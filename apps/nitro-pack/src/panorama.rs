// SPDX-License-Identifier: GPL-3.0-or-later
//! `panoramas` and `panorama-assemble`: the tracks' bands of scenery for HD bands
//! (`[[panorama]]`, `open_pod_nitro::sky_pack::PanoramaEntry`).
//!
//! ```text
//! panoramas ─▶ <TRACK>/band.png   the band unrolled, 1024 × 64, alpha 0 where colour 0 was
//!              <TRACK>/color.png  its colours, the holes filled from the nearest scenery,
//!              <TRACK>/mask.png   white where scenery, black where sky; both padded:
//!                                 the band's two ends wrapped around, rows repeated
//!      ─▶ an enlarger (Real-ESRGAN, then Qwen…) makes color-x16.png and mask-x16.png …
//! panorama-assemble ─▶ panoramas/<track>.png 8192 × 512 RGBA, panoramas.toml, sheets
//! ```
//!
//! The holes are filled before enlarging so that no black bleeds into the skyline; the
//! padding gives the enlarger the band's other end at each end, so the turn closes without a
//! seam. The enlarged mask, blurred a little and its edge steepened, is the HD band's alpha.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Args;
use open_pod_data::{DirSource, GameData};
use open_pod_formats::AssetVariant;
use open_pod_math::Fixed;
use open_pod_mesh::sky::{PANORAMA_BAND_HEIGHT, PANORAMA_BAND_WIDTH, SkyView};
use open_pod_mesh::{Rgba, RgbaImage};
use open_pod_nitro::png_io::{read_png, write_png, write_png_rgb};
use open_pod_nitro::sky_pack::{MAX_BAND_WIDTH, band_hash};

use crate::NOTICE;

/// The files `panoramas` writes per track, and those it reads back.
const BAND_FILE: &str = "band.png";
const COLOR_FILE: &str = "color.png";
const MASK_FILE: &str = "mask.png";
/// Rows repeated above and below the band, for the enlarger's sake.
const ROW_PAD: usize = 8;
/// The HD band's size: ×8.
const HD_SCALE: usize = MAX_BAND_WIDTH / PANORAMA_BAND_WIDTH;

/// `panoramas`: every track's band into `out/<TRACK>/`, with `pad` columns of the other end on
/// each side; a line per track, and `panoramas.tsv`.
pub(crate) fn export(
    data: &GameData<DirSource>,
    variant: AssetVariant,
    out: &Path,
    pad: usize,
) -> Result<()> {
    if pad > PANORAMA_BAND_WIDTH / 2 {
        bail!("--pad {pad}: at most {}", PANORAMA_BAND_WIDTH / 2);
    }
    fs::create_dir_all(out).with_context(|| out.display().to_string())?;
    let mut table = String::from("track\tchapter\tband_deg\tscenery\tpad\thash\n");
    for entry in data.tracks(variant).context("track list")? {
        let track = (data.load_track(&entry)).with_context(|| format!("loading {}", entry.id))?;
        let Some(panorama) = SkyView::from_track(&track).panorama else {
            println!("{}\tno panorama", entry.id);
            continue;
        };
        let id = entry.id.to_ascii_uppercase();
        let dir = out.join(&id);
        let band = panorama.band();
        write_png(&dir.join(BAND_FILE), &band)?;
        write_png_rgb(&dir.join(COLOR_FILE), &padded(&bled(&band), pad))?;
        write_png_rgb(&dir.join(MASK_FILE), &padded(&mask(&band), pad))?;
        let degrees = |raw: i32| Fixed::from_raw(raw).to_f32().atan().to_degrees();
        let scenery = coverage(&band);
        let line = format!(
            "{id}\t{}\t{:.1}..{:.1}\t{scenery:.3}\t{pad}\t{}",
            track.background.texture_name,
            degrees(track.background.start),
            degrees(track.background.end),
            band_hash(&band),
        );
        println!("{line}");
        table.push_str(&line);
        table.push('\n');
    }
    fs::write(out.join("panoramas.tsv"), table)?;
    fs::write(out.join("LISEZMOI.txt"), NOTICE)?;
    Ok(())
}

/// `panorama-assemble`'s arguments.
#[derive(Debug, Args)]
pub(crate) struct AssembleArgs {
    /// `panoramas`' folder, with the enlarged pictures in each track's folder.
    #[arg(long)]
    work: PathBuf,
    /// The enlarged colours, per track folder: padded as `color.png` and enlarged by a whole
    /// factor, or already 8192 × 512.
    #[arg(long, default_value = "color-x16.png")]
    color: String,
    /// The enlarged mask, likewise.
    #[arg(long, default_value = "mask-x16.png")]
    mask: String,
    /// Blur of the mask before its edge is steepened, in HD texels.
    #[arg(long, default_value_t = 1.5)]
    mask_blur: f32,
    /// How steep the edge is made again: 1 keeps the blur, larger is sharper.
    #[arg(long, default_value_t = 3.0)]
    mask_contrast: f32,
    /// Only these tracks (comma-separated); all by default.
    #[arg(long, value_delimiter = ',')]
    tracks: Vec<String>,
    /// Put this before each picture's name (`platinum-` …), when two editions' bands of a
    /// track share a pack.
    #[arg(long, default_value = "")]
    prefix: String,
    /// The pack folder: `panoramas/<name>.png` and `panoramas.toml` (the entries to paste,
    /// each with the hash of the band it was made from).
    #[arg(long)]
    out: PathBuf,
    /// Write a sheet per track there: the game's band against the HD band.
    #[arg(long)]
    sheets: Option<PathBuf>,
}

/// `panorama-assemble`: the HD bands from the enlarged pictures, with their entries.
pub(crate) fn assemble(args: &AssembleArgs) -> Result<()> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(&args.work)
        .with_context(|| args.work.display().to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join(BAND_FILE).exists())
        .collect();
    dirs.sort();
    let wanted =
        |id: &str| args.tracks.is_empty() || args.tracks.iter().any(|t| t.eq_ignore_ascii_case(id));
    let mut entries = String::new();
    for dir in dirs {
        let id = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_uppercase())
            .unwrap_or_default();
        if !wanted(&id) {
            continue;
        }
        let (color_path, mask_path) = (dir.join(&args.color), dir.join(&args.mask));
        if !color_path.exists() || !mask_path.exists() {
            println!("{id}\tskipped: no {} or {}", args.color, args.mask);
            continue;
        }
        let band = read_png(&dir.join(BAND_FILE))?;
        if coverage(&band) == 0.0 {
            println!("{id}\tskipped: no scenery in the band");
            continue;
        }
        let padded_size = read_png(&dir.join(COLOR_FILE))?;
        let geometry = (padded_size.width(), padded_size.height());
        let color = to_hd(&read_png(&color_path)?, geometry)
            .with_context(|| color_path.display().to_string())?;
        let alpha = to_hd(&read_png(&mask_path)?, geometry)
            .with_context(|| mask_path.display().to_string())?;
        let alpha = steepened(
            &blurred(&luminance(&alpha), args.mask_blur),
            args.mask_contrast,
        );
        // The edge's colours from the scenery within, never from what the enlarger made of the
        // sky around it.
        let inside: Vec<u8> = (alpha.iter())
            .map(|&a| if a >= 128 { u8::MAX } else { 0 })
            .collect();
        let hd = with_alpha(&bled(&with_alpha(&color, &inside)), &alpha);
        let name = format!("{}{}", args.prefix, id.to_ascii_lowercase());
        let path = args.out.join("panoramas").join(format!("{name}.png"));
        write_png(&path, &hd)?;
        let _ = write!(
            entries,
            "[[panorama]]\ntrack = \"{id}\"\npicture = \"panoramas/{name}.png\"\nhash = \"{}\"\n\n",
            band_hash(&band)
        );
        if let Some(sheets) = &args.sheets {
            write_png(&sheets.join(format!("{name}.png")), &sheet(&band, &hd))?;
        }
        println!(
            "{id}\t{}\tscenery {:.3} → {:.3}, seam {:.1} (game's {:.1}), columns {:.1}",
            path.display(),
            coverage(&band),
            coverage(&hd),
            seam(&hd),
            seam(&band),
            column_step(&hd),
        );
    }
    fs::create_dir_all(&args.out)?;
    fs::write(args.out.join("panoramas.toml"), entries)?;
    Ok(())
}

/// The band with every transparent texel given the colour of the nearest opaque one (around
/// the turn, across the rows), all opaque. A band without scenery stays as it is, opaque.
pub(crate) fn bled(band: &RgbaImage) -> RgbaImage {
    let (width, height) = (band.width(), band.height());
    let mut out = band.clone();
    let mut known: Vec<bool> = (0..width * height)
        .map(|k| band.get(k % width, k / width)[3] > 0)
        .collect();
    let mut front: Vec<usize> = (0..width * height).filter(|&k| known[k]).collect();
    // Breadth first, four neighbours, so each hole takes its nearest scenery's colour.
    while !front.is_empty() {
        let mut next = Vec::new();
        for k in front {
            let (x, y) = (k % width, k / width);
            let colour = out.get(x, y);
            let neighbours = [
                Some(((x + width - 1) % width, y)),
                Some(((x + 1) % width, y)),
                y.checked_sub(1).map(|above| (x, above)),
                (y + 1 < height).then_some((x, y + 1)),
            ];
            for (nx, ny) in neighbours.into_iter().flatten() {
                let index = ny * width + nx;
                if !known[index] {
                    known[index] = true;
                    out.row_mut(ny)[nx] = colour;
                    next.push(index);
                }
            }
        }
        front = next;
    }
    for y in 0..height {
        for px in out.row_mut(y) {
            px[3] = u8::MAX;
        }
    }
    out
}

/// White where the band has scenery, black where the sky shows; opaque.
pub(crate) fn mask(band: &RgbaImage) -> RgbaImage {
    let mut out = band.clone();
    for y in 0..out.height() {
        for px in out.row_mut(y) {
            let v = if px[3] > 0 { u8::MAX } else { 0 };
            *px = [v, v, v, u8::MAX];
        }
    }
    out
}

/// `image` with `pad` columns of its other end on each side (it wraps around the turn) and
/// [`ROW_PAD`] rows repeated above and below.
pub(crate) fn padded(image: &RgbaImage, pad: usize) -> RgbaImage {
    let (w, h) = (image.width(), image.height());
    let mut out = RgbaImage::filled(w + 2 * pad, h + 2 * ROW_PAD, [0; 4]);
    for y in 0..out.height() {
        let sy = y.saturating_sub(ROW_PAD).min(h - 1);
        for (x, px) in out.row_mut(y).iter_mut().enumerate() {
            *px = image.get((x + w - pad % w) % w, sy);
        }
    }
    out
}

/// An enlarged picture back to the HD band's 8192 × 512: the padding of `padded` (whose size
/// is `geometry`) cut off, then brought to the size; or already that size.
pub(crate) fn to_hd(image: &RgbaImage, geometry: (usize, usize)) -> Result<RgbaImage> {
    let (w, h) = (image.width(), image.height());
    let size = (
        HD_SCALE * PANORAMA_BAND_WIDTH,
        HD_SCALE * PANORAMA_BAND_HEIGHT,
    );
    if (w, h) == size {
        return Ok(image.clone());
    }
    let (gw, gh) = geometry;
    if !w.is_multiple_of(gw) || w / gw != h / gh || h % gh != 0 {
        bail!(
            "{w} × {h}: neither {} × {} nor {gw} × {gh} enlarged",
            size.0,
            size.1
        );
    }
    let factor = w / gw;
    let pad = (gw - PANORAMA_BAND_WIDTH) / 2;
    let (left, top) = (pad * factor, ROW_PAD * factor);
    let (cw, ch) = (PANORAMA_BAND_WIDTH * factor, PANORAMA_BAND_HEIGHT * factor);
    let mut cropped = RgbaImage::filled(cw, ch, [0; 4]);
    for y in 0..ch {
        for (x, px) in cropped.row_mut(y).iter_mut().enumerate() {
            *px = image.get(left + x, top + y);
        }
    }
    Ok(resized(&cropped, size.0, size.1))
}

/// `image` brought to `w` × `h`: an average over each target texel's footprint when smaller
/// (an exact box when the factor is whole), bilinear when larger. Wraps across, as the band.
pub(crate) fn resized(image: &RgbaImage, w: usize, h: usize) -> RgbaImage {
    let (sw, sh) = (image.width(), image.height());
    if (sw, sh) == (w, h) {
        return image.clone();
    }
    let (fx, fy) = (sw as f32 / w as f32, sh as f32 / h as f32);
    let mut out = RgbaImage::filled(w, h, [0; 4]);
    for y in 0..h {
        for x in 0..w {
            let px = if fx >= 1.0 && fy >= 1.0 {
                let (x0, x1) = (
                    (x as f32 * fx) as usize,
                    ((x + 1) as f32 * fx).ceil() as usize,
                );
                let (y0, y1) = (
                    (y as f32 * fy) as usize,
                    ((y + 1) as f32 * fy).ceil() as usize,
                );
                let mut sum = [0u32; 4];
                let mut n = 0;
                for sy in y0..y1.min(sh) {
                    for sx in x0..x1.min(sw) {
                        let p = image.get(sx, sy);
                        (0..4).for_each(|k| sum[k] += u32::from(p[k]));
                        n += 1;
                    }
                }
                sum.map(|s| ((s + n / 2) / n.max(1)) as u8)
            } else {
                bilinear(image, (x as f32 + 0.5) * fx, (y as f32 + 0.5) * fy)
            };
            out.row_mut(y)[x] = px;
        }
    }
    out
}

/// Bilinear sample at continuous `(x, y)` (texel centres at `.5`), wrapped across, clamped down.
fn bilinear(image: &RgbaImage, across: f32, down: f32) -> Rgba {
    let (width, height) = (image.width() as i64, image.height() as i64);
    let (left, top) = ((across - 0.5).floor(), (down - 0.5).floor());
    let (fx, fy) = (across - 0.5 - left, down - 0.5 - top);
    let at = |dx: i64, dy: i64| {
        let px = (left as i64 + dx).rem_euclid(width) as usize;
        let py = (top as i64 + dy).clamp(0, height - 1) as usize;
        image.get(px, py).map(f32::from)
    };
    let corners = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
    std::array::from_fn(|k| {
        let upper = corners[0][k] + (corners[1][k] - corners[0][k]) * fx;
        let lower = corners[2][k] + (corners[3][k] - corners[2][k]) * fx;
        (upper + (lower - upper) * fy).round() as u8
    })
}

/// One value per texel, row by row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Field {
    width: usize,
    values: Vec<f32>,
}

impl Field {
    fn height(&self) -> usize {
        self.values.len() / self.width
    }
}

/// Grey level of each texel, 0 to 1.
fn luminance(image: &RgbaImage) -> Field {
    let mut values = Vec::with_capacity(image.width() * image.height());
    for y in 0..image.height() {
        for x in 0..image.width() {
            let [r, g, b, _] = image.get(x, y).map(f32::from);
            values.push((0.299 * r + 0.587 * g + 0.114 * b) / 255.0);
        }
    }
    Field {
        width: image.width(),
        values,
    }
}

/// A Gaussian blur of `sigma` texels, wrapped across, clamped down.
fn blurred(field: &Field, sigma: f32) -> Field {
    if sigma <= 0.0 {
        return field.clone();
    }
    let (w, h) = (field.width, field.height());
    let radius = (3.0 * sigma).ceil() as i64;
    let kernel: Vec<f32> = (-radius..=radius)
        .map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp())
        .collect();
    let total: f32 = kernel.iter().sum();
    let pass = |source: &[f32], along: bool| -> Vec<f32> {
        let mut out = vec![0.0; source.len()];
        for y in 0..h {
            for x in 0..w {
                out[y * w + x] = (kernel.iter().enumerate())
                    .map(|(k, g)| {
                        let offset = k as i64 - radius;
                        let at = if along {
                            y * w + (x as i64 + offset).rem_euclid(w as i64) as usize
                        } else {
                            (y as i64 + offset).clamp(0, h as i64 - 1) as usize * w + x
                        };
                        g * source[at]
                    })
                    .sum::<f32>()
                    / total;
            }
        }
        out
    };
    Field {
        width: w,
        values: pass(&pass(&field.values, true), false),
    }
}

/// The blurred mask's edge made `contrast` times steeper around one half: the alpha.
fn steepened(field: &Field, contrast: f32) -> Vec<u8> {
    (field.values.iter())
        .map(|v| (((v - 0.5) * contrast + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect()
}

/// `color` with `alpha` (one value per texel, row by row).
fn with_alpha(color: &RgbaImage, alpha: &[u8]) -> RgbaImage {
    let mut out = color.clone();
    let w = out.width();
    for y in 0..out.height() {
        for (x, px) in out.row_mut(y).iter_mut().enumerate() {
            px[3] = alpha[y * w + x];
        }
    }
    out
}

/// Share of the band that is scenery (alpha weighted).
fn coverage(band: &RgbaImage) -> f32 {
    let mut sum = 0.0f64;
    for y in 0..band.height() {
        for x in 0..band.width() {
            sum += f64::from(band.get(x, y)[3]) / 255.0;
        }
    }
    (sum / (band.width() * band.height()).max(1) as f64) as f32
}

/// Mean colour step where the band closes the turn (last column against the first), over
/// opaque texels.
fn seam(band: &RgbaImage) -> f32 {
    step(band, band.width() - 1, 0)
}

/// The same between two ordinary neighbouring columns, averaged over the band: what the seam's
/// step should not much exceed.
fn column_step(band: &RgbaImage) -> f32 {
    let w = band.width();
    let samples = 64;
    (0..samples)
        .map(|k| {
            let x = (k * w / samples + 1) % w;
            step(band, x - 1, x)
        })
        .sum::<f32>()
        / samples as f32
}

fn step(band: &RgbaImage, left: usize, right: usize) -> f32 {
    let mut sum = 0.0;
    let mut count = 0;
    for y in 0..band.height() {
        let (p, q) = (band.get(left, y), band.get(right, y));
        if p[3] > 128 && q[3] > 128 {
            sum += (0..3).map(|k| f32::from(p[k].abs_diff(q[k]))).sum::<f32>() / 3.0;
            count += 1;
        }
    }
    if count == 0 { 0.0 } else { sum / count as f32 }
}

/// Sky behind the sheets' bands, so their transparency shows.
const SHEET_SKY: [f32; 3] = [150.0, 185.0, 225.0];
/// The sheets' width, and the band positions of their close-up (a ×8 window).
const SHEET_WIDTH: usize = 2048;
const CLOSE_UP: usize = SHEET_WIDTH / 2 / HD_SCALE;

/// A sheet: the whole game band (nearest) over the whole HD band, then a close-up of each side
/// by side, ×8, at the band's busiest stretch; all over a sky blue.
pub(crate) fn sheet(band: &RgbaImage, hd: &RgbaImage) -> RgbaImage {
    let strip = SHEET_WIDTH * PANORAMA_BAND_HEIGHT / PANORAMA_BAND_WIDTH;
    let close = PANORAMA_BAND_HEIGHT * HD_SCALE;
    let mut out = RgbaImage::filled(SHEET_WIDTH, 2 * strip + close, [0; 4]);
    let over = |px: Rgba| -> Rgba {
        let a = f32::from(px[3]) / 255.0;
        let c = |k: usize| (f32::from(px[k]) * a + SHEET_SKY[k] * (1.0 - a)).round() as u8;
        [c(0), c(1), c(2), u8::MAX]
    };
    let whole_game = resized_nearest(band, SHEET_WIDTH, strip);
    let whole_hd = resized(hd, SHEET_WIDTH, strip);
    let start = busiest(band, CLOSE_UP);
    for y in 0..out.height() {
        for x in 0..SHEET_WIDTH {
            let px = if y < strip {
                whole_game.get(x, y)
            } else if y < 2 * strip {
                whole_hd.get(x, y - strip)
            } else {
                let (cx, cy) = (x % (SHEET_WIDTH / 2), y - 2 * strip);
                if x < SHEET_WIDTH / 2 {
                    band.get((start + cx / HD_SCALE) % band.width(), cy / HD_SCALE)
                } else {
                    hd.get((start * HD_SCALE + cx) % hd.width(), cy)
                }
            };
            out.row_mut(y)[x] = over(px);
        }
    }
    out
}

fn resized_nearest(image: &RgbaImage, w: usize, h: usize) -> RgbaImage {
    let mut out = RgbaImage::filled(w, h, [0; 4]);
    for y in 0..h {
        for (x, px) in out.row_mut(y).iter_mut().enumerate() {
            *px = image.get(x * image.width() / w, y * image.height() / h);
        }
    }
    out
}

/// Where `span` positions of the band hold the most skyline (alpha changes down the columns).
fn busiest(band: &RgbaImage, span: usize) -> usize {
    let w = band.width();
    let edges: Vec<usize> = (0..w)
        .map(|x| {
            (1..band.height())
                .filter(|&y| (band.get(x, y)[3] > 0) != (band.get(x, y - 1)[3] > 0))
                .count()
                + (0..band.height())
                    .filter(|&y| (band.get(x, y)[3] > 0) != (band.get((x + 1) % w, y)[3] > 0))
                    .count()
        })
        .collect();
    (0..w)
        .max_by_key(|&s| (0..span).map(|k| edges[(s + k) % w]).sum::<usize>())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A band: scenery below a slanted skyline, a colour per column.
    fn band() -> RgbaImage {
        let mut band = RgbaImage::filled(PANORAMA_BAND_WIDTH, PANORAMA_BAND_HEIGHT, [0; 4]);
        for y in 0..PANORAMA_BAND_HEIGHT {
            for (x, px) in band.row_mut(y).iter_mut().enumerate() {
                if y > 20 + x % 30 {
                    *px = [(x % 256) as u8, 50, 100, 255];
                }
            }
        }
        band
    }

    #[test]
    fn holes_take_the_colour_of_the_nearest_scenery() {
        let band = band();
        let filled = bled(&band);
        for y in 0..band.height() {
            for x in 0..band.width() {
                let p = filled.get(x, y);
                assert_eq!(p[3], 255);
                if band.get(x, y)[3] > 0 {
                    assert_eq!(p, band.get(x, y));
                }
            }
        }
        // A lone scenery texel gives its colour to the whole band.
        let mut one = RgbaImage::filled(16, 8, [0; 4]);
        one.row_mut(5)[3] = [7, 8, 9, 255];
        assert_eq!(bled(&one), RgbaImage::filled(16, 8, [7, 8, 9, 255]));
        // Around the turn: a lone texel at x = 1023 reaches x = 0's row.
        let mut lone = RgbaImage::filled(8, 2, [0; 4]);
        lone.row_mut(0)[7] = [9, 9, 9, 255];
        assert_eq!(bled(&lone).get(0, 0), [9, 9, 9, 255]);
    }

    #[test]
    fn padding_wraps_around_the_turn_and_comes_off_again() {
        let band = band();
        let pad = 32;
        let p = padded(&band, pad);
        assert_eq!((p.width(), p.height()), (1024 + 64, 64 + 2 * ROW_PAD));
        assert_eq!(p.get(0, ROW_PAD + 40), band.get(1024 - 32, 40));
        assert_eq!(p.get(pad + 1024, ROW_PAD + 40), band.get(0, 40));
        assert_eq!(p.get(pad, 0), band.get(0, 0));
        assert_eq!(p.get(pad, p.height() - 1), band.get(0, 63));
        // Enlarged ×16 nearest, then brought back: the band ×8.
        let geometry = (p.width(), p.height());
        let big = resized_nearest(&p, p.width() * 16, p.height() * 16);
        let hd = to_hd(&big, geometry).unwrap();
        assert_eq!((hd.width(), hd.height()), (8192, 512));
        for (x, y) in [(0, 0), (5, 40), (1023, 63), (512, 30)] {
            assert_eq!(hd.get(x * 8 + 3, y * 8 + 4), band.get(x, y), "({x}, {y})");
        }
        // Already 8192 × 512: kept; anything else refused.
        assert_eq!(to_hd(&hd, geometry).unwrap(), hd);
        assert!(to_hd(&RgbaImage::filled(1000, 70, [0; 4]), geometry).is_err());
    }

    #[test]
    fn the_mask_becomes_a_soft_but_steep_alpha() {
        // A hard step at x = 50 of a 100-wide field.
        let field = Field {
            width: 100,
            values: (0..100 * 4)
                .map(|k| if k % 100 < 50 { 0.0 } else { 1.0 })
                .collect(),
        };
        let alpha = steepened(&blurred(&field, 2.0), 3.0);
        assert_eq!(alpha[10], 0);
        assert_eq!(alpha[90], 255);
        // A few texels of ramp, rising, half way at the step.
        let ramp: Vec<u8> = alpha[44..56].to_vec();
        assert!(ramp.windows(2).all(|w| w[0] <= w[1]), "{ramp:?}");
        let partial = ramp.iter().filter(|a| **a > 0 && **a < 255).count();
        assert!((2..=8).contains(&partial), "{ramp:?}");
        // Symmetric about the step.
        assert!(alpha[49] < 128 && alpha[50] > 128);
        assert!((u32::from(alpha[49]) + u32::from(alpha[50])).abs_diff(255) <= 1);
    }

    #[test]
    fn edges_take_their_colour_from_within() {
        // Scenery (red) on the left half; the enlarger's sky (blue) beyond.
        let mut color = RgbaImage::filled(8, 2, [0, 0, 255, 255]);
        let mut inside = vec![0u8; 16];
        for y in 0..2 {
            for x in 0..4 {
                color.row_mut(y)[x] = [255, 0, 0, 255];
                inside[y * 8 + x] = 255;
            }
        }
        let alpha: Vec<u8> = (0..16)
            .map(|k| [255, 255, 255, 255, 100, 0, 0, 0][k % 8])
            .collect();
        let hd = with_alpha(&bled(&with_alpha(&color, &inside)), &alpha);
        assert_eq!(hd.get(4, 0), [255, 0, 0, 100]);
        assert_eq!(hd.get(3, 1), [255, 0, 0, 255]);
    }

    #[test]
    fn a_sheet_shows_both_bands_whole_and_close_up() {
        let band = band();
        let hd = resized_nearest(&band, 8192, 512);
        let s = sheet(&band, &hd);
        assert_eq!((s.width(), s.height()), (2048, 128 * 2 + 512));
        // The close-ups of a nearest enlargement match side by side.
        assert_eq!(s.get(100, 300), s.get(1024 + 100, 300));
        // The nearest enlargement closes the turn as the band does: column 1023 against 0.
        assert!((seam(&hd) - step(&band, 1023, 0)).abs() < 1e-3);
    }
}
