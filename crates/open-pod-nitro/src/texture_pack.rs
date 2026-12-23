// SPDX-License-Identifier: GPL-3.0-or-later
//! HD texture packs (`ROADMAP-NITRO.md` §1): pictures outside the game's data that replace
//! texture pages of the original, matched by a manifest. A page the manifest does not name
//! keeps the game's texture.
//!
//! A pack is a folder with `pack.toml`:
//!
//! ```toml
//! name = "Beltane, essai"
//! scale = 4                 # every HD page is 4 × the original page (256 → 1024)
//!
//! [[page]]
//! chapter = "BELTANE"       # the texture chapter's name, as `nitro-pack export` lists it
//! page = 3                  # the page in that chapter, from 0
//! color = "beltane/03.png"  # colour, optional
//! normal = "beltane/03_n.png" # tangent-space normals, optional (flat without)
//! roughness = "beltane/03_r.png" # optional, kept for the renderer to come
//! hash = "9c0f…"            # optional: the game page it was made from, see below
//! ```
//!
//! A chapter is found by its name only, and names are not unique: several tracks have their own
//! `lepano` or `Barriere`, some in two spellings (`LEPANO`, `Lepano`) of different pictures. An
//! entry with a `hash` ([`page_hash`] of the game's page it was made from) replaces only a page
//! with those texels; one without replaces the named page whatever it holds, as packs did before.
//!
//! Pages are what the game's faces address (a page index and texel corners), so a replaced
//! page keeps every face's UVs: the HD atlas is the game's atlas `scale` times larger, laid out
//! the same way, its UVs unchanged.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use open_pod_mesh::{Rgba, RgbaImage, TextureAtlas};
use serde::{Deserialize, Serialize};

use crate::png_io::{PngError, read_png};

/// The manifest's file name in a pack's folder.
pub const MANIFEST: &str = "pack.toml";
/// The largest scale: 256-texel pages become 2048.
pub const MAX_SCALE: u32 = 8;
/// A flat normal: straight out of the surface.
pub const FLAT_NORMAL: Rgba = [128, 128, 255, 255];
/// Roughness where a pack gives none: fully rough, the game's matte look.
pub const FULL_ROUGHNESS: Rgba = [255, 255, 255, 255];

/// Why a pack could not be used.
#[derive(Debug, thiserror::Error)]
pub enum PackError {
    /// The manifest could not be read.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The failure.
        source: std::io::Error,
    },
    /// The manifest is not valid.
    #[error("{path}: {source}")]
    Manifest {
        /// The file.
        path: PathBuf,
        /// The failure.
        source: Box<toml::de::Error>,
    },
    /// The scale is not a power of two from 1 to [`MAX_SCALE`].
    #[error("scale {0}: 1, 2, 4 or 8")]
    Scale(u32),
    /// A picture could not be read.
    #[error(transparent)]
    Png(#[from] PngError),
    /// A picture is not the HD page's size.
    #[error("{path}: {width} × {height}, the page needs {size} × {size}")]
    Size {
        /// The picture.
        path: PathBuf,
        /// Its width.
        width: usize,
        /// Its height.
        height: usize,
        /// The HD page's side.
        size: usize,
    },
    /// An interface picture is not the size its entry needs ([`crate::ui_pack`]).
    #[error("{path}: {width} × {height}, the picture needs {} × {}", wanted.0, wanted.1)]
    PictureSize {
        /// The picture.
        path: PathBuf,
        /// Its width.
        width: usize,
        /// Its height.
        height: usize,
        /// The size it needs.
        wanted: (usize, usize),
    },
    /// A sky picture is not equirectangular, or too small or too large
    /// ([`crate::sky_pack`]).
    #[error(
        "{path}: {width} × {height}, a sky needs width = 2 × height, from {} to {} wide",
        crate::sky_pack::MIN_SKY_WIDTH,
        crate::sky_pack::MAX_SKY_WIDTH
    )]
    SkySize {
        /// The picture.
        path: PathBuf,
        /// Its width.
        width: usize,
        /// Its height.
        height: usize,
    },
    /// An HD panorama band is not the game's band enlarged, or too large ([`crate::sky_pack`]).
    #[error(
        "{path}: {width} × {height}, a panorama band needs width = 16 × height, from {} to {} wide",
        crate::sky_pack::MIN_BAND_WIDTH,
        crate::sky_pack::MAX_BAND_WIDTH
    )]
    BandSize {
        /// The picture.
        path: PathBuf,
        /// Its width.
        width: usize,
        /// Its height.
        height: usize,
    },
    /// A chapter's pages do not agree on their scale.
    #[error("{0}: every page of a chapter must have the same scale")]
    MixedScales(String),
    /// The page is beyond the chapter's.
    #[error("{chapter} has {count} pages: no page {page}")]
    Page {
        /// The chapter.
        chapter: String,
        /// The page asked for.
        page: usize,
        /// The pages it has.
        count: usize,
    },
}

/// `pack.toml`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// What the pack is, for the log.
    pub name: String,
    /// HD pages are this many times the original's side.
    pub scale: u32,
    /// The replaced pages.
    #[serde(default, rename = "page")]
    pub pages: Vec<PageEntry>,
    /// Open-Pod Nitro's interface: the menus' pictures replaced ([`crate::ui_pack`]).
    #[serde(default, rename = "picture", skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<crate::ui_pack::PictureEntry>,
    /// The interface: the fonts' glyph pages replaced, the HUD's pictures among them
    /// ([`crate::ui_pack`]).
    #[serde(default, rename = "glyph_page", skip_serializing_if = "Vec::is_empty")]
    pub glyph_pages: Vec<crate::ui_pack::GlyphPageEntry>,
    /// Skies in place of the tracks' sky planes ([`crate::sky_pack`]).
    #[serde(default, rename = "sky", skip_serializing_if = "Vec::is_empty")]
    pub skies: Vec<crate::sky_pack::SkyEntry>,
    /// Open-Pod Nitro: HD bands in place of the tracks' panoramas ([`crate::sky_pack`]).
    #[serde(default, rename = "panorama", skip_serializing_if = "Vec::is_empty")]
    pub panoramas: Vec<crate::sky_pack::PanoramaEntry>,
}

/// One replaced page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageEntry {
    /// The texture chapter, by name; case does not matter.
    pub chapter: String,
    /// The page, from 0.
    pub page: usize,
    /// Colour, relative to the pack's folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<PathBuf>,
    /// Tangent-space normals (OpenGL convention, green up), relative to the pack's folder; the
    /// alpha channel is the height (255 the top, 0 the deepest), for parallax and cavities.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal: Option<PathBuf>,
    /// How much larger than the game's page this page is, if not the pack's `scale`: a track
    /// and its cars may differ. A chapter's pages must agree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    /// Roughness in the red channel, relative to the pack's folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roughness: Option<PathBuf>,
    /// The [`page_hash`] of the game's page this one was made from: the entry then replaces only
    /// a page with those texels, whichever track or car has a chapter of that name. Without, it
    /// replaces the named page whatever it holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
}

/// A pack: its folder and its manifest.
#[derive(Clone, Debug)]
pub struct TexturePack {
    root: PathBuf,
    manifest: Manifest,
}

/// A chapter's atlases with a pack's pages: colour, normals and roughness, each the game's atlas
/// `scale` times larger with the same layout, so the game's UVs address them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HdAtlas {
    /// Colour: the pack's pages, the game's elsewhere (enlarged, texels kept sharp).
    pub color: RgbaImage,
    /// Normals, height in alpha: the pack's pages, flat elsewhere.
    pub normal: RgbaImage,
    /// Roughness: the pack's pages, fully rough elsewhere.
    pub roughness: RgbaImage,
    /// How much larger than the game's atlas.
    pub scale: u32,
    /// The pages the pack replaced, any of their pictures.
    pub replaced: Vec<usize>,
    /// Whether a replaced page has normals: without, the atlas needs no relief.
    pub normals: bool,
}

impl TexturePack {
    /// Reads `pack.toml` in `root`.
    pub fn load(root: &Path) -> Result<Self, PackError> {
        let path = root.join(MANIFEST);
        let text = fs::read_to_string(&path).map_err(|source| PackError::Io {
            path: path.clone(),
            source,
        })?;
        let manifest = toml::from_str(&text).map_err(|source| PackError::Manifest {
            path,
            source: Box::new(source),
        })?;
        Self::new(root, manifest)
    }

    /// A pack from its parts.
    pub fn new(root: &Path, manifest: Manifest) -> Result<Self, PackError> {
        let scales = std::iter::once(manifest.scale)
            .chain(manifest.pages.iter().filter_map(|entry| entry.scale))
            .chain(manifest.pictures.iter().filter_map(|entry| entry.scale))
            .chain(manifest.glyph_pages.iter().filter_map(|entry| entry.scale));
        for scale in scales {
            if !(scale.is_power_of_two() && scale <= MAX_SCALE) {
                return Err(PackError::Scale(scale));
            }
        }
        Ok(Self {
            root: root.to_owned(),
            manifest,
        })
    }

    /// The manifest.
    #[must_use]
    pub const fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The pack's folder, which its pictures' paths start from.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The entries of a chapter, by page, whatever their `hash`; a later entry for a page wins.
    #[must_use]
    pub fn chapter(&self, chapter: &str) -> BTreeMap<usize, &PageEntry> {
        (self.manifest.pages.iter())
            .filter(|entry| entry.chapter.eq_ignore_ascii_case(chapter))
            .map(|entry| (entry.page, entry))
            .collect()
    }

    /// The entries for the chapter's pages in the game's `atlas`, by page: those of its name
    /// whose `hash`, if any, is the page's. A later entry for a page wins.
    #[must_use]
    pub fn entries_for(&self, chapter: &str, atlas: &TextureAtlas) -> BTreeMap<usize, &PageEntry> {
        let mut hashes = BTreeMap::new();
        (self.manifest.pages.iter())
            .filter(|entry| entry.chapter.eq_ignore_ascii_case(chapter))
            .filter(|entry| {
                let Some(hash) = &entry.hash else {
                    return true;
                };
                // A page beyond the atlas has no hash: the entry does not match.
                entry.page < atlas.page_count()
                    && hashes
                        .entry(entry.page)
                        .or_insert_with(|| page_hash(atlas, entry.page))
                        .eq_ignore_ascii_case(hash)
            })
            .map(|entry| (entry.page, entry))
            .collect()
    }

    /// Whether the pack gives normals for a page of the chapter, by name only ([`HdAtlas::normals`]
    /// tells it for the pages a game's atlas matched).
    #[must_use]
    pub fn has_normals(&self, chapter: &str) -> bool {
        self.chapter(chapter)
            .values()
            .any(|entry| entry.normal.is_some())
    }

    /// The chapter's HD atlases from the game's `atlas`; `None` when the pack replaces none of
    /// its pages.
    pub fn hd_atlas(
        &self,
        chapter: &str,
        atlas: &TextureAtlas,
    ) -> Result<Option<HdAtlas>, PackError> {
        layered_hd_atlas(std::slice::from_ref(self), chapter, atlas)
    }

    /// A pack picture, which must be the HD page's size.
    fn picture(&self, file: &Path, size: usize) -> Result<RgbaImage, PackError> {
        let path = self.root.join(file);
        let picture = read_png(&path)?;
        if picture.width() != size || picture.height() != size {
            return Err(PackError::Size {
                path,
                width: picture.width(),
                height: picture.height(),
                size,
            });
        }
        Ok(picture)
    }
}

/// The chapter's HD atlases from several packs, page by page: each page from the first pack that
/// has it, so an earlier pack (a hand-made one) keeps its pages over a later one (the generated
/// cache), which fills the rest. The chapter's scale is the first pack's that has any of its
/// pages: a later pack's pages of another scale are left out (one pack's must agree).
/// `None` when no pack replaces any of its pages.
pub fn layered_hd_atlas(
    packs: &[TexturePack],
    chapter: &str,
    atlas: &TextureAtlas,
) -> Result<Option<HdAtlas>, PackError> {
    let mut chosen: BTreeMap<usize, (usize, &TexturePack, &PageEntry)> = BTreeMap::new();
    let mut scale = None;
    for (k, pack) in packs.iter().enumerate() {
        let entries = pack.entries_for(chapter, atlas);
        let scale_of = |entry: &PageEntry| entry.scale.unwrap_or(pack.manifest.scale);
        if let Some(first) = entries.values().next().map(|entry| scale_of(entry)) {
            if entries.values().any(|entry| scale_of(entry) != first) {
                return Err(PackError::MixedScales(chapter.to_owned()));
            }
            if *scale.get_or_insert(first) != first {
                continue;
            }
        }
        for (page, entry) in entries {
            chosen.entry(page).or_insert((k, pack, entry));
        }
    }
    let Some(scale) = scale.filter(|_| !chosen.is_empty()) else {
        return Ok(None);
    };
    let page_size = atlas.image().width();
    let hd = page_size * scale as usize;
    let mut color = enlarge(atlas.image(), scale as usize);
    let mut normal = RgbaImage::filled(color.width(), color.height(), FLAT_NORMAL);
    let mut roughness = RgbaImage::filled(color.width(), color.height(), FULL_ROUGHNESS);
    let count = atlas.page_count();
    for (&page, &(_, pack, entry)) in &chosen {
        if page >= count {
            return Err(PackError::Page {
                chapter: chapter.to_owned(),
                page,
                count,
            });
        }
        for (file, target) in [
            (&entry.color, &mut color),
            (&entry.normal, &mut normal),
            (&entry.roughness, &mut roughness),
        ] {
            if let Some(file) = file {
                let picture = pack.picture(file, hd)?;
                paste(target, &picture, page * hd);
            }
        }
    }
    Ok(Some(HdAtlas {
        color,
        normal,
        roughness,
        scale,
        normals: chosen.values().any(|(_, _, entry)| entry.normal.is_some()),
        replaced: chosen.into_keys().collect(),
    }))
}

/// A fingerprint of page `page` of the game's `atlas`: FNV-1a (64 bits) of its RGBA texels, row
/// by row, in 16 hex digits. Pages with the same texels have the same hash, whatever their
/// chapter's name; a pack entry's `hash` names the page it was made from.
///
/// # Panics
///
/// If the atlas has no page `page`.
#[must_use]
pub fn page_hash(atlas: &TextureAtlas, page: usize) -> String {
    assert!(page < atlas.page_count(), "no page {page}");
    let size = atlas.image().width();
    let mut hash = Fnv::new();
    for y in page * size..(page + 1) * size {
        for x in 0..size {
            hash.write(&atlas.image().get(x, y));
        }
    }
    hash.hex()
}

/// FNV-1a, 64 bits: the packs' fingerprints of the game's pictures.
pub(crate) struct Fnv(u64);

impl Fnv {
    pub(crate) const fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub(crate) fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    /// The hash in 16 hex digits.
    pub(crate) fn hex(&self) -> String {
        format!("{:016x}", self.0)
    }
}

/// An image `scale` times larger, each texel a block: the game's pages stay as sharp as they
/// were, beside the pack's.
#[must_use]
pub fn enlarge(image: &RgbaImage, scale: usize) -> RgbaImage {
    let mut out = RgbaImage::filled(image.width() * scale, image.height() * scale, [0; 4]);
    for y in 0..out.height() {
        let source = y / scale;
        for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
            *pixel = image.get(x / scale, source);
        }
    }
    out
}

/// An image `scale` times larger, smoothly (bilinear, edges clamped): the "agrandissement HD de
/// référence" a test pack starts from. Texels' centres keep their colours.
#[must_use]
pub fn smooth_enlarge(image: &RgbaImage, scale: usize) -> RgbaImage {
    let (w, h) = (image.width(), image.height());
    let mut out = RgbaImage::filled(w * scale, h * scale, [0; 4]);
    let source = |i: usize, n: usize| {
        let at = ((i as f32 + 0.5) / scale as f32 - 0.5).clamp(0.0, (n - 1) as f32);
        let low = at.floor() as usize;
        (low, (low + 1).min(n - 1), at - low as f32)
    };
    for y in 0..out.height() {
        let (y0, y1, fy) = source(y, h);
        for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
            let (x0, x1, fx) = source(x, w);
            let corners = [
                image.get(x0, y0),
                image.get(x1, y0),
                image.get(x0, y1),
                image.get(x1, y1),
            ];
            for (index, channel) in pixel.iter_mut().enumerate() {
                let [nw, ne, sw, se] = corners.map(|p| f32::from(p[index]));
                let top = nw + (ne - nw) * fx;
                let bottom = sw + (se - sw) * fx;
                *channel = (top + (bottom - top) * fy).round() as u8;
            }
        }
    }
    out
}

/// Tangent-space normals (OpenGL convention: green up) from an image's brightness taken as
/// height, `strength` the slope per unit of brightness across a texel. A stand-in for authored
/// normals, to test the renderer: it reads paint as relief.
#[must_use]
pub fn normals_from_brightness(image: &RgbaImage, strength: f32) -> RgbaImage {
    let (w, h) = (image.width(), image.height());
    let height = |x: usize, y: usize| {
        let [red, green, blue, _] = image.get(x.min(w - 1), y.min(h - 1));
        (0.299 * f32::from(red) + 0.587 * f32::from(green) + 0.114 * f32::from(blue)) / 255.0
    };
    let mut out = RgbaImage::filled(w, h, FLAT_NORMAL);
    for y in 0..h {
        for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
            // Central differences, clamped at the edges; rows go down, the normal's y up.
            let dx = (height(x + 1, y) - height(x.saturating_sub(1), y)) / 2.0;
            let dy_down = (height(x, y + 1) - height(x, y.saturating_sub(1))) / 2.0;
            let n = [-dx * strength, dy_down * strength, 1.0];
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            let encode = |v: f32| ((v / length * 0.5 + 0.5) * 255.0).round() as u8;
            *pixel = [encode(n[0]), encode(n[1]), encode(n[2]), 255];
        }
    }
    out
}

/// Brightness of each pixel, 0 to 1, row after row.
fn luma(image: &RgbaImage) -> Vec<f32> {
    (0..image.height())
        .flat_map(|y| (0..image.width()).map(move |x| image.get(x, y)))
        .map(|[red, green, blue, _]| {
            (0.299 * f32::from(red) + 0.587 * f32::from(green) + 0.114 * f32::from(blue)) / 255.0
        })
        .collect()
}

/// The mean over a square `2 × radius + 1` across, edges clamped: two passes of running sums.
fn box_blur(values: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    if radius == 0 {
        return values.to_vec();
    }
    let span = (2 * radius + 1) as f32;
    // One pass along `count` lines of `len` values; `index(line, i)` places a value.
    let pass = |input: &[f32], len: usize, count: usize, index: &dyn Fn(usize, usize) -> usize| {
        let mut out = vec![0.0; input.len()];
        for line in 0..count {
            // Positions shifted by `radius`, so that the window never goes below zero.
            let get =
                |shifted: usize| input[index(line, shifted.saturating_sub(radius).min(len - 1))];
            let mut sum: f32 = (0..=2 * radius).map(get).sum();
            for i in 0..len {
                out[index(line, i)] = sum / span;
                sum += get(i + 2 * radius + 1) - get(i);
            }
        }
        out
    };
    let across = pass(values, width, height, &|row, col| row * width + col);
    pass(&across, height, width, &|col, row| row * width + col)
}

/// Tangent-space normals (OpenGL, green up) for a detailed colour picture, such as an AI
/// enlargement: the height is the brightness smoothed over `smooth` texels, less its mean over
/// `flatten` texels (0: kept whole), so that the light painted into the picture (dark corners,
/// glows) does not tilt whole panels while cracks, joints and rivets stand out; `strength` the
/// slope per unit of height across a texel. Sobel gradients. The height goes in alpha (255 the
/// top), for the parallax and the cavities.
#[must_use]
pub fn normals_from_detail(
    image: &RgbaImage,
    strength: f32,
    smooth: usize,
    flatten: usize,
) -> RgbaImage {
    let (width, height) = (image.width(), image.height());
    let brightness = luma(image);
    let mut heights = box_blur(&brightness, width, height, smooth);
    if flatten > 0 {
        let broad = box_blur(&brightness, width, height, flatten);
        for (fine, broad) in heights.iter_mut().zip(broad) {
            *fine -= broad;
        }
    }
    // The height at a neighbour, `dx`/`dy` in -1..=1, edges clamped.
    let at = |col: usize, row: usize, dx: i8, dy: i8| {
        let col = col.saturating_add_signed(dx.into()).min(width - 1);
        let row = row.saturating_add_signed(dy.into()).min(height - 1);
        heights[row * width + col]
    };
    // The height in alpha: the median surface on top (255), what lies above it too, the hollows
    // below spread down to the 2nd percentile (0).
    let mut sorted = heights.clone();
    sorted.sort_by(f32::total_cmp);
    let high = sorted[sorted.len() / 2];
    // Few hollows (under 2 % of the page): the deepest.
    let low = Some(sorted[sorted.len() / 50])
        .filter(|&low| low < high)
        .unwrap_or(sorted[0]);
    let span = (high - low).max(1e-6);
    let mut out = RgbaImage::filled(width, height, FLAT_NORMAL);
    for row in 0..height {
        for (col, pixel) in out.row_mut(row).iter_mut().enumerate() {
            let h = |dx, dy| at(col, row, dx, dy);
            let across =
                (h(1, -1) + 2.0 * h(1, 0) + h(1, 1) - h(-1, -1) - 2.0 * h(-1, 0) - h(-1, 1)) / 8.0;
            let down =
                (h(-1, 1) + 2.0 * h(0, 1) + h(1, 1) - h(-1, -1) - 2.0 * h(0, -1) - h(1, -1)) / 8.0;
            let normal = [-across * strength, down * strength, 1.0];
            let length = normal.iter().map(|v| v * v).sum::<f32>().sqrt();
            let encode = |v: f32| ((v / length * 0.5 + 0.5) * 255.0).round() as u8;
            let top = ((h(0, 0) - low) / span).clamp(0.0, 1.0);
            *pixel = [
                encode(normal[0]),
                encode(normal[1]),
                encode(normal[2]),
                (top * 255.0).round() as u8,
            ];
        }
    }
    out
}

/// `enlarged` (an enlargement of `original` by `scale`) with the game's colour key kept: pure
/// black where the original's texel is pure black (faces drop those texels), never pure black
/// elsewhere. An AI enlargement blurs both ways.
#[must_use]
pub fn keep_color_key(enlarged: &RgbaImage, original: &RgbaImage, scale: usize) -> RgbaImage {
    let mut out = enlarged.clone();
    for y in 0..out.height() {
        for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
            let [red, green, blue, _] = original.get(x / scale, y / scale);
            if red == 0 && green == 0 && blue == 0 {
                *pixel = [0, 0, 0, 255];
            } else if pixel[..3] == [0, 0, 0] {
                *pixel = [1, 1, 1, 255];
            }
        }
    }
    out
}

/// Roughness guessed from colour, for pages enlarged without one: bare metal (unsaturated and
/// light) smooth, rust, paint and dark grime rough. Roughness in red, as packs store it.
#[must_use]
pub fn roughness_from_color(image: &RgbaImage) -> RgbaImage {
    let mut out = RgbaImage::filled(image.width(), image.height(), FULL_ROUGHNESS);
    for y in 0..image.height() {
        for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
            let [red, green, blue, _] = image.get(x, y).map(|c| f32::from(c) / 255.0);
            let high = red.max(green).max(blue);
            let saturation = if high > 0.0 {
                (high - red.min(green).min(blue)) / high
            } else {
                0.0
            };
            let luma = 0.299 * red + 0.587 * green + 0.114 * blue;
            let light = ((luma - 0.2) / 0.5).clamp(0.0, 1.0);
            let gloss = (1.0 - saturation * 2.5).clamp(0.0, 1.0) * light * light * 0.85;
            let rough = ((1.0 - gloss) * 255.0).round() as u8;
            *pixel = [rough, rough, rough, 255];
        }
    }
    out
}

/// Roughness guessed from the material a colour looks like, for richly detailed pages (AI
/// retextures): bare metal (unsaturated) glossy, the more so the lighter it is; rust (orange to
/// brown, saturated) fully rough; paint (other saturated colours) nearly matte; near black
/// (grime, holes, the colour key) rough. Roughness in red, as packs store it.
#[must_use]
pub fn roughness_from_material(image: &RgbaImage) -> RgbaImage {
    let smooth = |low: f32, high: f32, x: f32| {
        let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let mut out = RgbaImage::filled(image.width(), image.height(), FULL_ROUGHNESS);
    for y in 0..image.height() {
        for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
            let texel = image.get(x, y);
            let top = texel[0].max(texel[1]).max(texel[2]);
            let [red, green, blue, _] = texel.map(|c| f32::from(c) / 255.0);
            let high = red.max(green).max(blue);
            let low = red.min(green).min(blue);
            let saturation = if high > 0.0 { (high - low) / high } else { 0.0 };
            let hue = if high - low < 1e-6 {
                0.0
            } else if top == texel[0] {
                (60.0 * (green - blue) / (high - low)).rem_euclid(360.0)
            } else if top == texel[1] {
                60.0 * (blue - red) / (high - low) + 120.0
            } else {
                60.0 * (red - green) / (high - low) + 240.0
            };
            let luma = 0.299 * red + 0.587 * green + 0.114 * blue;
            let metal = (1.0 - smooth(0.10, 0.32, saturation)) * smooth(0.08, 0.55, luma);
            // Orange to brown, between red (0°) and yellow (50°).
            let rusty = smooth(0.25, 0.45, saturation) * (1.0 - smooth(40.0, 55.0, hue));
            let paint =
                0.15 * smooth(0.25, 0.45, saturation) * (1.0 - rusty) * smooth(0.1, 0.5, luma);
            let gloss = (0.9 * metal).max(paint) * smooth(0.04, 0.10, luma);
            let rough = ((1.0 - gloss) * 255.0).round() as u8;
            *pixel = [rough, rough, rough, 255];
        }
    }
    out
}

impl HdAtlas {
    /// The one picture the relief shader reads (`open-pod-render`'s `HdTextures::relief`): the
    /// normal's x and y in red and green (its z follows), the height in blue, the gloss (1 −
    /// roughness) in alpha.
    #[must_use]
    pub fn relief_map(&self) -> RgbaImage {
        let mut out = self.normal.clone();
        for y in 0..out.height() {
            for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
                let [_, _, _, height] = self.normal.get(x, y);
                let [rough, _, _, _] = self.roughness.get(x, y);
                pixel[2] = height;
                pixel[3] = 255 - rough;
            }
        }
        out
    }
}

/// Copies `picture` into `target` from row `top`, at the left edge.
fn paste(target: &mut RgbaImage, picture: &RgbaImage, top: usize) {
    for y in 0..picture.height() {
        let row = target.row_mut(top + y);
        for (x, pixel) in row.iter_mut().take(picture.width()).enumerate() {
            *pixel = picture.get(x, y);
        }
    }
}

/// The texture chapter of each of a track's atlases, in the order `TrackScene::from_track`
/// builds them (`open-pod-mesh`): the route's, then one per decoration descriptor.
pub(crate) fn track_chapters(
    track: &open_pod_formats::track::Track,
) -> impl Iterator<Item = (&str, &open_pod_formats::common::TextureChapter)> {
    let descriptors = track.environment.iter().flat_map(|env| &env.descriptors);
    std::iter::once((track.route.texture_name.as_str(), &track.route.textures)).chain(
        descriptors.map(|descriptor| (descriptor.texture_name.as_str(), &descriptor.textures)),
    )
}

/// The names of [`track_chapters`]: one per atlas of the track's scene.
#[must_use]
pub fn track_atlas_chapters(track: &open_pod_formats::track::Track) -> Vec<String> {
    track_chapters(track)
        .map(|(name, _)| name.to_owned())
        .collect()
}

/// A track's HD atlases from `pack`, one per atlas of its scene (`None`: the game's), each
/// with whether the pack gives it normals.
pub fn track_hd_atlases(
    pack: &TexturePack,
    track: &open_pod_formats::track::Track,
) -> Result<Vec<Option<(HdAtlas, bool)>>, PackError> {
    layered_track_hd_atlases(std::slice::from_ref(pack), track)
}

/// [`track_hd_atlases`] from several packs, page by page as [`layered_hd_atlas`] takes them.
pub fn layered_track_hd_atlases(
    packs: &[TexturePack],
    track: &open_pod_formats::track::Track,
) -> Result<Vec<Option<(HdAtlas, bool)>>, PackError> {
    track_chapters(track)
        .map(|(name, chapter)| {
            let atlas = TextureAtlas::from_chapter(Some(chapter));
            let hd = layered_hd_atlas(packs, name, &atlas)?;
            Ok(hd.map(|hd| {
                let normals = hd.normals;
                (hd, normals)
            }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use open_pod_formats::common::{ColorFormat, TextureChapter};

    use super::*;
    use crate::png_io::write_png;

    /// A chapter of `pages` 4 × 4 RGB565 pages, page `p` all of grey level `p`.
    fn chapter(pages: usize) -> TextureChapter {
        TextureChapter {
            regions: vec![Vec::new(); pages],
            format: ColorFormat::Rgb565,
            page_size: 4,
            pages: (0..pages)
                .map(|p| {
                    let v = (p as u16) << 11 | (p as u16) << 6 | p as u16;
                    v.to_le_bytes().repeat(16)
                })
                .collect(),
        }
    }

    fn pack_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("open-pod-nitro-pack-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn manifest(scale: u32, pages: Vec<PageEntry>) -> Manifest {
        Manifest {
            name: "test".to_owned(),
            scale,
            pages,
            pictures: Vec::new(),
            glyph_pages: Vec::new(),
            skies: Vec::new(),
            panoramas: Vec::new(),
        }
    }

    fn entry(page: usize, color: Option<&str>, normal: Option<&str>) -> PageEntry {
        PageEntry {
            chapter: "beltane".to_owned(),
            page,
            color: color.map(PathBuf::from),
            normal: normal.map(PathBuf::from),
            scale: None,
            roughness: None,
            hash: None,
        }
    }

    #[test]
    fn smooth_enlarging_keeps_flat_colours_and_blends_edges() {
        let flat = RgbaImage::filled(2, 2, [40, 80, 120, 255]);
        assert_eq!(
            smooth_enlarge(&flat, 4),
            RgbaImage::filled(8, 8, [40, 80, 120, 255])
        );
        let mut two = RgbaImage::filled(2, 1, [0, 0, 0, 255]);
        two.row_mut(0)[1] = [200, 200, 200, 255];
        let big = smooth_enlarge(&two, 4);
        let row: Vec<u8> = (0..8).map(|x| big.get(x, 0)[0]).collect();
        assert_eq!(row[0], 0);
        assert_eq!(row[7], 200);
        assert!(row.windows(2).all(|w| w[0] <= w[1]), "{row:?}");
    }

    #[test]
    fn brightness_slopes_tilt_the_normals() {
        let flat = RgbaImage::filled(3, 3, [90, 90, 90, 255]);
        assert_eq!(normals_from_brightness(&flat, 2.0).get(1, 1), FLAT_NORMAL);
        // Brighter to the right: the surface rises to the right, its normal leans left.
        let mut ramp = RgbaImage::filled(3, 1, [0, 0, 0, 255]);
        ramp.row_mut(0)[1] = [128, 128, 128, 255];
        ramp.row_mut(0)[2] = [255, 255, 255, 255];
        let n = normals_from_brightness(&ramp, 2.0).get(1, 0);
        assert!(n[0] < 128 && n[2] > 128, "{n:?}");
        assert_eq!(n[1], 128);
    }

    #[test]
    fn the_manifest_reads() {
        let text = "name = \"Beltane\"\nscale = 4\n[[page]]\nchapter = \"BELTANE\"\npage = 3\n\
                    color = \"b/03.png\"\n";
        let manifest: Manifest = toml::from_str(text).unwrap();
        assert_eq!(manifest.scale, 4);
        assert_eq!(
            manifest.pages,
            vec![PageEntry {
                chapter: "BELTANE".to_owned(),
                page: 3,
                color: Some(PathBuf::from("b/03.png")),
                normal: None,
                scale: None,
                roughness: None,
                hash: None,
            }]
        );
        assert!(toml::from_str::<Manifest>("name = \"x\"\nscale = 2\nsize = 3\n").is_err());
    }

    #[test]
    fn only_powers_of_two_scale() {
        for scale in [0, 3, 16] {
            assert!(TexturePack::new(Path::new("."), manifest(scale, Vec::new())).is_err());
        }
        assert!(TexturePack::new(Path::new("."), manifest(8, Vec::new())).is_ok());
    }

    #[test]
    fn a_chapter_without_entries_keeps_the_game_s_atlas() {
        let atlas = TextureAtlas::from_chapter(Some(&chapter(2)));
        let pack =
            TexturePack::new(Path::new("."), manifest(2, vec![entry(0, None, None)])).unwrap();
        assert_eq!(pack.hd_atlas("OTHER", &atlas).unwrap(), None);
    }

    #[test]
    fn named_pages_are_replaced_and_the_rest_enlarged() {
        let dir = pack_dir("replace");
        let red = RgbaImage::filled(8, 8, [255, 0, 0, 255]);
        let bumpy = RgbaImage::filled(8, 8, [100, 150, 230, 255]);
        write_png(&dir.join("p1.png"), &red).unwrap();
        write_png(&dir.join("p1_n.png"), &bumpy).unwrap();
        let atlas = TextureAtlas::from_chapter(Some(&chapter(3)));
        let pack = TexturePack::new(
            &dir,
            manifest(2, vec![entry(1, Some("p1.png"), Some("p1_n.png"))]),
        )
        .unwrap();
        let hd = pack
            .hd_atlas("BELTANE", &atlas)
            .unwrap()
            .expect("a page replaced");

        let game = atlas.image();
        assert_eq!(
            (hd.color.width(), hd.color.height()),
            (game.width() * 2, game.height() * 2)
        );
        assert_eq!(hd.replaced, vec![1]);
        // Page 0 and 2 enlarged, page 1 the pack's; the white strip stays white.
        assert_eq!(hd.color.get(7, 7), game.get(3, 3));
        assert_eq!(hd.color.get(0, 8), [255, 0, 0, 255]);
        assert_eq!(hd.color.get(7, 15), [255, 0, 0, 255]);
        assert_eq!(hd.color.get(5, 17), game.get(2, 8));
        assert_eq!(hd.color.get(0, hd.color.height() - 1), [255, 255, 255, 255]);
        assert_eq!(hd.normal.get(3, 12), [100, 150, 230, 255]);
        assert_eq!(hd.normal.get(3, 3), FLAT_NORMAL);
        assert_eq!(hd.roughness.get(3, 12), FULL_ROUGHNESS);
        // The game's UVs address the same page in the larger atlas.
        let uv = atlas.uv(1, [0, 0]).unwrap();
        let y = (uv.y * hd.color.height() as f32) as usize;
        assert_eq!(y / 8, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A hand-made pack keeps its pages over the generated cache, which fills the others; a
    /// later pack of another scale than the chapter's is left out.
    #[test]
    fn an_earlier_pack_keeps_its_pages_over_a_later_one() {
        let (hand, generated) = (pack_dir("layer-hand"), pack_dir("layer-generated"));
        write_png(
            &hand.join("p1.png"),
            &RgbaImage::filled(8, 8, [255, 0, 0, 255]),
        )
        .unwrap();
        for page in 0..3 {
            let picture = RgbaImage::filled(8, 8, [0, 0, 255, 255]);
            write_png(&generated.join(format!("p{page}.png")), &picture).unwrap();
        }
        write_png(
            &generated.join("big.png"),
            &RgbaImage::filled(16, 16, [0; 4]),
        )
        .unwrap();
        let atlas = TextureAtlas::from_chapter(Some(&chapter(4)));
        let hand = TexturePack::new(&hand, manifest(2, vec![entry(1, Some("p1.png"), None)]));
        let mut big = entry(3, Some("big.png"), None);
        big.scale = Some(4);
        let cache_entries = vec![
            entry(0, Some("p0.png"), Some("p0.png")),
            entry(1, Some("p1.png"), None),
            entry(2, Some("p2.png"), None),
        ];
        let other = TexturePack::new(&generated, manifest(2, vec![big])).unwrap();
        let generated = TexturePack::new(&generated, manifest(2, cache_entries));
        let packs = [hand.unwrap(), generated.unwrap()];
        let three = [packs[0].clone(), packs[1].clone(), other];
        let hd = layered_hd_atlas(&three, "BELTANE", &atlas)
            .unwrap()
            .unwrap();
        assert_eq!(hd.replaced, vec![0, 1, 2]);
        let hd = layered_hd_atlas(&packs, "BELTANE", &atlas)
            .unwrap()
            .unwrap();
        assert_eq!((hd.scale, hd.replaced.clone()), (2, vec![0, 1, 2]));
        assert!(hd.normals);
        assert_eq!(hd.color.get(0, 0), [0, 0, 255, 255]);
        assert_eq!(hd.color.get(0, 8), [255, 0, 0, 255]);
        assert_eq!(hd.color.get(0, 16), [0, 0, 255, 255]);
        // Page 3 stays the game's, enlarged.
        assert_eq!(hd.color.get(0, 24), atlas.image().get(0, 12));
        // The cache alone, the other way round: its page 1.
        let swapped = [packs[1].clone(), packs[0].clone()];
        let hd = layered_hd_atlas(&swapped, "BELTANE", &atlas)
            .unwrap()
            .unwrap();
        assert_eq!(hd.color.get(0, 8), [0, 0, 255, 255]);
    }

    #[test]
    fn wrong_sizes_and_pages_are_refused() {
        let dir = pack_dir("refuse");
        write_png(&dir.join("small.png"), &RgbaImage::filled(4, 4, [0; 4])).unwrap();
        let atlas = TextureAtlas::from_chapter(Some(&chapter(2)));
        let small =
            TexturePack::new(&dir, manifest(2, vec![entry(0, Some("small.png"), None)])).unwrap();
        assert!(matches!(
            small.hd_atlas("BELTANE", &atlas),
            Err(PackError::Size { .. })
        ));
        let beyond = TexturePack::new(&dir, manifest(2, vec![entry(5, None, None)])).unwrap();
        assert!(matches!(
            beyond.hd_atlas("BELTANE", &atlas),
            Err(PackError::Page { .. })
        ));
        let missing =
            TexturePack::new(&dir, manifest(2, vec![entry(0, Some("none.png"), None)])).unwrap();
        assert!(matches!(
            missing.hd_atlas("BELTANE", &atlas),
            Err(PackError::Png(_))
        ));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn page_hashes_tell_pages_apart_by_their_texels() {
        let atlas = TextureAtlas::from_chapter(Some(&chapter(3)));
        let hashes: Vec<String> = (0..3).map(|p| page_hash(&atlas, p)).collect();
        assert_eq!(hashes[0].len(), 16);
        assert!(
            hashes[0] != hashes[1] && hashes[1] != hashes[2],
            "{hashes:?}"
        );
        // The same texels in another atlas (a car's with the chrome page after) hash the same.
        let with_extra = TextureAtlas::with_page(Some(&chapter(3)), &chapter(1));
        assert_eq!(page_hash(&with_extra, 1), hashes[1]);
    }

    /// Two chapters of one name (`lepano` in two tracks, or `LEPANO` and `lepano` in one):
    /// hashed entries go to the page they were made from, plain ones to any.
    #[test]
    fn hashed_entries_replace_only_their_own_page() {
        let dir = pack_dir("hash");
        write_png(
            &dir.join("a.png"),
            &RgbaImage::filled(8, 8, [255, 0, 0, 255]),
        )
        .unwrap();
        write_png(
            &dir.join("b.png"),
            &RgbaImage::filled(8, 8, [0, 0, 255, 255]),
        )
        .unwrap();
        write_png(&dir.join("b_n.png"), &RgbaImage::filled(8, 8, [1, 2, 3, 4])).unwrap();
        let one = TextureAtlas::from_chapter(Some(&chapter(1)));
        // Another picture under the same name: page 0 of grey level 2.
        let mut other_chapter = chapter(3);
        other_chapter.pages.drain(..2);
        let other = TextureAtlas::from_chapter(Some(&other_chapter));
        let hashed = |file: &str, normal: Option<&str>, atlas: &TextureAtlas| PageEntry {
            hash: Some(page_hash(atlas, 0).to_uppercase()),
            ..entry(0, Some(file), normal)
        };
        let pack = TexturePack::new(
            &dir,
            manifest(
                2,
                vec![
                    hashed("a.png", None, &one),
                    hashed("b.png", Some("b_n.png"), &other),
                ],
            ),
        )
        .unwrap();
        let hd = pack.hd_atlas("BELTANE", &one).unwrap().expect("matched");
        assert_eq!(hd.color.get(0, 0), [255, 0, 0, 255]);
        assert!(!hd.normals);
        let hd = pack.hd_atlas("beltane", &other).unwrap().expect("matched");
        assert_eq!(hd.color.get(0, 0), [0, 0, 255, 255]);
        assert!(hd.normals);
        // A third picture of that name: no entry is its, the game's atlas stays.
        let mut third_chapter = chapter(2);
        third_chapter.pages.remove(0);
        let third = TextureAtlas::from_chapter(Some(&third_chapter));
        assert_eq!(pack.hd_atlas("BELTANE", &third).unwrap(), None);
        // A hashed entry beyond the atlas matches nothing rather than failing.
        let beyond = TexturePack::new(
            &dir,
            manifest(
                2,
                vec![PageEntry {
                    hash: Some("0".repeat(16)),
                    ..entry(4, Some("a.png"), None)
                }],
            ),
        )
        .unwrap();
        assert_eq!(beyond.hd_atlas("BELTANE", &one).unwrap(), None);
        // A plain entry still replaces the named page of any picture.
        let plain =
            TexturePack::new(&dir, manifest(2, vec![entry(0, Some("a.png"), None)])).unwrap();
        let hd = plain.hd_atlas("BELTANE", &third).unwrap().expect("matched");
        assert_eq!(hd.color.get(0, 0), [255, 0, 0, 255]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detail_normals_ignore_broad_light_and_follow_cracks() {
        // A left-to-right glow with a dark crack across the middle row.
        let mut image = RgbaImage::filled(64, 64, [0; 4]);
        for y in 0..64 {
            for (x, pixel) in image.row_mut(y).iter_mut().enumerate() {
                let v = if y == 32 { 20 } else { 100 + x as u8 * 2 };
                *pixel = [v, v, v, 255];
            }
        }
        let normals = normals_from_detail(&image, 8.0, 0, 8);
        // Away from the crack and the edges the broad glow leaves the normal nearly straight.
        let [_, _, z, _] = normals.get(30, 10);
        assert!(z > 245, "{z}");
        // Above the crack (it lies lower down the picture) the surface tilts down towards it.
        let [_, above, _, _] = normals.get(30, 31);
        let [_, below, _, _] = normals.get(30, 33);
        assert!(above < 128 && below > 128, "{above} {below}");
    }

    #[test]
    fn the_color_key_survives_an_enlargement() {
        let mut original = RgbaImage::filled(2, 1, [50, 60, 70, 255]);
        original.row_mut(0)[0] = [0, 0, 0, 255];
        let enlarged = RgbaImage::filled(4, 2, [3, 0, 0, 255]);
        let mut blacked = enlarged.clone();
        blacked.row_mut(1)[3] = [0, 0, 0, 255];
        let kept = keep_color_key(&blacked, &original, 2);
        assert_eq!(kept.get(1, 1), [0, 0, 0, 255]);
        assert_eq!(kept.get(2, 0), [3, 0, 0, 255]);
        assert_eq!(kept.get(3, 1), [1, 1, 1, 255]);
    }

    #[test]
    fn detail_heights_go_in_alpha_and_cracks_are_deep() {
        let mut image = RgbaImage::filled(64, 64, [120, 120, 120, 255]);
        for pixel in image.row_mut(32) {
            *pixel = [10, 10, 10, 255];
        }
        let normals = normals_from_detail(&image, 8.0, 0, 8);
        let [.., crack] = normals.get(20, 32);
        let [.., plain] = normals.get(20, 10);
        assert!(crack < 40 && plain > 200, "{crack} {plain}");
    }

    #[test]
    fn bare_metal_is_glossier_than_rust() {
        let mut image = RgbaImage::filled(2, 1, [180, 185, 190, 255]);
        image.row_mut(0)[1] = [150, 70, 30, 255];
        let rough = roughness_from_color(&image);
        assert!(rough.get(0, 0)[0] < 150, "{:?}", rough.get(0, 0));
        assert!(rough.get(1, 0)[0] > 240, "{:?}", rough.get(1, 0));
    }

    #[test]
    fn by_material_steel_shines_rust_and_paint_stay_matte() {
        // light steel, rust, teal paint, near black
        let mut image = RgbaImage::filled(4, 1, [170, 175, 180, 255]);
        image.row_mut(0)[1] = [150, 70, 30, 255];
        image.row_mut(0)[2] = [30, 140, 130, 255];
        image.row_mut(0)[3] = [12, 12, 12, 255];
        let rough = roughness_from_material(&image);
        let [steel, rust, paint, black] = [0, 1, 2, 3].map(|x| rough.get(x, 0)[0]);
        assert!(steel < 90, "steel {steel}");
        assert!(rust > 250, "rust {rust}");
        assert!((200..250).contains(&paint), "paint {paint}");
        assert!(black > 250, "black {black}");
        // darker steel is less glossy than lighter steel
        let dark = roughness_from_material(&RgbaImage::filled(1, 1, [70, 72, 75, 255]));
        assert!(dark.get(0, 0)[0] > steel, "{:?}", dark.get(0, 0));
    }

    #[test]
    fn the_relief_map_packs_normal_height_and_gloss() {
        let atlas = HdAtlas {
            color: RgbaImage::filled(1, 1, [0; 4]),
            normal: RgbaImage::filled(1, 1, [10, 20, 250, 77]),
            roughness: RgbaImage::filled(1, 1, [200, 200, 200, 255]),
            scale: 1,
            replaced: Vec::new(),
            normals: true,
        };
        assert_eq!(atlas.relief_map().get(0, 0), [10, 20, 77, 55]);
    }
}
