// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro's interface in HD: a texture pack's pictures for the menus' screens and
//! previews, and for the fonts' glyph pages, whose pictures include the HUD's cockpit (dials,
//! panels, the damage outline). Only the resolution changes: each picture is drawn in the place
//! and at the size of the game's, which the layout keeps addressing in the game's pixels.
//!
//! The same `pack.toml` as the textures' ([`crate::texture_pack`]), with two more tables:
//!
//! ```toml
//! [[picture]]                    # a menu picture
//! hash = "0123456789abcdef"      # picture_hash of the game's picture
//! width = 640                    # the game's picture's size
//! height = 480
//! image = "pictures/0123456789abcdef.png"   # scale × the size, RGB or RGBA (opaque)
//! scale = 4                      # optional, else the pack's
//! source = "French/0.img #1"     # optional, for people
//!
//! [[glyph_page]]                 # a page of a font file (HABILAGE.BP3, FNT_MENU.BP3)
//! chapter = "habille"            # the chapter, as the font file names it (case ignored)
//! page = 0
//! hash = "fedcba9876543210"      # optional: glyph_page_hash of the game's page
//! image = "glyphs/habille_00.png"   # scale × 256, RGBA, see-through where nothing is drawn
//! ```
//!
//! A picture is found by its fingerprint only: the menus' screens come in a folder per language
//! and several files share pictures, so the hash is what names one. A picture the pack does not
//! have keeps the game's. `nitro.toml`'s `[interface] pack` chooses the pack, apart from the
//! tracks' `[textures] pack` (one folder may serve both).
//!
//! The HUD's pages are see-through around their drawings (palette index 0). An enlarger blurs
//! that edge both ways, a dark halo where see-through black bleeds in, ghosts where it does not:
//! [`bleed`] gives the see-through texels their neighbours' colours before enlarging, and
//! [`with_alpha`] makes the coverage again from an enlargement of the alpha alone, sharp and
//! nowhere beyond the game's drawing.

use std::path::{Path, PathBuf};

use open_pod_formats::hud::FontFile;
use open_pod_formats::image::MenuImage;
use open_pod_mesh::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::fonts::{Pages, original_page};
use crate::png_io::read_png;
use crate::texture_pack::{Fnv, PackError, TexturePack};

/// A menu picture in a pack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PictureEntry {
    /// [`picture_hash`] of the game's picture.
    pub hash: String,
    /// The game's picture's width, in pixels.
    pub width: usize,
    /// Its height.
    pub height: usize,
    /// The HD picture, relative to the pack's folder: `scale` × the size.
    pub image: PathBuf,
    /// How much larger than the game's, if not the pack's `scale`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    /// Where the game has it, for people reading the manifest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// A glyph page in a pack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlyphPageEntry {
    /// The font file's chapter, by name; case does not matter.
    pub chapter: String,
    /// The page, from 0.
    pub page: usize,
    /// The HD page, relative to the pack's folder: `scale` × the game's page, RGBA.
    pub image: PathBuf,
    /// How much larger than the game's, if not the pack's `scale`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    /// [`glyph_page_hash`] of the game's page: the entry then replaces only a page with those
    /// texels. Without, it replaces the named page whatever it holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
}

/// A fingerprint of a menu picture: FNV-1a (64 bits) of its width, height (32-bit little
/// endian) and RGB pixels, in 16 hex digits.
#[must_use]
pub fn picture_hash(picture: &MenuImage) -> String {
    let mut hash = Fnv::new();
    for side in [picture.width, picture.height] {
        hash.write(&u32::try_from(side).unwrap_or(u32::MAX).to_le_bytes());
    }
    for pixel in &picture.pixels {
        hash.write(pixel);
    }
    hash.hex()
}

/// A fingerprint of a glyph page as RGBA ([`original_page`]): FNV-1a (64 bits) of its texels,
/// row by row, in 16 hex digits.
#[must_use]
pub fn glyph_page_hash(page: &RgbaImage) -> String {
    let mut hash = Fnv::new();
    hash.write(page.as_bytes());
    hash.hex()
}

impl TexturePack {
    /// Whether the pack has pictures for the interface.
    #[must_use]
    pub fn has_interface(&self) -> bool {
        let manifest = self.manifest();
        !(manifest.pictures.is_empty() && manifest.glyph_pages.is_empty())
    }

    /// The pack's picture for a menu picture, opaque, a whole number of times its size; none if
    /// the pack has none.
    pub fn hd_picture(&self, picture: &MenuImage) -> Result<Option<RgbaImage>, PackError> {
        let manifest = self.manifest();
        if manifest.pictures.is_empty() {
            return Ok(None);
        }
        let hash = picture_hash(picture);
        let Some(entry) = (manifest.pictures.iter().rev()).find(|entry| {
            entry.hash.eq_ignore_ascii_case(&hash)
                && entry.width == picture.width
                && entry.height == picture.height
        }) else {
            return Ok(None);
        };
        let scale = entry.scale.unwrap_or(manifest.scale) as usize;
        let mut image = self.sized(
            &entry.image,
            (picture.width * scale, picture.height * scale),
        )?;
        // The game draws its pictures opaque.
        for y in 0..image.height() {
            for pixel in image.row_mut(y) {
                pixel[3] = u8::MAX;
            }
        }
        Ok(Some(image))
    }

    /// The pack's glyph pages for a font file's pages, by chapter (as the file names it) and
    /// page; notes say which entries could not be used and why (those pages keep the game's).
    #[must_use]
    pub fn hd_glyph_pages(&self, file: &FontFile) -> (Pages, Vec<String>) {
        let manifest = self.manifest();
        let mut pages = Pages::new();
        let mut notes = Vec::new();
        if manifest.glyph_pages.is_empty() {
            return (pages, notes);
        }
        for chapter in &file.chapters {
            let size = chapter.chapter.page_size;
            for index in 0..chapter.chapter.pages.len() {
                let Some(original) = original_page(&chapter.chapter, index) else {
                    continue;
                };
                let mut hash = None;
                let entry = (manifest.glyph_pages.iter().rev()).find(|entry| {
                    entry.chapter.eq_ignore_ascii_case(&chapter.name)
                        && entry.page == index
                        && entry.hash.as_ref().is_none_or(|wanted| {
                            hash.get_or_insert_with(|| glyph_page_hash(&original))
                                .eq_ignore_ascii_case(wanted)
                        })
                });
                let Some(entry) = entry else { continue };
                let scale = entry.scale.unwrap_or(manifest.scale) as usize;
                match self.sized(&entry.image, (size * scale, size * scale)) {
                    Ok(image) => {
                        pages.insert((chapter.name.clone(), index), image);
                    }
                    Err(error) => notes.push(format!("{} page {index}: {error}", chapter.name)),
                }
            }
        }
        (pages, notes)
    }

    /// A pack picture, which must be `(width, height)`.
    fn sized(&self, file: &Path, (width, height): (usize, usize)) -> Result<RgbaImage, PackError> {
        let path = self.root().join(file);
        let picture = read_png(&path)?;
        if picture.width() != width || picture.height() != height {
            return Err(PackError::PictureSize {
                path,
                width: picture.width(),
                height: picture.height(),
                wanted: (width, height),
            });
        }
        Ok(picture)
    }
}

/// See-through texels given the colour of the nearest drawn ones, everything opaque: what an
/// enlarger is given, so that a drawing's edge does not blend with the see-through colour. Each
/// pass spreads the drawn colours one texel further (the mean of the coloured neighbours);
/// texels beyond `passes` take the drawing's mean colour.
#[must_use]
pub fn bleed(page: &RgbaImage, passes: usize) -> RgbaImage {
    let (width, height) = (page.width(), page.height());
    let mut out = page.clone();
    let mut known: Vec<bool> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| page.get(x, y)[3] != 0)
        .collect();
    let mut sum = [0u64; 3];
    let mut count = 0u64;
    for (index, &drawn) in known.iter().enumerate() {
        if drawn {
            let pixel = page.get(index % width, index / width);
            for (total, &channel) in sum.iter_mut().zip(&pixel[..3]) {
                *total += u64::from(channel);
            }
            count += 1;
        }
    }
    let mean = sum.map(|total| u8::try_from(total / count.max(1)).unwrap_or(u8::MAX));
    for _ in 0..passes {
        let mut next = known.clone();
        let mut changed = false;
        for y in 0..height {
            for x in 0..width {
                if known[y * width + x] {
                    continue;
                }
                let mut total = [0u32; 3];
                let mut n = 0u32;
                for (dx, dy) in NEIGHBOURS {
                    let (Some(nx), Some(ny)) = (x.checked_add_signed(dx), y.checked_add_signed(dy))
                    else {
                        continue;
                    };
                    if nx >= width || ny >= height || !known[ny * width + nx] {
                        continue;
                    }
                    let pixel = out.get(nx, ny);
                    for (t, &channel) in total.iter_mut().zip(&pixel[..3]) {
                        *t += u32::from(channel);
                    }
                    n += 1;
                }
                if n > 0 {
                    let color = total.map(|t| u8::try_from(t / n).unwrap_or(u8::MAX));
                    out.row_mut(y)[x] = [color[0], color[1], color[2], 0];
                    next[y * width + x] = true;
                    changed = true;
                }
            }
        }
        known = next;
        if !changed {
            break;
        }
    }
    for y in 0..height {
        for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
            if !known[y * width + x] {
                *pixel = [mean[0], mean[1], mean[2], 0];
            }
            pixel[3] = u8::MAX;
        }
    }
    out
}

/// The eight neighbours of a texel.
const NEIGHBOURS: [(isize, isize); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// A page's coverage as an opaque grey picture: white drawn, black see-through. Enlarged apart
/// from the colours, it gives [`with_alpha`] its edges.
#[must_use]
pub fn alpha_mask(page: &RgbaImage) -> RgbaImage {
    let mut out = RgbaImage::filled(page.width(), page.height(), [0, 0, 0, u8::MAX]);
    for y in 0..page.height() {
        for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
            let alpha = page.get(x, y)[3];
            *pixel = [alpha, alpha, alpha, u8::MAX];
        }
    }
    out
}

/// An enlarged glyph page made see-through again: `color` (the enlargement of [`bleed`]'s
/// page) with the coverage of `mask` (the enlargement of [`alpha_mask`]'s), both `scale` × the
/// game's `original` page. The coverage is the mask's grey steepened by `sharpness` around its
/// middle (1 keeps the enlarger's edge, larger narrows it), nothing where the game's texel and
/// all eight neighbours are see-through (no ghost beyond the drawing), whole where they are all
/// drawn (no hole inside it).
#[must_use]
pub fn with_alpha(
    color: &RgbaImage,
    mask: &RgbaImage,
    original: &RgbaImage,
    scale: usize,
    sharpness: f32,
) -> RgbaImage {
    let (width, height) = (original.width(), original.height());
    let drawn = |x: usize, y: usize| original.get(x, y)[3] != 0;
    // Per game texel: Some(true) all drawn around, Some(false) none, None an edge.
    let mut around = vec![None; width * height];
    for y in 0..height {
        for x in 0..width {
            let mut all = drawn(x, y);
            let mut any = all;
            for (dx, dy) in NEIGHBOURS {
                let (Some(nx), Some(ny)) = (x.checked_add_signed(dx), y.checked_add_signed(dy))
                else {
                    continue;
                };
                if nx >= width || ny >= height {
                    continue;
                }
                let d = drawn(nx, ny);
                all &= d;
                any |= d;
            }
            around[y * width + x] = if all {
                Some(true)
            } else if any {
                None
            } else {
                Some(false)
            };
        }
    }
    let mut out = color.clone();
    for y in 0..out.height() {
        for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
            let alpha = match around[(y / scale) * width + x / scale] {
                Some(true) => u8::MAX,
                Some(false) => 0,
                None => {
                    let grey = f32::from(mask.get(x, y)[0]) / 255.0;
                    let steep = ((grey - 0.5) * sharpness + 0.5).clamp(0.0, 1.0);
                    (steep * 255.0).round() as u8
                }
            };
            pixel[3] = alpha;
        }
    }
    out
}

/// How far an enlargement strays from the picture it was made from: `enlarged` reduced to
/// `original`'s size (the mean of each `scale` × `scale` block) against `original`, the mean
/// difference of their colours, 0 (the same) to 1. An enlarger keeps the reduced picture close
/// (a few hundredths); a broken output (noise, another picture) strays far.
#[must_use]
pub fn deviation(enlarged: &RgbaImage, original: &RgbaImage, scale: usize) -> f32 {
    let (width, height) = (original.width(), original.height());
    if width == 0
        || height == 0
        || scale == 0
        || enlarged.width() != width * scale
        || enlarged.height() != height * scale
    {
        return 1.0;
    }
    let block = (scale * scale) as f32;
    let mut total = 0.0f64;
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0.0f32; 3];
            for dy in 0..scale {
                for dx in 0..scale {
                    let pixel = enlarged.get(x * scale + dx, y * scale + dy);
                    for (s, &c) in sum.iter_mut().zip(&pixel[..3]) {
                        *s += f32::from(c);
                    }
                }
            }
            let game = original.get(x, y);
            for (s, &c) in sum.iter().zip(&game[..3]) {
                total += f64::from((s / block - f32::from(c)).abs());
            }
        }
    }
    (total / (width * height * 3) as f64 / 255.0) as f32
}

/// What an export for an interface pack holds (`interface.toml` beside its pictures), from
/// which an enlarged copy is assembled into a pack.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterfaceExport {
    /// The menu pictures: `image` relative to the export (`pictures/<hash>.png`).
    #[serde(default, rename = "picture")]
    pub pictures: Vec<PictureEntry>,
    /// The glyph pages: `image` relative to the export (`glyphs/<chapter>_<page>.png`), its
    /// coverage beside in [`ALPHA_DIR`] under the same name.
    #[serde(default, rename = "glyph_page")]
    pub glyph_pages: Vec<GlyphPageEntry>,
}

/// The export's file of contents.
pub const INTERFACE_EXPORT: &str = "interface.toml";
/// The export's folder of menu pictures.
pub const PICTURE_DIR: &str = "pictures";
/// The export's folder of glyph pages, see-through texels bled.
pub const GLYPH_DIR: &str = "glyphs";
/// The export's folder of the glyph pages' coverage, grey.
pub const ALPHA_DIR: &str = "glyph-alpha";

/// Every page of every palettised chapter of a font file as RGBA, by chapter and page.
#[must_use]
pub fn font_file_pages(file: &FontFile) -> Vec<((String, usize), RgbaImage)> {
    file.chapters
        .iter()
        .flat_map(|chapter| {
            (0..chapter.chapter.pages.len()).filter_map(move |index| {
                Some((
                    (chapter.name.clone(), index),
                    original_page(&chapter.chapter, index)?,
                ))
            })
        })
        .collect()
}

/// The export's folder of the glyph pages' text masks ([`text_masks`]).
pub const TEXT_DIR: &str = "glyph-text";

/// Where a font file's pages hold letters: white over the letter and digit glyph boxes of the
/// fonts that write text (those with all ten digits or all 26 capitals), black elsewhere: the
/// HUD's pictures (panels, dials, position markers), which its fonts also reach through
/// punctuation characters. A generative retouch keeps the enlarger's letters there.
#[must_use]
pub fn text_masks(file: &FontFile) -> Vec<((String, usize), RgbaImage)> {
    let mut masks: Vec<((String, usize), RgbaImage)> = file
        .chapters
        .iter()
        .flat_map(|chapter| {
            let size = chapter.chapter.page_size;
            (0..chapter.chapter.pages.len()).map(move |index| {
                let black = RgbaImage::filled(size, size, [0, 0, 0, u8::MAX]);
                ((chapter.name.clone(), index), black)
            })
        })
        .collect();
    for font in &file.fonts {
        let has = |range: std::ops::RangeInclusive<u8>| {
            range
                .clone()
                .all(|c| font.glyphs.iter().any(|g| g.character == c))
        };
        if !(has(b'0'..=b'9') || has(b'A'..=b'Z')) {
            continue;
        }
        for glyph in &font.glyphs {
            let character = char::from(glyph.character);
            if !character.is_ascii_alphanumeric() {
                continue;
            }
            let Some((_, mask)) = masks.iter_mut().find(|((name, page), _)| {
                name.eq_ignore_ascii_case(&font.chapter) && *page == glyph.page
            }) else {
                continue;
            };
            let (width, height) = (mask.width() as i32, mask.height() as i32);
            for y in glyph.top.max(0)..=glyph.bottom.min(height - 1) {
                let row = mask.row_mut(y as usize);
                for x in glyph.left.max(0)..=glyph.right.min(width - 1) {
                    row[x as usize] = [u8::MAX; 4];
                }
            }
        }
    }
    masks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texture_pack::Manifest;

    fn picture(value: u8) -> MenuImage {
        MenuImage {
            id: 1,
            width: 2,
            height: 1,
            pixels: vec![[value, 0, 0], [0, value, 0]],
        }
    }

    #[test]
    fn a_picture_hash_depends_on_its_pixels_and_size() {
        assert_eq!(picture_hash(&picture(1)), picture_hash(&picture(1)));
        assert_ne!(picture_hash(&picture(1)), picture_hash(&picture(2)));
        let mut tall = picture(1);
        (tall.width, tall.height) = (1, 2);
        assert_ne!(picture_hash(&picture(1)), picture_hash(&tall));
        assert_eq!(picture_hash(&picture(1)).len(), 16);
    }

    #[test]
    fn bleeding_colours_the_see_through_texels_from_their_neighbours() {
        let mut page = RgbaImage::filled(4, 1, [0; 4]);
        page.row_mut(0)[0] = [200, 100, 50, 255];
        let bled = bleed(&page, 8);
        for x in 0..4 {
            assert_eq!(bled.get(x, 0), [200, 100, 50, 255], "texel {x}");
        }
        // Nothing drawn: the mean of nothing, opaque.
        let empty = bleed(&RgbaImage::filled(2, 2, [0; 4]), 2);
        assert_eq!(empty.get(1, 1)[3], 255);
    }

    #[test]
    fn the_alpha_stays_within_the_drawing() {
        // A 3 × 1 page: drawn, see-through, see-through; enlarged twice.
        let mut original = RgbaImage::filled(4, 1, [0; 4]);
        original.row_mut(0)[0] = [255, 255, 255, 255];
        let color = RgbaImage::filled(8, 2, [10, 20, 30, 255]);
        // A mask that leaks grey everywhere.
        let mask = RgbaImage::filled(8, 2, [200, 200, 200, 255]);
        let out = with_alpha(&color, &mask, &original, 2, 2.0);
        // Texel 0 and 1 are edges (a drawn texel among their neighbours): the mask, steepened.
        let edge = ((200.0 / 255.0 - 0.5) * 2.0 + 0.5f32).clamp(0.0, 1.0);
        assert_eq!(out.get(0, 0)[3], (edge * 255.0).round() as u8);
        assert_eq!(out.get(3, 1)[3], (edge * 255.0).round() as u8);
        // Texels 2 and 3 have no drawn neighbour: see-through whatever the mask says.
        assert_eq!(out.get(4, 0)[3], 0);
        assert_eq!(out.get(7, 1)[3], 0);
        assert_eq!(out.get(5, 0)[..3], [10, 20, 30]);
    }

    #[test]
    fn noise_strays_from_the_picture_an_enlargement_keeps_close() {
        let mut original = RgbaImage::filled(2, 2, [100, 100, 100, 255]);
        original.row_mut(0)[0] = [200, 50, 0, 255];
        let enlarged = crate::texture_pack::enlarge(&original, 4);
        assert!(deviation(&enlarged, &original, 4) < 1e-6);
        let mut noise = enlarged.clone();
        for y in 0..noise.height() {
            for (x, pixel) in noise.row_mut(y).iter_mut().enumerate() {
                *pixel = if (x + y) % 2 == 0 {
                    [255; 4]
                } else {
                    [0, 0, 0, 255]
                };
            }
        }
        assert!(deviation(&noise, &original, 4) > 0.1);
        assert_eq!(deviation(&enlarged, &original, 2), 1.0);
    }

    #[test]
    fn only_the_letters_of_a_writing_font_are_text() {
        use open_pod_formats::common::{ColorFormat, TextureChapter};
        use open_pod_formats::hud::{Font, FontChapter, Glyph};
        let glyph = |character, left| Glyph {
            character,
            page: 0,
            left,
            top: 0,
            right: left + 1,
            bottom: 1,
        };
        let digits = Font {
            name: "digits".into(),
            chapter: "hud.PAG".into(),
            glyphs: (0..10)
                .map(|i| glyph(b'0' + i, i32::from(i) * 2))
                .chain([glyph(b'!', 22)])
                .collect(),
        };
        let markers = Font {
            name: "markers".into(),
            chapter: "HUD.pag".into(),
            glyphs: vec![glyph(b'A', 26)],
        };
        let file = FontFile {
            chapters: vec![FontChapter {
                name: "hud.PAG".into(),
                chapter: TextureChapter {
                    regions: Vec::new(),
                    format: ColorFormat::Rgb565,
                    page_size: 32,
                    pages: vec![vec![0; 32 * 32 * 2]],
                },
            }],
            fonts: vec![markers, digits],
        };
        let masks = text_masks(&file);
        assert_eq!(masks.len(), 1);
        let mask = &masks[0].1;
        assert_eq!(mask.get(19, 1), [u8::MAX; 4], "the last digit");
        assert_eq!(mask.get(20, 0), [0, 0, 0, u8::MAX], "beside the digits");
        assert_eq!(mask.get(4, 2), [0, 0, 0, u8::MAX], "below the glyphs");
        assert_eq!(
            mask.get(22, 0),
            [0, 0, 0, u8::MAX],
            "a picture behind punctuation"
        );
        assert_eq!(
            mask.get(26, 0),
            [0, 0, 0, u8::MAX],
            "a font that does not write"
        );
    }

    #[test]
    fn a_pack_gives_a_menu_picture_by_its_hash() {
        let dir = std::env::temp_dir().join(format!("nitro-ui-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let game = picture(7);
        let hd = RgbaImage::filled(4, 2, [7, 8, 9, 0]);
        crate::png_io::write_png(&dir.join("p.png"), &hd).unwrap();
        let entry = PictureEntry {
            hash: picture_hash(&game),
            width: 2,
            height: 1,
            image: "p.png".into(),
            scale: None,
            source: None,
        };
        let manifest = Manifest {
            name: "ui".to_owned(),
            scale: 2,
            pages: Vec::new(),
            pictures: vec![entry.clone()],
            glyph_pages: Vec::new(),
            skies: Vec::new(),
            panoramas: Vec::new(),
        };
        let text = toml::to_string(&manifest).unwrap();
        assert!(text.contains("[[picture]]"), "{text}");
        let pack = TexturePack::new(&dir, toml::from_str(&text).unwrap()).unwrap();
        assert!(pack.has_interface());
        let image = pack.hd_picture(&game).unwrap().unwrap();
        // Drawn opaque, as the game draws its pictures.
        assert_eq!(image.get(3, 1), [7, 8, 9, 255]);
        assert!(pack.hd_picture(&picture(8)).unwrap().is_none());
        // A picture of the wrong size is an error.
        let wrong = TexturePack::new(
            &dir,
            Manifest {
                scale: 4,
                ..manifest
            },
        )
        .unwrap();
        assert!(wrong.hd_picture(&game).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
