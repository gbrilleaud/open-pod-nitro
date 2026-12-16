// SPDX-License-Identifier: GPL-3.0-or-later
//! The demo race's director: which racers the views watch, and when they cut to another camera or
//! racer. It plays the race for 94 s.
//!
//! ```text
//!  start      view i watches (previous + 1 + rand % (racers − 1)) % racers: two views differ
//!  each frame timer ≥ 0: timer −= dt
//!             timer < 0: a view (rand % views in split screen, else the first), then rand % 4:
//!                        0  another camera of the view's three
//!                        1  another racer: (watched + 1 + rand % (racers − views)) % racers
//!                        2, 3  nothing
//!                        timer = 5 s + rand / 65536 s
//!  94 s on    the demo is over
//! ```

use open_pod_math::{Fixed, Rand};
use open_pod_physics::{CameraMode, Views};

/// How long the demo runs.
const LENGTH: Fixed = Fixed::from_int(94);
/// The least time between two picks: `rand` (at most 0x7FFF raw) adds under half a second.
const PAUSE: Fixed = Fixed::from_int(5);
/// The cut a pick draws: `rand % CHOICES`.
const CHOICES: usize = 4;
const CHOICE_CAMERA: usize = 0;
const CHOICE_RACER: usize = 1;

/// The camera modes the director cycles, by screen.
const SINGLE_CAMERAS: [CameraMode; 3] = [
    CameraMode::ChaseFar,
    CameraMode::Bonnet,
    CameraMode::ChaseNear,
];
const SPLIT_CAMERAS: [CameraMode; 3] = [
    CameraMode::Bonnet,
    CameraMode::SplitNear,
    CameraMode::SplitFar,
];

/// What a view shows now: its camera and the racer it watches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shown {
    pub(crate) camera: CameraMode,
    pub(crate) racer: usize,
}

/// A change the director makes to a view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cut {
    Camera { view: usize, mode: CameraMode },
    Racer { view: usize, racer: usize },
}

/// What a frame of the demo brings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Beat {
    Running(Option<Cut>),
    Over,
}

pub(crate) struct Director {
    /// Until the next pick; below zero, it is due.
    timer: Fixed,
    /// Since the demo started.
    elapsed: Fixed,
    rand: Rand,
}

impl Director {
    /// The first pick comes once a frame has passed, as the game's timer starts at 0.
    pub(crate) const fn new(rand: Rand) -> Self {
        Self {
            timer: Fixed::ZERO,
            elapsed: Fixed::ZERO,
            rand,
        }
    }

    /// The racers the views watch at the start, by view: never the same twice.
    pub(crate) fn start(&mut self, views: usize, racers: usize) -> Vec<usize> {
        let mut previous = None;
        (0..views)
            .map(|_| {
                let step = self.rand.below(racers.saturating_sub(1).max(1));
                let racer = previous.map_or(step, |p| p + 1 + step) % racers.max(1);
                previous = Some(racer);
                racer
            })
            .collect()
    }

    /// A frame `dt` long: maybe a cut to `shown`, the views' state; at 94 s the end.
    pub(crate) fn frame(&mut self, dt: Fixed, shown: &[Shown], racers: usize) -> Beat {
        let cut = if self.timer >= Fixed::ZERO {
            self.timer -= dt;
            None
        } else {
            let cut = self.pick(shown, racers);
            self.timer = PAUSE + Fixed::from_raw(self.rand.draw() as i32);
            cut
        };
        self.elapsed += dt;
        if self.elapsed > LENGTH {
            Beat::Over
        } else {
            Beat::Running(cut)
        }
    }

    fn pick(&mut self, shown: &[Shown], racers: usize) -> Option<Cut> {
        let screen = if shown.len() > 1 {
            Views::Split
        } else {
            Views::Single
        };
        let view = match screen {
            Views::Split => self.rand.below(shown.len()),
            Views::Single => 0,
        };
        let now = shown.get(view)?;
        match self.rand.below(CHOICES) {
            CHOICE_CAMERA => {
                let cycle = match screen {
                    Views::Single => SINGLE_CAMERAS,
                    Views::Split => SPLIT_CAMERAS,
                };
                let at = cycle.iter().position(|&m| m == now.camera).unwrap_or(0);
                let mode = cycle[(at + 1 + self.rand.below(2)) % cycle.len()];
                Some(Cut::Camera { view, mode })
            }
            CHOICE_RACER if shown.len() < racers => {
                let step = self.rand.below(racers - shown.len());
                let racer = (now.racer + 1 + step) % racers;
                Some(Cut::Racer { view, racer })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 60 Hz frame.
    const FRAME: Fixed = Fixed::from_raw(65_536 / 60);
    const RACERS: usize = 8;

    fn one(camera: CameraMode, racer: usize) -> [Shown; 1] {
        [Shown { camera, racer }]
    }

    #[test]
    fn two_views_start_on_different_racers() {
        for seed in 0..50 {
            let racers = Director::new(Rand::seeded(seed)).start(2, RACERS);
            assert_ne!(racers[0], racers[1], "seed {seed}");
            assert!(racers.iter().all(|&r| r < RACERS));
        }
    }

    /// The first pick at the second frame, then every 5 to 5.5 s.
    #[test]
    fn it_picks_every_five_seconds_and_a_half() {
        let mut director = Director::new(Rand::seeded(7));
        let shown = one(CameraMode::ChaseFar, 0);
        let mut picks = Vec::new();
        let mut was_due = false;
        for frame in 0..60 * 30 {
            let due = director.timer < Fixed::ZERO;
            if due && !was_due {
                picks.push(frame);
            }
            was_due = due;
            director.frame(FRAME, &shown, RACERS);
        }
        assert_eq!(picks[0], 1);
        for pair in picks.windows(2) {
            let gap = pair[1] - pair[0];
            assert!((300..=332).contains(&gap), "{gap} frames");
        }
    }

    /// A camera cut takes another of the screen's three; a racer cut another racer.
    #[test]
    fn cuts_change_what_the_view_shows() {
        let mut director = Director::new(Rand::seeded(3));
        let shown = one(CameraMode::Bonnet, 2);
        let cuts: Vec<Cut> = (0..400)
            .filter_map(|_| {
                director.timer = Fixed::from_int(-1);
                match director.frame(FRAME, &shown, RACERS) {
                    Beat::Running(cut) => cut,
                    Beat::Over => None,
                }
            })
            .collect();
        assert!(cuts.iter().any(|c| matches!(c, Cut::Camera { .. })));
        assert!(cuts.iter().any(|c| matches!(c, Cut::Racer { .. })));
        for cut in cuts {
            match cut {
                Cut::Camera { view, mode } => {
                    assert_eq!(view, 0);
                    assert_ne!(mode, CameraMode::Bonnet);
                    assert!(SINGLE_CAMERAS.contains(&mode));
                }
                Cut::Racer { view, racer } => {
                    assert_eq!(view, 0);
                    assert_ne!(racer, 2);
                    assert!(racer < RACERS);
                }
            }
        }
    }

    /// Split screen cuts either view, to its own three cameras.
    #[test]
    fn split_screen_cuts_either_view() {
        let mut director = Director::new(Rand::seeded(5));
        let shown = [
            Shown {
                camera: CameraMode::SplitNear,
                racer: 0,
            },
            Shown {
                camera: CameraMode::SplitFar,
                racer: 1,
            },
        ];
        let mut views = [false; 2];
        for _ in 0..400 {
            director.timer = Fixed::from_int(-1);
            if let Beat::Running(Some(cut)) = director.frame(FRAME, &shown, RACERS) {
                let (Cut::Camera { view, .. } | Cut::Racer { view, .. }) = cut;
                views[view] = true;
                if let Cut::Camera { mode, .. } = cut {
                    assert!(SPLIT_CAMERAS.contains(&mode));
                }
            }
        }
        assert_eq!(views, [true; 2]);
    }

    #[test]
    fn the_demo_is_over_after_94_seconds() {
        let mut director = Director::new(Rand::seeded(1));
        let shown = one(CameraMode::ChaseFar, 0);
        let frames = (0..60 * 100)
            .take_while(|_| director.frame(FRAME, &shown, RACERS) != Beat::Over)
            .count();
        assert_eq!(frames / 60, 94);
    }
}
