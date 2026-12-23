// SPDX-License-Identifier: GPL-3.0-or-later
//! The race start: the countdown, then "GO!" shown for a second.

use super::StartMode;
use crate::countdown::{Beat, Countdown};

/// How long "GO!" stays: a second. The game draws it once, as its countdown then ends.
const GO_TICKS: u32 = 60;

/// Where the start is: counting down, or racing with "GO!" still shown for a while.
#[derive(Clone, Copy, Debug)]
pub(super) struct Start {
    phase: StartMode,
    countdown: Countdown,
    /// Ticks "GO!" still shows.
    go_shown: u32,
}

impl Start {
    pub(super) fn new(phase: StartMode) -> Self {
        Self {
            phase,
            countdown: Countdown::default(),
            go_shown: 0,
        }
    }

    pub(super) fn counting_down(&self) -> bool {
        self.phase == StartMode::Countdown
    }

    /// A tick of the countdown: its beat, if one falls on it.
    pub(super) fn tick(&mut self) -> Option<Beat> {
        self.countdown.tick()
    }

    /// "GO!": racing, the word shown for a second.
    pub(super) fn go(&mut self) {
        self.phase = StartMode::Racing;
        self.go_shown = GO_TICKS;
    }

    /// Racing at once, without "GO!".
    pub(super) fn at_once(&mut self) {
        self.go();
        self.go_shown = 0;
    }

    /// A tick of "GO!" shown.
    pub(super) fn fade_go(&mut self) {
        self.go_shown = self.go_shown.saturating_sub(1);
    }

    /// What the HUD shows: the countdown's number, or "GO!".
    pub(super) fn shown(&self) -> Option<open_pod_hud::Countdown> {
        match self.countdown.number().filter(|_| self.counting_down()) {
            Some(number) => Some(open_pod_hud::Countdown::Number(number)),
            None => (self.go_shown > 0).then_some(open_pod_hud::Countdown::Go),
        }
    }
}
