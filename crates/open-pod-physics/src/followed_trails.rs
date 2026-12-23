// SPDX-License-Identifier: GPL-3.0-or-later
use open_pod_math::{Fixed, FixedVec3};

use crate::car::{Car, WHEELS};
use crate::skid::{Rolling, SkidMarks};
use crate::smoke::TyreSmoke;

/// The skid marks and smoke of a computer driver's car, for the display only: they follow the car
/// from outside, so the race, its rollbacks and its checksum know nothing of them *(port: the
/// original's computer drivers leave none)*.
pub struct FollowedTrails {
    /// The marks.
    pub skid_marks: SkidMarks,
    /// The smoke.
    pub smoke: TyreSmoke,
    /// The car at the last call, as its tick began: its axes and each wheel's rolling.
    last: Option<([FixedVec3; 3], [Rolling; WHEELS])>,
}

impl FollowedTrails {
    /// No trails yet, for wheels of these half widths.
    #[must_use]
    pub fn new(half_widths: [Fixed; WHEELS]) -> Self {
        Self {
            skid_marks: SkidMarks::new(half_widths),
            smoke: TyreSmoke::new(),
            last: None,
        }
    }

    /// Lays the trails of the tick `car` has just run; once a tick.
    pub fn follow(&mut self, car: &Car) {
        let now = (car.rot, Rolling::of_wheels(&car.parts));
        let (axes_before, rolling_before) = self.last.replace(now).unwrap_or(now);

        self.skid_marks.lay(&car.parts, car.rot[1], rolling_before);
        self.smoke.emit(&car.parts, &axes_before);
        // Faded smoke stays as it is: most cars have none most of the time.
        if self.smoke.is_visible() {
            self.smoke.drift();
        }
    }
}
