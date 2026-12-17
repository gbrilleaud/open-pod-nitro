// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{DamageMode, RunKind};

/// The difficulty level of a race.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Difficulty {
    /// `1`: the slowest cars.
    Easy,
    /// `2`.
    Normal,
    /// `4`: the fastest cars.
    Hard,
}

impl Difficulty {
    /// Every difficulty, easiest first.
    pub const ALL: [Self; 3] = [Self::Easy, Self::Normal, Self::Hard];

    /// The damage a difficulty brings when chosen: off, global, sector.
    #[must_use]
    pub const fn default_damage(self) -> DamageMode {
        match self {
            Self::Easy => DamageMode::Off,
            Self::Normal => DamageMode::Global,
            Self::Hard => DamageMode::Local,
        }
    }

    /// Whether the player may pick `damage` at this difficulty: easy any, normal not off,
    /// hard none (its damage is fixed).
    #[must_use]
    pub fn lets_choose(self, damage: DamageMode) -> bool {
        match self {
            Self::Easy => true,
            Self::Normal => damage != DamageMode::Off,
            Self::Hard => false,
        }
    }

    /// Its flag in the game's memory: 1, 2 or 4.
    #[must_use]
    pub const fn flag(self) -> u32 {
        match self {
            Self::Easy => 1,
            Self::Normal => 2,
            Self::Hard => 4,
        }
    }

    /// The difficulty of a flag; `None` for none of them.
    #[must_use]
    pub const fn from_flag(flag: u32) -> Option<Self> {
        match flag {
            1 => Some(Self::Easy),
            2 => Some(Self::Normal),
            4 => Some(Self::Hard),
            _ => None,
        }
    }

    /// Its `Difficulty` block in the track file: `EASY`, `MEDIUM`, `HARD`.
    #[must_use]
    pub const fn track_level(self) -> usize {
        match self {
            Self::Easy => 0,
            Self::Normal => 1,
            Self::Hard => 2,
        }
    }

    /// The difficulty a run's top speed follows: Time Attack's is the full one, as on Hard. Its
    /// driving lines keep the difficulty.
    #[must_use]
    pub const fn top_speed_for(self, kind: RunKind) -> Self {
        match kind {
            RunKind::Race => self,
            RunKind::TimeAttack | RunKind::FreePractice => Self::Hard,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_difficulty_brings_and_allows_its_damage() {
        let brought = Difficulty::ALL.map(Difficulty::default_damage);
        assert_eq!(brought, DamageMode::ALL);
        let choosable = |d: Difficulty| DamageMode::ALL.map(|m| d.lets_choose(m));
        assert_eq!(choosable(Difficulty::Easy), [true; 3]);
        assert_eq!(choosable(Difficulty::Normal), [false, true, true]);
        assert_eq!(choosable(Difficulty::Hard), [false; 3]);
    }
}
