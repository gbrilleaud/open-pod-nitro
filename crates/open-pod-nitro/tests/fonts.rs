// SPDX-License-Identifier: GPL-3.0-or-later
//! The vector font over the game's fonts: `HABILAGE.BP3` (HUD) and `FNT_MENU.BP3` (menus).
//! Needs the game data (`OPEN_POD_DATA_DIR`); skipped without it.

use open_pod_data::{DirSource, GameData, locate_data_dir};
use open_pod_formats::hud::{FontFile, Glyph};
use open_pod_mesh::RgbaImage;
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

/// The glyphs of a table of fonts and characters.
fn glyphs(file: &FontFile, table: &[(&str, &[u8])]) -> Vec<Glyph> {
    (table.iter())
        .flat_map(|(font, characters)| {
            let font = file.font(font).expect("a picture font");
            characters.iter().map(|character| {
                let mut glyphs = font.glyphs.iter();
                *glyphs.find(|g| g.character == *character).expect("a glyph")
            })
        })
        .collect()
}

/// A glyph's box of a page `scale` times as large as the game's.
fn texels(page: &RgbaImage, scale: usize, glyph: &Glyph) -> Vec<[u8; 4]> {
    let columns = glyph.left as usize * scale..(glyph.right as usize + 1) * scale;
    (glyph.top as usize * scale..(glyph.bottom as usize + 1) * scale)
        .flat_map(|y| columns.clone().map(move |x| page.get(x, y)))
        .collect()
}

/// The radar's cars, in the four colours.
const RADAR: [(&str, &[u8]); 4] = [
    ("typo029", b"(!?,\".&%"),
    ("typo030", b"(!?,\".&%"),
    ("typo031", b"(!?,\".&%"),
    ("typo032", b"(!?,\".&%"),
];

/// The radar's cars keep their headings: the cabin, their brightest texels, lies where the game
/// has it.
#[test]
fn the_radar_cars_head_as_the_games() {
    use open_pod_nitro::cockpit::redraw;
    use open_pod_nitro::fonts::Pages;
    let Some([hud, _]) = files() else {
        return;
    };
    let name = &hud.chapters[0].name;
    let packed = [0, 1, 2, 3].map(|page| (name.clone(), page));
    let mut pages: Pages = (packed.iter())
        .map(|key| (key.clone(), RgbaImage::filled(1024, 1024, [0; 4])))
        .collect();
    redraw(&hud, FontStyle::Original, &packed, &mut pages);
    let cabin = |drawn: &[[u8; 4]], width: usize| {
        let light = |t: &[u8; 4]| {
            if t[3] < 200 {
                0
            } else {
                t[0].max(t[1]).max(t[2])
            }
        };
        let most = drawn.iter().map(light).max().unwrap();
        let places: Vec<(f32, f32)> = (drawn.iter().enumerate())
            .filter(|(_, t)| light(t) >= most - most / 10)
            .map(|(i, _)| ((i % width) as f32 + 0.5, (i / width) as f32 + 0.5))
            .collect();
        let count = places.len() as f32;
        let sum = (places.iter()).fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
        (sum.0 / count, sum.1 / count)
    };
    for glyph in glyphs(&hud, &RADAR) {
        let game = original_page(&hud.chapters[0].chapter, glyph.page).unwrap();
        let width = glyph.width() as usize;
        let was = cabin(&texels(&game, 1, &glyph), width);
        let page = &pages[&(name.clone(), glyph.page)];
        let now = cabin(&texels(page, 4, &glyph), width * 4);
        let off = (now.0 / 4.0 - was.0).hypot(now.1 / 4.0 - was.1);
        assert!(off < 1.5, "{glyph:?}: cabin at {now:?} / 4 for {was:?}");
    }
}

/// The cockpit's words (the speed's unit, the gear in five languages, both sizes) and the
/// ranking's four round markers and the radar's cars, over a pack's pages: all redrawn under the
/// vector font, all but the words under the original look, nothing on pages that are not a pack's.
#[test]
fn the_cockpit_is_redrawn_over_an_interface_pack() {
    use open_pod_nitro::cockpit::redraw;
    use open_pod_nitro::fonts::Pages;
    let Some([hud, menus]) = files() else {
        return;
    };
    let marked = [90, 1, 200, 255];
    let name = &hud.chapters[0].name;
    let packed = [0, 1, 2, 3].map(|page| (name.clone(), page));
    let base = || -> Pages {
        (packed.iter())
            .map(|key| (key.clone(), RgbaImage::filled(1024, 1024, marked)))
            .collect()
    };
    let words = glyphs(
        &hud,
        &[
            ("typo024", &[0xA3, 0xA5, 0xA6, 0xA7, 0xAB, 0xAC, 0xB1]),
            ("typo028", &[0xB5, 0xB6, 0xBE, 0xBC, 0xB9, 0xBB, 0xBD]),
        ],
    );
    let discs = glyphs(
        &hud,
        &[
            ("typo020", b"`"),
            ("typo021", b"`"),
            ("typo022", b"`"),
            ("typo023", b"`"),
        ],
    );
    let segments = glyphs(
        &hud,
        &[
            "typo021", "typo022", "typo023", "typo030", "typo031", "typo032",
        ]
        .map(|font| (font, &b"$"[..])),
    );
    let cars = glyphs(&hud, &RADAR);

    let key = |glyph: &Glyph| (name.clone(), glyph.page);
    let mut vector = base();
    redraw(&hud, FontStyle::Vector, &packed, &mut vector);
    let mut original = base();
    redraw(&hud, FontStyle::Original, &packed, &mut original);
    let mut unpacked = base();
    redraw(&hud, FontStyle::Vector, &[], &mut unpacked);
    assert_eq!(unpacked, base());
    let mut other = base();
    redraw(&menus, FontStyle::Vector, &packed, &mut other);
    assert_eq!(other, base());

    for glyph in &words {
        let drawn = texels(&vector[&key(glyph)], 4, glyph);
        assert!(!drawn.contains(&marked), "the pack's word is left");
        let clear = drawn.iter().filter(|t| t[3] == 0).count();
        let light = drawn.iter().filter(|t| t[3] == 255 && t[0] > 200).count();
        assert!(clear > 0 && light > 100, "{clear} clear, {light} light");
        assert!(
            texels(&original[&key(glyph)], 4, glyph)
                .iter()
                .all(|t| *t == marked)
        );
    }
    // Blue, orange, red and green, as the game has them.
    let colours = [[0, 0, 255], [255, 115, 0], [255, 0, 0], [90, 148, 41]];
    for (glyph, colour) in discs.iter().zip(colours) {
        for pages in [&vector, &original] {
            let drawn = texels(&pages[&key(glyph)], 4, glyph);
            assert!(!drawn.contains(&marked), "the pack's marker is left");
            assert_eq!(drawn[0][3], 0, "a corner is not clear");
            let middle = drawn[drawn.len() / 2 + glyph.width() as usize * 2];
            let near = (middle.iter().zip(colour)).all(|(a, b)| a.abs_diff(b) <= 40);
            assert!(near, "{middle:?} for {colour:?}");
        }
    }
    for glyph in cars.iter().chain(&segments) {
        for pages in [&vector, &original] {
            let drawn = texels(&pages[&key(glyph)], 4, glyph);
            assert!(!drawn.contains(&marked), "the pack's picture is left");
        }
    }
    // Every texel outside those boxes is the pack's still.
    let inside = |page: usize, x: usize, y: usize| {
        words
            .iter()
            .chain(&discs)
            .chain(&cars)
            .chain(&segments)
            .any(|g| {
                g.page == page
                    && (g.left..=g.right).contains(&(x as i32 / 4))
                    && (g.top..=g.bottom).contains(&(y as i32 / 4))
            })
    };
    for ((_, page), picture) in &vector {
        for y in 0..1024 {
            for x in 0..1024 {
                assert!(picture.get(x, y) == marked || inside(*page, x, y));
            }
        }
    }
}
