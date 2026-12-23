// SPDX-License-Identifier: GPL-3.0-or-later
//! `interface-export` and `interface-assemble`: the menus' pictures and the fonts' glyph pages
//! (the HUD's cockpit among them) for an interface pack (`open_pod_nitro::ui_pack`).
//!
//! `interface-export` writes every distinct menu picture (`pictures/<hash>.png`), every glyph
//! page with its see-through texels bled (`glyphs/<file>_<chapter>_<page>.png`) and its
//! coverage apart (`glyph-alpha/…`), and `interface.toml`. An enlarger (Real-ESRGAN) makes a
//! copy of those three folders `scale` times larger; `interface-assemble` reads both and writes
//! the pack, see-through again where the game's pages are.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use open_pod_data::{DirSource, GameData};
use open_pod_formats::hud::FontFile;
use open_pod_mesh::RgbaImage;
use open_pod_nitro::png_io::{read_png, write_png, write_png_rgb};
use open_pod_nitro::texture_pack::{MANIFEST, MAX_SCALE, Manifest};
use open_pod_nitro::ui_pack::{
    ALPHA_DIR, GLYPH_DIR, GlyphPageEntry, INTERFACE_EXPORT, InterfaceExport, PICTURE_DIR,
    PictureEntry, TEXT_DIR, alpha_mask, bleed, deviation, font_file_pages, glyph_page_hash,
    picture_hash, text_masks, with_alpha,
};

use crate::{NOTICE, file_stem};

/// Where the game keeps its menu pictures, under the DATA folder.
const PICTURES: &str = "BINARY/MIMG";
/// How far see-through texels take their neighbours' colours, in texels of the game's page.
const BLEED_PASSES: usize = 16;

/// `interface-export`: the menus' pictures and the fonts' pages of the DATA folder `root`.
pub(crate) fn export(data: &GameData<DirSource>, root: &Path, out: &Path) -> Result<()> {
    let mut contents = InterfaceExport::default();
    let mut seen = BTreeSet::new();
    let mut files = Vec::new();
    picture_files(&root.join(PICTURES), &mut files)?;
    files.sort();
    std::fs::create_dir_all(out.join(PICTURE_DIR))?;
    for file in &files {
        let bytes = std::fs::read(file).with_context(|| format!("reading {}", file.display()))?;
        // Not every `.img` is the menus' format (`PRGS.IMG`): the game does not read those here.
        let pictures = match open_pod_formats::picture::parse(&bytes) {
            Ok(pictures) => pictures,
            Err(error) => {
                log::warn!("{} skipped: {error}", file.display());
                continue;
            }
        };
        let name = file
            .strip_prefix(root.join(PICTURES))
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        for picture in pictures {
            if picture.width == 0 || picture.height == 0 {
                continue;
            }
            let hash = picture_hash(&picture);
            if !seen.insert(hash.clone()) {
                continue;
            }
            let image_path = PathBuf::from(format!("{PICTURE_DIR}/{hash}.png"));
            let mut image = RgbaImage::filled(picture.width, picture.height, [0, 0, 0, 255]);
            for (y, row) in picture.pixels.chunks_exact(picture.width).enumerate() {
                for (pixel, &[r, g, b]) in image.row_mut(y).iter_mut().zip(row) {
                    *pixel = [r, g, b, 255];
                }
            }
            write_png_rgb(&out.join(&image_path), &image)?;
            contents.pictures.push(PictureEntry {
                hash,
                width: picture.width,
                height: picture.height,
                image: image_path,
                scale: None,
                source: Some(format!("{name} #{}", picture.id)),
            });
        }
    }
    std::fs::create_dir_all(out.join(GLYPH_DIR))?;
    std::fs::create_dir_all(out.join(ALPHA_DIR))?;
    let fonts: [(&str, FontFile); 2] = [
        ("hud", data.load_hud_fonts().context("HUD fonts")?),
        ("menu", data.load_menu_fonts().context("menu fonts")?),
    ];
    for (file, fonts) in &fonts {
        for ((chapter, page), mask) in text_masks(fonts) {
            let name = format!("{file}_{}_{page:02}.png", file_stem(&chapter));
            write_png_rgb(&out.join(TEXT_DIR).join(&name), &mask)?;
        }
        for ((chapter, page), image) in font_file_pages(fonts) {
            let name = format!("{file}_{}_{page:02}.png", file_stem(&chapter));
            write_png(
                &out.join(GLYPH_DIR).join(&name),
                &bleed(&image, BLEED_PASSES),
            )?;
            write_png_rgb(&out.join(ALPHA_DIR).join(&name), &alpha_mask(&image))?;
            contents.glyph_pages.push(GlyphPageEntry {
                hash: Some(glyph_page_hash(&image)),
                chapter,
                page,
                image: PathBuf::from(format!("{GLYPH_DIR}/{name}")),
                scale: None,
            });
        }
    }
    std::fs::write(out.join(INTERFACE_EXPORT), toml::to_string(&contents)?)?;
    std::fs::write(out.join("LISEZMOI.txt"), NOTICE)?;
    log::info!(
        "{} menu pictures (from {} files) and {} glyph pages written to {}",
        contents.pictures.len(),
        files.len(),
        contents.glyph_pages.len(),
        out.display()
    );
    Ok(())
}

/// The `.img` files under `dir`, any case, in every subfolder.
fn picture_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(dir).with_context(|| format!("listing {}", dir.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            picture_files(&path, out)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("img"))
        {
            out.push(path);
        }
    }
    Ok(())
}

/// How `interface-assemble` treats the glyph pages' edges, and which enlargements it takes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Edges {
    /// How much steeper than the enlarged coverage the edge is (1 keeps it).
    pub(crate) sharpness: f32,
    /// The most an enlargement may stray from the game's picture ([`deviation`]) to be taken;
    /// beyond, the picture keeps the game's (an enlarger's broken output).
    pub(crate) max_deviation: f32,
}

/// Whether an enlargement is close enough to the game's picture; logs it when not.
fn faithful(
    file: &Path,
    enlarged: &RgbaImage,
    original: &RgbaImage,
    k: usize,
    edges: Edges,
) -> bool {
    let strays = deviation(enlarged, original, k);
    if strays > edges.max_deviation {
        log::warn!(
            "{}: strays {strays:.3} from the game's picture (most {}): left out",
            file.display(),
            edges.max_deviation
        );
        return false;
    }
    true
}

/// `interface-assemble`: the pack in `out` from the export `export` and its enlargement `from`
/// (the same folders, `scale` times larger). Pictures missing from `from` keep the game's; a
/// pack already in `out` keeps its track pages.
pub(crate) fn assemble(
    export: &Path,
    from: &Path,
    scale: u32,
    edges: Edges,
    out: &Path,
) -> Result<()> {
    if !(scale.is_power_of_two() && (2..=MAX_SCALE).contains(&scale)) {
        bail!("--scale {scale}: 2, 4 or 8");
    }
    let text = std::fs::read_to_string(export.join(INTERFACE_EXPORT))
        .with_context(|| format!("reading {}", export.join(INTERFACE_EXPORT).display()))?;
    let contents: InterfaceExport = toml::from_str(&text)?;
    std::fs::create_dir_all(out.join(PICTURE_DIR))?;
    std::fs::create_dir_all(out.join(GLYPH_DIR))?;
    let dirs = Dirs { export, from, out };
    let mut pictures = Vec::new();
    for entry in &contents.pictures {
        if assemble_picture(dirs, entry, scale, edges)? {
            pictures.push(entry.clone());
        }
    }
    let mut glyph_pages = Vec::new();
    for entry in &contents.glyph_pages {
        if assemble_glyph_page(dirs, entry, scale, edges)? {
            glyph_pages.push(entry.clone());
        }
    }
    log::info!(
        "{} of {} menu pictures and {} of {} glyph pages written to the pack in {}",
        pictures.len(),
        contents.pictures.len(),
        glyph_pages.len(),
        contents.glyph_pages.len(),
        out.display()
    );
    write_manifest(out, scale, pictures, glyph_pages)
}

/// `interface-assemble`'s folders: the export, its enlargement, the pack.
#[derive(Clone, Copy)]
struct Dirs<'a> {
    export: &'a Path,
    from: &'a Path,
    out: &'a Path,
}

/// A menu picture's enlargement into the pack; false if there is none or it strays.
fn assemble_picture(
    dirs: Dirs<'_>,
    entry: &PictureEntry,
    scale: u32,
    edges: Edges,
) -> Result<bool> {
    let k = scale as usize;
    let enlarged = dirs.from.join(&entry.image);
    if !enlarged.exists() {
        return Ok(false);
    }
    let image = read_png(&enlarged)?;
    if (image.width(), image.height()) != (entry.width * k, entry.height * k) {
        bail!(
            "{}: {} × {}, ×{scale} needs {} × {}",
            enlarged.display(),
            image.width(),
            image.height(),
            entry.width * k,
            entry.height * k
        );
    }
    let original = read_png(&dirs.export.join(&entry.image))?;
    if !faithful(&enlarged, &image, &original, k, edges) {
        return Ok(false);
    }
    std::fs::copy(&enlarged, dirs.out.join(&entry.image))?;
    Ok(true)
}

/// A glyph page's enlargement into the pack, see-through again; false if there is none or its
/// colours stray. A missing or straying enlarged coverage gives way to the game's, smoothly
/// enlarged.
fn assemble_glyph_page(
    dirs: Dirs<'_>,
    entry: &GlyphPageEntry,
    scale: u32,
    edges: Edges,
) -> Result<bool> {
    let k = scale as usize;
    let Some(name) = entry.image.file_name() else {
        return Ok(false);
    };
    let color_file = dirs.from.join(GLYPH_DIR).join(name);
    if !color_file.exists() {
        return Ok(false);
    }
    let color = read_png(&color_file)?;
    let coverage = read_png(&dirs.export.join(ALPHA_DIR).join(name))?;
    let side = coverage.width() * k;
    if (color.width(), color.height()) != (side, side) {
        bail!(
            "{}: {} × {}, ×{scale} needs {side} × {side}",
            color_file.display(),
            color.width(),
            color.height()
        );
    }
    let bled = read_png(&dirs.export.join(&entry.image))?;
    if !faithful(&color_file, &color, &bled, k, edges) {
        return Ok(false);
    }
    // The game's page's coverage, as alpha.
    let mut original = coverage.clone();
    for y in 0..original.height() {
        for pixel in original.row_mut(y) {
            pixel[3] = pixel[0];
        }
    }
    let smooth = || open_pod_nitro::texture_pack::smooth_enlarge(&coverage, k);
    let mask_file = dirs.from.join(ALPHA_DIR).join(name);
    let mask = if mask_file.exists() {
        let mask = read_png(&mask_file)?;
        if (mask.width(), mask.height()) != (side, side) {
            bail!("{}: not {side} × {side}", mask_file.display());
        }
        if faithful(&mask_file, &mask, &coverage, k, edges) {
            mask
        } else {
            smooth()
        }
    } else {
        smooth()
    };
    let page = with_alpha(&color, &mask, &original, k, edges.sharpness);
    write_png(&dirs.out.join(&entry.image), &page)?;
    Ok(true)
}

/// `pack.toml` with the interface's entries; a pack already there keeps its name, scale and
/// track pages (the entries then say their own scale if it differs).
fn write_manifest(
    out: &Path,
    scale: u32,
    mut pictures: Vec<PictureEntry>,
    mut glyph_pages: Vec<GlyphPageEntry>,
) -> Result<()> {
    let mut manifest = Manifest {
        name: format!("Interface x{scale}"),
        scale,
        pages: Vec::new(),
        pictures: Vec::new(),
        glyph_pages: Vec::new(),
        skies: Vec::new(),
        panoramas: Vec::new(),
    };
    if let Ok(text) = std::fs::read_to_string(out.join(MANIFEST)) {
        let existing: Manifest = toml::from_str(&text)
            .with_context(|| format!("reading {}", out.join(MANIFEST).display()))?;
        if existing.scale != scale {
            for entry in &mut pictures {
                entry.scale = Some(scale);
            }
            for entry in &mut glyph_pages {
                entry.scale = Some(scale);
            }
        }
        manifest.scale = existing.scale;
        manifest.name = existing.name;
        manifest.pages = existing.pages;
    }
    manifest.pictures = pictures;
    manifest.glyph_pages = glyph_pages;
    std::fs::write(out.join(MANIFEST), toml::to_string(&manifest)?)?;
    std::fs::write(out.join("LISEZMOI.txt"), NOTICE)?;
    Ok(())
}
