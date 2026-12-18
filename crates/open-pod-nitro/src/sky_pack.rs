// SPDX-License-Identifier: GPL-3.0-or-later
//! A texture pack's skies: a panoramic picture that replaces a track's sky plane.
//!
//! The game draws its sky as a textured plane above the eye, clipped below 10.5° elevation, and
//! a band of scenery (the "panorama") around the horizon (`open_pod_mesh::sky`). A pack can put
//! one picture, all around the eye, in place of the plane:
//!
//! ```toml
//! [[sky]]
//! track = "BELTANE"            # the track's file name, case ignored
//! picture = "skies/beltane.png" # equirectangular: width = 2 × height, the horizon halfway
//! yaw = 0.0                    # degrees the picture is turned, clockwise seen from above
//! panorama = true              # keep the game's scenery band in front of it
//! brightness = 1.0             # multiplies the picture's colours
//! ```
//!
//! The picture's centre column looks along the track's +x axis (POD axes), and its columns run
//! clockwise seen from above, as one sees them turning right from the inside: see
//! [`equirect_uv`]. [`bake_original`] makes such a picture from the game's own sky, so a pack
//! can start from the original look (enlarged, for instance) rather than a foreign one.

use std::f32::consts::{PI, TAU};
use std::path::PathBuf;

use glam::Vec3;
use open_pod_mesh::RgbaImage;
use open_pod_mesh::sky::{
    HORIZON_SIN, HorizonFill, PANORAMA_BAND_HEIGHT, PANORAMA_BAND_WIDTH, Panorama, PanoramaLayout,
    SKY_NEAR, SkyPlane, SkyView, extended_texture_share, extended_tint_distance,
};
use serde::{Deserialize, Serialize};

use crate::png_io::read_png;
use crate::texture_pack::{PackError, TexturePack};

/// The widest sky picture: 8192 × 4096, which every GPU of the supported platforms holds.
pub const MAX_SKY_WIDTH: usize = 8192;
/// The narrowest: below, the sky is blurrier than the game's.
pub const MIN_SKY_WIDTH: usize = 256;

/// One sky of `pack.toml`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkyEntry {
    /// The track, by file name (`BELTANE`); case does not matter.
    pub track: String,
    /// The equirectangular picture, relative to the pack's folder.
    pub picture: PathBuf,
    /// Degrees the picture is turned around the vertical, clockwise seen from above.
    #[serde(default)]
    pub yaw: f32,
    /// Whether the game's scenery band stays in front of the picture.
    #[serde(default = "keep")]
    pub panorama: bool,
    /// Factor on the picture's colours.
    #[serde(default = "unity")]
    pub brightness: f32,
}

const fn keep() -> bool {
    true
}

const fn unity() -> f32 {
    1.0
}

/// A pack's sky for a track, read and checked.
#[derive(Clone, Debug, PartialEq)]
pub struct PackSky {
    /// The equirectangular picture.
    pub image: RgbaImage,
    /// Turn of the picture, in radians, clockwise seen from above.
    pub yaw: f32,
    /// Whether the game's scenery band stays in front.
    pub panorama: bool,
    /// Factor on the colours.
    pub brightness: f32,
}

impl TexturePack {
    /// The pack's sky entry for `track` (a later entry wins).
    #[must_use]
    pub fn sky_entry(&self, track: &str) -> Option<&SkyEntry> {
        (self.manifest().skies.iter())
            .rev()
            .find(|entry| entry.track.eq_ignore_ascii_case(track))
    }

    /// The pack's sky for `track`, read; none if the pack has none for it.
    pub fn sky(&self, track: &str) -> Result<Option<PackSky>, PackError> {
        let Some(entry) = self.sky_entry(track) else {
            return Ok(None);
        };
        let path = self.root().join(&entry.picture);
        let image = read_png(&path)?;
        let (width, height) = (image.width(), image.height());
        if width != 2 * height || !(MIN_SKY_WIDTH..=MAX_SKY_WIDTH).contains(&width) {
            return Err(PackError::SkySize {
                path,
                width,
                height,
            });
        }
        Ok(Some(PackSky {
            image,
            yaw: entry.yaw.to_radians(),
            panorama: entry.panorama,
            brightness: entry.brightness.max(0.0),
        }))
    }
}

/// The first of `packs` with a sky for `track`, read: `[skies]`'s pack, then the textures'.
pub fn layered_sky<'a>(
    packs: impl IntoIterator<Item = &'a TexturePack>,
    track: &str,
) -> Result<Option<PackSky>, PackError> {
    for pack in packs {
        if pack.sky_entry(track).is_some() {
            return pack.sky(track);
        }
    }
    Ok(None)
}

/// Open-Pod Nitro: an HD panorama band of `pack.toml`, in place of the game's band of scenery:
///
/// ```toml
/// [[panorama]]
/// track = "BELTANE"                  # the track's file name, case ignored
/// picture = "panoramas/beltane.png"  # RGBA, 16 × as wide as high: the band unrolled
/// hash = "9c0f…"                     # optional: the game's band it was made from
/// ```
///
/// The picture is the game's 1024 × 64 band (`open_pod_mesh::sky::Panorama::band`) enlarged, by
/// any factor up to ×8: column 0 at the band's position 0, row 0 its top, alpha its
/// transparency (0 where the sky shows through). It stands at the same elevations as the game's
/// band, wherever that one is drawn: in front of the game's sky, of a pack's picture with
/// `panorama = true` or of the dynamic sky. With a `hash` ([`band_hash`]), the entry replaces
/// only the band it was made from: POD Gold's and POD Platinum's POMPEII, for instance, share
/// a name but not their band.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanoramaEntry {
    /// The track, by file name (`BELTANE`); case does not matter.
    pub track: String,
    /// The band, relative to the pack's folder.
    pub picture: PathBuf,
    /// The [`band_hash`] of the game's band it was made from; without, any band of the track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
}

/// The fingerprint of a track's band: FNV-1a over the unrolled band's texels
/// (`open_pod_mesh::sky::Panorama::band`, or its PNG), in 16 hex digits.
#[must_use]
pub fn band_hash(band: &RgbaImage) -> String {
    let mut hash = crate::texture_pack::Fnv::new();
    for y in 0..band.height() {
        for x in 0..band.width() {
            hash.write(&band.get(x, y));
        }
    }
    hash.hex()
}

/// The narrowest HD band: the game's own.
pub const MIN_BAND_WIDTH: usize = PANORAMA_BAND_WIDTH;
/// The widest: ×8, 8192 × 512.
pub const MAX_BAND_WIDTH: usize = 8 * PANORAMA_BAND_WIDTH;

/// Whether `width` × `height` is an HD band's size: the game's proportions, 1024 to 8192 wide.
#[must_use]
pub fn is_band_size(width: usize, height: usize) -> bool {
    width * PANORAMA_BAND_HEIGHT == height * PANORAMA_BAND_WIDTH
        && (MIN_BAND_WIDTH..=MAX_BAND_WIDTH).contains(&width)
}

impl TexturePack {
    /// The pack's HD band entry for `track`, whose game band has the [`band_hash`] `hash`: an
    /// entry without a hash, or with that one (a later entry wins).
    #[must_use]
    pub fn panorama_entry(&self, track: &str, hash: &str) -> Option<&PanoramaEntry> {
        (self.manifest().panoramas.iter()).rev().find(|entry| {
            entry.track.eq_ignore_ascii_case(track)
                && (entry.hash.as_ref()).is_none_or(|h| h.eq_ignore_ascii_case(hash))
        })
    }

    /// The pack's HD band for `track`, whose game band has the [`band_hash`] `hash`, read and
    /// checked; none if the pack has none for it.
    pub fn panorama(&self, track: &str, hash: &str) -> Result<Option<RgbaImage>, PackError> {
        let Some(entry) = self.panorama_entry(track, hash) else {
            return Ok(None);
        };
        let path = self.root().join(&entry.picture);
        let image = read_png(&path)?;
        let (width, height) = (image.width(), image.height());
        if !is_band_size(width, height) {
            return Err(PackError::BandSize {
                path,
                width,
                height,
            });
        }
        Ok(Some(image))
    }
}

/// The first of `packs` with an HD band for `track`, whose game band is `band`
/// (`open_pod_mesh::sky::Panorama::band`), read: `[skies]`'s pack, then the textures'.
pub fn layered_panorama<'a>(
    packs: impl IntoIterator<Item = &'a TexturePack>,
    track: &str,
    band: &RgbaImage,
) -> Result<Option<RgbaImage>, PackError> {
    let hash = band_hash(band);
    for pack in packs {
        if pack.panorama_entry(track, &hash).is_some() {
            return pack.panorama(track, &hash);
        }
    }
    Ok(None)
}

/// `image` with its colours multiplied by its alpha, as the GPU filters an HD band: a
/// transparent texel's colour (black, in an enlarged copy of the game's band) then adds nothing
/// to its neighbours, and the mipmaps average what shows.
#[must_use]
pub fn premultiplied(image: &RgbaImage) -> RgbaImage {
    let mut out = image.clone();
    for y in 0..out.height() {
        for px in out.row_mut(y) {
            let a = u32::from(px[3]);
            for c in &mut px[..3] {
                *c = ((u32::from(*c) * a + 127) / 255) as u8;
            }
        }
    }
    out
}

/// Picture coordinates `(u, v)`, each in `[0, 1)`, of a view direction in renderer axes (y up,
/// POD `(x, y)` = renderer `(x, −z)`), for a picture turned by `yaw` radians. `u = 0.5` looks
/// along +x; `u` grows turning clockwise seen from above; `v = 0` is straight up.
/// `PACK_SKY_FS` (`open-pod-render`) computes the same.
#[must_use]
pub fn equirect_uv(direction: Vec3, yaw: f32) -> (f32, f32) {
    let d = direction.normalize_or_zero();
    // POD heading: atan2(y, x), counter-clockwise seen from above.
    let heading = (-d.z).atan2(d.x);
    let u = (0.5 - (heading - yaw) / TAU).rem_euclid(1.0);
    let v = 0.5 - d.y.clamp(-1.0, 1.0).asin() / PI;
    (u, v.clamp(0.0, 1.0 - f32::EPSILON))
}

/// The view direction (renderer axes, unit) of picture coordinates `(u, v)`: the inverse of
/// [`equirect_uv`].
#[must_use]
pub fn equirect_direction(u: f32, v: f32, yaw: f32) -> Vec3 {
    let heading = (0.5 - u) * TAU + yaw;
    let elevation = (0.5 - v) * PI;
    let (sin_e, cos_e) = elevation.sin_cos();
    Vec3::new(heading.cos() * cos_e, sin_e, -heading.sin() * cos_e)
}

/// Bilinear sample at continuous texel `(x, y)` (texel centres at `.5`), wrapped across.
fn sample_wrapped(image: &RgbaImage, x: f32, y: f32) -> [f32; 4] {
    let (w, h) = (image.width() as i64, image.height() as i64);
    let (left, top) = ((x - 0.5).floor(), (y - 0.5).floor());
    let (across, down) = (x - 0.5 - left, y - 0.5 - top);
    let at = |right: i64, below: i64| {
        let px = (left as i64 + right).rem_euclid(w) as usize;
        let py = (top as i64 + below).rem_euclid(h) as usize;
        image.get(px, py).map(f32::from)
    };
    let corners = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
    std::array::from_fn(|k| {
        let upper = corners[0][k] + (corners[1][k] - corners[0][k]) * across;
        let lower = corners[2][k] + (corners[3][k] - corners[2][k]) * across;
        upper + (lower - upper) * down
    })
}

/// Mean colour of a picture.
fn average(image: &RgbaImage) -> [f32; 3] {
    let mut sum = [0.0f64; 3];
    for y in 0..image.height() {
        for x in 0..image.width() {
            let p = image.get(x, y);
            for k in 0..3 {
                sum[k] += f64::from(p[k]);
            }
        }
    }
    let n = (image.width() * image.height()).max(1) as f64;
    sum.map(|s| (s / n) as f32)
}

/// Extended centred sky: page rim, in texels from the centre (`PLANE_FS`'s `RIM`).
const RIM: f32 = 126.0;
/// Texel span the sky mapping addresses (`PLANE_FS` samples at `texel / 256`), whatever the page's
/// size: BL4's 128-texel page is stretched over it, an enlarged page holds more texels in it.
const PAGE: f32 = 256.0;

/// The panorama band (`open_pod_mesh::sky::Panorama::texel`): `u` per half turn and its offset,
/// positions along the horizon, per BL4 strip, and the band's last row.
const BAND_HALF_TURN: f32 = 131_072.0;
const BAND_U_OFFSET: f32 = 512.0;
const BAND_LENGTH: f32 = 1024.0;
const BAND_STRIP: f32 = 256.0;
const BAND_HEIGHT: f32 = 63.0;

/// Colour of the sky plane in unit `direction`, as the extended sky draws it from an eye `depth`
/// below the plane, at time 0; its picture may be larger than the game's page (enlarged).
fn plane_color(plane: &SkyPlane, fill: HorizonFill, average: [f32; 3], d: Vec3) -> [f32; 3] {
    let depth = plane.height.max(1.0);
    let sin = d.y;
    let lifted = Vec3::new(d.x, sin.max(HORIZON_SIN), d.z);
    let off = lifted * depth / lifted.y;
    let pod = Vec3::new(off.x, -off.z, off.y);
    let mut texel = if plane.centred {
        SkyPlane::centred_texel(pod)
    } else {
        plane.world_texel(glam::Vec2::new(pod.x, pod.y), 0.0)
    };
    if plane.centred {
        let from_centre = texel - glam::Vec2::splat(PAGE / 2.0);
        if from_centre.length() > RIM {
            texel = glam::Vec2::splat(PAGE / 2.0) + from_centre.normalize() * RIM;
        }
    }
    let scale = plane.image.width() as f32 / PAGE;
    let c = sample_wrapped(&plane.image, texel.x * scale, texel.y * scale);
    let share = extended_texture_share(sin);
    let settled = if plane.centred && fill == HorizonFill::Haze {
        [255.0; 3]
    } else {
        average
    };
    let mixed: [u8; 3] =
        std::array::from_fn(|k| (settled[k] + (c[k] - settled[k]) * share).round() as u8);
    let shaded = plane
        .shading
        .shade(extended_tint_distance(depth, sin), mixed);
    let light = fill.brightness(sin);
    shaded.map(|c| f32::from(c) * light)
}

/// The panorama's colour (premultiplied) and alpha in unit direction `d`, if within its band.
fn panorama_color(panorama: &Panorama, d: Vec3) -> Option<([f32; 3], f32)> {
    let horizontal = (d.x * d.x + d.z * d.z).sqrt().max(1e-4);
    let tan = d.y / horizontal;
    if tan < panorama.tan_start || tan > panorama.tan_end {
        return None;
    }
    let heading = (-d.z).atan2(d.x);
    let scale = (panorama.image.width() as f32 / PAGE).max(1.0);
    let p = match panorama.layout {
        // BL4's upright strips: the position along the horizon and the height as
        // `Panorama::texel` finds them, kept fractional so an enlarged page shows its detail.
        PanoramaLayout::Strips => {
            let turn = (heading + PI) / PI;
            let u = f32::midpoint(turn * BAND_HALF_TURN, BAND_HALF_TURN) + BAND_U_OFFSET;
            let position = (u / 128.0).rem_euclid(BAND_LENGTH);
            let height =
                (tan - panorama.tan_start) / (panorama.tan_end - panorama.tan_start) * BAND_HEIGHT;
            let strip = (position / BAND_STRIP).floor();
            let x = (position - strip * BAND_STRIP) * scale;
            // Within the strip's rows, so an enlarged page's neighbour strip does not bleed in.
            let top = strip * (BAND_HEIGHT + 1.0) * scale;
            let y = (top + (BAND_HEIGHT + 0.5 - height) * scale)
                .clamp(top, top + (BAND_HEIGHT + 1.0) * scale - 1.0);
            panorama.image.get(
                (x as usize).min(panorama.image.width() - 1),
                (y as usize).min(panorama.image.height() - 1),
            )
        }
        // BL3's sideways columns: the game's texel (an enlarged BL3 page is not expected).
        PanoramaLayout::Interleaved => {
            let (x, y) = panorama.texel(heading, tan)?;
            let k = scale as usize;
            panorama.image.get(
                (x * k + k / 2).min(panorama.image.width() - 1),
                (y * k + k / 2).min(panorama.image.height() - 1),
            )
        }
    };
    let alpha = f32::from(p[3]) / 255.0;
    (alpha > 0.0).then(|| ([0, 1, 2].map(|k| f32::from(p[k]) * alpha), alpha))
}

/// The game's sky of `view` as an equirectangular picture `width` wide (`width / 2` high), for a
/// [`SkyEntry`]: the sky plane as the extended style draws it (on to the horizon, from an eye
/// at ground level), with the panorama when `panorama` is set, black where the game shows
/// nothing. The plane's and panorama's pictures may be enlarged copies of the game's pages.
/// The wind's drift is not in it: a picture stands still.
#[must_use]
pub fn bake_original(view: &SkyView, width: usize, panorama: bool) -> RgbaImage {
    let height = (width / 2).max(1);
    let mut out = RgbaImage::filled(width, height, view.clear);
    let fill = view.horizon_fill();
    let mean = view.plane.as_ref().map(|p| average(&p.image));
    for y in 0..height {
        let row = out.row_mut(y);
        for (x, px) in row.iter_mut().enumerate() {
            let u = (x as f32 + 0.5) / width as f32;
            let v = (y as f32 + 0.5) / height as f32;
            let d = equirect_direction(u, v, 0.0);
            let mut rgb = [view.clear[0], view.clear[1], view.clear[2]].map(f32::from);
            if let (Some(plane), Some(mean)) = (&view.plane, mean) {
                rgb = plane_color(plane, fill, mean, d);
            }
            if panorama
                && let Some(band) = &view.panorama
                && let Some((color, alpha)) = panorama_color(band, d)
            {
                rgb = std::array::from_fn(|k| color[k] + rgb[k] * (1.0 - alpha));
            }
            *px = [
                rgb[0].round().clamp(0.0, 255.0) as u8,
                rgb[1].round().clamp(0.0, 255.0) as u8,
                rgb[2].round().clamp(0.0, 255.0) as u8,
                u8::MAX,
            ];
        }
    }
    out
}

/// Where the track's sun stands in a picture with `yaw`: its `(u, v)`, to turn a picture's own
/// sun onto the game's lens flare.
#[must_use]
pub fn sun_uv(view: &SkyView, yaw: f32) -> Option<(f32, f32)> {
    view.sun.map(|sun| equirect_uv(sun, yaw))
}

/// Whether the band of `view`'s panorama is upright (BL4) or sideways (BL3), for the log.
#[must_use]
pub fn panorama_layout_name(view: &SkyView) -> Option<&'static str> {
    view.panorama.as_ref().map(|p| match p.layout {
        PanoramaLayout::Interleaved => "bl3",
        PanoramaLayout::Strips => "bl4",
    })
}

/// The game's lowest sky elevation, in degrees (10.5°).
#[must_use]
pub fn sky_near_degrees() -> f32 {
    SKY_NEAR.asin().to_degrees()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use open_pod_mesh::sky::SkyShading;

    use super::*;
    use crate::png_io::write_png;
    use open_pod_mesh::Rgba;

    use crate::texture_pack::Manifest;

    const fn opaque(rgb: [u8; 3]) -> Rgba {
        [rgb[0], rgb[1], rgb[2], u8::MAX]
    }

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn picture_centre_looks_along_x_and_columns_turn_clockwise() {
        assert_eq!(equirect_uv(Vec3::X, 0.0), (0.5, 0.5));
        // Straight up and down are the top and bottom rows.
        assert!(equirect_uv(Vec3::Y, 0.0).1 < 1e-6);
        assert!(equirect_uv(-Vec3::Y, 0.0).1 > 0.999);
        // POD +y (renderer −z) is a quarter turn counter-clockwise from +x: to the left.
        let (u, _) = equirect_uv(-Vec3::Z, 0.0);
        assert!((u - 0.25).abs() < 1e-6, "{u}");
        // Turning right (clockwise) from +x moves right in the picture.
        let (u, _) = equirect_uv(Vec3::Z, 0.0);
        assert!((u - 0.75).abs() < 1e-6, "{u}");
    }

    #[test]
    fn yaw_turns_the_picture_clockwise() {
        // With a quarter turn, what was at +x now looks along renderer +z (clockwise).
        let yaw = -std::f32::consts::FRAC_PI_2;
        assert!((equirect_uv(Vec3::Z, yaw).0 - 0.5).abs() < 1e-6);
    }

    #[test]
    fn direction_is_the_inverse_of_the_picture_coordinates() {
        for &(u, v) in &[(0.1, 0.2), (0.5, 0.5), (0.9, 0.7), (0.3, 0.95)] {
            for yaw in [0.0, 1.0, -2.5] {
                let d = equirect_direction(u, v, yaw);
                let (u2, v2) = equirect_uv(d, yaw);
                assert!(
                    (u - u2).abs() < 1e-4 && (v - v2).abs() < 1e-4,
                    "{u} {v} {yaw}"
                );
                assert!(close(equirect_direction(u2, v2, yaw), d));
            }
        }
    }

    fn view(centred: bool, panorama: bool) -> SkyView {
        let mut page = RgbaImage::filled(256, 256, [0, 0, 200, 255]);
        // The page centre, which the mapping puts at texel coordinate 128 (between texels).
        for y in 127..=128 {
            page.row_mut(y)[127..=128].fill([255, 0, 0, 255]);
        }
        SkyView {
            plane: Some(SkyPlane {
                image: page,
                height: 1000.0,
                centred,
                texels_per_unit: 2f32.powi(16 - 13 - 7),
                scroll_per_second: 0.0,
                shading: SkyShading::even(0),
            }),
            panorama: panorama.then(|| Panorama {
                image: RgbaImage::filled(256, 256, [0, 255, 0, 255]),
                tan_start: 0.0,
                tan_end: 0.2,
                layout: PanoramaLayout::Strips,
            }),
            sun: None,
            clear: [0, 0, 0, 255],
            flare_page: None,
        }
    }

    #[test]
    fn baked_sky_is_the_plane_above_the_band_and_dark_below() {
        let picture = bake_original(&view(true, true), 512, true);
        assert_eq!((picture.width(), picture.height()), (512, 256));
        // High up: the blue page, barely tinted.
        let top = picture.get(10, 20);
        assert!(top[2] > 150 && top[0] < 30, "{top:?}");
        // Just above the horizon: the green band in front of the sky.
        let band = picture.get(10, 120);
        assert_eq!(band, [0, 255, 0, 255]);
        // Well below: the clear colour.
        assert_eq!(picture.get(10, 250), [0, 0, 0, 255]);
        // Without the band, the sky (or its fade) shows there.
        let bare = bake_original(&view(true, true), 512, false);
        assert_ne!(bare.get(10, 120), [0, 255, 0, 255]);
    }

    #[test]
    fn zenith_of_a_centred_sky_is_the_page_centre() {
        let picture = bake_original(&view(true, false), 1024, false);
        // The red texel at the page centre lands on the top rows.
        let top = picture.get(0, 0);
        assert!(top[0] > 200 && top[2] < 50, "{top:?}");
    }

    fn sky_pack(name: &str, entries: &str, picture: Option<(usize, usize)>) -> TexturePack {
        let dir = std::env::temp_dir().join(format!("open-pod-nitro-sky-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("skies")).unwrap();
        if let Some((w, h)) = picture {
            write_png(
                &dir.join("skies/sky.png"),
                &RgbaImage::filled(w, h, opaque([10, 20, 30])),
            )
            .unwrap();
        }
        fs::write(
            dir.join("pack.toml"),
            format!("name = \"t\"\nscale = 4\n{entries}"),
        )
        .unwrap();
        TexturePack::load(&dir).unwrap()
    }

    #[test]
    fn manifest_reads_sky_entries_with_their_defaults() {
        let text = "name = \"t\"\nscale = 4\n[[sky]]\ntrack = \"beltane\"\npicture = \"a.png\"\n";
        let manifest: Manifest = toml::from_str(text).unwrap();
        let sky = &manifest.skies[0];
        assert_eq!(sky.track, "beltane");
        assert_eq!(sky.yaw, 0.0);
        assert!(sky.panorama);
        assert_eq!(sky.brightness, 1.0);
        // An unknown key is refused, as everywhere in the manifest.
        let bad = format!("{text}colour = 1\n");
        assert!(toml::from_str::<Manifest>(&bad).is_err());
    }

    #[test]
    fn pack_sky_is_found_by_track_whatever_the_case() {
        let entries = "[[sky]]\ntrack = \"BELTANE\"\npicture = \"skies/sky.png\"\nyaw = 90\npanorama = false\n";
        let pack = sky_pack("found", entries, Some((512, 256)));
        let sky = pack.sky("beltane").unwrap().unwrap();
        assert_eq!((sky.image.width(), sky.image.height()), (512, 256));
        assert!((sky.yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!(!sky.panorama);
        assert!(pack.sky("ALDERON").unwrap().is_none());
        assert!(
            layered_sky(&[pack], "Beltane")
                .unwrap()
                .is_some_and(|s| !s.panorama)
        );
    }

    /// `[skies]`'s pack passes first; a track it lacks falls to the textures' pack.
    #[test]
    fn the_first_pack_with_the_track_gives_its_sky() {
        let skies = sky_pack(
            "first",
            "[[sky]]\ntrack = \"BELTANE\"\npicture = \"skies/sky.png\"\nyaw = 90\n",
            Some((512, 256)),
        );
        let textures = sky_pack(
            "second",
            "[[sky]]\ntrack = \"BELTANE\"\npicture = \"skies/sky.png\"\n[[sky]]\ntrack = \"ARCADE\"\npicture = \"skies/sky.png\"\n",
            Some((512, 256)),
        );
        let packs = [skies, textures];
        let beltane = layered_sky(&packs, "BELTANE").unwrap().unwrap();
        assert!(beltane.yaw > 1.0, "the sky pack's own BELTANE");
        let arcade = layered_sky(&packs, "ARCADE").unwrap().unwrap();
        assert_eq!(arcade.yaw, 0.0);
        assert!(layered_sky(&packs, "ALDERON").unwrap().is_none());
    }

    fn band_pack(name: &str, entries: &str, band: (usize, usize)) -> TexturePack {
        let pack = sky_pack(name, entries, None);
        let dir = pack.root().to_path_buf();
        fs::create_dir_all(dir.join("panoramas")).unwrap();
        write_png(
            &dir.join("panoramas/band.png"),
            &RgbaImage::filled(band.0, band.1, [10, 20, 30, 128]),
        )
        .unwrap();
        TexturePack::load(&dir).unwrap()
    }

    /// `[[panorama]]`: found by track whatever the case, the first pack with the track giving it,
    /// its picture checked against the band's proportions.
    #[test]
    fn hd_bands_are_found_by_track_and_checked() {
        let entry = "[[panorama]]\ntrack = \"BELTANE\"\npicture = \"panoramas/band.png\"\n";
        let game = RgbaImage::filled(1024, 64, [1, 2, 3, 255]);
        let pack = band_pack("band-found", entry, (8192, 512));
        let band = pack.panorama("beltane", "any").unwrap().unwrap();
        assert_eq!((band.width(), band.height()), (8192, 512));
        assert!(pack.panorama("ALDERON", "any").unwrap().is_none());
        // No sky entry is needed for a band, nor a band for a sky.
        assert!(pack.sky("BELTANE").unwrap().is_none());
        let other = band_pack("band-other", entry, (2048, 128));
        let first = layered_panorama([&other, &pack], "Beltane", &game);
        assert_eq!(first.unwrap().unwrap().width(), 2048);
        let none = layered_panorama([&other, &pack], "ARCADE", &game);
        assert!(none.unwrap().is_none());
        for (w, h) in [(8192, 256), (16384, 1024), (512, 32)] {
            let wrong = band_pack("band-wrong", entry, (w, h));
            assert!(
                matches!(
                    wrong.panorama("BELTANE", "any"),
                    Err(PackError::BandSize { .. })
                ),
                "{w} × {h}"
            );
        }
        assert!(is_band_size(1024, 64) && is_band_size(4096, 256) && !is_band_size(1000, 62));
        let unknown_key = format!("name = \"t\"\nscale = 4\n{entry}yaw = 1\n");
        assert!(toml::from_str::<Manifest>(&unknown_key).is_err());
    }

    /// Two editions' POMPEII in one pack: each entry with its hash goes to its own band only.
    #[test]
    fn hashed_bands_replace_only_the_band_they_were_made_from() {
        let gold = RgbaImage::filled(1024, 64, [1, 2, 3, 255]);
        let platinum = RgbaImage::filled(1024, 64, [1, 2, 4, 255]);
        let (h_gold, h_platinum) = (band_hash(&gold), band_hash(&platinum));
        assert_eq!(h_gold.len(), 16);
        assert_ne!(h_gold, h_platinum);
        let entries = format!(
            "[[panorama]]\ntrack = \"POMPEII\"\npicture = \"panoramas/band.png\"\nhash = \"{h_gold}\"\n"
        );
        let pack = band_pack("band-hash", &entries, (8192, 512));
        assert!(
            layered_panorama([&pack], "POMPEII", &gold)
                .unwrap()
                .is_some()
        );
        assert!(
            layered_panorama([&pack], "POMPEII", &platinum)
                .unwrap()
                .is_none()
        );
        assert!(
            pack.panorama_entry("pompeii", &h_gold.to_uppercase())
                .is_some()
        );
    }

    #[test]
    fn premultiplied_bands_hide_the_colour_of_transparent_texels() {
        let mut band = RgbaImage::filled(2, 1, [200, 100, 50, 255]);
        band.row_mut(0)[1] = [255, 255, 255, 0];
        let p = premultiplied(&band);
        assert_eq!(p.get(0, 0), [200, 100, 50, 255]);
        assert_eq!(p.get(1, 0), [0, 0, 0, 0]);
        let half = premultiplied(&RgbaImage::filled(1, 1, [200, 100, 50, 128]));
        assert_eq!(half.get(0, 0), [100, 50, 25, 128]);
    }

    #[test]
    fn pack_sky_must_be_twice_as_wide_as_high() {
        let entries = "[[sky]]\ntrack = \"BELTANE\"\npicture = \"skies/sky.png\"\n";
        let pack = sky_pack("shape", entries, Some((512, 512)));
        assert!(matches!(
            pack.sky("BELTANE"),
            Err(PackError::SkySize { width: 512, .. })
        ));
        let missing = sky_pack("missing", entries, None);
        assert!(missing.sky("BELTANE").is_err());
    }
}
