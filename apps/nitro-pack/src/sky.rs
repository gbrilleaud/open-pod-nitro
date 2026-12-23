// SPDX-License-Identifier: GPL-3.0-or-later
//! `skies` and `sky`: the tracks' skies as the game draws them, and a pack sky made from one
//! (`open_pod_nitro::sky_pack`).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Args;
use open_pod_data::{DirSource, GameData};
use open_pod_formats::AssetVariant;
use open_pod_math::Fixed;
use open_pod_mesh::RgbaImage;
use open_pod_mesh::sky::SkyView;
use open_pod_nitro::dynamic_sky;
use open_pod_nitro::png_io::{read_png, write_png};
use open_pod_nitro::sky_pack::{MAX_SKY_WIDTH, MIN_SKY_WIDTH, bake_original, sun_uv};

use crate::{NOTICE, load_track};

/// The plane's page, the panorama's page and the baked picture, as `sky` writes them.
const PLANE_FILE: &str = "sky.png";
const PANORAMA_FILE: &str = "panorama.png";
const PICTURE_FILE: &str = "equirect.png";
/// The plane's page three times across and down, for an enlarger: the page repeats over the
/// sky, so its enlarged copy must join itself; the centre third is taken back.
const TILED_FILE: &str = "sky-3x3.png";

/// `skies`: one line per track, tab-separated, with a header.
pub(crate) fn list(data: &GameData<DirSource>, variant: AssetVariant) -> Result<()> {
    println!(
        "track\tsky\theight\tzoom\twind\tshade_start\tshade_intensity\tchapter\tpage\tpanorama\tband_deg\tsun_uv"
    );
    for entry in data.tracks(variant).context("track list")? {
        let track = (data.load_track(&entry)).with_context(|| format!("loading {}", entry.id))?;
        let sky = &track.sky;
        let kind = match (sky.is_enabled(), sky.has_sun()) {
            (false, _) => "none",
            (true, true) => "centred+sun",
            (true, false) => "world",
        };
        let band = |raw: i32| Fixed::from_raw(raw).to_f32().atan().to_degrees();
        let panorama =
            if track.world.background_on != 0 && track.background.textures.page_count() > 0 {
                format!(
                    "{}\t{:.1}..{:.1}",
                    track.background.texture_name,
                    band(track.background.start),
                    band(track.background.end)
                )
            } else {
                "-\t-".to_owned()
            };
        let view = SkyView::from_track(&track);
        let sun = sun_uv(&view, 0.0).map_or("-".to_owned(), |(u, v)| format!("{u:.3},{v:.3}"));
        println!(
            "{}\t{kind}\t{:.0}\t{}\t{}\t{}\t{}\t{}\t{}\t{panorama}\t{sun}",
            entry.id,
            sky.height.to_f32(),
            sky.zoom,
            sky.wind_speed,
            sky.gouraud_start,
            sky.gouraud_intensity,
            sky.texture_name,
            sky.textures.page_size,
        );
    }
    Ok(())
}

/// `sky`'s arguments.
#[derive(Debug, Args)]
pub(crate) struct SkyArgs {
    /// Track, by file name.
    #[arg(long, default_value = "BELTANE")]
    track: String,
    /// Folder of enlarged copies of `sky.png` and `panorama.png` to make the picture from.
    #[arg(long)]
    from: Option<PathBuf>,
    /// Width of the picture (its height is half).
    #[arg(long, default_value_t = 4096)]
    width: usize,
    /// Put the panorama in the picture (the entry then hides the game's).
    #[arg(long)]
    with_panorama: bool,
    /// Folder to write to.
    #[arg(long)]
    out: PathBuf,
}

/// `sky`: the track's sky pages and its baked equirectangular picture into `out`, with the
/// `[[sky]]` entry to paste in a pack; from enlarged pages in `from` if given.
pub(crate) fn export(
    data: &GameData<DirSource>,
    variant: AssetVariant,
    args: &SkyArgs,
) -> Result<()> {
    let SkyArgs {
        track: id,
        from,
        width,
        with_panorama: panorama,
        out,
    } = args;
    let (from, width, panorama) = (from.as_deref(), *width, *panorama);
    if !width.is_multiple_of(2) || !(MIN_SKY_WIDTH..=MAX_SKY_WIDTH).contains(&width) {
        bail!("--width {width}: even, from {MIN_SKY_WIDTH} to {MAX_SKY_WIDTH}");
    }
    let track = load_track(data, variant, id)?;
    let mut view = SkyView::from_track(&track);
    if view.plane.is_none() && view.panorama.is_none() {
        bail!("{id} has neither sky plane nor panorama");
    }
    fs::create_dir_all(out).with_context(|| out.display().to_string())?;
    if let Some(plane) = &view.plane {
        write_png(&out.join(PLANE_FILE), &plane.image)?;
        write_png(&out.join(TILED_FILE), &tiled(&plane.image))?;
    }
    if let Some(band) = &view.panorama {
        write_png(&out.join(PANORAMA_FILE), &band.image)?;
    }
    if let Some(from) = from {
        if let Some(plane) = &mut view.plane {
            let side = plane.image.width();
            plane.image = if from.join(TILED_FILE).exists() {
                centre_third(&enlarged(&from.join(TILED_FILE), 3 * side)?)
            } else {
                enlarged(&from.join(PLANE_FILE), side)?
            };
        }
        if let Some(band) = &mut view.panorama {
            band.image = enlarged(&from.join(PANORAMA_FILE), band.image.width())?;
        }
    }
    let picture = bake_original(&view, width, panorama);
    write_png(&out.join(PICTURE_FILE), &picture)?;
    let entry = format!(
        "[[sky]]\ntrack = \"{}\"\npicture = \"skies/{}.png\"\nyaw = 0.0\npanorama = {}\nbrightness = 1.0\n",
        id.to_ascii_uppercase(),
        id.to_ascii_lowercase(),
        !panorama && view.panorama.is_some(),
    );
    fs::write(out.join("sky.toml"), entry)?;
    fs::write(out.join("LISEZMOI.txt"), NOTICE)?;
    println!(
        "{id}: {} {}×{}{}",
        out.join(PICTURE_FILE).display(),
        picture.width(),
        picture.height(),
        if from.is_some() {
            " (enlarged pages)"
        } else {
            ""
        }
    );
    Ok(())
}

/// `dynamic-skies`: every track's dynamic sky parameters into `out`, derived from its sky
/// (`open_pod_nitro::dynamic_sky::derive`); files already there kept unless `replace`. One line
/// per track: written or kept, with the event kind.
pub(crate) fn dynamic_skies(
    data: &GameData<DirSource>,
    variant: AssetVariant,
    out: &Path,
    origin: &str,
    replace: bool,
) -> Result<()> {
    fs::create_dir_all(out).with_context(|| out.display().to_string())?;
    for entry in data.tracks(variant).context("track list")? {
        let track = (data.load_track(&entry)).with_context(|| format!("loading {}", entry.id))?;
        let id = entry.id.to_ascii_uppercase();
        let path = out.join(format!("{id}.toml"));
        if path.exists() && !replace {
            println!("{id}\tkept");
            continue;
        }
        let view = SkyView::from_track(&track);
        let light = (track.lighting.as_ref())
            .map(|l| -open_pod_mesh::coords::to_render(l.direction).normalize_or_zero())
            .filter(|d| d.length_squared() > 0.0);
        let sky = dynamic_sky::derive(&view, light);
        fs::write(&path, dynamic_sky::file_text(&id, origin, &sky))
            .with_context(|| path.display().to_string())?;
        println!(
            "{id}\twritten\t{:?}\tzenith {}\thorizon {}\tclouds {}",
            sky.events.kind,
            sky.gradient.zenith,
            sky.gradient.horizon,
            sky.clouds
                .last()
                .map_or(String::new(), |c| c.color.to_string()),
        );
    }
    Ok(())
}

/// An enlarged copy of a page `side` texels wide: square, a whole multiple of the page.
fn enlarged(path: &Path, side: usize) -> Result<RgbaImage> {
    let image = read_png(path)?;
    let (w, h) = (image.width(), image.height());
    if w != h || !w.is_multiple_of(side) {
        bail!(
            "{}: {w}×{h}, an enlarged page must be square, a multiple of {side}",
            path.display()
        );
    }
    Ok(image)
}

/// `image` three times across and down.
fn tiled(image: &RgbaImage) -> RgbaImage {
    let (w, h) = (image.width(), image.height());
    let mut out = RgbaImage::filled(3 * w, 3 * h, [0; 4]);
    for y in 0..3 * h {
        for (x, px) in out.row_mut(y).iter_mut().enumerate() {
            *px = image.get(x % w, y % h);
        }
    }
    out
}

/// The centre third of `image`, across and down.
fn centre_third(image: &RgbaImage) -> RgbaImage {
    let (w, h) = (image.width() / 3, image.height() / 3);
    let mut out = RgbaImage::filled(w, h, [0; 4]);
    for y in 0..h {
        for (x, px) in out.row_mut(y).iter_mut().enumerate() {
            *px = image.get(w + x, h + y);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_centre_third_of_the_tiled_page_is_the_page() {
        let mut page = RgbaImage::filled(4, 2, [1, 2, 3, 255]);
        page.row_mut(1)[3] = [9, 9, 9, 255];
        let tiles = tiled(&page);
        assert_eq!((tiles.width(), tiles.height()), (12, 6));
        assert_eq!(tiles.get(11, 5), [9, 9, 9, 255]);
        assert_eq!(centre_third(&tiles), page);
    }
}
