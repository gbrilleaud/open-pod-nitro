// SPDX-License-Identifier: GPL-3.0-or-later
//! Multi Player's connection screen (menu 53): split screen, the LAN and its port, the internet.
//! *Port:* on the graphics screen's bare plate, titled, without LINK, MODEM and GAME SERVICE;
//! SPLIT, NETWORK, INTERNET centred (see [`layout`]).
//!
//! ```text
//! main ─ Multi Player ─ 53: Split ──── OK ─▶ 51 lobby ─ Continue ─▶ cars ─▶ race / championship
//!                           Network [port] ─┬ OK ─▶ 54 sessions ─▶ 51 (host or client)
//!                           Internet ───────┘
//! ```

use open_pod_formats::menu::OptionKind;
use open_pod_options::Views;

use crate::edit::{self, Edit, Ending, Filter, Purpose};
use crate::front_end::FrontEnd;
use crate::function::Function;
use crate::handlers::Flow;
use crate::menu_id::MenuId;
use crate::sessions::Transport;
use open_pod_formats::menu::OptionState;
use open_pod_frame::{SpriteDraw, TextDraw};

/// The LAN ports one may type: unprivileged, with a next for the host.
pub(crate) const LAN_PORTS: std::ops::RangeInclusive<u16> = 1024..=65534;
/// The port box's digits (the original's holds 4).
const PORT_DIGITS: i32 = 5;

/// The functions of this module.
pub(crate) const FUNCTIONS: [Function; 7] = [
    Function::SplitScreenToggle,
    Function::NetworkToggle,
    Function::InternetToggle,
    Function::ChangePort,
    Function::InitConnection,
    Function::ConnectionBack,
    Function::ConnectionOk,
];

/// The connections' poly variables: split, link, modem, network, internet.
const CONNECTION_VARIABLES: std::ops::Range<usize> = 28..33;
const SPLIT_VARIABLE: usize = 28;
const NETWORK_VARIABLE: usize = 31;
const INTERNET_VARIABLE: usize = 32;
const ON: i32 = 1;

/// The screen's options.
mod options {
    /// OK: selectable once a connection is chosen.
    pub(super) const OK: usize = 27;
    /// The LAN's port (the original's IPX socket number box).
    pub(super) const PORT: usize = 14;
    /// *Port:* LINK, MODEM, the link's ports, the calls, the numbers, the addresses, the phone
    /// book, the covers and GAME SERVICE (Gold's only); the original disables some and hides the
    /// rest.
    pub(super) const HIDDEN: [std::ops::RangeInclusive<usize>; 3] = [1..=2, 6..=13, 15..=44];
    /// SPLIT, NETWORK, INTERNET, from the top.
    pub(super) const BUTTONS: [usize; 3] = [0, 3, 4];
    /// CANCEL.
    pub(super) const CANCEL: usize = 5;
}

/// *Port:* the screen's own background has every connection painted on, the inert ones too;
/// it is drawn on the graphics screen's bare plate instead, with the buttons' own images,
/// the controls screen's BACK and OK, and Options' volume box as the port's field.
mod layout {
    use open_pod_formats::menu::Frame;

    use crate::graphics::Slices;
    use open_pod_frame::{Part, SpriteDraw};

    /// SPLIT, NETWORK, INTERNET: their images' size, a step apart, centred on the screen.
    const BUTTON: (i32, i32) = (100, 33);
    const STEP: i32 = 50;
    /// As OK's right inset.
    const LEFT: i32 = crate::graphics::OK_INSET;
    const MIDDLE: i32 = 240;
    /// The three buttons' height, from SPLIT's top to INTERNET's bottom.
    const HEIGHT: i32 = BUTTON.1 + 2 * STEP;

    /// The `k`th button's frame, from the top.
    pub(super) const fn button(k: i32) -> Frame {
        let top = MIDDLE - HEIGHT / 2 + k * STEP;
        Frame {
            top,
            bottom: top + BUTTON.1,
            left: LEFT,
            right: LEFT + BUTTON.0,
        }
    }

    /// Options' volume box (a text entry field) on its screen, frame included; its middle
    /// stretched to hold the port's 5 digits.
    const FIELD: Slices = Slices {
        part: Part {
            x: 293,
            y: 146,
            width: 83,
            height: 40,
        },
        end: 12,
        strip: 40,
    };
    /// The field beside NETWORK, centred on its row.
    const FIELD_FRAME: Frame = {
        let network = button(1);
        let top = i32::midpoint(network.top, network.bottom) - FIELD.part.height / 2;
        Frame {
            top,
            bottom: top + FIELD.part.height,
            left: network.right + 10,
            right: network.right + 120,
        }
    };
    /// The port's text inside the field, as the volume's is inside its box.
    pub(super) const PORT: Frame = Frame {
        top: FIELD_FRAME.top + 6,
        bottom: FIELD_FRAME.bottom - 5,
        left: FIELD_FRAME.left + 4,
        right: FIELD_FRAME.right - 7,
    };

    /// The port's field.
    pub(super) fn field() -> [SpriteDraw; 3] {
        crate::graphics::sliced(crate::graphics::OPTIONS_IMAGE, &FIELD, &FIELD_FRAME)
    }
}

/// Lays the screen out on the bare plate (see [`layout`]).
pub(crate) fn install(front_end: &mut FrontEnd) {
    use crate::graphics::{BACK_FRAME, BORROWED_BACK, BORROWED_OK, OK_FRAME, PLATE};

    let menu = front_end.menu_mut(MenuId::Connection);
    menu.background = PLATE;
    for (k, option) in (0..).zip(options::BUTTONS) {
        menu.options[option].frame = layout::button(k);
    }
    let port = &mut menu.options[options::PORT];
    port.frame = layout::PORT;
    if let OptionKind::EditBox(edit) = &mut port.kind {
        edit.length = PORT_DIGITS;
    }
    for (option, frame, [shown, pressed]) in [
        (options::CANCEL, BACK_FRAME, BORROWED_BACK),
        (options::OK, OK_FRAME, BORROWED_OK),
    ] {
        menu.options[option].frame = frame;
        menu.options[option].kind = OptionKind::Image {
            images: [shown, shown, pressed],
        };
    }
}

/// The focus border of BACK and OK, as on the graphics screen.
pub(crate) fn border(menu: MenuId, option: usize) -> Option<crate::focus::Border> {
    (menu == MenuId::Connection && [options::CANCEL, options::OK].contains(&option)).then(|| {
        crate::focus::Border::new(crate::focus::Style::Pulse, crate::graphics::BACK_OK_BORDER)
    })
}

impl FrontEnd {
    pub(crate) fn run_multi_player(&mut self, function: Function) -> Option<Flow> {
        match function {
            Function::InitConnection => self.init_connection(),
            Function::SplitScreenToggle => self.toggle_split(),
            Function::NetworkToggle => self.toggle_transport(Transport::Lan),
            Function::InternetToggle => self.toggle_transport(Transport::Internet),
            Function::ChangePort => self.type_port(),
            Function::ConnectionBack => self.back(),
            Function::ConnectionOk => self.connect(),
            // One Player: one human; its menu opens as usual.
            Function::OnePlayer => {
                self.views = Views::Single;
                self.more_players = 0;
                self.duel = crate::lobby::Duel::Off;
                return Some(Flow::Continue);
            }
            _ => return None,
        }
        Some(Flow::Handled)
    }

    /// `INIT_MENU_53`: one human, no connection, OK off.
    fn init_connection(&mut self) {
        self.views = Views::Single;
        self.net.transport = Transport::None;
        for variable in CONNECTION_VARIABLES {
            self.poly[variable] = 0;
        }
        let count = self.menu_mut(MenuId::Connection).options.len();
        for option in options::HIDDEN.into_iter().flatten().filter(|&k| k < count) {
            self.set_state(option, OptionState::Hidden);
        }
        for option in &mut self.menu_mut(MenuId::Connection).options {
            if let OptionKind::CheckBox { checked, .. } = &mut option.kind {
                *checked = false;
            }
        }
        self.show_connection();
    }

    /// `MJ_SPLIT_ONOFF`: two humans on one screen, or one. *Port:* without asking for a joystick:
    /// both players may drive with the keys. Open-Pod Nitro: pressed again, three then four,
    /// but in a session, whose machines have two at most.
    fn toggle_split(&mut self) {
        let most = if self.net.transport == Transport::None {
            crate::turns::PLAYERS - 2
        } else {
            0
        };
        (self.views, self.more_players) = match self.views {
            Views::Single => (Views::Split, 0),
            Views::Split if self.more_players < most => (Views::Split, self.more_players + 1),
            Views::Split => (Views::Single, 0),
        };
        self.show_connection();
    }

    /// `MJ_NETWORK_ONOFF` (125), `MJ_INTERNET_ONOFF` (126): the LAN or the internet, or neither.
    /// *Port:* one at a time; no socket number, the LAN's sessions found on a fixed port; no
    /// address typed, the internet's host given by a ticket.
    fn toggle_transport(&mut self, transport: Transport) {
        self.net.transport = if self.net.transport == transport {
            Transport::None
        } else {
            self.more_players = 0;
            transport
        };
        self.show_connection();
    }

    /// OK: selectable with Split or a network.
    fn show_connection(&mut self) {
        let split = self.views == Views::Split;
        let network = self.net.transport != Transport::None;
        self.poly[SPLIT_VARIABLE] = if split { ON } else { 0 };
        let on = |transport| {
            if self.net.transport == transport {
                ON
            } else {
                0
            }
        };
        self.poly[NETWORK_VARIABLE] = on(Transport::Lan);
        self.poly[INTERNET_VARIABLE] = on(Transport::Internet);
        let port = if self.net.transport == Transport::Lan {
            OptionState::Selectable
        } else {
            OptionState::Hidden
        };
        self.set_state(options::PORT, port);
        let lan_port = self.settings.lan_port.to_string();
        if let OptionKind::EditBox(edit) = &mut self.option_mut(options::PORT).kind {
            edit.text = lan_port;
        }
        let ok = if split || network {
            OptionState::Selectable
        } else {
            OptionState::Disabled
        };
        self.set_state(options::OK, ok);
    }

    /// `MJ_CHANGE_SOCKET_NUMBER`: digits over the port shown.
    fn type_port(&mut self) {
        let OptionKind::EditBox(edit) = &self.option(options::PORT).kind else {
            return;
        };
        let (text, length) = (edit.text.clone(), edit.length);
        self.start_typing(Edit::new(
            options::PORT,
            Purpose::LanPort,
            text.clone(),
            text,
            usize::try_from(length).unwrap_or(1),
            Filter::Digits,
        ));
    }

    /// A typed port is taken if in [`LAN_PORTS`].
    pub(crate) fn typed_port(&mut self, edit: &Edit, ending: Ending) {
        if ending == Ending::Kept
            && let Ok(port) = u16::try_from(edit::number(&edit.text))
            && LAN_PORTS.contains(&port)
        {
            self.settings.lan_port = port;
        }
        self.show_connection();
    }

    /// `MJ_VALIDE_MODECONNEXION`: with a network, its sessions; with split screen alone, the lobby
    /// as its host.
    fn connect(&mut self) {
        if self.net.transport != Transport::None {
            self.enter(MenuId::Sessions);
        } else if self.views == Views::Split {
            self.enter(MenuId::Lobby);
        }
    }

    /// *Port:* the title, the split screen's players, and the port's field while the port is shown (see [`layout`]).
    pub(crate) fn connection_extras(&self, menu: MenuId) -> (Vec<SpriteDraw>, Vec<TextDraw>) {
        if menu != MenuId::Connection {
            return (Vec::new(), Vec::new());
        }
        // The port box's field, while the box is in use.
        let field = match self.option(options::PORT).state {
            OptionState::Hidden | OptionState::Shown => Vec::new(),
            _ => layout::field().to_vec(),
        };
        let words = crate::graphics_texts::words(self.settings.language);
        let mut texts = self.heading(words.multi_player);
        // Open-Pod Nitro: how many share the screen, beside SPLIT.
        if self.views == Views::Split {
            let text = format!("{} {}", self.humans(), words.player[1]);
            let frame = layout::button(0);
            texts.push(self.caption_beside(text, &frame));
        }
        (field, texts)
    }

    /// The humans on the screen.
    pub(crate) fn humans(&self) -> usize {
        match self.views {
            Views::Single => 1,
            Views::Split => 2 + self.more_players,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::tests::front_end;

    /// The first release's connection screen lacks Gold's last option, GAME SERVICE.
    #[test]
    fn the_first_release_s_connection_screen_opens() {
        let Some(mut fe) = front_end() else { return };
        fe.menu_mut(MenuId::Connection).options.pop();
        fe.open(MenuId::Connection);
        assert_eq!(fe.option(options::OK).state, OptionState::Disabled);
    }

    /// Open-Pod Nitro: SPLIT goes from two players to four, then off; a network keeps two. Each
    /// of the four chooses a car, and the race has them all.
    #[test]
    fn four_players_choose_their_cars() {
        use crate::choice::Outcome;
        use crate::navigation::tests::click;
        const MULTI_PLAYER: usize = 1;
        const SPLIT: usize = options::BUTTONS[0];
        const NETWORK: usize = options::BUTTONS[1];

        let Some(mut fe) = front_end() else { return };
        click(&mut fe, MULTI_PLAYER);
        for humans in [2, 3, 4, 1, 2, 3] {
            click(&mut fe, SPLIT);
            assert_eq!(fe.humans(), humans);
        }
        click(&mut fe, NETWORK);
        assert_eq!(fe.humans(), 2);
        click(&mut fe, SPLIT);
        assert_eq!(fe.humans(), 1);
        click(&mut fe, NETWORK);
        for _ in 0..3 {
            click(&mut fe, SPLIT);
        }
        click(&mut fe, options::OK);
        assert_eq!(fe.menu_id(), MenuId::Lobby);

        fe.start_championship(
            crate::championship::ChampionshipKind::Simple,
            vec![crate::championship::ChampionshipTrack::forward(0)],
        );
        fe.enter(MenuId::Cars);
        let count = fe.catalog.cars.len();
        for player in 0..4 {
            assert_eq!(fe.turns.chooser.index(), player);
            fe.car = (player + 1) % count;
            let started = click(&mut fe, crate::handlers::cars::GO);
            assert_eq!(started.is_some(), player == 3);
            if let Some(Outcome::Race(choice)) = started {
                let others = choice.second.iter().chain(&choice.more);
                let cars: Vec<usize> = std::iter::once(choice.car)
                    .chain(others.map(|other| other.car))
                    .collect();
                assert_eq!(cars, [1, 2, 3, 4].map(|car| car % count));
            }
        }
    }
}
