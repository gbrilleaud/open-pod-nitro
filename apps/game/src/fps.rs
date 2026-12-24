// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: the frame counter (`nitro.toml`'s `[fps]`), shown and hidden in a race by a
//! key and a pad's button. Drawn once a screen, over everything, right of the first view's
//! speed panel: the screen's corners are the HUD's.
//!
//! ```text
//!  │ 165 │                              │
//!  │ KMH │ ▐144 FPS  6.9 ms▌   00'09"51 │
//!  └─────┴──────────────────────────────┘
//! ```

use std::time::Duration;

use open_pod_data::{AssetSource, GameData};
use open_pod_hud::{Anchor, Edge, Seat};
use open_pod_input::{Bindings, Key, Pad, PadButton, Source};
use open_pod_nitro::FrameMeter;
use open_pod_render::Viewport;
use raylib::prelude::*;

use crate::input::{drives, pad_button_drives};
use crate::pads::Pads;

/// Behind the text, so that it reads on a white scene as on a black one.
const PLATE: Color = Color::new(0, 0, 0, 170);
/// raylib's own font is drawn on this height: whole multiples stay sharp.
const FONT_HEIGHT: i32 = 10;
/// The screen's height in lines of text.
const LINES: i32 = 48;
/// The speed panel's right edge in the layout, alone and in split screen, with a gap.
const PANEL_ALONE: f32 = 112.0;
const PANEL_SPLIT: f32 = 76.0;
/// Half the running time's width, about the view's middle, with a gap.
const HALF_CLOCK: f32 = 62.0;
/// The gap below the plate, in the layout.
const BELOW: f32 = 8.0;

/// The counter, kept from race to race with the player's choice.
#[derive(Debug, Default)]
pub(crate) struct FpsCounter {
    /// Shown or hidden; none before the first race, which takes `nitro.toml`'s.
    shown: Option<bool>,
    key: Option<Key>,
    pad_button: Option<PadButton>,
    meter: FrameMeter,
}

impl FpsCounter {
    /// A race starts, or starts again: its key and button read afresh, the choice kept.
    pub(crate) fn start_race<S: AssetSource>(&mut self, data: &GameData<S>) {
        self.set(crate::nitro::fps_settings(data));
    }

    fn set(&mut self, settings: open_pod_nitro::FpsSettings) {
        self.shown.get_or_insert(settings.shown);
        self.key = Some(settings.key);
        self.pad_button = settings.pad_button;
        self.meter.interrupt();
    }

    /// The pad button that shows and hides it.
    pub(crate) fn pad_button(&self) -> Option<PadButton> {
        self.pad_button
    }

    /// Shows or hides it if its key or button went down this frame (`pads` polled). `nitro`: the
    /// button that fires the nitro in this race.
    pub(crate) fn poll(
        &mut self,
        rl: &RaylibHandle,
        pads: &Pads,
        bindings: &Bindings,
        nitro: Option<PadButton>,
    ) {
        let key = (self.key)
            .filter(|&key| !drives(Source::Key(key), bindings))
            .and_then(|key| raylib::core::input::key_from_i32(i32::from(key.code())));
        let pad = (self.pad_button).is_some_and(|button| {
            pad_switches(button, &pads.pads_pressed(button), bindings, nitro)
        });
        if pad || key.is_some_and(|key| rl.is_key_pressed(key)) {
            self.toggle();
        }
    }

    fn toggle(&mut self) {
        let shown = !self.shown.unwrap_or_default();
        self.shown = Some(shown);
        log::info!("Nitro: frame counter {}", if shown { "on" } else { "off" });
    }

    /// Takes a frame's time, shown or not: the figure is there as soon as it is asked for.
    pub(crate) fn frame(&mut self, micros: u64) {
        self.meter.frame(Duration::from_micros(micros));
    }

    /// The race stood still.
    pub(crate) fn interrupt(&mut self) {
        self.meter.interrupt();
    }

    /// Draws it, if shown, in the first view, whose HUD sits at `seat`.
    pub(crate) fn draw(&self, d: &mut RaylibDrawHandle<'_>, first: Viewport, seat: Seat) {
        let Some(rate) = self.meter.rate().filter(|_| self.shown == Some(true)) else {
            return;
        };
        let size = text_size(d.get_screen_height());
        let space = free_space(first, seat);
        // Side by side, narrow views have room for the rate only.
        let long = rate.long();
        let pad = size / 2;
        let text = if d.measure_text(&long, size) + 2 * pad <= space.width {
            long
        } else {
            rate.short()
        };
        let (width, height) = (d.measure_text(&text, size) + 2 * pad, size + pad);
        let top = space.bottom - height;
        d.draw_rectangle(space.left, top, width, height, PLATE);
        d.draw_text(&text, space.left + pad, top + pad / 2, size, Color::WHITE);
    }
}

/// Whether the counter's `button`, gone down on `pressed` pads, switches it: not one that fires
/// the nitro, nor on a pad where it drives.
fn pad_switches(
    button: PadButton,
    pressed: &[Pad],
    bindings: &Bindings,
    nitro: Option<PadButton>,
) -> bool {
    nitro != Some(button) && (pressed.iter()).any(|&pad| !pad_button_drives(pad, button, bindings))
}

/// The text's height on a screen `height` pixels high.
fn text_size(height: i32) -> i32 {
    let line = height / LINES;
    ((line + FONT_HEIGHT / 2) / FONT_HEIGHT).max(1) * FONT_HEIGHT
}

/// The room between the speed panel and the running time, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Space {
    left: i32,
    width: i32,
    bottom: i32,
}

fn free_space(view: Viewport, seat: Seat) -> Space {
    let panel = match seat {
        Seat::Alone => PANEL_ALONE,
        _ => PANEL_SPLIT,
    };
    let (x, y, scale) = open_pod_render::layout_placement(view, seat, Anchor::Left, Edge::Bottom);
    let left = x + panel * scale;
    let clock = view.x as f32 + view.width as f32 / 2.0 - HALF_CLOCK * scale;
    Space {
        left: left as i32,
        width: (clock - left) as i32,
        bottom: (y + (seat.layout_height() as f32 - BELOW) * scale) as i32,
    }
}

#[cfg(test)]
mod tests {
    use open_pod_input::{Action, Player};
    use open_pod_nitro::FpsSettings;

    use super::*;

    const PAD: Pad = Pad {
        uuid: [7; 16],
        number: 1,
    };
    const OTHER: Pad = Pad { number: 2, ..PAD };

    /// Any pad's button switches it, unless it drives on that pad or fires the nitro.
    #[test]
    fn a_pad_button_switches_unless_it_has_another_use() {
        let button = PadButton::RightStick;
        let free = Bindings::default();
        let nitro = Some(PadButton::B);
        assert!(pad_switches(button, &[PAD], &free, nitro));
        assert!(pad_switches(button, &[OTHER], &free, None));
        assert!(!pad_switches(button, &[], &free, nitro));
        assert!(!pad_switches(button, &[PAD], &free, Some(button)));
        assert!(pad_switches(PadButton::Back, &[PAD], &free, nitro));

        let mut driving = Bindings::default();
        let source = Source::PadButton { pad: PAD, button };
        driving.bind(Player::One, Action::Brake, source);
        assert!(!pad_switches(button, &[PAD], &driving, nitro));
        assert!(pad_switches(button, &[PAD, OTHER], &driving, nitro));
    }

    /// The file says how the first race starts; then the player's choice stands, race after
    /// race.
    #[test]
    fn the_choice_outlives_the_race() {
        let mut fps = FpsCounter::default();
        fps.set(FpsSettings::default());
        assert_eq!(fps.shown, Some(false));
        fps.toggle();
        fps.set(FpsSettings::default());
        assert_eq!(fps.shown, Some(true));

        let mut fps = FpsCounter::default();
        let shown = FpsSettings {
            shown: true,
            ..FpsSettings::default()
        };
        fps.set(shown);
        assert_eq!(fps.shown, Some(true));
        fps.toggle();
        fps.set(shown);
        assert_eq!(fps.shown, Some(false));
    }

    #[test]
    fn the_text_grows_by_whole_steps() {
        let sizes = [480, 720, 1080, 1440, 2160].map(text_size);
        assert_eq!(sizes, [10, 20, 20, 30, 50]);
        assert_eq!(text_size(200), 10);
    }

    /// Inside the first view, whatever the split.
    #[test]
    fn the_counter_stays_in_the_first_view() {
        let view = |width, height| Viewport {
            x: 0,
            y: 0,
            width,
            height,
        };
        for (view, seat) in [
            (view(640, 480), Seat::Alone),
            (view(2560, 1440), Seat::Alone),
            (view(1920, 540), Seat::SplitFirst),
            (view(960, 1080), Seat::SplitFirst),
            (view(960, 540), Seat::QuarterFirst),
        ] {
            let space = free_space(view, seat);
            assert!(space.left > 0 && space.width >= 90, "{view:?}: {space:?}");
            assert!(space.left + space.width < view.width / 2);
            assert!(space.bottom <= view.height && space.bottom > view.height * 9 / 10);
        }
    }
}
