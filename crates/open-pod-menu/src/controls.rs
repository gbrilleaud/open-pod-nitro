// SPDX-License-Identifier: GPL-3.0-or-later
//! The controls screen: menu 13 reworked. Options' Controls opens it at once; menu 11's device
//! choice is left out, its Player 1 / Player 2 images switch the player shown.
//!
//! ```text
//!  Accelerate … Turn right (0–3, 11, 12) ──▶ waits: `?` in its row until the game hands
//!                                             in a source (capture); Escape gives up,
//!                                             the race's keys, pad Back and Start refused
//!  rows 13–18: each action's source        image: pad (8) or keyboard (10)
//!  Player (19, added) ──▶ the other player
//!  BACK (6), Escape: changes dropped     OK (7): kept, for the game to save
//! ```

use open_pod_formats::menu::{Align, Frame, Label, Links, MenuOption, OptionKind};
use open_pod_input::{Action, Bindings, Player, Source};

use crate::control_texts::ControlTexts;
use crate::front_end::FrontEnd;
use crate::function::Function;
use crate::handlers::Flow;
use crate::menu_id::MenuId;
use open_pod_formats::menu::OptionState;

/// The options menu's Controls button, which opened menu 11.
const OPTIONS_CONTROLS: usize = 5;

/// The menu whose screen file holds the player images.
pub const PLAYER_IMAGE_MENU: i32 = 11;
/// Its player images (file id) as sprite ids clear of every screen's and preview's.
pub const PLAYER_IMAGES: [(i32, i32); 4] = [
    (PLAYER_1, IMAGES_BASE + PLAYER_1),
    (PLAYER_1_BRIGHT, IMAGES_BASE + PLAYER_1_BRIGHT),
    (PLAYER_2, IMAGES_BASE + PLAYER_2),
    (PLAYER_2_BRIGHT, IMAGES_BASE + PLAYER_2_BRIGHT),
];
const IMAGES_BASE: i32 = 4096;
/// Menu 11's checkbox images: dim, and bright as checked.
const PLAYER_1: i32 = 72;
const PLAYER_1_BRIGHT: i32 = 31;
const PLAYER_2: i32 = 73;
const PLAYER_2_BRIGHT: i32 = 32;

/// The functions run here.
pub(crate) const FUNCTIONS: [Function; 10] = [
    Function::ControlsPlayer,
    Function::InitControls,
    Function::ControlsSecondPlayerBack,
    Function::ControlsBack,
    Function::BindAccelerate,
    Function::BindBrake,
    Function::BindGearUp,
    Function::BindGearDown,
    Function::BindTurnLeft,
    Function::BindTurnRight,
];

/// Menu 13's options.
mod options {
    /// The action buttons, in `Action::ALL`'s order: the keyboard's Turn left / right
    /// (11, 12) in the joysticks' ports' place.
    pub(super) const ACTIONS: [usize; 6] = [0, 1, 2, 3, 11, 12];
    /// Joy 1, Joy 2.
    pub(super) const PORTS: [usize; 2] = [4, 5];
    pub(super) const BACK: usize = 6;
    pub(super) const PAD_IMAGE: usize = 8;
    pub(super) const WHEEL_IMAGE: usize = 9;
    pub(super) const KEYBOARD_IMAGE: usize = 10;
    /// Each action's source, in the actions' order.
    pub(super) const ROWS: [usize; 6] = [13, 14, 15, 16, 17, 18];
    /// Added: the player shown.
    pub(super) const PLAYER: usize = 19;
}

/// Where the player button stands: menu 11's image size, below Turn right.
const PLAYER_FRAME: Frame = Frame {
    top: 407,
    bottom: 454,
    left: 112,
    right: 231,
};
/// A row waiting for its source.
const WAITING: &str = "?";

/// The screen's state: the bindings being changed and whose.
#[derive(Clone, Debug)]
pub(crate) struct ControlsScreen {
    /// The bindings in use.
    pub(crate) bindings: Bindings,
    /// Changed on the screen, kept by OK.
    editing: Bindings,
    player: Player,
    /// The action waiting for its source.
    capturing: Option<Action>,
    /// Kept by OK, for the game to save.
    kept: Option<Bindings>,
    /// The rows' words.
    texts: ControlTexts,
}

impl Default for ControlsScreen {
    fn default() -> Self {
        Self {
            bindings: Bindings::default(),
            editing: Bindings::default(),
            player: Player::One,
            capturing: None,
            kept: None,
            texts: ControlTexts::default(),
        }
    }
}

/// Options' Controls opens menu 13, which gets the player button.
pub(crate) fn install(front_end: &mut FrontEnd) {
    if let OptionKind::SubMenuImage { menu, .. } =
        &mut front_end.menu_mut(MenuId::Options).options[OPTIONS_CONTROLS].kind
    {
        *menu = MenuId::Controls.id();
    }
    let screen = front_end.menu_mut(MenuId::Controls);
    let activate_sound = screen.options[options::ACTIONS[0]].activate_sound;
    screen.options.push(MenuOption {
        frame: PLAYER_FRAME,
        label: Label {
            text: String::new(),
            align: Align::Left,
            size: 0,
            font: 0,
        },
        activate_sound,
        links: Links {
            up: options::ACTIONS[5] as i16,
            down: options::ACTIONS[0] as i16,
            left: options::PLAYER as i16,
            right: options::BACK as i16,
        },
        activate: Function::ControlsPlayer.id(),
        repeats: false,
        state: OptionState::Selectable,
        kind: OptionKind::Image {
            images: player_images(Player::One),
        },
    });
}

/// The player button's images: bright, pressed dim.
const fn player_images(player: Player) -> [i32; 3] {
    let (dim, bright) = match player {
        // Open-Pod Nitro: the screen has players 1 and 2.
        Player::One | Player::Three => (PLAYER_1, PLAYER_1_BRIGHT),
        Player::Two | Player::Four => (PLAYER_2, PLAYER_2_BRIGHT),
    };
    [
        IMAGES_BASE + bright,
        IMAGES_BASE + bright,
        IMAGES_BASE + dim,
    ]
}

/// The action an action button's function binds.
const fn action(function: Function) -> Option<Action> {
    Some(match function {
        Function::BindAccelerate => Action::Accelerate,
        Function::BindBrake => Action::Brake,
        Function::BindGearUp => Action::GearUp,
        Function::BindGearDown => Action::GearDown,
        Function::BindTurnLeft => Action::TurnLeft,
        Function::BindTurnRight => Action::TurnRight,
        _ => return None,
    })
}

impl FrontEnd {
    /// The bindings the screen starts from.
    #[must_use]
    pub fn with_bindings(mut self, bindings: Bindings) -> Self {
        self.controls.bindings = bindings;
        self
    }

    /// The rows' words in the game's language.
    #[must_use]
    pub fn with_control_texts(mut self, texts: ControlTexts) -> Self {
        self.controls.texts = texts;
        self
    }

    /// An action waits for its source: the game looks for the next key, button or stick
    /// push and hands it to [`Self::capture`].
    #[must_use]
    pub fn capturing(&self) -> bool {
        self.controls.capturing.is_some()
    }

    /// The source for the waiting action; it leaves any other action, either player's. The
    /// race's own keys and a pad's Back and Start are refused: the action waits on.
    pub fn capture(&mut self, source: Source) {
        if source.is_reserved() {
            return;
        }
        let screen = &mut self.controls;
        if let Some(action) = screen.capturing.take() {
            screen.editing.bind(screen.player, action, source);
        }
        self.show_controls();
    }

    /// Escape while waiting: nothing bound.
    pub(crate) fn cancel_capture(&mut self) {
        self.controls.capturing = None;
        self.show_controls();
    }

    /// The bindings OK kept, once: the game saves them.
    pub fn take_bindings(&mut self) -> Option<Bindings> {
        self.controls.kept.take()
    }

    pub(crate) fn run_controls(&mut self, function: Function) -> Option<Flow> {
        if let Some(action) = action(function) {
            self.controls.capturing = Some(action);
            self.show_controls();
            return Some(Flow::Handled);
        }
        match function {
            Function::InitControls => self.init_controls(),
            Function::ControlsPlayer => {
                self.controls.player = match self.controls.player {
                    Player::One => Player::Two,
                    _ => Player::One,
                };
                self.show_controls();
            }
            Function::ControlsBack => {
                let screen = &mut self.controls;
                screen.bindings = screen.editing.clone();
                screen.kept = Some(screen.bindings.clone());
                self.back();
            }
            Function::ControlsSecondPlayerBack => self.back(),
            _ => return None,
        }
        Some(Flow::Handled)
    }

    /// The screen opens on player 1's bindings in use; the ports' buttons give way to the
    /// turns', the rows and images only show.
    fn init_controls(&mut self) {
        let screen = &mut self.controls;
        screen.editing = screen.bindings.clone();
        screen.player = Player::One;
        screen.capturing = None;
        for option in options::PORTS {
            self.set_state(option, OptionState::Hidden);
        }
        for option in options::ACTIONS {
            self.set_state(option, OptionState::Selectable);
        }
        for option in options::ROWS {
            self.set_state(option, OptionState::Shown);
        }
        // Around: Accelerate up to the player button, Back left to it.
        self.option_mut(options::ACTIONS[0]).links.up = options::PLAYER as i16;
        self.option_mut(options::ACTIONS[5]).links.down = options::PLAYER as i16;
        self.option_mut(options::BACK).links.left = options::PLAYER as i16;
        self.show_controls();
    }

    /// The rows, the player button and the device's image as the bindings stand.
    fn show_controls(&mut self) {
        let screen = &self.controls;
        let player = screen.player;
        let rows: Vec<String> = Action::ALL
            .iter()
            .map(|&action| {
                if screen.capturing == Some(action) {
                    WAITING.to_owned()
                } else {
                    screen.editing.source(player, action).map_or_else(
                        || screen.texts.unbound().to_owned(),
                        |source| screen.texts.name(source),
                    )
                }
            })
            .collect();
        let pad = Action::ALL.iter().any(|&action| {
            matches!(
                screen.editing.source(player, action),
                Some(Source::PadButton { .. } | Source::PadAxis { .. })
            )
        });

        for (option, text) in options::ROWS.into_iter().zip(rows) {
            self.option_mut(option).label.text = text;
        }
        self.option_mut(options::PLAYER).kind = OptionKind::Image {
            images: player_images(player),
        };
        let (shown, hidden) = if pad {
            (options::PAD_IMAGE, options::KEYBOARD_IMAGE)
        } else {
            (options::KEYBOARD_IMAGE, options::PAD_IMAGE)
        };
        self.set_state(shown, OptionState::Shown);
        self.set_state(hidden, OptionState::Hidden);
        self.set_state(options::WHEEL_IMAGE, OptionState::Hidden);
    }
}
