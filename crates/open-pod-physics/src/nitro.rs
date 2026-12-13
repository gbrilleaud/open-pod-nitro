// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro's hooks into the car physics: the catch-up nitro's extra drive, and the top
//! speed it is tuned by. Not in the original: with [`Car::drive_boost`] at zero the tick is the
//! original's, bit for bit. The nitro's own logic lives in the `open-pod-nitro` crate.

use open_pod_math::Fixed;

use crate::car::{Car, WHEELS};

impl Car {
    /// The engine's drive with the nitro's share added: only forward drive grows, so engine
    /// braking and a stalled engine are left alone.
    pub(crate) fn boosted_drive(&self, drive: Fixed) -> Fixed {
        if self.drive_boost > Fixed::ZERO && drive > Fixed::ZERO {
            drive + drive.mul_fx(self.drive_boost)
        } else {
            drive
        }
    }

    /// The speed, m/s, at which the engine reaches its limit in the top gear: the setup's geared
    /// top speed (its speed value, scaled by the difficulty). `None` before a setup gives gears.
    #[must_use]
    pub fn geared_top_speed(&self) -> Option<f64> {
        let top = self.ratio.get(usize::from(self.gear_count))?.to_f64();
        if top <= 0.0 {
            return None;
        }
        let radius = self.parts[..WHEELS]
            .iter()
            .map(|p| p.radius.to_f64())
            .sum::<f64>()
            / WHEELS as f64;
        Some(self.max_rpm.to_f64() / top * radius)
    }
}
