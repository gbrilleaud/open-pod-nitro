// SPDX-License-Identifier: GPL-3.0-or-later
use open_pod_formats::car::{CarParams, CarPart, CarSettings};
use open_pod_math::Fixed;

use crate::Difficulty;
use crate::car::{Car, WHEELS};

/// The settings every computer driver's car races with, whatever its file says. Network races
/// use [`NETWORK_COMPUTER_SETTINGS`].
#[must_use]
pub const fn computer_settings(difficulty: Difficulty) -> CarSettings {
    let (accelerate, speed) = match difficulty {
        Difficulty::Hard => (100, 85),
        Difficulty::Easy | Difficulty::Normal => (80, 80),
    };
    CarSettings {
        accelerate,
        brakes: 35,
        grip: 75,
        handling: 30,
        speed,
    }
}

/// `x = trunc(x · factor)`, with the integers of the game's 0.8 and 0.9.
const fn top_speed(difficulty: Difficulty, value: i32) -> i32 {
    match difficulty {
        Difficulty::Easy => value * 8 / 10,
        Difficulty::Normal => value * 9 / 10,
        Difficulty::Hard => value,
    }
}

/// A network race's computer drivers' settings, at every difficulty.
pub const NETWORK_COMPUTER_SETTINGS: CarSettings = CarSettings {
    accelerate: 120,
    brakes: 35,
    grip: 120,
    handling: 30,
    speed: 120,
};

/// Entries of the motor curve.
const CURVE_LEN: usize = 64;
/// One over a percent, the factor the generators start from.
const PERCENT: f64 = 0.01;
/// Top speed base and its share of the speed setting, whole units.
const SPEED_BASE: i32 = 150;
/// Numerator of the highest gear's ratio per wheel radius.
const RATIO_NUMERATOR: i32 = 2250;
/// The first gear is this many times the sixth.
const GEAR_STEPS: i32 = 6;
/// A Bézier segment of the motor curve as RPM, torque units.
type Segment = [(i32, i32); 4];
/// Torque the first segment starts from.
const LOW_TORQUE: i32 = 83;
/// RPM of the first segment's corner, its end and the second segment's end.
const CURVE_CORNER: i32 = 3000;
const CURVE_PEAK: i32 = 8300;
const CURVE_END: i32 = 10000;
/// Torque at the end of the curve, and the lowest RPM.
const END_TORQUE: i32 = 375;
const LOWEST_RPM: i32 = -5;
/// Peak torque: base, and share of the accelerate setting per percent.
const PEAK_BASE: i32 = 500;
const PEAK_PER_PERCENT: i32 = 1500;
/// Steps through a Bézier parameter from 0 to 1.
const CURVE_STEP: usize = 64;
/// Torque scale and divisor.
const TORQUE_FACTOR: i32 = 7;
const TORQUE_DIVISOR: i64 = 26_214;
/// Return rate of the steering: 7.0.
const STEER_RECALL: Fixed = Fixed::from_int(7);

/// What a race changes in a car: at a race start the game regenerates all of this from the car's
/// five setup values, and the difficulty scales the speed value (`LANCEMENT_COURSE`). The values in
/// the car file are never raced with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    /// Torque per RPM/256.
    pub motor_curve: Vec<Fixed>,
    /// Gears 1 to 6.
    pub ratios: [Fixed; 6],
    /// Largest steering angle.
    pub steer_max: Fixed,
    /// Steering rate.
    pub steer_speed: Fixed,
    /// Steering return factor.
    pub steer_recall: Fixed,
    /// Brake build-up rate.
    pub brake_rate: Fixed,
    /// The wheels' mean radius, which scales the brakes.
    pub mean_radius: Fixed,
    /// Largest brake torque.
    pub brake_max: Fixed,
    /// Grip of all wheels, both directions.
    pub grip: Fixed,
}

/// A setup value that grows with its slider (0–100): `slider · scale %  + base`, as 16.16 raw.
#[derive(Clone, Copy, Debug)]
struct Linear {
    scale: f64,
    base: f64,
}

impl Linear {
    fn at(self, slider: f64) -> Fixed {
        chop(slider * self.scale * PERCENT + self.base)
    }
}

/// The handling slider's steering lock and rate.
const STEER_MAX: Linear = Linear {
    scale: 26214.4,
    base: 6553.6,
};
const STEER_SPEED: Linear = Linear {
    scale: 30382.4896,
    base: 7340.032,
};
/// The brakes slider's largest torque.
const BRAKE_MAX: Linear = Linear {
    scale: 111_411.2,
    base: 19660.8,
};
/// Its build-up rate grows with the square: `b · scale % · b % + base`.
const BRAKE_RATE: Linear = Linear {
    scale: 229_376.0,
    base: 32768.0,
};
/// The grip slider's grip.
const GRIP: Linear = Linear {
    scale: 170_393.6,
    base: 78643.2,
};

fn chop(value: f64) -> Fixed {
    Fixed::from_raw(value as i32)
}

fn mul(a: i32, b: i32) -> i32 {
    (Fixed::from_raw(a) * Fixed::from_raw(b)).raw()
}

impl Setup {
    /// Generates the setup of a car.
    #[must_use]
    pub fn generate(params: &CarParams, settings: &CarSettings, difficulty: Difficulty) -> Self {
        let radius = params.part(CarPart::FrontRight).radius;
        let ratios = gear_ratios(radius, settings.speed, difficulty);
        let motor_curve = motor_curve(settings.accelerate, ratios[5], radius);

        let handling = f64::from(settings.handling);
        let steer_max = STEER_MAX.at(handling);
        let steer_speed = STEER_SPEED.at(handling);

        // The mean wheel radius makes the torque.
        let mean_radius = Fixed::from_raw(
            CarPart::WHEELS
                .iter()
                .map(|&w| params.part(w).radius.raw())
                .sum::<i32>()
                >> 2,
        );
        let brakes = f64::from(settings.brakes);
        let brake_rate =
            chop(brakes * BRAKE_RATE.scale * PERCENT * brakes * PERCENT + BRAKE_RATE.base);
        let brake_max = BRAKE_MAX.at(brakes);

        let grip = GRIP.at(f64::from(settings.grip));

        Self {
            motor_curve,
            ratios,
            steer_max,
            steer_speed,
            steer_recall: STEER_RECALL,
            brake_rate: brake_rate * mean_radius,
            mean_radius,
            brake_max: brake_max * mean_radius,
            grip,
        }
    }
}

/// The gear ratios from the speed value and the difficulty.
fn gear_ratios(radius: Fixed, speed: i32, difficulty: Difficulty) -> [Fixed; 6] {
    let top = top_speed(difficulty, SPEED_BASE + speed / 2);
    let sixth = radius.raw().wrapping_mul(RATIO_NUMERATOR) / top;
    let first = sixth * GEAR_STEPS;
    [first, first / 2, first / 3, first / 4, first / 5, sixth].map(Fixed::from_raw)
}

/// The motor curve's points as the game keeps them in the stored setup, RPM and
/// torque: the segments' ends and control points, in the game's order.
#[must_use]
pub fn curve_points(accelerate: i32) -> [(i32, i32); 7] {
    let peak = peak_torque(accelerate);
    [
        (LOWEST_RPM, LOW_TORQUE),
        (CURVE_PEAK, peak),
        (CURVE_END, END_TORQUE),
        (CURVE_CORNER, peak),
        (CURVE_END, peak),
        (CURVE_CORNER, LOW_TORQUE),
        (CURVE_END, peak),
    ]
}

/// The curve's highest torque.
fn peak_torque(accelerate: i32) -> i32 {
    PEAK_BASE + accelerate * PEAK_PER_PERCENT / 100
}

/// The motor curve from two cubic Bézier segments.
fn motor_curve(accelerate: i32, sixth: Fixed, radius: Fixed) -> Vec<Fixed> {
    let peak = peak_torque(accelerate);
    let segments: [Segment; 2] = [
        [
            (LOWEST_RPM, LOW_TORQUE),
            (CURVE_CORNER, LOW_TORQUE),
            (CURVE_CORNER, peak),
            (CURVE_PEAK, peak),
        ],
        [
            (CURVE_PEAK, peak),
            (CURVE_END, peak),
            (CURVE_END, peak),
            (CURVE_END, END_TORQUE),
        ],
    ];
    let mut curve = vec![Fixed::ZERO; CURVE_LEN];
    for segment in segments {
        for t in (0..65_536).step_by(CURVE_STEP) {
            let u = 65_536 - t;
            let u2 = mul(u, u);
            let u3 = mul(u, u2);
            let t2 = mul(t, t);
            let t3 = mul(t2, t);
            let (three_t, three_t2) = (t * 3, t2 * 3);

            let [p0, p1, p2, p3] = segment;
            let x =
                p0.0.wrapping_mul(u3)
                    .wrapping_add(mul(three_t, p1.0.wrapping_mul(u2)))
                    .wrapping_add(mul(three_t2, p2.0.wrapping_mul(u)))
                    .wrapping_add(p3.0.wrapping_mul(t3));
            let Ok(index) = usize::try_from(x >> 24) else {
                continue;
            };
            if index >= CURVE_LEN || curve[index] != Fixed::ZERO {
                continue;
            }

            let value = mul(u3, p0.1 << 16)
                + mul(three_t, mul(u2, p1.1 << 16))
                + mul(three_t2, mul(u, p2.1 << 16))
                + mul(t3, p3.1 << 16);
            let scaled = value.wrapping_mul(TORQUE_FACTOR) >> 16;
            let torque = Fixed::from_raw(scaled).div_or_zero(sixth) * radius;
            curve[index] =
                Fixed::from_raw(((i64::from(torque.raw()) << 16) / TORQUE_DIVISOR) as i32);
        }
    }
    curve
}

impl Car {
    /// Puts a setup into the race car.
    pub fn apply_setup(&mut self, setup: &Setup) {
        self.motor_curve.clone_from(&setup.motor_curve);
        self.ratio[0] = Fixed::ZERO;
        self.ratio[1..=6].copy_from_slice(&setup.ratios);
        self.steer_max = setup.steer_max;
        self.steer_speed = setup.steer_speed;
        self.steer_recall = setup.steer_recall;
        self.brake_rate = setup.brake_rate;
        self.brake_max = setup.brake_max;
        for part in &mut self.parts[..WHEELS] {
            part.grip_x = setup.grip;
            part.grip_y = setup.grip;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The points `POD0.NS` keeps for a setup with acceleration 100.
    #[test]
    fn curve_points_as_a_save_keeps_them() {
        assert_eq!(
            curve_points(100),
            [
                (-5, 83),
                (8300, 2000),
                (10000, 375),
                (3000, 2000),
                (10000, 2000),
                (3000, 83),
                (10000, 2000)
            ]
        );
    }

    /// Time Attack's top speed is the full one, as on Hard.
    #[test]
    fn time_attack_ignores_the_difficulty_s_top_speed() {
        use crate::RunKind;
        for kind in [RunKind::TimeAttack, RunKind::FreePractice] {
            assert_eq!(Difficulty::Easy.top_speed_for(kind), Difficulty::Hard);
        }
        assert_eq!(
            Difficulty::Easy.top_speed_for(RunKind::Race),
            Difficulty::Easy
        );
    }

    #[test]
    fn harder_means_a_longer_top_gear() {
        let radius = Fixed::from_f32(0.64);
        let sixth = |difficulty| gear_ratios(radius, 66, difficulty)[5];
        assert!(sixth(Difficulty::Easy) > sixth(Difficulty::Normal));
        assert!(sixth(Difficulty::Normal) > sixth(Difficulty::Hard));
    }

    #[test]
    fn computer_cars_race_with_fixed_settings() {
        // Whatever the car file says: only Hard raises speed and acceleration.
        let normal = CarSettings {
            accelerate: 80,
            brakes: 35,
            grip: 75,
            handling: 30,
            speed: 80,
        };
        assert_eq!(computer_settings(Difficulty::Easy), normal);
        assert_eq!(computer_settings(Difficulty::Normal), normal);
        assert_eq!(
            computer_settings(Difficulty::Hard),
            CarSettings {
                accelerate: 100,
                speed: 85,
                ..normal
            }
        );
    }

    #[test]
    fn gears_divide_the_first() {
        let ratios = gear_ratios(Fixed::from_f32(0.64), 66, Difficulty::Normal);
        assert_eq!(ratios[0].raw(), ratios[5].raw() * GEAR_STEPS);
        assert_eq!(ratios[1].raw(), ratios[0].raw() / 2);
    }
}
