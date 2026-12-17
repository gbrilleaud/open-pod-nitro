// SPDX-License-Identifier: GPL-3.0-or-later
//! The attract cycle: left alone on the main menu, the game shows itself.
//!
//! ```text
//!  main menu ──120 s idle──▶ demo race ──▶ main menu ──120 s──▶ credits ──▶ main menu
//!      ▲                                                                       │ 120 s
//!      └──120 s── main menu ◀── after the last page ◀── records, a page every 8 s
//! ```
//!
//! Idle time counts on the main menu, and anywhere during the records tour. A focus change or the
//! activate key held starts it again. A key or click during the tour ends the tour once let go.

use open_pod_physics::Views;

use crate::choice::{DemoChoice, Outcome, Showing};
use crate::front_end::{FrontEnd, MenuInput};
use crate::menu_id::MenuId;
use crate::records_screen::TRACKS_PER_PAGE;
use open_pod_formats::menu::OptionState;

/// The game's time step per millisecond: 16.16 seconds, 65 a millisecond.
const DT_PER_MS: u32 = 65;
/// Idle time before the next step: 120 s.
const IDLE_LIMIT: u32 = 7_864_320;
/// A records page's time: 8 s.
const PAGE_TIME: u32 = 524_288;
/// The records screen's button turning the page.
const NEXT_PAGE: usize = 1;
/// The records screen's two buttons, whose states the tour keeps.
const BUTTONS: usize = 2;

/// The cycle's steps, in order: each follows the last when the idle time is up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
    /// On the menus; after a rest, the demo follows at once.
    #[default]
    Waiting,
    Demo,
    Credits,
    Records,
    /// Repeats until the last page.
    Pages,
    /// After the tour.
    Resting,
}

impl Step {
    const fn next(self) -> Self {
        match self {
            Self::Waiting => Self::Demo,
            Self::Demo => Self::Credits,
            Self::Credits => Self::Records,
            Self::Records | Self::Pages => Self::Pages,
            Self::Resting => Self::Waiting,
        }
    }
}

/// What the front end does for the cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Beat {
    Demo,
    Credits,
    OpenRecords,
    TurnPage,
    EndTour,
    /// Past the tour: nothing shown.
    Rest,
}

/// The player's hands on the keys and buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hands {
    Off,
    /// A key or button down.
    Down,
    /// Enter or the button held: down, and the idle time starts again.
    Activating,
}

/// What the cycle sees of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Frame {
    elapsed_ms: u32,
    on_main_menu: bool,
    /// The focused option: the menu's place and the option.
    focus: (usize, usize),
    hands: Hands,
    tracks: usize,
}

/// The cycle's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Attract {
    step: Step,
    /// In the game's time steps.
    idle: u32,
    limit: u32,
    last_focus: Option<(usize, usize)>,
    /// The records pages shown.
    pages: usize,
    /// The records tour runs (the game's demo bit).
    touring: bool,
    /// A key or click during the tour, waiting to be let go.
    interrupted: bool,
    /// The records screen's buttons' states before the tour.
    kept_buttons: [OptionState; BUTTONS],
}

impl Default for Attract {
    fn default() -> Self {
        Self {
            step: Step::Waiting,
            idle: 0,
            limit: IDLE_LIMIT,
            last_focus: None,
            pages: 0,
            touring: false,
            interrupted: false,
            kept_buttons: [OptionState::Disabled; BUTTONS],
        }
    }
}

impl Attract {
    /// Back on the menus after the demo race: the idle time anew, the step kept.
    pub(crate) fn back(&mut self) {
        *self = Self {
            step: self.step,
            ..Self::default()
        };
    }

    /// A frame: the idle time counted, and the next step once it is up.
    fn frame(&mut self, frame: &Frame) -> Option<Beat> {
        if frame.on_main_menu || self.touring {
            if self.last_focus == Some(frame.focus) {
                self.idle += frame.elapsed_ms * DT_PER_MS;
            } else {
                self.last_focus = Some(frame.focus);
                self.idle = 0;
            }
        }
        if frame.hands == Hands::Activating {
            self.idle = 0;
        }
        if self.touring {
            self.watch_tour(frame);
        } else {
            self.interrupted = false;
        }
        if self.idle <= self.limit {
            return None;
        }

        self.step = self.step.next();
        Some(self.run(frame.tracks))
    }

    /// A key or click during the tour ends it once let go.
    fn watch_tour(&mut self, frame: &Frame) {
        let down = frame.hands != Hands::Off;
        if !self.interrupted {
            self.interrupted = down;
            return;
        }
        if down {
            return;
        }
        if matches!(self.step, Step::Records | Step::Pages) {
            self.step = Step::Pages;
            self.pages = frame.tracks / TRACKS_PER_PAGE + 1;
            self.idle = self.limit + 1;
        }
    }

    fn run(&mut self, tracks: usize) -> Beat {
        self.idle = 0;
        match self.step {
            Step::Demo => Beat::Demo,
            Step::Credits => Beat::Credits,
            Step::Records => {
                self.touring = true;
                self.limit = PAGE_TIME;
                self.pages = 1;
                Beat::OpenRecords
            }
            Step::Pages if self.pages * TRACKS_PER_PAGE < tracks => {
                self.limit = PAGE_TIME;
                self.pages += 1;
                Beat::TurnPage
            }
            Step::Pages => {
                self.touring = false;
                self.limit = IDLE_LIMIT;
                self.step = Step::Resting;
                Beat::EndTour
            }
            // The rest is over: the demo follows on the next frame.
            Step::Waiting | Step::Resting => {
                self.step = Step::Waiting;
                self.idle = self.limit + 1;
                self.limit = IDLE_LIMIT;
                Beat::Rest
            }
        }
    }
}

impl FrontEnd {
    /// The attract cycle's frame, before the frame's input: the demo race to start, or `None`.
    pub(crate) fn step_attract(&mut self, input: &MenuInput) -> Option<Outcome> {
        let frame = Frame {
            elapsed_ms: input.elapsed_ms,
            on_main_menu: self.menu_id() == MenuId::Main && !self.paused(),
            focus: (self.current, self.focus),
            hands: hands(input),
            tracks: self.catalog.tracks.len(),
        };
        match self.attract.frame(&frame)? {
            Beat::Demo => return Some(Outcome::Demo(self.demo_choice())),
            Beat::Credits => self.requests.showing = Some(Showing::Credits),
            Beat::OpenRecords => {
                self.enter(MenuId::Records);
                let options = &self.menu_mut(MenuId::Records).options;
                self.attract.kept_buttons = [0, NEXT_PAGE].map(|option| options[option].state);
                self.focus = NEXT_PAGE;
            }
            // The button pressed for the player, then shown but out of reach.
            Beat::TurnPage => {
                self.option_mut(NEXT_PAGE).state = OptionState::Selectable;
                self.focus = NEXT_PAGE;
                let outcome = self.activate();
                self.option_mut(NEXT_PAGE).state = OptionState::Shown;
                return outcome;
            }
            Beat::EndTour => {
                let kept = self.attract.kept_buttons;
                let options = &mut self.menu_mut(MenuId::Records).options;
                for (option, state) in options.iter_mut().zip(kept) {
                    option.state = state;
                }
                self.enter(MenuId::Main);
            }
            Beat::Rest => {}
        }
        None
    }

    /// The demo race: a track drawn from the list, split screen one time in two.
    fn demo_choice(&mut self) -> DemoChoice {
        let track = self.random.below(self.catalog.tracks.len());
        let views = match self.random.below(2) {
            0 => Views::Single,
            _ => Views::Split,
        };
        DemoChoice { track, views }
    }
}

/// The frame's keys and buttons.
fn hands(input: &MenuInput) -> Hands {
    if input.activate_held {
        Hands::Activating
    } else if input.menu_keys_held
        || input.click
        || !input.actions.is_empty()
        || !input.keys.is_empty()
    {
        Hands::Down
    } else {
        Hands::Off
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::front_end::FrontEnd;

    const TRACKS: usize = 32;
    const FRAME_MS: u32 = 20;
    /// Frames past the 120 s: 7864320 time steps are 120 989 ms, the first frame takes the focus.
    const IDLE_FRAMES: u32 = 122_000 / FRAME_MS;
    const PAGE_FRAMES: u32 = 8_100 / FRAME_MS;

    fn still() -> Frame {
        Frame {
            elapsed_ms: FRAME_MS,
            on_main_menu: true,
            focus: (0, 0),
            hands: Hands::Off,
            tracks: TRACKS,
        }
    }

    /// The beats over `frames` frames like `frame`.
    fn run(attract: &mut Attract, frame: Frame, frames: u32) -> Vec<Beat> {
        (0..frames).filter_map(|_| attract.frame(&frame)).collect()
    }

    #[test]
    fn two_minutes_on_the_main_menu_start_the_demo() {
        let mut attract = Attract::default();
        assert_eq!(run(&mut attract, still(), IDLE_FRAMES - 200), []);
        assert_eq!(run(&mut attract, still(), 200), [Beat::Demo]);
    }

    #[test]
    fn a_focus_change_or_enter_held_starts_the_wait_again() {
        let mut attract = Attract::default();
        run(&mut attract, still(), IDLE_FRAMES - 100);
        let moved = Frame {
            focus: (0, 1),
            ..still()
        };
        assert_eq!(run(&mut attract, moved, IDLE_FRAMES - 100), []);
        attract.frame(&Frame {
            hands: Hands::Activating,
            ..moved
        });
        assert_eq!(run(&mut attract, moved, IDLE_FRAMES - 100), []);
        assert_eq!(run(&mut attract, moved, 200), [Beat::Demo]);
    }

    #[test]
    fn other_menus_do_not_count() {
        let mut attract = Attract::default();
        let elsewhere = Frame {
            on_main_menu: false,
            ..still()
        };
        assert_eq!(run(&mut attract, elsewhere, 3 * IDLE_FRAMES), []);
    }

    /// After the demo: the credits, the records a page every 8 s, then the demo again, each after
    /// two minutes on the main menu.
    #[test]
    fn the_cycle_after_the_demo() {
        let mut attract = Attract::default();
        run(&mut attract, still(), IDLE_FRAMES);
        attract.back();

        assert_eq!(run(&mut attract, still(), IDLE_FRAMES), [Beat::Credits]);
        assert_eq!(run(&mut attract, still(), IDLE_FRAMES), [Beat::OpenRecords]);
        // 32 tracks: six pages, five turns, then back.
        let records = Frame {
            on_main_menu: false,
            focus: (35, NEXT_PAGE),
            ..still()
        };
        let mut tour = Vec::new();
        for _ in 0..6 {
            tour.extend(run(&mut attract, records, PAGE_FRAMES));
        }
        assert_eq!(
            tour,
            [
                Beat::TurnPage,
                Beat::TurnPage,
                Beat::TurnPage,
                Beat::TurnPage,
                Beat::TurnPage,
                Beat::EndTour
            ]
        );
        assert_eq!(
            run(&mut attract, still(), IDLE_FRAMES),
            [Beat::Rest, Beat::Demo]
        );
    }

    #[test]
    fn a_key_ends_the_tour_once_let_go() {
        let mut attract = Attract {
            step: Step::Credits,
            idle: IDLE_LIMIT + 1,
            last_focus: Some(still().focus),
            ..Attract::default()
        };
        assert_eq!(attract.frame(&still()), Some(Beat::OpenRecords));
        let down = Frame {
            hands: Hands::Down,
            ..still()
        };
        assert_eq!(attract.frame(&down), None);
        assert_eq!(attract.frame(&down), None);
        assert_eq!(attract.frame(&still()), Some(Beat::EndTour));
    }

    /// The front end left alone: the demo, then the credits and the records pages, back on the
    /// main menu between them.
    #[test]
    fn the_front_end_runs_the_cycle() {
        let Some(mut fe) = crate::navigation::tests::front_end() else {
            return;
        };
        let idle = MenuInput {
            elapsed_ms: FRAME_MS,
            ..MenuInput::default()
        };
        let wait = |fe: &mut FrontEnd, frames: u32| (0..frames).find_map(|_| fe.update(&idle));

        let Some(Outcome::Demo(demo)) = wait(&mut fe, IDLE_FRAMES) else {
            panic!("no demo");
        };
        assert!(demo.track < fe.catalog.tracks.len());
        fe.after_demo();
        assert_eq!(fe.menu_id(), MenuId::Main);

        assert_eq!(wait(&mut fe, IDLE_FRAMES), None);
        assert_eq!(fe.take_showing(), Some(Showing::Credits));

        assert_eq!(wait(&mut fe, IDLE_FRAMES), None);
        assert_eq!(fe.menu_id(), MenuId::Records);
        assert!(fe.records_wanted().is_some());
        // 20 tracks: pages from 6, 12 and 18, then the main menu.
        for _ in 0..3 {
            assert_eq!(wait(&mut fe, PAGE_FRAMES), None);
            assert_eq!(fe.menu_id(), MenuId::Records);
            assert!(fe.records_wanted().is_some());
        }
        assert_eq!(wait(&mut fe, PAGE_FRAMES), None);
        assert_eq!(fe.menu_id(), MenuId::Main);
    }
}
