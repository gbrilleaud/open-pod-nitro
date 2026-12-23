// SPDX-License-Identifier: GPL-3.0-or-later

/// What kind of run a race is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunKind {
    /// A race: the clock runs from "GO!".
    Race,
    /// Time Attack over the race's laps: the clock starts at the line.
    TimeAttack,
    /// Free practice: lap after lap, timed from the line, never finished.
    FreePractice,
}
