// SPDX-License-Identifier: GPL-3.0-or-later
//! Skid marks and smoke as drawn. The humans' belong to the race; the computer drivers' follow
//! their cars for the display only.

use open_pod_math::{Fixed, FixedVec3};
use open_pod_physics::{Car, FollowedTrails, SkidMarks, TyreSmoke, WHEELS};

/// A quad's corners in POD axes.
pub(crate) type MarkQuad = [[f32; 3]; 4];
/// The same, each with its alpha.
pub(crate) type SmokeQuad = [([f32; 3], u8); 4];

/// What a car's trails show: every quad of their rings, or none if there is nothing to see.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ShownTrails {
    pub(crate) marks: Vec<MarkQuad>,
    pub(crate) smoke: Vec<SmokeQuad>,
}

impl ShownTrails {
    fn new(marks: Option<&SkidMarks>, smoke: Option<&TyreSmoke>) -> Self {
        Self {
            marks: (marks.filter(|marks| marks.is_visible()).into_iter())
                .flat_map(SkidMarks::quads)
                .map(|quad| quad.map(FixedVec3::to_f32_array))
                .collect(),
            smoke: (smoke.filter(|smoke| smoke.is_visible()).into_iter())
                .flat_map(TyreSmoke::quads)
                .map(|quad| quad.map(|(position, alpha)| (position.to_f32_array(), alpha)))
                .collect(),
        }
    }

    /// Those `car` carries: a human's.
    pub(crate) fn of(car: &Car) -> Self {
        Self::new(car.skid_marks.as_ref(), car.smoke.as_ref())
    }
}

/// A computer driver's trails.
pub(crate) struct RivalTrails {
    followed: FollowedTrails,
    pub(crate) shown: ShownTrails,
}

impl RivalTrails {
    /// None yet, for wheels of these half widths.
    pub(crate) fn new(half_widths: [Fixed; WHEELS]) -> Self {
        Self {
            followed: FollowedTrails::new(half_widths),
            shown: ShownTrails::default(),
        }
    }

    /// Lays those of the tick `car` has just run; once a tick.
    pub(crate) fn follow(&mut self, car: &Car) {
        self.followed.follow(car);
        self.shown = ShownTrails::new(Some(&self.followed.skid_marks), Some(&self.followed.smoke));
    }
}
