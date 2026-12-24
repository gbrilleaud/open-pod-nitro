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

/// An interface pack's page: under the original look the pack's page whole; under the vector
/// font its pictures kept (the panel's texel is the pack's) and its letters redrawn; a page of
/// another size brought to the vector font's.
#[test]
fn an_interface_page_lies_under_the_vector_font() {
    use open_pod_mesh::RgbaImage;
    use open_pod_nitro::font_pages_on;
    use open_pod_nitro::fonts::Pages;
    let Some([hud, _]) = files() else {
        return;
    };
    let key = (hud.chapters[0].name.clone(), 0);
    let marked = [1, 2, 3, 255];
    let base = |side| Pages::from([(key.clone(), RgbaImage::filled(side, side, marked))]);

    let original = FontSettings {
        style: FontStyle::Original,
        ..FontSettings::default()
    };
    let (pages, _) = font_pages_on(&hud, &original, base(1024));
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[&key].get(81, 81), marked);

    let vector = FontSettings {
        style: FontStyle::Vector,
        ..FontSettings::default()
    };
    for side in [1024, 2048] {
        let (pages, notes) = font_pages_on(&hud, &vector, base(side));
        assert!(notes.is_empty(), "{notes:?}");
        let page = &pages[&key];
        assert_eq!((page.width(), page.height()), (1024, 1024));
        assert_eq!(page.get(81, 81), marked, "side {side}");
    }
}

/// An interface pack finds a glyph page by chapter, page and hash; another hash leaves the
/// game's page.
#[test]
fn an_interface_pack_matches_glyph_pages_by_hash() {
    use open_pod_mesh::RgbaImage;
    use open_pod_nitro::texture_pack::{Manifest, TexturePack};
    use open_pod_nitro::ui_pack::{GlyphPageEntry, glyph_page_hash};
    let Some([hud, _]) = files() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("nitro-ui-glyphs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    open_pod_nitro::png_io::write_png(&dir.join("p.png"), &RgbaImage::filled(512, 512, [9; 4]))
        .unwrap();
    let chapter = &hud.chapters[0];
    let hash = glyph_page_hash(&original_page(&chapter.chapter, 0).unwrap());
    let pack = |hash: String| {
        let manifest = Manifest {
            name: "ui".to_owned(),
            scale: 2,
            pages: Vec::new(),
            pictures: Vec::new(),
            glyph_pages: vec![GlyphPageEntry {
                chapter: chapter.name.to_uppercase(),
                page: 0,
                image: "p.png".into(),
                scale: None,
                hash: Some(hash),
            }],
            skies: Vec::new(),
            panoramas: Vec::new(),
        };
        TexturePack::new(&dir, manifest).unwrap()
    };
    let (pages, notes) = pack(hash).hd_glyph_pages(&hud);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[&(chapter.name.clone(), 0)].get(0, 0), [9; 4]);
    let (pages, _) = pack("0".repeat(16)).hd_glyph_pages(&hud);
    assert!(pages.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
