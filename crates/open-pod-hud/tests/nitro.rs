// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: the damage outline's place (`Hud::damage_place`), where the nitro gauge goes.
//! Needs the game data (`OPEN_POD_DATA_DIR`); skipped without it.

use open_pod_data::{DirSource, GameData, locate_data_dir};
use open_pod_formats::car::Zone;
use open_pod_hud::{
    DamageMark, Hud, HudFonts, HudSetup, HudState, HudTexts, ModeWord, RaceState, Racer, Seat,
    SpeedUnit,
};
use open_pod_math::Fixed;

/// 1/60 s.
const FRAME: Fixed = Fixed::from_raw(0x444);

fn hud(seat: Seat) -> Option<Hud> {
    let data = GameData::new(DirSource::new(locate_data_dir(None)?));
    let layout = data.load_hud_layout().ok()?;
    let fonts = data.load_hud_fonts().ok()?;
    Some(Hud::new(
        &layout,
        HudFonts::new(&fonts),
        HudTexts::default(),
        HudSetup {
            language: 0,
            unit: SpeedUnit::Kmh,
            mode: ModeWord::SINGLE_RACE,
            seat,
        },
    ))
}

#[test]
fn the_damage_place_is_the_outline_s() {
    let Some(mut hud) = hud(Seat::Alone) else {
        eprintln!("no game data: skipped");
        return;
    };
    let state = HudState {
        race: RaceState {
            rank: 1,
            ranking: vec![Racer {
                number: 1,
                ..Racer::default()
            }],
            ..RaceState::default()
        },
        ..HudState::default()
    };
    let place = hud
        .damage_place(&state.race)
        .expect("the damage outline shows");
    let (x, y) = (place.x, place.y);
    let texts = hud.frame(&state, FRAME).texts;
    let outline = (texts.iter())
        .find(|d| (d.x, d.y) == (x, y))
        .expect("a draw at the outline's place");
    assert_eq!((outline.anchor, outline.edge), (place.anchor, place.edge));
    let measured = hud
        .fonts()
        .get(outline.font)
        .measure(&outline.text, outline.size);
    assert_eq!((place.width, place.height), measured);
    assert!(place.width > 0 && place.height > 0);
    // Beside the outline, the gauge stays on the layout.
    assert!(
        place.x + place.width + 10 <= open_pod_hud::LAYOUT_WIDTH,
        "{place:?}"
    );
    // The marks around it, for the gauge's offsets (`open-pod-nitro`'s `gauge.rs`).
    for zone in Zone::ALL {
        let mark = DamageMark { zone, level: 0 };
        if let Some((glyph, offset)) = hud.damage_mark_look(mark) {
            eprintln!("zone {zone:?}: glyph {glyph} at {offset:?} from ({x}, {y})");
        }
    }
    eprintln!("outline {place:?}");
}
