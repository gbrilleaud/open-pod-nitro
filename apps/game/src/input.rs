// SPDX-License-Identifier: GPL-3.0-or-later
use open_pod_data::{AssetSource, GameData, Language};
use open_pod_input::{Action, Bindings, Pad, PadButton, Player, Source};
use open_pod_math::Fixed;
use raylib::prelude::*;

use crate::human::Driving;
use crate::pads::{Devices, Pads};

/// Each player's next-camera key: F2 view 1, Insert view 2; players 3 and 4 have their pad's.
const CAMERA_KEYS: [Option<KeyboardKey>; Player::ALL.len()] = [
    Some(KeyboardKey::KEY_F2),
    Some(KeyboardKey::KEY_INSERT),
    None,
    None,
];
/// Each player's back-on-the-track key: the port's own; the others have none, the stuck watchdog puts
/// the car back, as the original's for everyone.
const RESPAWN_KEYS: [Option<KeyboardKey>; Player::ALL.len()] =
    [Some(KeyboardKey::KEY_BACKSPACE), None, None, None];

/// A camera key's move per tick: the original's 0.1 a frame as at 30 frames a second *(port: a
/// rate; the original's follows the frame rate)*.
const NUDGE_STEP: Fixed = Fixed::from_raw(6553 / 2);

/// The view keys with Ctrl, read by key position as the original's `DirectInput` codes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ViewKeys {
    /// Ctrl+E pressed: the first view watches the next racer.
    pub(crate) watch_first: bool,
    /// Ctrl+R pressed: the second view watches the next racer.
    pub(crate) watch_second: bool,
    /// Ctrl+F / V and Ctrl+G / B held: the lone camera's distance and height per tick.
    pub(crate) nudge: (Fixed, Fixed),
    /// Ctrl and the restart key held.
    pub(crate) restart: bool,
}

/// The move per tick of a pair of keys: a step up with `more`, down with `less`, none with
/// both or neither.
fn step(more: KeyboardKey, less: KeyboardKey, held: impl Fn(KeyboardKey) -> bool) -> Fixed {
    match (held(more), held(less)) {
        (true, false) => NUDGE_STEP,
        (false, true) => -NUDGE_STEP,
        _ => Fixed::ZERO,
    }
}

/// The restart key: the layout's Y, German's where English has Z.
fn restart_key(language: Language) -> KeyboardKey {
    match language {
        Language::German => KeyboardKey::KEY_Z,
        _ => KeyboardKey::KEY_Y,
    }
}

/// Reads the view keys; none without Ctrl.
pub(crate) fn view_keys(rl: &RaylibHandle, language: Language) -> ViewKeys {
    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    if !ctrl {
        return ViewKeys::default();
    }
    let held = |key| rl.is_key_down(key);
    ViewKeys {
        watch_first: rl.is_key_pressed(KeyboardKey::KEY_E),
        watch_second: rl.is_key_pressed(KeyboardKey::KEY_R),
        // V back, F forward; G up, B down.
        nudge: (
            step(KeyboardKey::KEY_V, KeyboardKey::KEY_F, held),
            step(KeyboardKey::KEY_G, KeyboardKey::KEY_B, held),
        ),
        restart: held(restart_key(language)),
    }
}

/// What a player does this frame.
pub(crate) struct Controls {
    /// The car's controls.
    pub(crate) driving: Driving,
    /// Next camera: the player's key, a pad's Back or Y.
    pub(crate) next_camera: bool,
    /// Back on the track.
    pub(crate) respawn: bool,
}

/// Reads the first `humans` players' bound keys and pads, and the race's own keys. `nitro`: the
/// pad button that fires the nitro in this race.
pub(crate) fn poll(
    rl: &RaylibHandle,
    pads: &Pads,
    bindings: &Bindings,
    humans: usize,
    nitro: Option<PadButton>,
) -> Vec<Controls> {
    let devices = Devices { rl, pads };
    let cameras = camera_pads(|button| pads.pads_pressed(button), bindings, nitro);
    Player::ALL
        .into_iter()
        .zip(CAMERA_KEYS.into_iter().zip(RESPAWN_KEYS))
        .take(humans)
        .map(|(player, (camera, respawn))| {
            let command = bindings.command(player, &devices);
            Controls {
                driving: Driving {
                    held: command.held,
                    presses: command.presses,
                    analog: command.analog,
                },
                next_camera: camera.is_some_and(|key| rl.is_key_pressed(key))
                    || changes_camera(player, &cameras, bindings),
                respawn: respawn.is_some_and(|key| rl.is_key_pressed(key)),
            }
        })
        .collect()
}

/// The pads that ask for the next camera this frame, from those a button went down on (`pressed`):
/// Back, and Open-Pod Nitro's Y, unless it drives on that pad or fires the nitro.
fn camera_pads(
    pressed: impl Fn(PadButton) -> Vec<Pad>,
    bindings: &Bindings,
    nitro: Option<PadButton>,
) -> Vec<Pad> {
    let mut pads = pressed(PadButton::Back);
    if nitro != Some(PadButton::Y) {
        let ys = pressed(PadButton::Y).into_iter();
        pads.extend(ys.filter(|&pad| !pad_button_drives(pad, PadButton::Y, bindings)));
    }
    pads
}

/// Open-Pod Nitro: whether a player bound a pad's button to a driving action.
pub(crate) fn pad_button_drives(pad: Pad, button: PadButton, bindings: &Bindings) -> bool {
    let source = Some(Source::PadButton { pad, button });
    Player::ALL.into_iter().any(|player| {
        (Action::ALL.into_iter()).any(|action| bindings.source(player, action) == source)
    })
}

/// Whether one of these pads changes a player's camera: a pad they drive with. A pad nobody
/// drives with is player 1's.
fn changes_camera(player: Player, pads: &[Pad], bindings: &Bindings) -> bool {
    pads.iter()
        .any(|&pad| bindings.player_of_pad(pad).unwrap_or(Player::One) == player)
}

/// The players' controls: the save folder's file, else the defaults.
pub(crate) fn load_bindings<S: AssetSource>(data: &GameData<S>) -> Bindings {
    let text = match data.load_controls() {
        Ok(Some(text)) => text,
        Ok(None) => return Bindings::default(),
        Err(error) => {
            log::warn!("{error}; the default controls apply");
            return Bindings::default();
        }
    };
    Bindings::from_toml(&text).unwrap_or_else(|error| {
        log::warn!("controls.toml: {error}; the default controls apply");
        Bindings::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAD: Pad = Pad {
        uuid: [7; 16],
        number: 1,
    };

    /// Back changes the camera of the pad's player; on a pad nobody drives with, player 1's.
    #[test]
    fn a_pads_back_changes_its_players_camera() {
        let mut bindings = Bindings::default();
        let cameras = |bindings: &Bindings| {
            [Player::One, Player::Two].map(|player| changes_camera(player, &[PAD], bindings))
        };
        assert_eq!(cameras(&bindings), [true, false]);

        let button = PadButton::A;
        bindings.bind(
            Player::Two,
            Action::Brake,
            Source::PadButton { pad: PAD, button },
        );
        assert_eq!(cameras(&bindings), [false, true]);

        assert!(!changes_camera(Player::One, &[], &bindings));
    }

    /// The camera changes of `player` over frames, each the buttons that went down in it.
    fn changes(
        player: Player,
        frames: &[&[(Pad, PadButton)]],
        bindings: &Bindings,
        nitro: Option<PadButton>,
    ) -> Vec<bool> {
        (frames.iter())
            .map(|frame| {
                let pressed = |wanted| {
                    (frame.iter().filter(|(_, button)| *button == wanted))
                        .map(|&(pad, _)| pad)
                        .collect()
                };
                changes_camera(player, &camera_pads(pressed, bindings, nitro), bindings)
            })
            .collect()
    }

    /// Y changes the camera once as it goes down, not again while held; Back still does.
    #[test]
    fn a_pads_y_changes_the_camera_once_a_press() {
        let bindings = Bindings::default();
        let nitro = Some(PadButton::B);
        let down: &[(Pad, PadButton)] = &[(PAD, PadButton::Y)];
        assert_eq!(
            changes(Player::One, &[down, &[], &[], down], &bindings, nitro),
            [true, false, false, true]
        );
        for (button, changed) in [(PadButton::Back, true), (PadButton::B, false)] {
            let frame: &[(Pad, PadButton)] = &[(PAD, button)];
            assert_eq!(
                changes(Player::One, &[frame], &bindings, nitro),
                [changed],
                "{button:?}"
            );
        }
    }

    /// In split screen each pad changes its own player's camera.
    #[test]
    fn a_pads_y_changes_its_players_camera_only() {
        let other = Pad { number: 2, ..PAD };
        let mut bindings = Bindings::default();
        for (player, pad) in [(Player::One, PAD), (Player::Two, other)] {
            let button = PadButton::A;
            bindings.bind(player, Action::Brake, Source::PadButton { pad, button });
        }
        let frames: [&[(Pad, PadButton)]; 2] = [&[(PAD, PadButton::Y)], &[(other, PadButton::Y)]];
        assert_eq!(
            changes(Player::One, &frames, &bindings, None),
            [true, false]
        );
        assert_eq!(
            changes(Player::Two, &frames, &bindings, None),
            [false, true]
        );
    }

    /// Y bound to drive, or set as the nitro's button, leaves the camera alone.
    #[test]
    fn a_y_with_another_use_keeps_it() {
        let frames: [&[(Pad, PadButton)]; 1] = [&[(PAD, PadButton::Y)]];
        let mut bindings = Bindings::default();
        let nitro = Some(PadButton::Y);
        assert_eq!(changes(Player::One, &frames, &bindings, nitro), [false]);

        let button = PadButton::Y;
        let source = Source::PadButton { pad: PAD, button };
        bindings.bind(Player::One, Action::Brake, source);
        assert_eq!(changes(Player::One, &frames, &bindings, None), [false]);
    }

    /// A key of a pair moves a step its way; both cancel.
    #[test]
    fn the_camera_keys_move_by_a_step() {
        let (v, f) = (KeyboardKey::KEY_V, KeyboardKey::KEY_F);
        assert_eq!(step(v, f, |key| key == v), NUDGE_STEP);
        assert_eq!(step(v, f, |key| key == f), -NUDGE_STEP);
        assert_eq!(step(v, f, |_| true), Fixed::ZERO);
    }

    /// The restart key is the layout's Y: on a German keyboard where Z is in English.
    #[test]
    fn the_restart_key_is_the_layouts_y() {
        assert_eq!(restart_key(Language::German), KeyboardKey::KEY_Z);
        assert_eq!(restart_key(Language::French), KeyboardKey::KEY_Y);
    }
}
