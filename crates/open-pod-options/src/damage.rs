// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{Difficulty, RunKind};

/// How hits damage a car (`Damage` in `Ubi.ini`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DamageMode {
    /// No damage.
    #[default]
    Off,
    /// Every hit spread over all six zones.
    Global,
    /// Only the zones that hit (`Sector`).
    Local,
}

impl DamageMode {
    /// Every mode, mildest first.
    pub const ALL: [Self; 3] = [Self::Off, Self::Global, Self::Local];

    /// Its value in the game's memory: 0, 1, 2.
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Global => 1,
            Self::Local => 2,
        }
    }

    /// The mode of a value; `None` for none of them.
    #[must_use]
    pub const fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Off),
            1 => Some(Self::Global),
            2 => Some(Self::Local),
            _ => None,
        }
    }

    /// The mode a race uses: the difficulty overrides the setting at load. Off stays off only on
    /// easy, global becomes local on hard.
    #[must_use]
    pub fn for_difficulty(self, difficulty: Difficulty) -> Self {
        match (self, difficulty) {
            (Self::Off, Difficulty::Easy) => Self::Off,
            (Self::Off, _) | (Self::Global, Difficulty::Hard) => Self::Local,
            (mode, _) => mode,
        }
    }

    /// The mode a run races with: a race the difficulty's, Time Attack none, whatever the setting.
    #[must_use]
    pub fn for_run(self, difficulty: Difficulty, kind: RunKind) -> Self {
        match kind {
            RunKind::Race => self.for_difficulty(difficulty),
            RunKind::TimeAttack | RunKind::FreePractice => Self::Off,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Time Attack races without damage, whatever the setting.
    #[test]
    fn time_attack_has_no_damage() {
        for kind in [RunKind::TimeAttack, RunKind::FreePractice] {
            assert_eq!(
                DamageMode::Local.for_run(Difficulty::Hard, kind),
                DamageMode::Off
            );
        }
        assert_eq!(
            DamageMode::Off.for_run(Difficulty::Hard, RunKind::Race),
            DamageMode::Local
        );
    }

    #[test]
    fn the_difficulty_overrides_the_setting() {
        use DamageMode::{Global, Local, Off};
        assert_eq!(Off.for_difficulty(Difficulty::Easy), Off);
        assert_eq!(Off.for_difficulty(Difficulty::Normal), Local);
        assert_eq!(Global.for_difficulty(Difficulty::Normal), Global);
        assert_eq!(Global.for_difficulty(Difficulty::Hard), Local);
        assert_eq!(Local.for_difficulty(Difficulty::Easy), Local);
    }
}
