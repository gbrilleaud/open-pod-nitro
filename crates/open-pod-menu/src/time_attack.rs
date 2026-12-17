// SPDX-License-Identifier: GPL-3.0-or-later
//! Time Attack's menu (18, "Choix du type de time attack"): the kind of run, then the cars.
//!
//! ```text
//! race mode ─ Time Attack ─ tracks ─ OK ─ Time Attack menu ─ GO ─ cars ─ race
//! ```

use open_pod_formats::menu::OptionKind;
use open_pod_physics::RunKind;

use crate::attack_results;
use crate::choice::Outcome;
use crate::front_end::FrontEnd;
use crate::function::Function;
use crate::handlers::Flow;
use crate::menu_id::MenuId;
use crate::results::{self, Page};
use open_pod_formats::menu::OptionState;
use open_pod_frame::{SpriteDraw, SpriteMirror};

/// The functions of this module.
pub(crate) const FUNCTIONS: [Function; 20] = [
    Function::InitGhostResults,
    Function::GhostLoad,
    Function::GhostExport,
    Function::GhostResultsLap,
    Function::GhostResultsOk,
    Function::GhostResultsContinue,
    Function::TimeAttackFree,
    Function::TimeAttackThreeLaps,
    Function::TimeAttackGhost,
    Function::GhostMode,
    Function::ChooseGhost,
    Function::TimeAttackMenu,
    Function::TimeAttackBack,
    Function::OpenTimeAttack,
    Function::TimeAttackGo,
    Function::InitFreeResults,
    Function::InitThreeLapsResults,
    Function::FreeResultsOk,
    Function::ThreeLapsResultsOk,
    Function::ThreeLapsResultsContinue,
];

/// Their page variables, OK's poly variables: 0, 10, 100.
pub(crate) const FREE_PAGE_VARIABLE: usize = 37;
pub(crate) const THREE_LAPS_PAGE_VARIABLE: usize = 38;
pub(crate) const GHOST_PAGE_VARIABLE: usize = 36;
/// The ghost results' lap buttons and Continue, shown on page 0 only.
const GHOST_PAGE_BUTTONS: std::ops::RangeInclusive<usize> = 1..=4;
/// The ghost results' lap buttons (options 1–3), each pressed or not by its poly variable.
const GHOST_LAP_BUTTONS: std::ops::RangeInclusive<usize> = 1..=3;
const GHOST_LAP_VARIABLES: [usize; 3] = [39, 40, 41];
/// The ghost results' statistics picture.
const GHOST_STATISTICS_PICTURE: i32 = 10;
pub(crate) const RECORDS_PAGE: i32 = 10;
pub(crate) const ALL_TIME_PAGE: i32 = 100;
/// Free practice's statistics picture, the screen file's second: pages 10 and 100 stand on it, page
/// 0 on the grid.
const FREE_STATISTICS_PICTURE: i32 = 3;

/// Menu 18's GO.
pub(crate) const GO_OPTION: usize = options::GO;

/// Menu 18's options.
mod options {
    pub(super) const RECORDS: usize = 3;
    pub(super) const TRACK: usize = 4;
    pub(super) const GO: usize = 8;
    pub(super) const BACK: usize = 9;
    /// The Top 5's lines (`ghost_menu`).
    pub(super) const LINES: std::ops::Range<usize> = 20..30;
    /// Two players, for three laps and for ghosts.
    pub(super) const TWO_PLAYERS: [usize; 2] = [30, 31];
}

/// What the menus lead to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GameMode {
    SingleRace,
    /// With the kind of run chosen, if any.
    TimeAttack(Option<AttackRun>),
    /// A championship, of any kind (`championship::ChampionshipKind`).
    Championship,
}

/// A kind of run of the menu, a radio button each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AttackRun {
    ThreeLaps,
    Free,
    /// Three laps against ghosts.
    Ghosts,
}

impl AttackRun {
    /// Its button.
    fn option(self) -> usize {
        match self {
            Self::ThreeLaps => 0,
            Self::Free => 1,
            Self::Ghosts => 2,
        }
    }

    /// Its button's pictures, raised and chosen.
    fn pictures(self) -> ([i32; 2], [i32; 2]) {
        match self {
            Self::ThreeLaps => ([185, 186], [187; 2]),
            Self::Free => ([188, 189], [190; 2]),
            Self::Ghosts => ([191, 192], [193; 2]),
        }
    }

    /// The race's kind and laps.
    pub(crate) fn race(self) -> (RunKind, u8) {
        match self {
            Self::ThreeLaps | Self::Ghosts => (RunKind::TimeAttack, 3),
            Self::Free => (RunKind::FreePractice, 1),
        }
    }
}

impl FrontEnd {
    /// Time Attack's functions; `None` for others.
    pub(crate) fn run_time_attack(&mut self, function: Function) -> Option<Flow> {
        match function {
            Function::TimeAttackMenu => {
                // On to the tracks, as a single race goes.
                self.start_time_attack();
                return Some(Flow::Continue);
            }
            Function::OpenTimeAttack => {
                self.init_time_attack();
                return Some(Flow::Continue);
            }
            Function::TimeAttackThreeLaps => self.choose_run(AttackRun::ThreeLaps),
            Function::TimeAttackFree => self.choose_run(AttackRun::Free),
            Function::TimeAttackGhost => self.choose_run(AttackRun::Ghosts),
            Function::GhostMode => self.switch_ghost_view(),
            Function::ChooseGhost => self.toggle_rank(),
            Function::GhostLoad => self.import_ghosts(),
            Function::GhostExport => self.export_ghosts(),
            Function::TimeAttackGo => {
                self.settle_ghosts();
                self.first_turn();
                self.menu_mut(MenuId::Cars).previous = MenuId::TimeAttack.id();
                self.enter(MenuId::Cars);
            }
            Function::TimeAttackBack => self.back(),
            Function::InitFreeResults => {
                let page = &mut self.poly[FREE_PAGE_VARIABLE];
                *page = if *page == ALL_TIME_PAGE {
                    RECORDS_PAGE
                } else {
                    0
                };
                return Some(Flow::Continue);
            }
            Function::InitThreeLapsResults => {
                // Back on page 0's menu, a page back.
                if self.menu_id() == MenuId::ThreeLapsResults {
                    let page = &mut self.poly[THREE_LAPS_PAGE_VARIABLE];
                    *page = match *page {
                        RECORDS_PAGE => 0,
                        ALL_TIME_PAGE => RECORDS_PAGE,
                        other => other,
                    };
                }
                return Some(Flow::Continue);
            }
            Function::FreeResultsOk => self.turn_free_results(),
            Function::InitGhostResults => {
                // Page 0 with its buttons; from page 100 back to 10.
                let page = &mut self.poly[GHOST_PAGE_VARIABLE];
                if *page == ALL_TIME_PAGE {
                    *page = RECORDS_PAGE;
                } else {
                    *page = 0;
                    for option in GHOST_PAGE_BUTTONS {
                        self.set_state(option, OptionState::Selectable);
                    }
                    self.choose_ghost_results_lap(1);
                }
                return Some(Flow::Continue);
            }
            // The lap of the button pressed heads page 0.
            Function::GhostResultsLap => {
                if GHOST_LAP_BUTTONS.contains(&self.focus) {
                    self.choose_ghost_results_lap(self.focus);
                }
            }
            Function::GhostResultsOk => self.turn_ghost_results(),
            Function::ThreeLapsResultsOk => return Some(self.turn_three_laps_results()),
            // Race again at once (menu mode 1); with two players the turn passes.
            Function::ThreeLapsResultsContinue | Function::GhostResultsContinue => {
                if function == Function::ThreeLapsResultsContinue {
                    self.pass_turn();
                } else {
                    self.ghost_turn();
                }
                return Some(Flow::Outcome(Outcome::Race(Box::new(self.race_choice()))));
            }
            _ => return None,
        }
        Some(Flow::Handled)
    }

    /// The lap heading the ghost page, its button pressed and the others raised.
    fn choose_ghost_results_lap(&mut self, lap: usize) {
        self.ghost_results_lap = lap;
        for (k, &variable) in GHOST_LAP_VARIABLES.iter().enumerate() {
            self.poly[variable] = i32::from(k + 1 == lap);
        }
    }

    /// The `LAP n` digits over page 0's rows, the chosen lap's first.
    pub(crate) fn ghost_lap_digits(&self, menu: MenuId) -> Vec<SpriteDraw> {
        if menu != MenuId::GhostResults || self.poly[GHOST_PAGE_VARIABLE] != 0 {
            return Vec::new();
        }
        attack_results::lap_order(self.ghost_results_lap)
            .iter()
            .zip(attack_results::LAP_DIGIT_PLACES)
            .map(|(&lap, (x, y))| SpriteDraw {
                id: attack_results::LAP_DIGITS[lap - 1],
                x,
                y,
                mirror: SpriteMirror::None,
                part: None,
                size: None,
            })
            .collect()
    }

    /// `FC_TAFREE_OK`: pages 0, 10, 100, then the main menu.
    fn turn_free_results(&mut self) {
        let page = &mut self.poly[FREE_PAGE_VARIABLE];
        match *page {
            0 => *page = RECORDS_PAGE,
            RECORDS_PAGE => *page = ALL_TIME_PAGE,
            _ => {
                *page = 0;
                self.enter(MenuId::Main);
            }
        }
    }

    /// `FC_GHOST_OK`: page 0's buttons go for page 10, then 100, then Time Attack's menu.
    fn turn_ghost_results(&mut self) {
        match self.poly[GHOST_PAGE_VARIABLE] {
            0 => {
                for option in GHOST_PAGE_BUTTONS {
                    self.set_state(option, OptionState::Hidden);
                }
                self.poly[GHOST_PAGE_VARIABLE] = RECORDS_PAGE;
            }
            RECORDS_PAGE => self.poly[GHOST_PAGE_VARIABLE] = ALL_TIME_PAGE,
            _ => {
                self.poly[GHOST_PAGE_VARIABLE] = 0;
                self.restart_turns();
                self.enter(MenuId::TimeAttack);
            }
        }
    }

    /// `FC_TA3LAPS_OK`: from page 0 its sub-menu, 3, shows page 10; then 100; then Time Attack's
    /// menu for the next run.
    fn turn_three_laps_results(&mut self) -> Flow {
        let page = &mut self.poly[THREE_LAPS_PAGE_VARIABLE];
        match *page {
            0 => {
                *page = RECORDS_PAGE;
                return Flow::Continue;
            }
            RECORDS_PAGE => *page = ALL_TIME_PAGE,
            _ => {
                *page = 0;
                self.enter(MenuId::TimeAttack);
            }
        }
        Flow::Handled
    }

    /// The page a Time Attack results menu shows, by its page variable.
    pub(crate) fn attack_page(&self, menu: MenuId) -> Option<Page> {
        let results = self.results.as_ref()?;
        let run = results.attack.as_ref()?;
        let track = &self.track_title();
        let fonts = &self.fonts;
        let texts = &self.result_texts;
        let page = match menu {
            MenuId::ThreeLapsResults | MenuId::ThreeLapsMore => {
                match self.poly[THREE_LAPS_PAGE_VARIABLE] {
                    0 => attack_results::three_laps(fonts, track, &results.player, run),
                    RECORDS_PAGE => attack_results::records(fonts, texts, track, run),
                    _ => results::records(fonts, texts, track, results),
                }
            }
            MenuId::GhostResults => match self.poly[GHOST_PAGE_VARIABLE] {
                0 => attack_results::ghost(fonts, &results.player, run, self.ghost_results_lap),
                RECORDS_PAGE => attack_results::records(fonts, texts, track, run),
                _ => results::records(fonts, texts, track, results),
            },
            MenuId::FreeResults => match self.poly[FREE_PAGE_VARIABLE] {
                0 => attack_results::free(fonts, track, &results.player, run),
                RECORDS_PAGE => attack_results::records(fonts, texts, track, run),
                _ => attack_results::best_laps(fonts, texts, track, run),
            },
            _ => return None,
        };
        Some(page)
    }

    /// The background a results page puts in place of its menu's, if any.
    pub(crate) fn results_background(&self, menu: MenuId) -> Option<i32> {
        match menu {
            MenuId::FreeResults => {
                (self.poly[FREE_PAGE_VARIABLE] != 0).then_some(FREE_STATISTICS_PICTURE)
            }
            MenuId::GhostResults => {
                (self.poly[GHOST_PAGE_VARIABLE] != 0).then_some(GHOST_STATISTICS_PICTURE)
            }
            _ => None,
        }
    }

    /// The results menu of the run just ended.
    pub(crate) fn results_menu(&self) -> Option<MenuId> {
        match self.mode {
            GameMode::TimeAttack(Some(AttackRun::ThreeLaps)) => Some(MenuId::ThreeLapsResults),
            GameMode::TimeAttack(Some(AttackRun::Free)) => Some(MenuId::FreeResults),
            GameMode::TimeAttack(Some(AttackRun::Ghosts)) => Some(MenuId::GhostResults),
            GameMode::SingleRace | GameMode::TimeAttack(None) | GameMode::Championship => None,
        }
    }

    /// `CHOIX_MENU_TIME_ATTACK`, also on the tracks' OK: no kind of run, no ghost list; GO waits
    /// for a kind.
    pub(crate) fn start_time_attack(&mut self) {
        self.drop_run();
        self.mode = GameMode::TimeAttack(None);
        self.one_player();
        let menu = self.menu_mut(MenuId::TimeAttack);
        let mut set = |option: usize, state: OptionState| menu.options[option].state = state;
        // The original's states: 2 for the buttons.
        set(options::TRACK, OptionState::Shown);
        set(options::RECORDS, OptionState::Checked);
        set(options::BACK, OptionState::Checked);
        set(options::GO, OptionState::Hidden);
        for option in options::LINES {
            menu.options[option].label.text.clear();
        }
        self.forget_ghosts();
    }

    /// `INSTALLE_CHOIX_TIME_ATTACK`: the track's name; before a kind with a two-player box, no
    /// boxes. The game hides them in ghost view 0, which GO leaves for good *(port: by the kind, so
    /// three laps keep their box before GO too)*.
    fn init_time_attack(&mut self) {
        let name = self.track_title();
        self.option_mut(options::TRACK).label.text = name;
        if !matches!(
            self.mode,
            GameMode::TimeAttack(Some(AttackRun::ThreeLaps | AttackRun::Ghosts))
        ) {
            for option in options::TWO_PLAYERS {
                self.set_state(option, OptionState::Hidden);
            }
        }
        self.refresh_ghosts();
    }

    /// One of the kinds: its button chosen, GO shown and focused.
    fn choose_run(&mut self, run: AttackRun) {
        self.drop_run();
        self.mode = GameMode::TimeAttack(Some(run));
        self.set_pictures(run.option(), run.pictures().1);
        match run {
            AttackRun::Ghosts => self.offer_ghosts(),
            AttackRun::ThreeLaps | AttackRun::Free => self.withdraw_ghosts(),
        }
        self.set_state(options::GO, OptionState::Checked);
        self.focus_on(options::GO);
        self.offer_two_players(run);
    }

    /// The kind's two-player box, both unticked: three laps box 30, ghosts box 31, free practice
    /// none.
    fn offer_two_players(&mut self, run: AttackRun) {
        let [three_laps, ghosts] = options::TWO_PLAYERS;
        let shown = match run {
            AttackRun::ThreeLaps => Some(three_laps),
            AttackRun::Ghosts => Some(ghosts),
            AttackRun::Free => None,
        };
        for option in options::TWO_PLAYERS {
            let state = if shown == Some(option) {
                OptionState::Selectable
            } else {
                OptionState::Hidden
            };
            self.set_state(option, state);
            if let OptionKind::CheckBox { checked, .. } = &mut self.option_mut(option).kind {
                *checked = false;
            }
        }
        self.one_player();
    }

    /// The chosen kind's button raised again.
    fn drop_run(&mut self) {
        if let GameMode::TimeAttack(Some(run)) = self.mode {
            let raised = run.pictures().0;
            let option = &mut self.menu_mut(MenuId::TimeAttack).options[run.option()];
            if let OptionKind::Image { images } = &mut option.kind {
                images[1..].copy_from_slice(&raised);
            }
        }
    }

    fn set_pictures(&mut self, option: usize, pictures: [i32; 2]) {
        if let OptionKind::Image { images } = &mut self.option_mut(option).kind {
            images[1..].copy_from_slice(&pictures);
        }
    }
}
