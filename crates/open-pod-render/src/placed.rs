// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: the tracks' placed lights (`lights/<TRACK>.toml`, `docs/nitro/raytracing-study.md`),
//! drawn per pixel by the track's shader (`placed_lamps_glsl` in `track.rs`) and per vertex on
//! the cars (`placedAt` in `LIT_VS`). Kept apart from `track.rs` so that upstream merges meet
//! only the shader block and [`crate::GpuTrack::set_placed_lamps`].

use glam::Vec3;
use raylib::prelude::*;

use crate::convert::vec3;

/// Placed lights at once in a view, the nearest to the eye (the shader's `MAX_PLACED`).
pub const MAX_PLACED_LAMPS: usize = 16;

/// A placed light, in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedLamp {
    /// Where.
    pub position: Vec3,
    /// Its colour times its intensity: 1 adds the plain light at its centre.
    pub color: Vec3,
    /// Where its light ends.
    pub radius: f32,
    /// A spot's unit axis and half angle in radians; `None`: all around.
    pub spot: Option<(Vec3, f32)>,
    /// The route sector it stands in: it shines only where that sector is drawn. None: always.
    pub sector: Option<usize>,
}

impl PlacedLamp {
    /// The light it adds at `at`, on a face of unit normal `normal`, in the shader's measure (1:
    /// the plain light again): the shader's `placedLamps` without the highlight.
    #[must_use]
    pub fn light_at(&self, at: Vec3, normal: Vec3) -> Vec3 {
        let d = self.position - at;
        let dist2 = d.length_squared();
        let r2 = self.radius * self.radius;
        if dist2 >= r2 {
            return Vec3::ZERO;
        }
        let l = d / dist2.max(1e-8).sqrt();
        let q = 1.0 - dist2 / r2;
        let cone = self.spot.map_or(1.0, |(axis, angle)| {
            let edge = angle.cos();
            smoothstep(edge, edge + (1.0 - edge) * 0.3, (-l).dot(axis))
        });
        self.color * (q * q * cone * normal.dot(l).max(0.0))
    }

    /// Whether it shines where sector `seen` accepts its sector.
    #[must_use]
    pub fn shines_in(&self, seen: impl Fn(usize) -> bool) -> bool {
        self.sector.is_none_or(seen)
    }
}

/// GLSL's `smoothstep`.
fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The `MAX_PLACED_LAMPS` lamps nearest to `eye` whose light reaches nearer than `reach` to it,
/// nearest first.
pub fn nearest_placed_lamps<'a>(
    lamps: impl IntoIterator<Item = &'a PlacedLamp>,
    eye: Vec3,
    reach: f32,
) -> Vec<PlacedLamp> {
    let gap = |lamp: &PlacedLamp| (lamp.position.distance(eye) - lamp.radius).max(0.0);
    let mut near: Vec<PlacedLamp> = (lamps.into_iter())
        .filter(|l| gap(l) < reach)
        .copied()
        .collect();
    near.sort_by(|a, b| gap(a).total_cmp(&gap(b)));
    near.truncate(MAX_PLACED_LAMPS);
    near
}

/// Where a shader takes the placed lights (`placed_lamps_glsl`).
pub(crate) struct PlacedLocations {
    count: i32,
    position: i32,
    color: i32,
    axis: i32,
    radius: i32,
}

impl PlacedLocations {
    pub(crate) fn of(shader: &Shader) -> Self {
        Self {
            count: shader.get_shader_location("placedCount"),
            position: shader.get_shader_location("placedPosition"),
            color: shader.get_shader_location("placedColor"),
            axis: shader.get_shader_location("placedAxis"),
            radius: shader.get_shader_location("placedRadius"),
        }
    }

    pub(crate) fn set(&self, shader: &mut Shader, lamps: &[PlacedLamp]) {
        let lamps = &lamps[..lamps.len().min(MAX_PLACED_LAMPS)];
        shader.set_shader_value(self.count, lamps.len() as i32);
        if lamps.is_empty() {
            return;
        }
        let positions: Vec<Vector3> = lamps.iter().map(|lamp| vec3(lamp.position)).collect();
        let colors: Vec<Vector3> = lamps.iter().map(|lamp| vec3(lamp.color)).collect();
        let axes: Vec<Vector4> = (lamps.iter())
            .map(|lamp| match lamp.spot {
                Some((axis, angle)) => Vector4::new(axis.x, axis.y, axis.z, angle.cos()),
                None => Vector4::new(0.0, 0.0, 0.0, -2.0),
            })
            .collect();
        let radii: Vec<f32> = lamps.iter().map(|lamp| lamp.radius).collect();
        shader.set_shader_value_v(self.position, &positions);
        shader.set_shader_value_v(self.color, &colors);
        shader.set_shader_value_v(self.axis, &axes);
        shader.set_shader_value_v(self.radius, &radii);
    }
}

/// Where the light shader (`LIT_VS`) takes the placed lights that shine on a car, which it adds
/// per vertex as [`PlacedLamp::light_at`] does, their colour taken as grey: a car's corner has one
/// light index.
pub(crate) struct VertexPlacedLocations(PlacedLocations);

impl VertexPlacedLocations {
    pub(crate) fn of(shader: &Shader) -> Self {
        Self(PlacedLocations {
            count: shader.get_shader_location("vertexPlacedCount"),
            position: shader.get_shader_location("vertexPlacedPosition"),
            color: shader.get_shader_location("vertexPlacedColor"),
            axis: shader.get_shader_location("vertexPlacedAxis"),
            radius: shader.get_shader_location("vertexPlacedRadius"),
        })
    }

    pub(crate) fn set(&self, shader: &mut Shader, lamps: &[PlacedLamp]) {
        self.0.set(shader, lamps);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp(spot: Option<(Vec3, f32)>) -> PlacedLamp {
        PlacedLamp {
            position: Vec3::new(0.0, 10.0, 0.0),
            color: Vec3::ONE,
            radius: 20.0,
            spot,
            sector: None,
        }
    }

    #[test]
    fn a_lamp_lights_what_faces_it_within_its_reach() {
        let lamp = lamp(None);
        let below = lamp.light_at(Vec3::ZERO, Vec3::Y);
        // (1 - 100/400)² = 0.5625, facing straight up.
        assert!((below.x - 0.5625).abs() < 1e-5, "{below}");
        assert_eq!(lamp.light_at(Vec3::ZERO, Vec3::NEG_Y), Vec3::ZERO);
        assert_eq!(
            lamp.light_at(Vec3::new(0.0, -15.0, 0.0), Vec3::Y),
            Vec3::ZERO
        );
    }

    #[test]
    fn a_spot_lights_only_inside_its_cone() {
        let lamp = lamp(Some((Vec3::NEG_Y, 30_f32.to_radians())));
        assert!(lamp.light_at(Vec3::ZERO, Vec3::Y).x > 0.5);
        // 45° off the axis, outside the 30° cone.
        let aside = Vec3::new(10.0, 0.0, 0.0);
        assert_eq!(lamp.light_at(aside, Vec3::Y), Vec3::ZERO);
    }

    #[test]
    fn the_nearest_lamps_are_kept_nearest_first() {
        let at = |x: f32| PlacedLamp {
            position: Vec3::new(x, 0.0, 0.0),
            ..lamp(None)
        };
        let lamps: Vec<PlacedLamp> = (0..40).map(|k| at(k as f32 * 10.0)).rev().collect();
        let near = nearest_placed_lamps(&lamps, Vec3::ZERO, 150.0);
        assert_eq!(near.len(), MAX_PLACED_LAMPS);
        // The gap is from the light's edge: the three within 20 of the eye come first, then the
        // others by distance; 16 of the 17 in reach (gap under 150) are kept.
        let xs: Vec<f32> = near.iter().map(|l| l.position.x).collect();
        assert!(xs[..3].iter().all(|&x| x <= 20.0), "{xs:?}");
        assert!(xs[3..].windows(2).all(|w| w[0] < w[1]), "{xs:?}");
        assert_eq!(xs[15], 150.0);
    }

    #[test]
    fn a_lamp_of_a_sector_shines_only_where_it_is_seen() {
        let mut lamp = lamp(None);
        assert!(lamp.shines_in(|_| false));
        lamp.sector = Some(3);
        assert!(lamp.shines_in(|s| s == 3));
        assert!(!lamp.shines_in(|s| s == 4));
    }
}
