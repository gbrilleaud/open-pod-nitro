// SPDX-License-Identifier: GPL-3.0-or-later
//! Finds the lamps painted on a track's pictures, for a first `lights/<TRACK>.toml`
//! (`docs/nitro/raytracing-study.md` §3.2, means 2): POD paints its lamps, neons and lit windows
//! as small bright patches on darker walls, and few of its tracks hold real lights.
//!
//! A patch is a small connected set of bright texels whose surroundings are much darker. Each
//! face whose picture shows a patch's middle gets a light there, a little off the face, of the
//! patch's colour. Neighbours merge, the strongest first. Meant for `nitro-pack lights --find`:
//! the game never runs it.

use glam::{Vec2, Vec3};
use open_pod_mesh::{
    KEYED_UNLIT_ALPHA, LayerKind, RgbaImage, TextureAtlas, TrackScene, UNLIT_ALPHA,
};

use crate::lights::{LightShape, PlacedLight};

/// A texel is bright from this on, by its strongest channel.
const BRIGHT: u8 = 222;
/// The surroundings' strongest channel stays below this share of the patch's.
const CONTRAST: f32 = 0.6;
/// How far around a patch its surroundings go, in texels of a page of 256.
const RING: usize = 4;
/// A patch's texels, on a page of 256: smaller is noise, larger is snow, sky or a light wall.
const PATCH_TEXELS: std::ops::RangeInclusive<usize> = 24..=2600;
/// Its mean strongest channel at least: a lamp is bright all over, a glint only at its heart.
const GLOW: f32 = 238.0;
/// Its shorter side at least, in texels of a page of 256: edges catch the light in thin lines.
const SIDE: f32 = 4.0;
/// The least share of its box a patch fills: lamps are compact, cracks and glints are not.
const FILL: f32 = 0.45;
/// A lamp's area on the track, in square units.
const LAMP_AREA: std::ops::RangeInclusive<f32> = 0.04..=40.0;
/// A face looking up more than this is road: its bright patches are paint.
const ROAD_UP: f32 = 0.7;
/// How far off its face a lamp's light stands.
const OFF_FACE: f32 = 1.8;
/// The least distance between two lamps: 16 at most light a view.
const SPACING: f32 = 14.0;
/// The farthest a lamp stands from the way the cars drive: further, it lights no road.
const ROADSIDE: f32 = 22.0;

/// Where a patch lies: its atlas (0 the route's), page and texel of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    /// The atlas, 0 the route's.
    pub atlas: usize,
    /// Its page.
    pub page: usize,
    /// The patch's middle on the page.
    pub texel: [usize; 2],
}

/// A lamp found, and the picture it is painted on.
pub type Found = (PlacedLight, Picture);

/// A bright patch of a page.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Patch {
    /// Its middle, in texels of the atlas.
    middle: Vec2,
    texels: usize,
    /// Its place, for the reader ([`Picture`]).
    source: Picture,
    /// Its mean colour, 0 to 1.
    color: Vec3,
}

/// The lamps painted on `scene`'s route and decorations, strongest first, none nearer than
/// [`SPACING`] to another or to one of `known`. `scene` in the software look
/// (`RenderProfile::Software`), whose vertices hold the light as painted by the game; `way`, points
/// of the cars' way in renderer space, keeps those within [`ROADSIDE`] of it (empty: all).
/// `wanted` says which pictures hold lamps, for those who looked at them: the finder takes
/// some paint and rust for light.
#[must_use]
pub fn painted_lamps(
    scene: &TrackScene,
    way: &[Vec3],
    known: &[PlacedLight],
    wanted: impl Fn(Picture) -> bool,
) -> Vec<Found> {
    let patches: Vec<Vec<Patch>> = (scene.atlases.iter().enumerate())
        .map(|(k, atlas)| {
            let mut patches = patches_of(atlas, k);
            patches.retain(|patch| wanted(patch.source));
            patches
        })
        .collect();
    let light = sector_light(scene);
    let mut found: Vec<Found> = Vec::new();
    for layer in &scene.layers {
        if layer.kind == LayerKind::Mirror {
            continue;
        }
        let image = scene.atlases[layer.atlas].image();
        let size = Vec2::new(image.width() as f32, image.height() as f32);
        let mesh = &layer.mesh;
        for corner in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = corner.map(|i| i as usize);
            let at = [a, b, c].map(|i| mesh.positions[i]);
            let uv = [a, b, c].map(|i| mesh.uvs[i] * size);
            let across = (at[1] - at[0]).cross(at[2] - at[0]);
            let normal = across.normalize_or_zero();
            let glows = matches!(mesh.colors[a][3], UNLIT_ALPHA | KEYED_UNLIT_ALPHA);
            let texels = (uv[1] - uv[0]).perp_dot(uv[2] - uv[0]).abs();
            if texels < 1.0 || (normal.y > ROAD_UP && !glows) {
                continue;
            }
            let per_texel = across.length() / texels;
            for patch in &patches[layer.atlas] {
                let area = patch.texels as f32 * per_texel;
                if !LAMP_AREA.contains(&area) {
                    continue;
                }
                let Some(share) = inside(patch.middle, uv) else {
                    continue;
                };
                let on_face = at[0] * share[0] + at[1] * share[1] + at[2] * share[2];
                if !way.is_empty() && way.iter().all(|w| w.distance(on_face) > ROADSIDE) {
                    continue;
                }
                let near = light.get(layer.sector).copied().flatten().unwrap_or(1.0);
                let lamp = lamp(on_face + normal * OFF_FACE, area, patch.color, near);
                found.push((
                    PlacedLight {
                        sector: Some(layer.sector),
                        ..lamp
                    },
                    patch.source,
                ));
            }
        }
    }
    let strength = |(lamp, _): &Found| lamp.intensity * lamp.radius;
    found.sort_by(|a, b| strength(b).total_cmp(&strength(a)));
    let mut kept: Vec<Found> = Vec::new();
    for (lamp, picture) in found {
        let at = Vec3::from_array(lamp.position);
        let apart = |other: &PlacedLight| Vec3::from_array(other.position).distance(at) >= SPACING;
        if known
            .iter()
            .chain(kept.iter().map(|(lamp, _)| lamp))
            .all(apart)
        {
            kept.push((lamp, picture));
        }
    }
    kept
}

/// The light of a lamp of `area` and `color` at `at`, where the game's own light is `near` (1:
/// plain): a larger lamp shines more and further, and any less where it is light already.
fn lamp(at: Vec3, area: f32, color: Vec3, near: f32) -> PlacedLight {
    let size = area.sqrt();
    let tenth = |v: f32| (v * 10.0).round() / 10.0;
    let hundredth = |v: f32| (v * 100.0).round() / 100.0;
    PlacedLight {
        kind: LightShape::Point,
        position: at.to_array().map(tenth),
        // Squared: a lamp's painted heart is whiter than the light it throws.
        color: (color / color.max_element().max(1e-3))
            .powf(2.0)
            .to_array()
            .map(hundredth),
        intensity: hundredth((1.0 + 0.5 * size).min(2.6) * (1.6 - near).clamp(0.25, 1.2)),
        radius: tenth((16.0 + 5.0 * size).min(32.0)),
        direction: None,
        angle: None,
        sector: None,
        note: None,
    }
}

/// The mean light the game paints on each sector's route, 1 the plain light; `None` without
/// lit vertices.
fn sector_light(scene: &TrackScene) -> Vec<Option<f32>> {
    let mut sums: Vec<(f32, usize)> = Vec::new();
    for layer in scene.layers.iter().filter(|l| l.kind == LayerKind::Road) {
        if sums.len() <= layer.sector {
            sums.resize(layer.sector + 1, (0.0, 0));
        }
        let (sum, count) = &mut sums[layer.sector];
        for color in &layer.mesh.colors {
            if matches!(color[3], 0 | 255) {
                *sum += f32::from(color[1]) / 128.0;
                *count += 1;
            }
        }
    }
    (sums.into_iter())
        .map(|(sum, count)| (count > 0).then(|| sum / count as f32))
        .collect()
}

/// The weights of `corners` that give `point`, if it lies in their triangle.
fn inside(point: Vec2, corners: [Vec2; 3]) -> Option<[f32; 3]> {
    let [origin, second, third] = corners;
    let (along, across, to) = (second - origin, third - origin, point - origin);
    let whole = along.perp_dot(across);
    let v = to.perp_dot(across) / whole;
    let w = along.perp_dot(to) / whole;
    // One edge open: a middle on a quad's diagonal counts once.
    (v > 0.0 && w >= 0.0 && v + w < 1.0).then_some([1.0 - v - w, v, w])
}

/// The bright patches of every page of `atlas`, the scene's `number`th.
fn patches_of(atlas: &TextureAtlas, number: usize) -> Vec<Patch> {
    let image = atlas.image();
    let size = image.width();
    (0..atlas.page_count())
        .flat_map(|page| {
            (page_patches(image, page * size, size).into_iter()).map(move |mut patch| {
                (patch.source.atlas, patch.source.page) = (number, page);
                patch
            })
        })
        .collect()
}

/// The bright patches of the page of `size` texels a side that starts at row `top`.
fn page_patches(image: &RgbaImage, top: usize, size: usize) -> Vec<Patch> {
    let texel = |x: usize, y: usize| image.get(x, top + y);
    let peak = |x: usize, y: usize| {
        let [r, g, b, _] = texel(x, y);
        r.max(g).max(b)
    };
    // Areas in texels of a page of 256.
    let scale = (256.0 / size as f32).powi(2);
    let ring = (RING * size).div_ceil(256).max(1);
    let mut seen = vec![false; size * size];
    let mut patches = Vec::new();
    for start in 0..size * size {
        if seen[start] || peak(start % size, start / size) < BRIGHT {
            continue;
        }
        seen[start] = true;
        let mut patch = vec![start];
        let mut next = 0;
        while let Some(&k) = patch.get(next) {
            next += 1;
            let (x, y) = (k % size, k / size);
            let around = [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ];
            for (x, y) in around {
                if x < size && y < size && !seen[y * size + x] && peak(x, y) >= BRIGHT {
                    seen[y * size + x] = true;
                    patch.push(y * size + x);
                }
            }
        }
        let texels = (patch.len() as f32 * scale).round() as usize;
        if !PATCH_TEXELS.contains(&texels) {
            continue;
        }
        let xs = patch.iter().map(|k| k % size);
        let ys = patch.iter().map(|k| k / size);
        let (x0, x1) = (xs.clone().min().unwrap_or(0), xs.clone().max().unwrap_or(0));
        let (y0, y1) = (ys.clone().min().unwrap_or(0), ys.clone().max().unwrap_or(0));
        let count = patch.len() as f32;
        let narrow = (x1 - x0 + 1).min(y1 - y0 + 1) as f32 * scale.sqrt();
        if narrow < SIDE || count < FILL * ((x1 - x0 + 1) * (y1 - y0 + 1)) as f32 {
            continue;
        }
        let (mut around, mut rest) = (0.0, 0usize);
        for y in y0.saturating_sub(ring)..=(y1 + ring).min(size - 1) {
            for x in x0.saturating_sub(ring)..=(x1 + ring).min(size - 1) {
                if !((x0..=x1).contains(&x) && (y0..=y1).contains(&y)) {
                    around += f32::from(peak(x, y));
                    rest += 1;
                }
            }
        }
        let own = patch.iter().map(|&k| f32::from(peak(k % size, k / size)));
        let own = own.sum::<f32>() / count;
        if own < GLOW || rest == 0 || around / rest as f32 > CONTRAST * own {
            continue;
        }
        let color = (patch.iter())
            .map(|&k| {
                let [r, g, b, _] = texel(k % size, k / size);
                Vec3::new(f32::from(r), f32::from(g), f32::from(b)) / 255.0
            })
            .sum::<Vec3>()
            / count;
        let middle = [xs.sum::<usize>(), ys.sum::<usize>()].map(|sum| sum as f32 / count);
        patches.push(Patch {
            middle: Vec2::new(middle[0] + 0.5, top as f32 + middle[1] + 0.5),
            source: Picture {
                texel: middle.map(|v| v as usize),
                ..Picture::default()
            },
            texels: patch.len(),
            color,
        });
    }
    patches
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dark page of 64 texels, `fill` painted over it.
    fn page(fill: impl Fn(usize, usize) -> Option<[u8; 4]>) -> RgbaImage {
        let mut image = RgbaImage::filled(64, 64, [40, 40, 40, 255]);
        for y in 0..64 {
            for (x, texel) in image.row_mut(y).iter_mut().enumerate() {
                *texel = fill(x, y).unwrap_or(*texel);
            }
        }
        image
    }

    #[test]
    fn a_bright_square_on_a_dark_wall_is_a_lamp() {
        let red = [255, 60, 30, 255];
        let image = page(|x, y| ((10..16).contains(&x) && (20..24).contains(&y)).then_some(red));
        let patches = page_patches(&image, 0, 64);
        assert_eq!(patches.len(), 1);
        assert_eq!(patches[0].texels, 24);
        assert_eq!(patches[0].middle, Vec2::new(13.0, 22.0));
        assert!(patches[0].color.x > 0.99 && patches[0].color.z < 0.2);
    }

    #[test]
    fn snow_light_walls_and_lines_are_no_lamps() {
        let white = [250, 250, 250, 255];
        // Too large.
        assert_eq!(
            page_patches(&page(|x, _| (x < 40).then_some(white)), 0, 64),
            []
        );
        // Hardly brighter than what is around.
        let grey = page(|x, y| {
            let lamp = (10..16).contains(&x) && (20..24).contains(&y);
            Some(if lamp { white } else { [200, 200, 200, 255] })
        });
        assert_eq!(page_patches(&grey, 0, 64), []);
        // A slanted line fills little of its box.
        let line = page(|x, y| (x.abs_diff(y) < 2 && (10..30).contains(&x)).then_some(white));
        assert_eq!(page_patches(&line, 0, 64), []);
    }

    #[test]
    fn a_middle_on_the_diagonal_counts_for_one_triangle() {
        let [a, b, c, d] = [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)].map(Vec2::from);
        let hits =
            [[a, b, c], [a, c, d]].map(|t| usize::from(inside(Vec2::new(2.0, 2.0), t).is_some()));
        assert_eq!(hits.iter().sum::<usize>(), 1);
        assert!(inside(Vec2::new(5.0, 1.0), [a, b, c]).is_none());
    }

    #[test]
    fn a_lamp_shines_less_where_it_is_light_already() {
        let at = |near| lamp(Vec3::ZERO, 1.0, Vec3::new(0.5, 0.25, 0.0), near);
        assert!(at(0.3).intensity > 2.0 * at(1.2).intensity);
        assert_eq!(at(1.0).color, [1.0, 0.25, 0.0]);
    }
}
