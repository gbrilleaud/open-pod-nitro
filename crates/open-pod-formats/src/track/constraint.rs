// SPDX-License-Identifier: GPL-3.0-or-later
//! A driving line's constraint word, decoded.
//!
//! ```text
//!   bits  0-3   kind
//!         4-5   graph, not read by the race
//!         6     shortcut      7  disabled
//!         8-15  duration, in line points
//!        16-31  parameter: a speed in whole units, or a set of racers
//! ```

const KIND_MASK: u32 = 0x0F;
const GRAPH_MASK: u32 = 0x03;
const GRAPH_SHIFT: u32 = 4;
const SHORTCUT: u32 = 0x40;
const DISABLED: u32 = 0x80;
const DURATION_SHIFT: u32 = 8;
const PARAMETER_SHIFT: u32 = 16;

/// What a line asks of its driver.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineKind {
    /// Nothing; unknown kinds read as this.
    #[default]
    Plain,
    /// Taken only above a speed.
    RequireSpeed,
    /// No throttle above a speed.
    LimitSpeed,
    /// No attacks.
    StopAttack,
    /// Back onto the track.
    Recover,
    /// Into the pits.
    Pit,
    /// Off the grid.
    Start,
}

impl LineKind {
    const fn from_code(code: u32) -> Self {
        match code {
            1 => Self::RequireSpeed,
            2 => Self::LimitSpeed,
            3 => Self::StopAttack,
            4 => Self::Recover,
            5 => Self::Pit,
            6 => Self::Start,
            _ => Self::Plain,
        }
    }

    const fn code(self) -> u32 {
        match self {
            Self::Plain => 0,
            Self::RequireSpeed => 1,
            Self::LimitSpeed => 2,
            Self::StopAttack => 3,
            Self::Recover => 4,
            Self::Pit => 5,
            Self::Start => 6,
        }
    }
}

/// A line's constraint: what it asks, for how long, and whether it is chosen at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Constraint {
    /// What it asks.
    pub kind: LineKind,
    /// Kept as loaded.
    pub graph: u8,
    /// A hidden shortcut's line.
    pub shortcut: bool,
    /// Never chosen.
    pub disabled: bool,
    /// Line points it lasts for.
    pub duration: u8,
    /// A speed in whole units, or for a pit line the racers it admits, one bit each.
    pub parameter: u16,
}

impl Constraint {
    /// None at all.
    pub const NONE: Self = Self {
        kind: LineKind::Plain,
        graph: 0,
        shortcut: false,
        disabled: false,
        duration: 0,
        parameter: 0,
    };

    /// The constraint of a stored word.
    #[must_use]
    pub const fn from_word(word: u32) -> Self {
        Self {
            kind: LineKind::from_code(word & KIND_MASK),
            graph: ((word >> GRAPH_SHIFT) & GRAPH_MASK) as u8,
            shortcut: word & SHORTCUT != 0,
            disabled: word & DISABLED != 0,
            duration: (word >> DURATION_SHIFT) as u8,
            parameter: (word >> PARAMETER_SHIFT) as u16,
        }
    }

    /// Its stored word.
    #[must_use]
    pub const fn word(self) -> u32 {
        let mut word = self.kind.code()
            | (self.graph as u32) << GRAPH_SHIFT
            | (self.duration as u32) << DURATION_SHIFT
            | (self.parameter as u32) << PARAMETER_SHIFT;
        if self.shortcut {
            word |= SHORTCUT;
        }
        if self.disabled {
            word |= DISABLED;
        }
        word
    }

    /// The parameter as a speed: 16.16 raw, unsigned, as the game compares it.
    #[must_use]
    pub const fn speed(self) -> u32 {
        (self.parameter as u32) << 16
    }

    /// Whether the parameter admits `racer`, as a pit line's does.
    #[must_use]
    pub fn admits(self, racer: usize) -> bool {
        u32::try_from(racer)
            .ok()
            .and_then(|racer| 1u32.checked_shl(racer))
            .is_some_and(|bit| u32::from(self.parameter) & bit != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shipped words round-trip; their parts land in their fields.
    #[test]
    fn words_round_trip() {
        // Pit, graph 1, 200 points, racers 0 and 2.
        let pit = Constraint::from_word(0x0005_C815);
        assert_eq!(
            pit,
            Constraint {
                kind: LineKind::Pit,
                graph: 1,
                duration: 200,
                parameter: 5,
                ..Constraint::NONE
            }
        );
        assert!(pit.admits(0) && !pit.admits(1) && pit.admits(2) && !pit.admits(40));

        for word in [0, 0x0005_C815, 0x0032_0D92, 0x0000_00C3, 0x004A_0A02] {
            assert_eq!(Constraint::from_word(word).word(), word);
        }
        assert!(Constraint::from_word(0xC0).shortcut);
        assert!(Constraint::from_word(0xC0).disabled);
    }

    /// The speed parameter is whole units of 16.16.
    #[test]
    fn the_parameter_is_a_speed_in_whole_units() {
        assert_eq!(Constraint::from_word(0x0014_0302).speed(), 20 << 16);
    }
}
