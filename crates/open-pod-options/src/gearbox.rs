// SPDX-License-Identifier: GPL-3.0-or-later

/// The automatic gearbox's mode bit.
const AUTOMATIC: u8 = 4;
/// The manual gearbox's mode, as the car menu sets it (`CONDUITE_MANUAUTO`).
const MANUAL: u8 = 2;

/// Who changes gear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Gearbox {
    /// The car.
    #[default]
    Automatic,
    /// The driver.
    Manual,
}

impl Gearbox {
    /// The racer's byte, which becomes the car's `gearMode`.
    #[must_use]
    pub const fn mode(self) -> u8 {
        match self {
            Self::Automatic => AUTOMATIC,
            Self::Manual => MANUAL,
        }
    }

    /// The gearbox of a racer's byte: automatic if its bit is set.
    #[must_use]
    pub const fn from_mode(mode: u8) -> Self {
        if mode & AUTOMATIC == 0 {
            Self::Manual
        } else {
            Self::Automatic
        }
    }
}
