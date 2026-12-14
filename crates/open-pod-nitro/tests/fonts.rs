// SPDX-License-Identifier: GPL-3.0-or-later
//! The vector font over the game's fonts: `HABILAGE.BP3` (HUD) and `FNT_MENU.BP3` (menus).
//! Needs the game data (`OPEN_POD_DATA_DIR`); skipped without it.

use open_pod_data::{DirSource, GameData, locate_data_dir};
use open_pod_formats::hud::FontFile;
use open_pod_nitro::fonts::original_page;
use open_pod_nitro::{FontSettings, FontStyle, font_pages};

fn files() -> Option<[FontFile; 2]> {
    let data = GameData::new(DirSource::new(locate_data_dir(None)?));
    Some([
        data.load_hud_fonts().expect("HUD fonts"),
        data.load_menu_fonts().expect("menu fonts"),
    ])
}

/// Every page comes back four times as large; the letters change, and the HUD's pictures
/// (a texel far from any text glyph) stay the game's.
#[test]
fn every_page_is_redrawn_larger() {
    let Some(files) = files() else {
        return;
    };
    let settings = FontSettings {
        style: FontStyle::Vector,
        ..FontSettings::default()
    };
    for file in &files {
        let (pages, notes) = font_pages(file, &settings);
        assert!(notes.is_empty(), "{notes:?}");
        let count: usize = file.chapters.iter().map(|c| c.chapter.pages.len()).sum();
        assert_eq!(pages.len(), count);
        for chapter in &file.chapters {
            for index in 0..chapter.chapter.pages.len() {
                let page = &pages[&(chapter.name.clone(), index)];
                assert_eq!((page.width(), page.height()), (1024, 1024));
            }
        }
    }

    // A HUD letter's box differs from the game's; a texel of the HUD's panel picture does not.
    let hud = &files[0];
    let (pages, _) = font_pages(hud, &settings);
    let font = hud.font("typo027").expect("typo027");
    let glyph = font.glyphs.iter().find(|g| g.character == b'R').expect("R");
    let chapter = &hud
        .chapters
        .iter()
        .find(|c| c.name.eq_ignore_ascii_case(&font.chapter))
        .unwrap();
    let original = original_page(&chapter.chapter, glyph.page).unwrap();
    let redrawn = &pages[&(chapter.name.clone(), glyph.page)];
    let differs = (glyph.top..=glyph.bottom).any(|y| {
        (glyph.left..=glyph.right).any(|x| {
            let (x, y) = (x as usize, y as usize);
            original.get(x, y) != redrawn.get(x * 4 + 1, y * 4 + 1)
        })
    });
    assert!(differs, "the R of typo027 kept the game's picture");
    let panel = original_page(&hud.chapters[0].chapter, 0).unwrap();
    let redrawn = &pages[&(hud.chapters[0].name.clone(), 0)];
    assert_eq!(panel.get(20, 20), redrawn.get(81, 81));
}
