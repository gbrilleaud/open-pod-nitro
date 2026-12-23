// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro's hooks into the car physics: the catch-up nitro's extra drive, its push and
//! kick, and the top speed it is tuned by. Not in the original: with [`Car::drive_boost`],
//! [`Car::thrust_boost`] and [`Car::kick_boost`] at zero the tick is the original's, bit for
//! bit. The nitro's own logic lives in the `open-pod-nitro` crate.

use open_pod_math::Fixed;

use crate::car::{Car, WHEELS};
use open_pod_formats::car::Gear;

impl Car {
    /// Whether the nitro runs this tick.
    fn boosting(&self) -> bool {
        self.drive_boost > Fixed::ZERO || self.thrust_boost > Fixed::ZERO
    }

    /// The engine's drive with the nitro's share added: forward drive grows; while the nitro
    /// runs in a forward gear the engine does not brake either, or past the top speed the
    /// over-revving engine would hold back the push.
    pub(crate) fn boosted_drive(&self, drive: Fixed) -> Fixed {
        if !self.boosting() {
            return drive;
        }
        if drive > Fixed::ZERO {
            drive + drive.mul_fx(self.drive_boost)
        } else if self.gear != Gear::Neutral && self.gear != Gear::Reverse {
            Fixed::ZERO
        } else {
            drive
        }
    }

    /// The nitro's push, added to the wheels' torque: the force that gives the chassis
    /// [`Car::thrust_boost`] m/s² (as gravity gives it its weight), shared by the wheels on the
    /// ground, each turning it into torque by its radius as the traction turns it back. Through
    /// the wheels and not on the body, or the tyres would hold the body back to the wheels'
    /// speed. None in the air.
    pub(crate) fn add_thrust(&self, torque: &mut [Fixed; WHEELS]) {
        let down = self.grounded_wheels();
        if self.thrust_boost <= Fixed::ZERO || down == 0 {
            return;
        }
        let force = (self.chassis_mass.sar(8) * self.thrust_boost).sar(8);
        let share = Fixed::from_raw(force.raw() / down);
        for (torque, part) in torque.iter_mut().zip(&self.parts) {
            if part.on_ground {
                *torque += share * part.radius;
            }
        }
    }

    /// The nitro's kick: [`Car::kick_boost`] m/s more along the nose, with a wheel down; spent
    /// either way.
    pub(crate) fn take_kick(&mut self) {
        if self.kick_boost > Fixed::ZERO && self.grounded_wheels() > 0 {
            self.vel += self.rot[0].scale(self.kick_boost);
        }
        self.kick_boost = Fixed::ZERO;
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
