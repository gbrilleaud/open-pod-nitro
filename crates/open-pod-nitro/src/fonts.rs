// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro's looks for the game's bitmap fonts: glyph pages larger than the game's
//! 256-texel ones, the glyphs at the same places scaled, which the renderer draws smooth
//! instead of the original pages drawn crisp (`open_pod_render::GlyphPages`). Layout, widths
//! and spacing stay the game's: only the pictures change.
//!
//! [`FontStyle::Vector`] redraws letters, digits and punctuation from a freely licensed vector
//! font, in the original glyph's box, colours and outline; the HUD's pictures (dials, panels)
//! keep the game's, enlarged. Guillaume chose it on 14 December 2026 over pages enlarged by
//! Real-ESRGAN and a distance-field smoothing of the original glyphs (`docs/nitro/fonts.md`).
//!
//! The pages of a font file are keyed by their chapter's name, as the file names it, and
//! index.

use std::collections::HashMap;

use ab_glyph::{Font as _, FontRef, PxScale, point};
use open_pod_formats::common::{ColorFormat, TextureChapter};
use open_pod_formats::hud::{FontFile, Glyph};
use open_pod_mesh::RgbaImage;
use serde::{Deserialize, Serialize};

/// The vector font of [`FontStyle::Vector`]: Saira Semi Condensed `SemiBold`, SIL Open Font
/// License 1.1 (`fonts/OFL.txt`).
pub const VECTOR_FONT: &[u8] = include_bytes!("../fonts/SairaSemiCondensed-SemiBold.ttf");

/// Palette index 0 is see-through.
const TRANSPARENT: u8 = 0;

/// How the game's fonts look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontStyle {
    /// The game's pages, drawn crisp.
    Original,
    /// Letters and digits from a vector font: the default since 24 December 2026.
    #[default]
    Vector,
}

/// `nitro.toml`'s `[fonts]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FontSettings {
    /// The look.
    pub style: FontStyle,
    /// How many times as large as the game's [`FontStyle::Vector`]'s pages are, from 2 to 8.
    pub scale: u32,
}

/// [`FontSettings::scale`]'s default: crisp up to a 1920-pixel-high screen.
const DEFAULT_SCALE: u32 = 4;
/// [`FontSettings::scale`]'s range.
const SCALES: std::ops::RangeInclusive<u32> = 2..=8;

impl Default for FontSettings {
    fn default() -> Self {
        Self {
            style: FontStyle::default(),
            scale: DEFAULT_SCALE,
        }
    }
}

impl FontSettings {
    /// The settings brought into range, with a note for each that was not.
    #[must_use]
    pub fn checked(mut self) -> (Self, Vec<String>) {
        let mut notes = Vec::new();
        if !SCALES.contains(&self.scale) {
            notes.push(format!(
                "fonts scale {} not in [2, 8]: {DEFAULT_SCALE}",
                self.scale
            ));
            self.scale = DEFAULT_SCALE;
        }
        (self, notes)
    }
}

/// Replacement pages by chapter name and page index.
pub type Pages = HashMap<(String, usize), RgbaImage>;

/// The pages of `file` in `settings`' look; none for the original look. Notes say what was
/// left out and why.
#[must_use]
pub fn font_pages(file: &FontFile, settings: &FontSettings) -> (Pages, Vec<String>) {
    font_pages_on(file, settings, Pages::new())
}

/// As [`font_pages`], on `base`'s pages where it has them (an interface pack's, larger than the
/// game's): the vector font redraws its glyphs over them, and the original look keeps them
/// whole. A base page of another size than the vector font's is enlarged or reduced to it.
#[must_use]
pub fn font_pages_on(
    file: &FontFile,
    settings: &FontSettings,
    base: Pages,
) -> (Pages, Vec<String>) {
    match settings.style {
        FontStyle::Original => (base, Vec::new()),
        FontStyle::Vector => match FontRef::try_from_slice(VECTOR_FONT) {
            Ok(font) => (
                vector_pages(file, settings.scale as usize, &font, base),
                Vec::new(),
            ),
            Err(error) => (base, vec![format!("vector font unusable: {error}")]),
        },
    }
}

/// A page of a chapter as RGBA, palette index 0 see-through; none if the chapter is not
/// palettised.
#[must_use]
pub fn original_page(chapter: &TextureChapter, page: usize) -> Option<RgbaImage> {
    let ColorFormat::Indexed8 { palette } = &chapter.format else {
        return None;
    };
    let size = chapter.page_size;
    let texels = chapter.pages.get(page)?;
    let mut image = RgbaImage::filled(size, size, [0; 4]);
    for (y, row) in texels.chunks_exact(size).enumerate() {
        for (pixel, &texel) in image.row_mut(y).iter_mut().zip(row) {
            let [r, g, b] = palette[usize::from(texel)];
            let alpha = if texel == TRANSPARENT { 0 } else { u8::MAX };
            *pixel = [r, g, b, alpha];
        }
    }
    Some(image)
}

/// Every page of every palettised chapter of `file`, as RGBA, with its key.
fn original_pages(file: &FontFile) -> impl Iterator<Item = ((String, usize), RgbaImage)> + '_ {
    file.chapters.iter().flat_map(|chapter| {
        (0..chapter.chapter.pages.len()).filter_map(move |index| {
            let image = original_page(&chapter.chapter, index)?;
            Some(((chapter.name.clone(), index), image))
        })
    })
}

/// The lightness from which a texel belongs to a glyph's fill rather than its rim.
pub(crate) const CORE_LUMA: u8 = 128;

pub(crate) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The punctuation the vector font redraws, besides letters and digits.
const PUNCTUATION: &str = "!\"%&'()*+,-./:;<=>?";
/// Characters that sit on the baseline without descending: where a font's baseline is read.
const ON_BASELINE: &str = "0123456789ABCDEFGHIJKLMNOPRSTUVWXYZacemnorsuvwxz";

/// [`FontStyle::Vector`]'s pages: the game's pages `scale` times as large, crisp, with the
/// glyphs of the fonts that write text (those with all ten digits) redrawn from `font`.
fn vector_pages(file: &FontFile, scale: usize, font: &FontRef<'_>, mut base: Pages) -> Pages {
    let mut pages: Pages = original_pages(file)
        .map(|(key, page)| {
            let side = page.width() * scale;
            let enlarged = match base.remove(&key) {
                Some(hd) if hd.width() == side && hd.height() == side => hd,
                Some(hd) => resample(&hd, side),
                None => enlarge_nearest(&page, scale),
            };
            (key, enlarged)
        })
        .collect();
    let originals: HashMap<(String, usize), RgbaImage> = original_pages(file).collect();
    for pod_font in &file.fonts {
        let has_digits = (b'0'..=b'9').all(|c| pod_font.glyphs.iter().any(|g| g.character == c));
        if !has_digits {
            continue;
        }
        let Some(chapter) = file
            .chapters
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(&pod_font.chapter))
        else {
            continue;
        };
        let inks: Vec<(Glyph, Ink)> = pod_font
            .glyphs
            .iter()
            .filter_map(|glyph| {
                let page = originals.get(&(chapter.name.clone(), glyph.page))?;
                Some((*glyph, ink(page, glyph)?))
            })
            .collect();
        let Some(metrics) = FontMetrics::read(&inks) else {
            continue;
        };
        let redrawn: Vec<(Glyph, Ink)> = inks
            .into_iter()
            .filter(|(glyph, _)| {
                let character = char::from(glyph.character);
                character.is_alphanumeric() || PUNCTUATION.contains(character)
            })
            .collect();
        let glyphs: Vec<Glyph> = redrawn.iter().map(|(glyph, _)| *glyph).collect();
        let tones = tones(
            |glyph| originals.get(&(chapter.name.clone(), glyph.page)),
            &glyphs,
        );
        for (glyph, ink) in &redrawn {
            let character = char::from(glyph.character);
            let Some(page) = pages.get_mut(&(chapter.name.clone(), glyph.page)) else {
                continue;
            };
            draw_vector_glyph(page, scale, font, character, glyph, ink, metrics, tones);
        }
    }
    pages
}

/// A page `scale` times as large, each texel a square.
fn enlarge_nearest(page: &RgbaImage, scale: usize) -> RgbaImage {
    let mut out = RgbaImage::filled(page.width() * scale, page.height() * scale, [0; 4]);
    for y in 0..out.height() {
        for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
            *pixel = page.get(x / scale, y / scale);
        }
    }
    out
}

/// A square page resampled to `side` × `side`, each output pixel the mean of the source pixels
/// it covers (or the nearest one when enlarging).
fn resample(page: &RgbaImage, side: usize) -> RgbaImage {
    let mut out = RgbaImage::filled(side, side, [0; 4]);
    let (w, h) = (page.width(), page.height());
    for y in 0..side {
        let (y0, y1) = (
            y * h / side,
            ((y + 1) * h).div_ceil(side).max(y * h / side + 1),
        );
        for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
            let (x0, x1) = (
                x * w / side,
                ((x + 1) * w).div_ceil(side).max(x * w / side + 1),
            );
            let mut sum = [0u32; 4];
            let mut n = 0u32;
            for sy in y0..y1.min(h) {
                for sx in x0..x1.min(w) {
                    for (total, channel) in sum.iter_mut().zip(page.get(sx, sy)) {
                        *total += u32::from(channel);
                    }
                    n += 1;
                }
            }
            *pixel = sum.map(|total| u8::try_from(total / n.max(1)).unwrap_or(u8::MAX));
        }
    }
    out
}

/// The opaque texels' bounds within a glyph's box, edges inclusive, in page texels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ink {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

/// The ink of a glyph; none if it is all see-through.
fn ink(page: &RgbaImage, glyph: &Glyph) -> Option<Ink> {
    ink_of(page, glyph, |pixel| pixel[3] != 0)
}

/// The bounds of the texels of a glyph's box that `counts` takes; none without any.
pub(crate) fn ink_of(
    page: &RgbaImage,
    glyph: &Glyph,
    counts: impl Fn([u8; 4]) -> bool,
) -> Option<Ink> {
    let mut bounds: Option<Ink> = None;
    for y in glyph.top.max(0)..=glyph.bottom.min(page.height() as i32 - 1) {
        for x in glyph.left.max(0)..=glyph.right.min(page.width() as i32 - 1) {
            if !counts(page.get(x as usize, y as usize)) {
                continue;
            }
            bounds = Some(match bounds {
                None => Ink {
                    left: x,
                    top: y,
                    right: x,
                    bottom: y,
                },
                Some(b) => Ink {
                    left: b.left.min(x),
                    top: b.top.min(y),
                    right: b.right.max(x),
                    bottom: b.bottom.max(y),
                },
            });
        }
    }
    bounds
}

/// Where a font's letters stand: read from its capitals and digits.
#[derive(Clone, Copy, Debug, PartialEq)]
struct FontMetrics {
    /// The capitals' and digits' height, outline included, in texels.
    cap_height: f32,
    /// From the baseline down to the box's bottom edge, in texels.
    below_baseline: f32,
}

impl FontMetrics {
    fn read(inks: &[(Glyph, Ink)]) -> Option<Self> {
        let caps: Vec<f32> = inks
            .iter()
            .filter(|(g, _)| g.character.is_ascii_digit() || g.character.is_ascii_uppercase())
            .map(|(_, ink)| (ink.bottom - ink.top + 1) as f32)
            .collect();
        let below: Vec<f32> = inks
            .iter()
            .filter(|(g, _)| ON_BASELINE.contains(char::from(g.character)))
            .map(|(g, ink)| (g.bottom - ink.bottom) as f32)
            .collect();
        Some(Self {
            cap_height: median(caps)?,
            below_baseline: median(below)?,
        })
    }
}

fn median(mut values: Vec<f32>) -> Option<f32> {
    values.sort_by(f32::total_cmp);
    values.get(values.len() / 2).copied()
}

/// A font's colours: its letters' fill and their outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tones {
    pub(crate) fill: [u8; 3],
    pub(crate) edge: [u8; 3],
    /// Whether the edge is drawn apart: the game's glyphs mostly have a darker rim.
    pub(crate) outlined: bool,
}

/// The most frequent light colour of `glyphs` and the most frequent dark one: a font's glyphs
/// share them, and a small glyph (a quote) may have too few texels of either. Without dark
/// texels, no outline.
pub(crate) fn tones<'a>(
    page_of: impl Fn(&Glyph) -> Option<&'a RgbaImage>,
    glyphs: &[Glyph],
) -> Tones {
    let mut light: HashMap<[u8; 3], u32> = HashMap::new();
    let mut dark: HashMap<[u8; 3], u32> = HashMap::new();
    for glyph in glyphs {
        let Some(page) = page_of(glyph) else {
            continue;
        };
        for y in glyph.top.max(0)..=glyph.bottom.min(page.height() as i32 - 1) {
            for x in glyph.left.max(0)..=glyph.right.min(page.width() as i32 - 1) {
                let [r, g, b, a] = page.get(x as usize, y as usize);
                if a == 0 {
                    continue;
                }
                let side = if luma([r, g, b]) >= CORE_LUMA {
                    &mut light
                } else {
                    &mut dark
                };
                *side.entry([r, g, b]).or_default() += 1;
            }
        }
    }
    let most = |counts: &HashMap<[u8; 3], u32>| {
        counts
            .iter()
            .max_by_key(|&(color, count)| (*count, *color))
            .map(|(color, _)| *color)
    };
    match (most(&light), most(&dark)) {
        (Some(fill), Some(edge)) => Tones {
            fill,
            edge,
            outlined: true,
        },
        (Some(only), None) | (None, Some(only)) => Tones {
            fill: only,
            edge: only,
            outlined: false,
        },
        (None, None) => Tones {
            fill: [u8::MAX; 3],
            edge: [u8::MAX; 3],
            outlined: false,
        },
    }
}

pub(crate) fn luma([r, g, b]: [u8; 3]) -> u8 {
    ((u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000) as u8
}

/// Redraws `character` in `glyph`'s box of a page `scale` times as large: `font`'s outline at
/// the POD font's cap height and baseline, centred on the original ink, squeezed to the box if
/// wider, filled and rimmed with the original's colours.
#[allow(clippy::too_many_arguments)]
fn draw_vector_glyph(
    page: &mut RgbaImage,
    scale: usize,
    font: &FontRef<'_>,
    character: char,
    glyph: &Glyph,
    ink: &Ink,
    metrics: FontMetrics,
    tones: Tones,
) {
    let id = font.glyph_id(character);
    if id.0 == 0 {
        return;
    }
    let k = scale as f32;
    let rim = if tones.outlined { 1.0 } else { 0.0 };
    // The fill's cap height in output pixels, and the size that gives it.
    let cap = ((metrics.cap_height - 2.0 * rim) * k).max(1.0);
    let Some(reference) = font.outline_glyph(
        font.glyph_id('H')
            .with_scale_and_position(100.0, point(0.0, 0.0)),
    ) else {
        return;
    };
    let size = 100.0 * cap / reference.px_bounds().height();
    let baseline = (glyph.bottom as f32 + 1.0 - metrics.below_baseline - rim) * k;
    let box_left = glyph.left as f32 * k;
    let box_width = glyph.width() as f32 * k;
    let room = box_width - 2.0 * rim * k;
    let centre = (ink.left + ink.right + 1) as f32 / 2.0 * k;

    let outline_at = |scale_x: f32| {
        font.outline_glyph(id.with_scale_and_position(
            PxScale {
                x: scale_x,
                y: size,
            },
            point(0.0, baseline),
        ))
    };
    let Some(mut outline) = outline_at(size) else {
        return;
    };
    let bounds = outline.px_bounds();
    if bounds.width() > room && room > 0.0 {
        let Some(squeezed) = outline_at(size * room / bounds.width()) else {
            return;
        };
        outline = squeezed;
    }
    let bounds = outline.px_bounds();
    let shift = (centre - f32::midpoint(bounds.min.x, bounds.max.x)).round();
    // Letters and digits stand on the font's baseline. Punctuation centres on the original's
    // ink: its box may be no taller than the mark (the HUD's '"' of seconds).
    let rise = if character.is_alphanumeric() {
        0.0
    } else {
        let middle = (ink.top + ink.bottom + 1) as f32 / 2.0 * k;
        (middle - f32::midpoint(bounds.min.y, bounds.max.y)).round()
    };

    // The glyph's box in output pixels; coverage drawn into it.
    let (bw, bh) = (
        glyph.width() as usize * scale,
        glyph.height() as usize * scale,
    );
    let mut coverage = vec![0.0f32; bw * bh];
    outline.draw(|x, y, c| {
        let px = bounds.min.x + shift + x as f32 - box_left;
        let py = bounds.min.y + rise + y as f32 - glyph.top as f32 * k;
        if px >= 0.0 && py >= 0.0 && (px as usize) < bw && (py as usize) < bh {
            coverage[py as usize * bw + px as usize] = c.clamp(0.0, 1.0);
        }
    });
    paint(page, scale, glyph, &coverage, tones);
}

/// A glyph's box of a page `scale` times as large, replaced by `coverage` filled and rimmed (a
/// texel wide) in `tones`.
pub(crate) fn paint(
    page: &mut RgbaImage,
    scale: usize,
    glyph: &Glyph,
    coverage: &[f32],
    tones: Tones,
) {
    let (bx, by) = (glyph.left as usize * scale, glyph.top as usize * scale);
    let (bw, bh) = (
        glyph.width() as usize * scale,
        glyph.height() as usize * scale,
    );
    let rimmed = if tones.outlined {
        dilate(coverage, bw, bh, scale as f32)
    } else {
        coverage.to_vec()
    };
    for y in 0..bh {
        let row = &mut page.row_mut(by + y)[bx..bx + bw];
        for (x, pixel) in row.iter_mut().enumerate() {
            let (fill, alpha) = (coverage[y * bw + x], rimmed[y * bw + x]);
            if alpha <= 0.0 {
                *pixel = [0; 4];
                continue;
            }
            let t = fill / alpha;
            let mut out = [0u8; 4];
            for (c, value) in out.iter_mut().take(3).enumerate() {
                let edge = f32::from(tones.edge[c]);
                *value = lerp(edge, f32::from(tones.fill[c]), t).round() as u8;
            }
            out[3] = (alpha * 255.0).round() as u8;
            *pixel = out;
        }
    }
}

/// Coverage grown by `radius` pixels: each pixel the most of its neighbours within the disc,
/// faded over the disc's last pixel.
fn dilate(coverage: &[f32], width: usize, height: usize, radius: f32) -> Vec<f32> {
    let reach = radius.ceil() as i32;
    let mut out = vec![0.0f32; coverage.len()];
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let mut most = 0.0f32;
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 {
                        continue;
                    }
                    let distance = ((dx * dx + dy * dy) as f32).sqrt();
                    let weight = (radius + 0.5 - distance).clamp(0.0, 1.0);
                    most = most.max(coverage[ny as usize * width + nx as usize] * weight);
                }
            }
            out[y as usize * width + x as usize] = most;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_original_look_makes_no_pages() {
        assert_eq!(FontSettings::default().style, FontStyle::Vector);
        let settings = FontSettings {
            style: FontStyle::Original,
            ..FontSettings::default()
        };
        let (pages, notes) = font_pages(
            &FontFile {
                chapters: Vec::new(),
                fonts: Vec::new(),
            },
            &settings,
        );
        assert!(pages.is_empty() && notes.is_empty());
    }

    #[test]
    fn settings_out_of_range_come_back() {
        let (settings, notes) = FontSettings {
            style: FontStyle::Vector,
            scale: 40,
        }
        .checked();
        assert_eq!(settings.scale, DEFAULT_SCALE);
        assert_eq!(settings.style, FontStyle::Vector);
        assert_eq!(notes.len(), 1);
    }

    /// A rimmed font's letter: drawn in the box, white inside, dark at its rim, the rest of
    /// the box see-through.
    #[test]
    fn vector_glyphs_take_the_original_colours() {
        let font = FontRef::try_from_slice(VECTOR_FONT).unwrap();
        // A 20×30 box at (10, 10): an 'O' of a white fill and a grey rim, ink 12..28 × 12..36.
        let mut original = RgbaImage::filled(64, 64, [0; 4]);
        for y in 12..=36 {
            for x in 12..=27 {
                let rim = x == 12 || x == 27 || y == 12 || y == 36;
                original.row_mut(y)[x] = if rim {
                    [60, 60, 60, 255]
                } else {
                    [250, 250, 250, 255]
                };
            }
        }
        let glyph = Glyph {
            character: b'O',
            page: 0,
            left: 10,
            top: 10,
            right: 29,
            bottom: 39,
        };
        let ink = ink(&original, &glyph).unwrap();
        assert_eq!(
            ink,
            Ink {
                left: 12,
                top: 12,
                right: 27,
                bottom: 36
            }
        );
        let tones = tones(|_| Some(&original), &[glyph]);
        assert!(tones.outlined);
        assert_eq!((tones.fill, tones.edge), ([250; 3], [60; 3]));
        let metrics = FontMetrics {
            cap_height: 25.0,
            below_baseline: 3.0,
        };
        let mut page = enlarge_nearest(&original, 4);
        draw_vector_glyph(&mut page, 4, &font, 'O', &glyph, &ink, metrics, tones);
        // The middle of the 'O' is its counter: see-through. Its left stroke is filled white.
        assert_eq!(page.get(80, 96)[3], 0);
        let stroke = (48..80)
            .map(|x| page.get(x, 96))
            .find(|p| p[0] > 240 && p[3] == 255);
        assert!(stroke.is_some());
        // Rim pixels are dark.
        assert!((48..80).any(|x| {
            let p = page.get(x, 96);
            p[3] > 200 && p[0] < 100
        }));
    }
}
