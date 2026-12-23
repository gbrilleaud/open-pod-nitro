// SPDX-License-Identifier: GPL-3.0-or-later
//! Planar reflections: the track's mirror planes and the cars each of them reflects.
//!
//! ```text
//!   eye        car
//!      \      /
//!  ─────\────/─────  mirror faces, blended over the reflection
//!        \  /
//!         reflected car, drawn a second time
//! ```

use std::collections::BTreeMap;

use glam::{Mat4, Vec3};
use open_pod_formats::track::Track;

use crate::coords::to_render;
use crate::light::RenderProfile;

/// Cars at least this far from the camera are not reflected (Manhattan distance).
const CAR_RANGE: f32 = 70.0;
/// A mirror face reflects cars nearer than this to its centre (Manhattan distance).
const FACE_RANGE: f32 = 40.0;

/// A mirror plane, in renderer space.
#[derive(Clone, Copy, Debug, PartialEq)]
struct MirrorPlane {
    point: Vec3,
    /// Unit length.
    normal: Vec3,
}

impl MirrorPlane {
    /// The reflection through the plane: `p' = p − 2·((p − point)·n)·n`.
    fn reflection(self) -> Mat4 {
        let n = self.normal;
        let axis = |unit: Vec3| (unit - 2.0 * unit.dot(n) * n).extend(0.0);
        let shift = 2.0 * self.point.dot(n) * n;
        Mat4::from_cols(
            axis(Vec3::X),
            axis(Vec3::Y),
            axis(Vec3::Z),
            shift.extend(1.0),
        )
    }
}

/// A route face that mirrors, in renderer space.
#[derive(Clone, Copy, Debug, PartialEq)]
struct MirrorFace {
    sector: usize,
    /// Index into [`Mirrors::planes`].
    plane: usize,
    center: Vec3,
    normal: Vec3,
}

impl MirrorFace {
    /// Whether `point` is on the side the face shows.
    fn faces(&self, point: Vec3) -> bool {
        (point - self.center).dot(self.normal) > 0.0
    }
}

/// A track's mirror faces and their planes; the 3dfx build's only.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mirrors {
    planes: Vec<MirrorPlane>,
    faces: Vec<MirrorFace>,
}

impl Mirrors {
    /// The mirror faces of `track`, a plane per mirror group: through the average of its faces'
    /// centres, with its last face's normal, as the game.
    pub(crate) fn new(track: &Track, profile: RenderProfile) -> Self {
        if profile == RenderProfile::Software {
            return Self::default();
        }

        let mut groups: BTreeMap<i32, Vec<MirrorFace>> = BTreeMap::new();
        for (sector, route_sector) in track.route.sectors.iter().enumerate() {
            let mesh = &route_sector.mesh;
            for face in mesh.faces.iter().filter(|face| face.is_mirror()) {
                let corners = face.indices.as_slice();
                let sum: Vec3 = (corners.iter())
                    .map(|&corner| to_render(mesh.vertices[corner as usize]))
                    .sum();
                let group = groups.entry(face.mirror.unwrap_or_default()).or_default();
                group.push(MirrorFace {
                    sector,
                    plane: 0,
                    center: sum / corners.len() as f32,
                    normal: to_render(face.normal).normalize_or_zero(),
                });
            }
        }

        let mut mirrors = Self::default();
        for (plane, faces) in groups.into_values().enumerate() {
            let centers: Vec3 = faces.iter().map(|face| face.center).sum();
            mirrors.planes.push(MirrorPlane {
                point: centers / faces.len() as f32,
                normal: faces.last().map_or(Vec3::Y, |face| face.normal),
            });
            let of_plane = faces.into_iter().map(|face| MirrorFace { plane, ..face });
            mirrors.faces.extend(of_plane);
        }
        mirrors
    }

    /// The number of mirror planes.
    #[must_use]
    pub fn plane_count(&self) -> usize {
        self.planes.len()
    }

    /// The reflections of a car at `car` seen from `eye`, one per plane at most, through the
    /// faces of the drawn `sectors`: the car near the camera and a face, both in front of it.
    pub fn reflections(
        &self,
        eye: Vec3,
        car: Vec3,
        sectors: impl Fn(usize) -> bool,
    ) -> impl Iterator<Item = Mat4> {
        let near = manhattan(car, eye) < CAR_RANGE;
        let reflects = move |face: &MirrorFace| {
            near && manhattan(car, face.center) < FACE_RANGE
                && face.faces(eye)
                && face.faces(car)
                && sectors(face.sector)
        };
        (self.planes.iter().enumerate())
            .filter(move |(plane, _)| {
                (self.faces.iter()).any(|face| face.plane == *plane && reflects(face))
            })
            .map(|(_, plane)| plane.reflection())
    }
}

fn manhattan(a: Vec3, b: Vec3) -> f32 {
    (a - b).abs().element_sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: Vec3 = Vec3::new(-10.0, 5.0, 0.0);
    const CAR: Vec3 = Vec3::new(3.0, 3.0, 1.0);
    const FLOOR_HEIGHT: f32 = 2.0;

    /// A floor of two faces in sectors 0 and 1.
    fn floor() -> Mirrors {
        let point = Vec3::Y * FLOOR_HEIGHT;
        let face = |sector| MirrorFace {
            sector,
            plane: 0,
            center: point,
            normal: Vec3::Y,
        };
        Mirrors {
            planes: vec![MirrorPlane {
                point,
                normal: Vec3::Y,
            }],
            faces: vec![face(0), face(1)],
        }
    }

    fn count(eye: Vec3, car: Vec3) -> usize {
        floor().reflections(eye, car, |_| true).count()
    }

    #[test]
    fn a_car_is_reflected_below_the_floor_once() {
        let reflections: Vec<Mat4> = floor().reflections(EYE, CAR, |_| true).collect();
        assert_eq!(reflections.len(), 1);

        let below = reflections[0].transform_point3(CAR);
        assert!(below.abs_diff_eq(Vec3::new(3.0, 1.0, 1.0), 1e-6), "{below}");
        assert!(reflections[0].determinant() < 0.0);
    }

    #[test]
    fn a_slanted_plane_keeps_its_own_points() {
        let normal = Vec3::new(1.0, 2.0, -2.0) / 3.0;
        let point = Vec3::new(4.0, -1.0, 7.0);
        let reflection = MirrorPlane { point, normal }.reflection();

        assert!(reflection.transform_point3(point).abs_diff_eq(point, 1e-5));
        let front = reflection.transform_point3(point + normal);
        assert!(front.abs_diff_eq(point - normal, 1e-5));
    }

    #[test]
    fn far_cars_are_not_reflected() {
        // 39 and 41 from the face, then 69 and 71 from the camera.
        assert_eq!(count(EYE, Vec3::new(38.0, 3.0, 0.0)), 1);
        assert_eq!(count(EYE, Vec3::new(40.0, 3.0, 0.0)), 0);
        assert_eq!(count(Vec3::new(-66.0, 5.0, 0.0), CAR), 0);
        assert_eq!(count(Vec3::new(-62.0, 5.0, 0.0), CAR), 1);
    }

    #[test]
    fn nothing_is_reflected_from_behind() {
        let below = Vec3::new(0.0, FLOOR_HEIGHT - 1.0, 0.0);
        assert_eq!(count(below, CAR), 0);
        assert_eq!(count(EYE, below), 0);
    }

    #[test]
    fn only_the_drawn_sectors_reflect() {
        assert_eq!(floor().reflections(EYE, CAR, |s| s == 1).count(), 1);
        assert_eq!(floor().reflections(EYE, CAR, |s| s == 2).count(), 0);
    }
}
