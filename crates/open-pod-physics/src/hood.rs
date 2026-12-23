// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: where the hood camera stands on a car, from its models.
//!
//! ```text
//!              eye ●───────────────▶ forward
//!      windscreen ╱  ╲  ╲ SEEN
//!        ________╱     ╲   ╲___________
//!       │                  ╲            ╲ nose
//!       └──(rear)────────────(front)─────┘
//! ```
//!
//! The scan goes back from the nose, the eye [`CLEARANCE`] above the bodywork, and stops at the
//! foot of a windscreen, or behind the front axle once the bodywork ahead shows in the picture.

use open_pod_formats::car::{Car, CarPart, ChassisPiece, DamageState};
use open_pod_formats::common::Mesh;
use open_pod_math::{Fixed, FixedVec3};

use crate::car::box_extents;

/// The eye above the bodywork under it.
const CLEARANCE: f32 = 0.3;
/// The step of the scan, and how far around the eye the bodywork counts as under it.
const STEP: f32 = 0.05;
const UNDER: f32 = 0.15;
/// The eye stays this far behind the nose.
const BEHIND_NOSE: f32 = 0.6;
/// How far down (per unit ahead) the line over the bodywork goes: the scan stops when it is no
/// steeper than `SEEN`, and the eye goes up where it is flatter than `MOST`. The race view sees down
/// to 1.25, a split screen's to 0.63.
const SEEN: f32 = 0.5;
const MOST: f32 = 0.35;
/// A windscreen: the bodywork this much higher this far behind; the scan stops at its foot if the
/// line over the hood is no steeper than `SCREEN_SEEN`.
const SCREEN_RISE: f32 = 0.45;
const SCREEN_RUN: f32 = 0.35;
const SCREEN_SEEN: f32 = 0.9;
/// The scan ends at this share of the wheelbase behind the front axle.
const REARMOST: f32 = 0.9;
/// Where the bodywork is measured across: under the eye, and ahead of it.
const MIDDLE: [f32; 5] = [-0.3, -0.15, 0.0, 0.15, 0.3];
const WIDE: [f32; 9] = [-0.8, -0.6, -0.4, -0.2, 0.0, 0.2, 0.4, 0.6, 0.8];

/// The hood camera's place in the frame of the car's body: X forward, Y left, Z up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HoodPlace(pub(crate) FixedVec3);

impl HoodPlace {
    /// The place on a car.
    #[must_use]
    pub fn of(car: &Car) -> Self {
        let x = |part| car.params.part(part).offset.x.to_f32();
        let body = x(CarPart::Chassis);
        let front = x(CarPart::FrontRight) - body;
        let rear = x(CarPart::RearRight) - body;
        let (x, z) = place(&Bodywork::of(car), front, rear);
        Self(FixedVec3::new(
            Fixed::from_f32(x),
            Fixed::ZERO,
            Fixed::from_f32(z),
        ))
    }

    /// The place, in units.
    #[must_use]
    pub fn position(self) -> [f32; 3] {
        self.0.to_f32_array()
    }
}

/// A triangle of a mesh, in the body's frame.
type Triangle = [[f32; 3]; 3];

/// The height of a car along its length, wheels included: a motorbike's front one is as wide as its
/// body.
struct Bodywork {
    /// The nose's X: the first sample.
    nose: f32,
    /// By step back from the nose, the top across the middle and across the width.
    middle: Vec<Option<f32>>,
    wide: Vec<Option<f32>>,
    /// The top across the middle of the body alone, in every damage state, so no dent rises into
    /// the camera.
    body: Vec<Option<f32>>,
}

impl Bodywork {
    fn of(car: &Car) -> Self {
        let body = |damage| {
            ChassisPiece::ALL.into_iter().flat_map(move |piece| {
                triangles(&car.models.chassis_piece(damage, piece).mesh, [0.0; 3])
            })
        };
        // The body hangs half the height of the car's box below the chassis point; a standing
        // car's suspension is pushed in.
        let chassis = car.params.part(CarPart::Chassis).offset.to_f32_array();
        let lowered = box_extents(&car.models).z.to_f32();
        let wheels = (car.models.wheels.iter().zip(CarPart::WHEELS)).flat_map(|(wheel, part)| {
            let part = car.params.part(part);
            let [x, y, _] = part.offset.to_f32_array();
            let z = part.susp_max.to_f32() - (chassis[2] - lowered);
            triangles(&wheel.mesh, [x - chassis[0], y - chassis[1], z])
        });
        let intact: Vec<Triangle> = body(DamageState::Intact).chain(wheels).collect();
        let bodies: Vec<Triangle> = DamageState::ALL.into_iter().flat_map(body).collect();
        Self::over(&intact, &bodies)
    }

    fn over(intact: &[Triangle], bodies: &[Triangle]) -> Self {
        let xs = || intact.iter().flatten().map(|corner| corner[0]);
        let (nose, tail) = (
            xs().fold(f32::NEG_INFINITY, f32::max),
            xs().fold(f32::INFINITY, f32::min),
        );
        let steps = if nose > tail {
            ((nose - tail) / STEP) as usize
        } else {
            0
        };
        let mut bodywork = Self {
            nose,
            middle: vec![None; steps + 1],
            wide: vec![None; steps + 1],
            body: vec![None; steps + 1],
        };
        // Only the steps a triangle spans.
        let span = |triangle: &Triangle| {
            let backs = triangle.map(|corner| (nose - corner[0]) / STEP);
            let first = backs.into_iter().fold(f32::INFINITY, f32::min) as usize;
            let last = backs.into_iter().fold(0.0, f32::max) as usize;
            first..=last.min(steps)
        };
        for triangle in intact {
            for step in span(triangle) {
                let x = bodywork.x(step);
                raise(&mut bodywork.middle[step], triangle, x, &MIDDLE);
                raise(&mut bodywork.wide[step], triangle, x, &WIDE);
            }
        }
        for triangle in bodies {
            for step in span(triangle) {
                let x = bodywork.x(step);
                raise(&mut bodywork.body[step], triangle, x, &MIDDLE);
            }
        }
        bodywork
    }

    fn x(&self, step: usize) -> f32 {
        self.nose - step as f32 * STEP
    }

    /// The top under an eye at `step`, over the body: not over a wheel alone.
    fn under(&self, step: usize) -> Option<f32> {
        let around = (UNDER / STEP).round() as usize;
        let first = step.saturating_sub(around);
        let last = self.body.len().min(step + around + 1);
        self.body.get(step).copied().flatten()?;
        let (body, wheels) = (&self.body[first..last], &self.middle[first..last]);
        highest(body)
            .into_iter()
            .chain(highest(wheels))
            .reduce(f32::max)
    }

    /// The eye's height at `step` that sees over the bodywork ahead no flatter than `slope`.
    fn over_ahead(&self, step: usize, slope: f32) -> f32 {
        let run = |ahead: usize| (step - ahead) as f32 * STEP;
        (0..step)
            .filter_map(|ahead| Some(self.wide[ahead]? + slope * run(ahead)))
            .fold(f32::NEG_INFINITY, f32::max)
    }

    /// Whether a windscreen rises right behind `step`.
    fn at_windscreen(&self, step: usize, under: f32) -> bool {
        let run = (SCREEN_RUN / STEP).round() as usize;
        let behind = self.middle.get(step + run).copied().flatten();
        behind.is_some_and(|top| top - under > SCREEN_RISE)
    }
}

/// A mesh's triangles, moved by `at`.
fn triangles(mesh: &Mesh, at: [f32; 3]) -> impl Iterator<Item = Triangle> + '_ {
    mesh.faces.iter().flat_map(move |face| {
        let corners: Vec<[f32; 3]> = (face.indices.as_slice().iter())
            .map(|&i| {
                let corner = mesh.vertices[i as usize].to_f32_array();
                std::array::from_fn(|k| corner[k] + at[k])
            })
            .collect();
        (2..corners.len())
            .map(|k| [corners[0], corners[k - 1], corners[k]])
            .collect::<Vec<_>>()
    })
}

fn highest(tops: &[Option<f32>]) -> Option<f32> {
    tops.iter().flatten().copied().reduce(f32::max)
}

/// Raises `top` to a triangle's height at `x`, across `ys`.
fn raise(top: &mut Option<f32>, triangle: &Triangle, x: f32, ys: &[f32]) {
    for z in ys.iter().filter_map(|&y| height(triangle, x, y)) {
        *top = Some(top.map_or(z, |top| top.max(z)));
    }
}

/// A triangle's height at a point of the ground plane; `None` beside it, or if it is upright.
#[allow(clippy::many_single_char_names)] // corners, coordinates and weights: the usual letters
fn height([a, b, c]: &Triangle, x: f32, y: f32) -> Option<f32> {
    /// Points this close to an edge count as inside.
    const EDGE: f32 = -1e-4;
    let area = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if area.abs() < 1e-7 {
        return None;
    }
    let u = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / area;
    let v = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / area;
    let w = 1.0 - u - v;
    (u >= EDGE && v >= EDGE && w >= EDGE).then(|| u * a[2] + v * b[2] + w * c[2])
}

/// The eye's X and Z over a body with its axles at `front` and `rear`.
fn place(bodywork: &Bodywork, front: f32, rear: f32) -> (f32, f32) {
    let rearmost = front - REARMOST * (front - rear);
    let first = (BEHIND_NOSE / STEP) as usize;
    let mut best: Option<(f32, f32, f32)> = None;
    for step in first..bodywork.middle.len() {
        let x = bodywork.x(step);
        if x < rearmost {
            break;
        }
        let Some(under) = bodywork.under(step) else {
            continue;
        };
        let eye = under + CLEARANCE;
        // How far the eye is above where the bodywork ahead would show enough: the least is best.
        let hidden = eye - bodywork.over_ahead(step, SEEN);
        let z = eye.max(bodywork.over_ahead(step, MOST));
        let at_windscreen =
            bodywork.at_windscreen(step, under) && eye <= bodywork.over_ahead(step, SCREEN_SEEN);
        if at_windscreen || (x <= front && hidden <= 0.0) {
            return (x, z);
        }
        if x <= front && best.is_none_or(|(_, _, least)| hidden < least) {
            best = Some((x, z, hidden));
        }
    }
    // No bodywork in the middle: above everything, over the front axle.
    best.map_or_else(
        || {
            let top = highest(&bodywork.wide).unwrap_or_default();
            (front, top + CLEARANCE)
        },
        |(x, z, _)| (x, z),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body one unit to each side, its top through these points from the nose back.
    fn body(top: &[(f32, f32)]) -> Bodywork {
        let triangles: Vec<_> = (top.windows(2))
            .flat_map(|pair| {
                let [(x0, z0), (x1, z1)] = [pair[0], pair[1]];
                let (a, b) = ([x0, -1.0, z0], [x0, 1.0, z0]);
                let (c, d) = ([x1, -1.0, z1], [x1, 1.0, z1]);
                [[a, b, c], [b, d, c]]
            })
            .collect();
        Bodywork::over(&triangles, &triangles)
    }

    /// The body's height at `x` and the steepness of the line over what lies ahead of the eye.
    fn seen(bodywork: &Bodywork, (x, z): (f32, f32)) -> (f32, f32) {
        let step = ((bodywork.nose - x) / STEP).round() as usize;
        let slope = (0..step)
            .filter_map(|k| Some((z - bodywork.wide[k]?) / (bodywork.x(k) - x)))
            .fold(f32::INFINITY, f32::min);
        (bodywork.under(step).unwrap(), slope)
    }

    /// A wedge, as most cars: the eye behind the front axle, just over the body, its front in
    /// the picture.
    #[test]
    fn on_a_wedge_the_front_shows() {
        let wedge = body(&[(3.5, -0.4), (1.5, 0.7), (0.5, 0.8), (-3.5, 0.8)]);
        let eye = place(&wedge, 1.5, -2.0);
        assert!(eye.0 <= 1.5 && eye.0 > -1.0, "{eye:?}");
        let (under, slope) = seen(&wedge, eye);
        assert!((eye.1 - under - CLEARANCE).abs() < 0.02, "{eye:?}");
        assert!((MOST..=SEEN + 0.01).contains(&slope), "{slope}");
    }

    /// A truck: on its hood at the foot of the windscreen, not on the cab, which is already behind
    /// the front axle.
    #[test]
    fn on_a_truck_at_the_foot_of_the_windscreen() {
        let truck = body(&[(3.5, 0.0), (3.4, 1.4), (2.5, 1.6), (2.3, 2.4), (-0.2, 2.5)]);
        let (x, z) = place(&truck, 2.1, -2.6);
        assert!(x > 2.5 && x < 2.9, "{x}");
        assert!(z < 2.1, "{z}");
    }

    /// A ship: the prow higher than the deck is seen over, and the mast stays behind.
    #[test]
    fn on_a_ship_over_the_prow_before_the_mast() {
        let ship = body(&[
            (2.7, 1.0),
            (1.0, 0.65),
            (0.4, 0.65),
            (0.3, 3.9),
            (0.2, 0.65),
            (-2.0, 0.65),
        ]);
        let eye = place(&ship, 1.2, -2.3);
        assert!(eye.0 > 0.4, "{eye:?}");
        assert!(eye.1 > 1.0 + CLEARANCE && eye.1 < 2.0, "{eye:?}");
        assert!(seen(&ship, eye).1 >= MOST - 0.01);
    }

    /// Nothing in the middle, or nothing at all: over the front axle, above the rest.
    #[test]
    fn without_a_middle_above_the_rest() {
        let side = |y: f32| [[2.0, y, 1.0], [-2.0, y, 1.0], [0.0, y * 1.5, 1.0]];
        let sides = [side(0.5), side(-0.5)];
        let twin = Bodywork::over(&sides, &sides);
        assert_eq!(place(&twin, 1.5, -1.5), (1.5, 1.0 + CLEARANCE));
        assert_eq!(
            place(&Bodywork::over(&[], &[]), 1.5, -1.5),
            (1.5, CLEARANCE)
        );
    }
}
