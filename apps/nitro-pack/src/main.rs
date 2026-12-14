// SPDX-License-Identifier: GPL-3.0-or-later
//! `nitro-pack`: Open-Pod Nitro's tool for HD texture packs (`ROADMAP-NITRO.md` §1).
//!
//! - `chapters`: a track's texture chapters, their pages and named regions.
//! - `tunnel`: the route sectors at a track's tunnel beacons and the pages they use.
//! - `export`: a chapter's pages as PNG files, the artists' starting point, with a manifest
//!   template.
//! - `reference`: a test pack: the pages enlarged smoothly ("agrandissement HD de référence")
//!   and normals guessed from their brightness. Not artwork: a test resource made from the
//!   player's own copy of the game, never to be shared.
//!
//! - `assemble`: a pack from pages enlarged by another tool (an AI upscaler such as
//!   Real-ESRGAN, run locally on `export`'s pages): the game's colour key restored, relief
//!   normals drawn from the enlarged detail.
//!
//! Everything written comes from the game's data: keep it out of the repository and of any
//! release.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use open_pod_data::{DirSource, GameData, locate_data_dir};
use open_pod_formats::AssetVariant;
use open_pod_formats::common::{FaceFill, TextureChapter};
use open_pod_formats::track::Track;
use open_pod_math::FixedVec3;
use open_pod_mesh::{RgbaImage, TextureAtlas};
use open_pod_nitro::png_io::write_png;
use open_pod_nitro::texture_pack::{MANIFEST, MAX_SCALE, Manifest, PageEntry};

/// Event types that open and close a tunnel in the track's beacon chains.
const TUNNEL_EVENTS: [&str; 2] = ["Tunnel Entree", "Tunnel Sortie"];
/// How far around a beacon's centre a sector's box still counts, in track units.
const TUNNEL_MARGIN: f32 = 5.0;
/// The note written beside every export.
const NOTICE: &str = "Ces fichiers proviennent des donnees de votre copie de POD. Usage local \
uniquement : ne pas les versionner, ne pas les publier, ne pas les redistribuer.\n";

/// Open-Pod Nitro: texture pages for HD packs.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    // Plain help string instead of a doc comment: clap prints it verbatim, so no Markdown.
    #[arg(
        long,
        value_name = "DIR",
        global = true,
        help = "The game's DATA directory [default: $OPEN_POD_DATA_DIR, else DATA beside the program or in the current directory]"
    )]
    data: Option<PathBuf>,

    /// The track's files: bl4 (3dfx, the game's default) or bl3 (Software).
    #[arg(long, value_enum, default_value = "bl4", global = true)]
    variant: Variant,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// List a track's texture chapters.
    Chapters {
        /// Track, by file name (BELTANE).
        #[arg(long, default_value = "BELTANE")]
        track: String,
    },
    /// List the route sectors at the track's tunnel beacons and the pages they use.
    Tunnel {
        /// Track, by file name.
        #[arg(long, default_value = "BELTANE")]
        track: String,
    },
    /// Write a chapter's pages as PNG files, with a manifest template.
    Export {
        /// A car, by file name (`AV1`…), whose texture chapter to take instead of a track's.
        #[arg(long, conflicts_with = "chapter")]
        car: Option<String>,
        /// Track, by file name.
        #[arg(long, default_value = "BELTANE")]
        track: String,
        /// Chapter, by name [default: the route's].
        #[arg(long)]
        chapter: Option<String>,
        /// Folder to write to.
        #[arg(long)]
        out: PathBuf,
    },
    /// Write a test pack: pages enlarged smoothly, normals from their brightness.
    Reference {
        /// Track, by file name.
        #[arg(long, default_value = "BELTANE")]
        track: String,
        /// Chapter, by name [default: the route's].
        #[arg(long)]
        chapter: Option<String>,
        /// Pages, from 0 [default: the tunnel's pages for the route, else every page].
        #[arg(long, value_delimiter = ',')]
        pages: Vec<usize>,
        /// How much larger: 2, 4 or 8.
        #[arg(long, default_value_t = 4)]
        scale: u32,
        /// How steep the guessed relief is.
        #[arg(long, default_value_t = 2.0)]
        strength: f32,
        /// Folder to write the pack to.
        #[arg(long)]
        out: PathBuf,
    },
    /// Make a pack from enlarged pages (`NN.png`, as `export` names them), with relief normals.
    Assemble {
        /// A car, by file name (`AV1`…), whose texture chapter to take instead of a track's.
        #[arg(long, conflicts_with = "chapter")]
        car: Option<String>,
        /// Track, by file name.
        #[arg(long, default_value = "BELTANE")]
        track: String,
        /// Chapter, by name [default: the route's].
        #[arg(long)]
        chapter: Option<String>,
        /// Folder of the enlarged pages; pages missing there keep the game's.
        #[arg(long)]
        from: PathBuf,
        /// How steep the relief is, per texel of the game's page (whatever the enlargement).
        #[arg(long, default_value_t = 6.0)]
        strength: f32,
        /// Enlarged texels the height is smoothed over (noise), 0 for none [default: a quarter
        /// of the enlargement, at least 1].
        #[arg(long)]
        smooth: Option<usize>,
        /// Texels of the game's page over which the light painted in the pages is taken out of
        /// the height; 0 keeps it.
        #[arg(long, default_value_t = 6)]
        flatten: usize,
        /// Folder to write the pack to.
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Variant {
    Bl3,
    Bl4,
}

impl From<Variant> for AssetVariant {
    fn from(variant: Variant) -> Self {
        match variant {
            Variant::Bl3 => Self::Software,
            Variant::Bl4 => Self::Voodoo,
        }
    }
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let cli = Cli::parse();
    let root = locate_data_dir(cli.data.as_deref())
        .context("POD data directory not found: pass --data or set OPEN_POD_DATA_DIR")?;
    let data = GameData::new(DirSource::new(root));
    let variant = cli.variant.into();
    match cli.command {
        Command::Chapters { track } => {
            let track = load_track(&data, variant, &track)?;
            for (name, chapter) in chapters(&track) {
                println!(
                    "{name}: {} pages of {} texels",
                    chapter.page_count(),
                    chapter.page_size
                );
                for (page, regions) in chapter.regions.iter().enumerate() {
                    let names: Vec<_> = regions.iter().map(|r| r.name.as_str()).collect();
                    println!("  page {page}: {}", names.join(", "));
                }
            }
        }
        Command::Tunnel { track } => {
            let track = load_track(&data, variant, &track)?;
            let sectors = tunnel_sectors(&track);
            if sectors.is_empty() {
                println!("no tunnel beacons");
            }
            for (sector, pages) in &sectors {
                println!("sector {sector}: pages {pages:?}");
            }
            println!("route pages in the tunnel: {:?}", tunnel_pages(&sectors));
        }
        Command::Export {
            car,
            track,
            chapter,
            out,
        } => {
            let (name, chapter) =
                source(&data, variant, car.as_deref(), &track, chapter.as_deref())?;
            export(&name, &chapter, &out)?;
        }
        Command::Reference {
            track,
            chapter,
            pages,
            scale,
            strength,
            out,
        } => {
            if !(scale.is_power_of_two() && (2..=MAX_SCALE).contains(&scale)) {
                bail!("--scale {scale}: 2, 4 or 8");
            }
            let track = load_track(&data, variant, &track)?;
            let (name, chapter_data) = pick(&track, chapter.as_deref())?;
            let pages = if !pages.is_empty() {
                pages
            } else if chapter.is_none() {
                let tunnel = tunnel_pages(&tunnel_sectors(&track));
                if tunnel.is_empty() {
                    (0..chapter_data.page_count()).collect()
                } else {
                    tunnel
                }
            } else {
                (0..chapter_data.page_count()).collect()
            };
            reference(&name, chapter_data, &pages, scale, strength, &out)?;
        }
        Command::Assemble {
            car,
            track,
            chapter,
            from,
            strength,
            smooth,
            flatten,
            out,
        } => {
            let (name, chapter) =
                source(&data, variant, car.as_deref(), &track, chapter.as_deref())?;
            let relief = Relief {
                strength,
                smooth,
                flatten,
            };
            assemble(&name, &chapter, &from, relief, &out)?;
        }
    }
    Ok(())
}

fn load_track(data: &GameData<DirSource>, variant: AssetVariant, id: &str) -> Result<Track> {
    let tracks = data.tracks(variant).context("track list")?;
    let entry = (tracks.iter())
        .find(|t| t.id.eq_ignore_ascii_case(id))
        .with_context(|| format!("no track {id} in this variant's files"))?;
    data.load_track(entry)
        .with_context(|| format!("loading {}", entry.id))
}

/// The chapter to work on and its name: `car`'s if given, else `track`'s `chapter`.
fn source(
    data: &GameData<DirSource>,
    variant: AssetVariant,
    car: Option<&str>,
    track: &str,
    chapter: Option<&str>,
) -> Result<(String, TextureChapter)> {
    if let Some(id) = car {
        let cars = data.cars(variant).context("car list")?;
        let entry = (cars.iter())
            .find(|c| c.id.eq_ignore_ascii_case(id))
            .with_context(|| format!("no car {id} in this variant's files"))?;
        let car = data
            .load_car(entry)
            .with_context(|| format!("loading {}", entry.id))?;
        let textures = (car.models.textures)
            .with_context(|| format!("{id} has no textures (Gouraud only)"))?;
        return Ok((car.models.texture_name, textures));
    }
    let track = load_track(data, variant, track)?;
    let (name, chapter) = pick(&track, chapter)?;
    Ok((name, chapter.clone()))
}

/// The track's chapters by name: the route's first, then the decorations'.
fn chapters(track: &Track) -> Vec<(String, &TextureChapter)> {
    let mut out = vec![(track.route.texture_name.clone(), &track.route.textures)];
    if let Some(environment) = &track.environment {
        for descriptor in &environment.descriptors {
            if !out.iter().any(|(name, _)| *name == descriptor.texture_name) {
                out.push((descriptor.texture_name.clone(), &descriptor.textures));
            }
        }
    }
    out
}

fn pick<'a>(track: &'a Track, name: Option<&str>) -> Result<(String, &'a TextureChapter)> {
    let all = chapters(track);
    match name {
        None => Ok(all.into_iter().next().expect("the route's chapter")),
        Some(name) => (all.into_iter())
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .with_context(|| format!("no chapter {name}; `chapters` lists them")),
    }
}

/// A beacon's centre.
fn centre(corners: &[FixedVec3; 4]) -> [f32; 3] {
    let mut c = [0.0; 3];
    for corner in corners {
        c[0] += corner.x.to_f32() / 4.0;
        c[1] += corner.y.to_f32() / 4.0;
        c[2] += corner.z.to_f32() / 4.0;
    }
    c
}

/// The route sectors whose box holds a tunnel beacon's centre, with the route pages each one's
/// faces use.
fn tunnel_sectors(track: &Track) -> BTreeMap<usize, Vec<usize>> {
    let mut out = BTreeMap::new();
    let Some(beacons) = &track.forward.beacons else {
        return out;
    };
    let is_tunnel = |kind: usize| {
        (track.event_types.get(kind)).is_some_and(|name| {
            TUNNEL_EVENTS
                .iter()
                .any(|t| name.trim().eq_ignore_ascii_case(t))
        })
    };
    for beacon in &beacons.beacons {
        let mut next = beacon.event_forward;
        let mut tunnel = false;
        let mut steps = 0;
        while let Some(index) = next
            && steps < beacons.events.len()
        {
            let Some(event) = beacons.events.get(index) else {
                break;
            };
            tunnel |= is_tunnel(event.kind);
            next = event.next;
            steps += 1;
        }
        if !tunnel {
            continue;
        }
        let at = centre(&beacon.corners);
        for (s, sector) in track.route.sectors.iter().enumerate() {
            let (lo, hi) = (sector.bbox_min, sector.bbox_max);
            let inside = [(lo.x, hi.x), (lo.y, hi.y), (lo.z, hi.z)]
                .iter()
                .zip(at)
                .all(|(&(lo, hi), v)| {
                    v >= lo.to_f32() - TUNNEL_MARGIN && v <= hi.to_f32() + TUNNEL_MARGIN
                });
            if inside {
                let mut pages: Vec<usize> = (sector.mesh.faces.iter())
                    .filter_map(|face| match face.fill {
                        FaceFill::Texture { page, .. } => Some(page as usize),
                        FaceFill::Color(_) => None,
                    })
                    .collect();
                pages.sort_unstable();
                pages.dedup();
                out.insert(s, pages);
            }
        }
    }
    out
}

fn tunnel_pages(sectors: &BTreeMap<usize, Vec<usize>>) -> Vec<usize> {
    let mut pages: Vec<usize> = sectors.values().flatten().copied().collect();
    pages.sort_unstable();
    pages.dedup();
    pages
}

/// Page `page` of the chapter's atlas.
fn page_image(atlas: &TextureAtlas, page: usize) -> RgbaImage {
    let size = atlas.image().width();
    let mut out = RgbaImage::filled(size, size, [0; 4]);
    for y in 0..size {
        for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
            *pixel = atlas.image().get(x, page * size + y);
        }
    }
    out
}

fn file_stem(chapter: &str) -> String {
    let stem: String = (chapter.chars())
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    stem.to_ascii_lowercase()
}

fn export(name: &str, chapter: &TextureChapter, out: &Path) -> Result<()> {
    let atlas = TextureAtlas::from_chapter(Some(chapter));
    let stem = file_stem(name);
    let mut template = format!(
        "# Pages de {name} : {} pages de {} texels.\n# Pour un pack, reprendre ce fichier, \
         fixer scale et pointer color/normal/roughness sur les images HD.\nname = \"{name}\"\n\
         scale = 4\n",
        atlas.page_count(),
        atlas.image().width()
    );
    for page in 0..atlas.page_count() {
        let file = format!("{stem}/{page:02}.png");
        write_png(&out.join(&file), &page_image(&atlas, page))?;
        let regions: Vec<_> = (chapter.regions.get(page).into_iter().flatten())
            .map(|r| {
                format!(
                    "{} ({},{})-({},{})",
                    r.name, r.left, r.top, r.right, r.bottom
                )
            })
            .collect();
        let _ = write!(
            template,
            "\n# {file}: {}\n# [[page]]\n# chapter = \"{name}\"\n# page = {page}\n\
             # color = \"hd/{stem}/{page:02}.png\"\n# normal = \"hd/{stem}/{page:02}_n.png\"\n",
            regions.join("; ")
        );
    }
    std::fs::write(out.join("pack.template.toml"), template)?;
    std::fs::write(out.join("LISEZMOI.txt"), NOTICE)?;
    log::info!(
        "{} pages of {name} written to {}",
        atlas.page_count(),
        out.display()
    );
    Ok(())
}

fn reference(
    name: &str,
    chapter: &TextureChapter,
    pages: &[usize],
    scale: u32,
    strength: f32,
    out: &Path,
) -> Result<()> {
    let atlas = TextureAtlas::from_chapter(Some(chapter));
    let stem = file_stem(name);
    let mut manifest = Manifest {
        name: format!("{name}, reference x{scale} (test)"),
        scale,
        pages: Vec::new(),
    };
    for &page in pages {
        if page >= atlas.page_count() {
            bail!("{name} has {} pages: no page {page}", atlas.page_count());
        }
        let color =
            open_pod_nitro::texture_pack::smooth_enlarge(&page_image(&atlas, page), scale as usize);
        let normal = open_pod_nitro::texture_pack::normals_from_brightness(&color, strength);
        let (color_file, normal_file) = (
            PathBuf::from(format!("{stem}/{page:02}.png")),
            PathBuf::from(format!("{stem}/{page:02}_n.png")),
        );
        write_png(&out.join(&color_file), &color)?;
        write_png(&out.join(&normal_file), &normal)?;
        manifest.pages.push(PageEntry {
            chapter: name.to_owned(),
            page,
            color: Some(color_file),
            normal: Some(normal_file),
            scale: None,
            roughness: None,
        });
    }
    std::fs::write(out.join(MANIFEST), toml::to_string(&manifest)?)?;
    std::fs::write(out.join("LISEZMOI.txt"), NOTICE)?;
    log::info!(
        "test pack of {} pages of {name} written to {}",
        pages.len(),
        out.display()
    );
    Ok(())
}

/// How `assemble` draws relief from the enlarged pages.
#[derive(Clone, Copy, Debug)]
struct Relief {
    strength: f32,
    smooth: Option<usize>,
    flatten: usize,
}

fn assemble(
    name: &str,
    chapter: &TextureChapter,
    from: &Path,
    relief: Relief,
    out: &Path,
) -> Result<()> {
    let atlas = TextureAtlas::from_chapter(Some(chapter));
    let size = atlas.image().width();
    let stem = file_stem(name);
    let mut scale = None;
    let mut pages = Vec::new();
    for page in 0..atlas.page_count() {
        let source = from.join(format!("{page:02}.png"));
        if !source.is_file() {
            continue;
        }
        let enlarged = open_pod_nitro::png_io::read_png(&source)
            .with_context(|| format!("reading {}", source.display()))?;
        let page_scale = enlarged.width() / size;
        if enlarged.width() != size * page_scale || enlarged.height() != enlarged.width() {
            bail!(
                "{}: {}×{} is not a square multiple of {size}",
                source.display(),
                enlarged.width(),
                enlarged.height()
            );
        }
        if *scale.get_or_insert(page_scale) != page_scale {
            bail!("{}: every page must be enlarged as much", source.display());
        }
        let original = page_image(&atlas, page);
        let color = open_pod_nitro::texture_pack::keep_color_key(&enlarged, &original, page_scale);
        // The settings are per game texel: as steep and as broad at any enlargement.
        let normal = open_pod_nitro::texture_pack::normals_from_detail(
            &color,
            relief.strength * page_scale as f32,
            relief.smooth.unwrap_or((page_scale / 4).max(1)),
            relief.flatten * page_scale,
        );
        let roughness = open_pod_nitro::texture_pack::roughness_from_color(&color);
        let (color_file, normal_file, roughness_file) = (
            PathBuf::from(format!("{stem}/{page:02}.png")),
            PathBuf::from(format!("{stem}/{page:02}_n.png")),
            PathBuf::from(format!("{stem}/{page:02}_r.png")),
        );
        write_png(&out.join(&color_file), &color)?;
        write_png(&out.join(&normal_file), &normal)?;
        write_png(&out.join(&roughness_file), &roughness)?;
        pages.push(PageEntry {
            chapter: name.to_owned(),
            page,
            color: Some(color_file),
            normal: Some(normal_file),
            scale: None,
            roughness: Some(roughness_file),
        });
    }
    let Some(scale) = scale else {
        bail!("no enlarged page (00.png, 01.png…) in {}", from.display());
    };
    let page_count = pages.len();
    let scale = u32::try_from(scale)?;
    if !(scale.is_power_of_two() && (2..=MAX_SCALE).contains(&scale)) {
        bail!("pages enlarged ×{scale}: 2, 4 or 8");
    }
    // Another chapter's pages already in the pack stay: a track and its cars share one pack.
    let mut manifest = Manifest {
        name: format!("{name}, enlarged x{scale}"),
        scale,
        pages: Vec::new(),
    };
    if let Ok(text) = std::fs::read_to_string(out.join(MANIFEST)) {
        let existing: Manifest = toml::from_str(&text)
            .with_context(|| format!("reading {}", out.join(MANIFEST).display()))?;
        // Pages of another scale than the pack's say theirs.
        if existing.scale != scale {
            for entry in &mut pages {
                entry.scale = Some(scale);
            }
        }
        manifest.scale = existing.scale;
        manifest.name = format!("{} + {name}", existing.name);
        manifest.pages = (existing.pages.into_iter())
            .filter(|entry| !entry.chapter.eq_ignore_ascii_case(name))
            .collect();
    }
    manifest.pages.extend(pages);
    std::fs::write(out.join(MANIFEST), toml::to_string(&manifest)?)?;
    std::fs::write(out.join("LISEZMOI.txt"), NOTICE)?;
    log::info!(
        "{} pages of {name} written to the pack in {}",
        page_count,
        out.display()
    );
    Ok(())
}
