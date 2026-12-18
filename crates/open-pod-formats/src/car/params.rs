// SPDX-License-Identifier: GPL-3.0-or-later
use open_pod_math::{Fixed, FixedVec3};
use open_pod_pbdf::Reader;

/// Gear ratio slots: neutral, up to seven forward, reverse.
pub const GEAR_SLOTS: usize = 9;
/// Reverse's ratio slot, the last.
const REVERSE_SLOT: usize = GEAR_SLOTS - 1;

/// A car's gear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Gear {
    /// No drive.
    #[default]
    Neutral,
    /// Gear 1 and up.
    Forward(u8),
    /// Backwards.
    Reverse,
}

impl Gear {
    /// Its slot in the ratio table: 0 neutral, 1–7 forward, 8 reverse.
    #[must_use]
    pub const fn slot(self) -> usize {
        match self {
            Self::Neutral => 0,
            Self::Forward(n) => n as usize,
            Self::Reverse => REVERSE_SLOT,
        }
    }

    /// The gear of a ratio slot, as the original records it.
    #[must_use]
    pub const fn from_slot(slot: usize) -> Self {
        match slot {
            0 => Self::Neutral,
            REVERSE_SLOT => Self::Reverse,
            n => Self::Forward(n as u8),
        }
    }

    /// The gear below forward gear `n`: neutral below the first.
    #[must_use]
    pub const fn below(n: u8) -> Self {
        match n {
            0 | 1 => Self::Neutral,
            n => Self::Forward(n - 1),
        }
    }
}

/// A body zone of a car, with its piece and its damage mark; in the game's bit order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Zone {
    /// Rear right corner.
    RearRight,
    /// Rear left corner.
    RearLeft,
    /// Right side.
    RightSide,
    /// Left side.
    LeftSide,
    /// Front right corner.
    FrontRight,
    /// Front left corner.
    FrontLeft,
}

impl Zone {
    /// Every zone, in bit order.
    pub const ALL: [Self; 6] = [
        Self::RearRight,
        Self::RearLeft,
        Self::RightSide,
        Self::LeftSide,
        Self::FrontRight,
        Self::FrontLeft,
    ];

    /// Its place in [`Zone::ALL`]: the piece's and the mark's.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Its bit in a zone mask, as the championship save stores it.
    #[must_use]
    pub const fn bit(self) -> u8 {
        1 << self as u8
    }

    /// The zone of a mask's bit; `None` for anything else.
    #[must_use]
    pub fn from_bit(bit: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|zone| zone.bit() == bit)
    }
}

/// Size of the raw parameter block.
pub const CAR_PARAMS_SIZE: usize = 1368;
const PART_SIZE: usize = 216;

/// The five physical parts of a car, in file order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CarPart {
    /// Front-right wheel.
    FrontRight = 0,
    /// Rear-right wheel.
    RearRight = 1,
    /// Front-left wheel.
    FrontLeft = 2,
    /// Rear-left wheel.
    RearLeft = 3,
    /// Chassis contact point.
    Chassis = 4,
}

/// Wheels per car.
pub const WHEELS: usize = 4;

impl CarPart {
    /// The four wheels in file order.
    pub const WHEELS: [Self; WHEELS] = [
        Self::FrontRight,
        Self::RearRight,
        Self::FrontLeft,
        Self::RearLeft,
    ];
    /// All five parts in file order.
    pub const ALL: [Self; 5] = [
        Self::FrontRight,
        Self::RearRight,
        Self::FrontLeft,
        Self::RearLeft,
        Self::Chassis,
    ];
}

/// Configured values of one part record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PartParams {
    /// Ground-correction scale (0 in all shipped cars).
    pub suspension: Fixed,
    /// Mass.
    pub mass: Fixed,
    /// Attachment point relative to the car origin (POD axes: X fwd, Y left, Z up).
    pub offset: FixedVec3,
    /// Wheel / contact-sphere radius.
    pub radius: Fixed,
    /// Rolling-resistance coefficient.
    pub wheel_friction: Fixed,
    /// Grip: X longitudinal, Y lateral, Z unused.
    pub grip: FixedVec3,
    /// Spring stiffness.
    pub susp_stiffness: Fixed,
    /// Damper coefficient.
    pub susp_damping: Fixed,
    /// Rest travel ("Z vide"); the runtime `offset.z` starts here.
    pub susp_rest: Fixed,
    /// Maximum travel.
    pub susp_max: Fixed,
    /// Minimum travel.
    pub susp_min: Fixed,
}

/// Drive layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Transmission {
    /// All four wheels driven.
    FourWheel,
    /// Front-wheel drive.
    Front,
    /// Rear-wheel drive.
    Rear,
    /// A value not seen in the shipped data.
    Unknown(i32),
}

/// The car physics parameter block.
///
/// In the game this is the in-memory physics struct written to disk as-is; runtime-only
/// fields are zero in the files. The typed fields below are the documented configuration
/// values. The raw block is kept for the physics port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarParams {
    /// Per-part values (FR, RR, FL, RL, chassis).
    pub parts: [PartParams; 5],
    /// Number of forward gears.
    pub gear_count: u8,
    /// Gear ratios; `[0]` neutral, `[1..=gear_count]` forward, `[8]` reverse.
    pub ratios: [Fixed; GEAR_SLOTS],
    /// Maximum steering angle (rad).
    pub steer_max: Fixed,
    /// Steering speed (rad/s).
    pub steer_speed: Fixed,
    /// Steering return factor.
    pub steer_recall: Fixed,
    /// Inertia moments (0 in files; computed at load).
    pub inertia: FixedVec3,
    /// Commanded-RPM rise rate.
    pub rpm_up_rate: Fixed,
    /// Commanded-RPM fall rate.
    pub rpm_down_rate: Fixed,
    /// Chassis mass.
    pub chassis_mass: Fixed,
    /// Gravity multiplier.
    pub gravity_factor: Fixed,
    /// Aero drag coefficient along X.
    pub aero_x: Fixed,
    /// Aero lift coefficient along Z.
    pub aero_z: Fixed,
    /// Front brake share.
    pub brake_balance: Fixed,
    /// Position-integration time scale ("Coefficient de Zoom").
    pub time_scale: Fixed,
    /// Viscous friction (unused by the physics step).
    pub viscous_friction: Fixed,
    /// Brake build-up rate.
    pub brake_rate: Fixed,
    /// Maximum brake torque.
    pub brake_max: Fixed,
    /// Drive layout.
    pub transmission: Transmission,
    raw: Box<[u8; CAR_PARAMS_SIZE]>,
}

impl CarParams {
    /// Decodes the documented fields from the raw block.
    pub fn from_bytes(raw: [u8; CAR_PARAMS_SIZE]) -> Self {
        let at = Field(&raw);
        let parts = CarPart::ALL.map(|part| {
            let base = part as usize * PART_SIZE;
            PartParams {
                suspension: at.fixed(base + 60),
                mass: at.fixed(base + 64),
                offset: at.vec3(base + 72),
                radius: at.fixed(base + 84),
                wheel_friction: at.fixed(base + 144),
                grip: at.vec3(base + 148),
                susp_stiffness: at.fixed(base + 172),
                susp_damping: at.fixed(base + 176),
                susp_rest: at.fixed(base + 180),
                susp_max: at.fixed(base + 184),
                susp_min: at.fixed(base + 188),
            }
        });
        let transmission = match at.i32(1356) {
            1 => Transmission::FourWheel,
            2 => Transmission::Front,
            3 => Transmission::Rear,
            other => Transmission::Unknown(other),
        };
        Self {
            parts,
            gear_count: raw[1099],
            ratios: std::array::from_fn(|i| at.fixed(1100 + 4 * i)),
            steer_max: at.fixed(1156),
            steer_speed: at.fixed(1160),
            steer_recall: at.fixed(1164),
            inertia: at.vec3(1288),
            rpm_up_rate: at.fixed(1304),
            rpm_down_rate: at.fixed(1308),
            chassis_mass: at.fixed(1312),
            gravity_factor: at.fixed(1320),
            aero_x: at.fixed(1328),
            aero_z: at.fixed(1332),
            brake_balance: at.fixed(1336),
            time_scale: at.fixed(1340),
            viscous_friction: at.fixed(1344),
            brake_rate: at.fixed(1348),
            brake_max: at.fixed(1352),
            transmission,
            raw: Box::new(raw),
        }
    }

    /// Values of one part.
    pub fn part(&self, part: CarPart) -> &PartParams {
        &self.parts[part as usize]
    }

    /// The raw 1368-byte block as stored in the file.
    pub fn raw(&self) -> &[u8; CAR_PARAMS_SIZE] {
        &self.raw
    }
}

/// Reads fields at fixed offsets of the parameter block (all in range by construction).
struct Field<'a>(&'a [u8; CAR_PARAMS_SIZE]);

impl Field<'_> {
    fn reader(&self, offset: usize) -> Reader<'_> {
        let mut r = Reader::new(self.0);
        r.seek(offset).expect("parameter offset inside the block");
        r
    }

    fn i32(&self, offset: usize) -> i32 {
        self.reader(offset)
            .i32()
            .expect("parameter offset inside the block")
    }

    fn fixed(&self, offset: usize) -> Fixed {
        Fixed::from_raw(self.i32(offset))
    }

    fn vec3(&self, offset: usize) -> FixedVec3 {
        self.reader(offset)
            .vec3()
            .expect("parameter offset inside the block")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zones round-trip through their mask bits.
    #[test]
    fn zones_round_trip_through_their_bits() {
        assert_eq!(
            Zone::ALL.map(Zone::bit),
            [0x01, 0x02, 0x04, 0x08, 0x10, 0x20]
        );
        assert!(
            Zone::ALL
                .iter()
                .all(|&z| Zone::from_bit(z.bit()) == Some(z))
        );
        assert_eq!(Zone::from_bit(0x03), None);
    }

    /// Every gear has its own ratio slot, and comes back from it.
    #[test]
    fn gears_round_trip_through_their_slots() {
        let gears = [
            Gear::Neutral,
            Gear::Forward(1),
            Gear::Forward(7),
            Gear::Reverse,
        ];
        assert_eq!(gears.map(Gear::slot), [0, 1, 7, 8]);
        assert!(gears.iter().all(|&g| Gear::from_slot(g.slot()) == g));
    }

    fn put(raw: &mut [u8; CAR_PARAMS_SIZE], offset: usize, value: i32) {
        raw[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    #[test]
    fn decodes_documented_offsets() {
        let mut raw = [0u8; CAR_PARAMS_SIZE];
        put(&mut raw, 432 + 84, 32_768); // FL radius
        put(&mut raw, 432 + 72, 120_000); // FL offset.x
        put(&mut raw, 864 + 64, 50 << 16); // chassis mass part
        raw[1099] = 6;
        put(&mut raw, 1100 + 4 * 8, -3_126_060); // reverse ratio
        put(&mut raw, 1312, 1500 << 16);
        put(&mut raw, 1356, 3);
        let p = CarParams::from_bytes(raw);
        assert_eq!(p.part(CarPart::FrontLeft).radius.to_f32(), 0.5);
        assert_eq!(p.part(CarPart::FrontLeft).offset.x.raw(), 120_000);
        assert_eq!(p.part(CarPart::Chassis).mass.to_f32(), 50.0);
        assert_eq!(p.gear_count, 6);
        assert!(p.ratios[8].to_f32() < -47.0);
        assert_eq!(p.chassis_mass.to_f32(), 1500.0);
        assert_eq!(p.transmission, Transmission::Rear);
        assert_eq!(p.raw()[1099], 6);
    }
}
