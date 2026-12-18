// SPDX-License-Identifier: GPL-3.0-or-later
//! View frustum culling with bounding spheres: models wholly outside a camera's frustum are not
//! drawn.
//!
//! ```text
//!   outside \     inside     / outside
//!            \              /
//!             \            /       four planes through the eye; what is
//!              \          /        behind it is outside at least one
//!               ── eye ──
//! ```

use glam::{Mat4, Vec3};
use raylib::prelude::Camera3D;

/// Rounding: a sphere this near outside still counts as inside.
const MARGIN: f32 = 0.01;

/// A mesh's bounding sphere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundingSphere {
    center: Vec3,
    radius: f32,
}

impl BoundingSphere {
    /// The sphere around the points, centred in their bounding box.
    pub(crate) fn around(points: &[Vec3]) -> Self {
        let Some(&first) = points.first() else {
            return Self {
                center: Vec3::ZERO,
                radius: 0.0,
            };
        };
        let (low, high) =
            (points.iter()).fold((first, first), |(low, high), &p| (low.min(p), high.max(p)));
        let center = low.midpoint(high);
        let radius = (points.iter()).fold(0.0, |radius: f32, p| radius.max(p.distance(center)));
        Self { center, radius }
    }

    /// The sphere moved with its mesh; never too small, also when `transform` stretches or
    /// shears, as a shadow's may.
    pub(crate) fn moved(self, transform: Mat4) -> Self {
        let axes = [transform.x_axis, transform.y_axis, transform.z_axis];
        let lengths: f32 = axes.iter().map(|a| a.truncate().length_squared()).sum();
        // A rotation's three axes sum to 3, so this is √3 too large then: cheap and safe.
        Self {
            center: transform.transform_point3(self.center),
            radius: self.radius * lengths.sqrt(),
        }
    }
}

/// A camera's view frustum: its four side planes, without near and far plane.
#[derive(Clone, Copy, Debug)]
pub struct Frustum {
    eye: Vec3,
    /// The side planes' normals, pointing in.
    sides: [Vec3; 4],
}

impl Frustum {
    /// The frustum of `camera` for a picture of `aspect`, width over height.
    #[must_use]
    pub fn new(camera: &Camera3D, aspect: f32) -> Self {
        let vector = |v: raylib::prelude::Vector3| Vec3::new(v.x, v.y, v.z);
        let eye = vector(camera.position);
        let forward = (vector(camera.target) - eye).normalize_or_zero();
        let right = forward.cross(vector(camera.up)).normalize_or_zero();
        let up = right.cross(forward);

        let tall = (camera.fovy / 2.0).to_radians().tan();
        let wide = tall * aspect;
        let sides = [
            forward * wide + right,
            forward * wide - right,
            forward * tall + up,
            forward * tall - up,
        ];
        Self {
            eye,
            sides: sides.map(Vec3::normalize_or_zero),
        }
    }

    /// Whether some of `sphere` may be inside.
    #[must_use]
    pub fn intersects(&self, sphere: BoundingSphere) -> bool {
        let at = sphere.center - self.eye;
        (self.sides.iter()).all(|side| side.dot(at) >= -(sphere.radius + MARGIN))
    }
}

/// Which parts of a model are left out.
#[derive(Clone, Copy, Debug)]
pub enum Culling<'f> {
    /// None.
    Off,
    /// Those wholly outside this frustum.
    Frustum(&'f Frustum),
}

impl Culling<'_> {
    pub(crate) fn keeps(self, sphere: BoundingSphere) -> bool {
        match self {
            Self::Off => true,
            Self::Frustum(frustum) => frustum.intersects(sphere),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use raylib::prelude::Vector3;

    /// From (10, 0, 0) along −Z, 90° high, twice as wide.
    fn frustum() -> Frustum {
        let camera = Camera3D::perspective(
            Vector3::new(10.0, 0.0, 0.0),
            Vector3::new(10.0, 0.0, -1.0),
            Vector3::new(0.0, 1.0, 0.0),
            90.0,
        );
        Frustum::new(&camera, 2.0)
    }

    fn sphere(x: f32, y: f32, z: f32) -> BoundingSphere {
        BoundingSphere {
            center: Vec3::new(x, y, z),
            radius: 1.0,
        }
    }

    #[test]
    fn what_is_in_front_is_inside_and_what_is_behind_is_not() {
        assert!(frustum().intersects(sphere(10.0, 0.0, -50.0)));
        assert!(!frustum().intersects(sphere(10.0, 0.0, 50.0)));
    }

    /// At depth 10 the picture reaches 10 up and 20 to the side; a sphere of 1 reaches in up to
    /// 1.41 and 2.24 past that.
    #[test]
    fn a_sphere_is_inside_until_all_of_it_is_past_a_side() {
        let at = |right: f32, up: f32| frustum().intersects(sphere(10.0 + right, up, -10.0));
        for sign in [-1.0, 1.0] {
            assert!(at(0.0, sign * 11.3) && !at(0.0, sign * 11.6));
            assert!(at(sign * 22.1, 0.0) && !at(sign * 22.4, 0.0));
        }
    }

    #[test]
    fn a_sphere_around_the_eye_is_inside() {
        assert!(frustum().intersects(sphere(10.0, 0.0, 0.5)));
    }

    /// Every corner stays inside the sphere, also through a shear that lengthens more than any
    /// of its axes.
    #[test]
    fn a_moved_sphere_holds_its_mesh() {
        let points = [Vec3::new(1.0, 1.0, 0.0), Vec3::new(-1.0, -1.0, 2.0)];
        let shear = Mat4::from_cols_array(&[
            1.0, 0.0, 0.0, 0.0, 0.9, 1.0, 0.0, 0.0, 0.0, 0.3, 2.0, 0.0, 5.0, 6.0, 7.0, 1.0,
        ]);
        let sphere = BoundingSphere::around(&points).moved(shear);
        for p in points {
            let distance = shear.transform_point3(p).distance(sphere.center);
            assert!(distance <= sphere.radius, "{distance} > {}", sphere.radius);
        }
    }
}
