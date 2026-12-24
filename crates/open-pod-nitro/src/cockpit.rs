// SPDX-License-Identifier: GPL-3.0-or-later
//! The cockpit's small pictures redrawn over an interface pack's HUD pages: the words under the
//! speed (its unit, the gear) in the vector font, the ranking's round markers and the rev
//! counter's segments in relief, lit from the top left, and the radar's cars.
//! In the game they are a dozen texels high, which every enlarger smears. All is read from the
//! game's pictures, never the pack's, so a pack's author has nothing to prepare; one whose
//! pictures are clean already says so in [`PACK_FILE`] (`docs/nitro/interface-hd.md`).

use std::path::Path;

use ab_glyph::{Font as _, FontRef, ScaleFont as _, point};
use open_pod_formats::hud::{FontFile, Glyph};
use open_pod_mesh::RgbaImage;
use serde::Deserialize;

use crate::fonts::{
    CORE_LUMA, FontStyle, Pages, Tones, VECTOR_FONT, ink_of, lerp, luma, original_page, paint,
    tones,
};

/// The words that are pictures: the picture font each is a glyph of (`typo024` alone on the
/// screen, `typo028` in split screen), its character, as `HABI.BIN`'s elements 20 (the gear, a
/// word per language) and 21 (the speed's unit) name them, and what the picture says.
const WORDS: [(&str, u8, &str); 14] = [
    ("typo024", 0xA3, "KMH"),
    ("typo024", 0xA5, "MPH"),
    ("typo024", 0xA6, "Gear"),
    ("typo024", 0xA7, "Rapport"),
    ("typo024", 0xAB, "Gang"),
    ("typo024", 0xAC, "Marcha"),
    ("typo024", 0xB1, "Marcia"),
    ("typo028", 0xB5, "KMH"),
    ("typo028", 0xB6, "MPH"),
    ("typo028", 0xBE, "Gear"),
    ("typo028", 0xBC, "Rapport"),
    ("typo028", 0xB9, "Gang"),
    ("typo028", 0xBB, "Marcha"),
    ("typo028", 0xBD, "Marcia"),
];
/// The ranking's round markers, a colour per font (element 9).
const DISCS: [(&str, u8); 4] = [
    ("typo020", b'`'),
    ("typo021", b'`'),
    ("typo022", b'`'),
    ("typo023", b'`'),
];
/// The rev counter's segments, a colour per font (element 2), alone on the screen and in split
/// screen.
const SEGMENTS: [(&str, u8); 6] = [
    ("typo021", b'$'),
    ("typo022", b'$'),
    ("typo023", b'$'),
    ("typo030", b'$'),
    ("typo031", b'$'),
    ("typo032", b'$'),
];
/// A segment's lit and shadowed edges, and its corners' radius, in the game's texels.
const BEVEL: f32 = 1.0;
const SEGMENT_CORNER: f32 = 0.75;
/// The radar's cars, a colour per font (element 5): a frame and a cabin towards one end, which
/// says where the car heads.
const CARS: [&str; 4] = ["typo029", "typo030", "typo031", "typo032"];
/// The radar's characters: the cabin down, then an eighth of a turn clockwise each.
const HEADINGS: &[u8; 8] = b"(!?,\".&%";
/// A radar car's frame, as the game's, in its texels: length and width, the line's width and the
/// corners' radius.
const CAR: (f32, f32) = (16.0, 7.0);
const CAR_LINE: f32 = 1.25;
const CAR_CORNER: f32 = 1.0;
/// Its cabin: length and width, and how far it lies from the middle.
const CABIN: (f32, f32) = (4.5, 2.5);
const CABIN_OFFSET: f32 = 3.0;
/// Texels whose channels differ by this much are coloured, the others a grey edge.
const CHROMA: u8 = 40;
/// The room added between a word's letters, in capital heights.
const WORD_SPACING: f32 = 0.05;
/// The size a word is measured at before it is fitted.
const REFERENCE: f32 = 400.0;
/// A marker's metal ring, the dark gap inside it and the cap's side wall, in the game's texels.
const RING: f32 = 0.7;
const GAP: f32 = 0.2;
const WALL: f32 = 0.45;
/// The ring's grey.
const METAL: [f32; 3] = [118.0, 118.0, 122.0];

/// The file beside `pack.toml` where a pack says that its words and markers are clean already.
/// Not a key of `pack.toml`: the versions before it refuse a pack with a key they do not know.
pub const PACK_FILE: &str = "cockpit.toml";

/// [`PACK_FILE`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
struct PackCockpit {
    /// The pack's words and markers are to be shown as they are.
    ready: bool,
}

/// Whether the pack in `root` says that its words and markers are clean already ([`PACK_FILE`]);
/// a file that cannot be read says nothing, with a note.
#[must_use]
pub fn pack_ready(root: &Path) -> (bool, Option<String>) {
    let path = root.join(PACK_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return (false, None),
        Err(error) => return (false, Some(format!("{}: {error}", path.display()))),
    };
    match toml::from_str::<PackCockpit>(&text) {
        Ok(cockpit) => (cockpit.ready, None),
        Err(error) => (false, Some(format!("{}: {error}", path.display()))),
    }
}

/// A picture to redraw: its page, its place there and the page as the game has it.
struct Spot {
    key: (String, usize),
    glyph: Glyph,
    original: RgbaImage,
}

/// Redraws the words (under the vector font only: under the original look they stay the pack's)
/// and the markers and the radar's cars (under either) on those of `pages` that `packed` names, a pack's. The game's
/// own pages stay as they are.
pub fn redraw(file: &FontFile, style: FontStyle, packed: &[(String, usize)], pages: &mut Pages) {
    let spot = |name: &str, character: u8| {
        let font = file.font(name)?;
        let glyph = font.glyphs.iter().find(|g| g.character == character)?;
        let chapter =
            (file.chapters.iter()).find(|c| c.name.eq_ignore_ascii_case(&font.chapter))?;
        let key = (chapter.name.clone(), glyph.page);
        packed.contains(&key).then_some(())?;
        let original = original_page(&chapter.chapter, glyph.page)?;
        let inside = glyph.left >= 0
            && glyph.top >= 0
            && glyph.left <= glyph.right
            && glyph.top <= glyph.bottom
            && (glyph.right as usize) < original.width()
            && (glyph.bottom as usize) < original.height();
        inside.then_some(Spot {
            key,
            glyph: *glyph,
            original,
        })
    };

    let discs: Vec<Spot> = DISCS.iter().filter_map(|&(f, c)| spot(f, c)).collect();
    // One size for all the colours.
    let radius = (discs.iter().filter_map(disc_place))
        .map(|(_, radius)| radius)
        .fold(f32::INFINITY, f32::min);
    for spot in &discs {
        if let (Some((centre, _)), Some((colour, _)), Some(page)) = (
            disc_place(spot),
            colours(std::iter::once(spot)),
            pages.get_mut(&spot.key),
        ) {
            draw_button(page, spot, centre, radius, colour);
        }
    }
    for (font, character) in SEGMENTS {
        let Some(spot) = spot(font, character) else {
            continue;
        };
        if let (Some((colour, _)), Some(page)) =
            (colours(std::iter::once(&spot)), pages.get_mut(&spot.key))
        {
            draw_segment(page, &spot, colour);
        }
    }
    for font in CARS {
        let cars: Vec<(usize, Spot)> = (HEADINGS.iter().enumerate())
            .filter_map(|(turn, &c)| Some((turn, spot(font, c)?)))
            .collect();
        let Some((cabin, frame)) = colours(cars.iter().map(|(_, spot)| spot)) else {
            continue;
        };
        for (turn, spot) in &cars {
            if let Some(page) = pages.get_mut(&spot.key) {
                draw_car(page, spot, *turn, cabin, frame);
            }
        }
    }

    let font = match style {
        FontStyle::Vector => FontRef::try_from_slice(VECTOR_FONT).ok(),
        FontStyle::Original => None,
    };
    let Some(font) = font else { return };
    let (words, spots): (Vec<&str>, Vec<Spot>) = (WORDS.iter())
        .filter_map(|&(f, c, word)| Some((word, spot(f, c)?)))
        .unzip();
    // One look for them all: a small word alone has too few texels of its letters' colour.
    let tones = shared_tones(&spots);
    for (word, spot) in words.iter().zip(&spots) {
        if let Some(page) = pages.get_mut(&spot.key) {
            let scale = page.width() / spot.original.width();
            draw_word(page, &spot.original, scale, &font, word, &spot.glyph, tones);
        }
    }
}

/// The colours the game's pictures share.
fn shared_tones(spots: &[Spot]) -> Tones {
    let glyphs: Vec<Glyph> = spots.iter().map(|spot| spot.glyph).collect();
    tones(
        |glyph| (spots.iter().find(|s| s.glyph == *glyph)).map(|spot| &spot.original),
        &glyphs,
    )
}

/// The colours of pictures of one hue: the brightest (a marker's, a segment's, a car's cabin) and
/// the next one down (a car's frame on its lit side); none without any colour.
fn colours<'a>(spots: impl Iterator<Item = &'a Spot>) -> Option<([f32; 3], [f32; 3])> {
    let texels: Vec<[u8; 3]> = spots
        .flat_map(
            |Spot {
                 glyph, original, ..
             }| {
                (glyph.top..=glyph.bottom)
                    .flat_map(|y| (glyph.left..=glyph.right).map(move |x| (x, y)))
                    .map(|(x, y)| original.get(x as usize, y as usize))
            },
        )
        .filter(|pixel| pixel[3] != 0)
        .map(|[r, g, b, _]| [r, g, b])
        .filter(|&colour| chroma(colour) >= CHROMA)
        .collect();
    let light = |colour: &[u8; 3]| f32::from(colour.iter().copied().max().unwrap_or(0));
    let most = texels.iter().map(light).fold(0.0, f32::max);
    let mean = |range: std::ops::RangeInclusive<f32>| {
        let mut sum = [0.0f32; 3];
        let mut count = 0.0f32;
        for colour in texels.iter().filter(|c| range.contains(&(light(c) / most))) {
            for (sum, channel) in sum.iter_mut().zip(colour) {
                *sum += f32::from(*channel);
            }
            count += 1.0;
        }
        (count > 0.0).then(|| sum.map(|sum| sum / count))
    };
    let bright = mean(0.9..=1.0)?;
    Some((bright, mean(0.5..=0.8).unwrap_or(bright)))
}

/// Replaces a radar car's box by the car, `turn` eighths of a turn from the cabin down, in the
/// middle of the game's.
fn draw_car(page: &mut RgbaImage, spot: &Spot, turn: usize, cabin: [f32; 3], frame: [f32; 3]) {
    let glyph = &spot.glyph;
    let Some(ink) = ink_of(&spot.original, glyph, |pixel| pixel[3] != 0) else {
        return;
    };
    let scale = page.width() / spot.original.width();
    let k = scale as f32;
    // The middle of the drawn texels, the car kept inside its box.
    let (sin, cos) = (turn as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
    let reach = |a: f32, b: f32| f32::midpoint(CAR.0 * a.abs(), CAR.1 * b.abs()) - CAR_CORNER * 0.5;
    let middle = |low: i32, high: i32, edge: i32, room: i32, reach: f32| {
        let room = room as f32;
        let reach = reach.min(room / 2.0);
        (f32::midpoint(low as f32, high as f32 + 1.0) - edge as f32).clamp(reach, room - reach)
    };
    let x0 = middle(
        ink.left,
        ink.right,
        glyph.left,
        glyph.width(),
        reach(sin, cos),
    );
    let y0 = middle(
        ink.top,
        ink.bottom,
        glyph.top,
        glyph.height(),
        reach(cos, sin),
    );

    let covered = |distance: f32| (0.5 - distance * k).clamp(0.0, 1.0);
    fill_box(page, scale, glyph, |x, y| {
        let (dx, dy) = (x - x0, y - y0);
        // Along towards the cabin, across to its side.
        let (along, across) = (dy * cos - dx * sin, dx * cos + dy * sin);
        let edge = outside((along, across), CAR, CAR_CORNER);
        let line = covered(edge) * (1.0 - covered(edge + CAR_LINE));
        let inside = covered(outside(
            (along - CABIN_OFFSET, across),
            CABIN,
            CAR_CORNER * 0.5,
        ));
        let (colour, alpha) = if inside > line {
            (cabin, inside)
        } else {
            (frame, line)
        };
        let [r, g, b] = colour.map(|channel| channel.round() as u8);
        [r, g, b, (alpha * 255.0).round() as u8]
    });
}

/// The signed distance to a rectangle with round corners around the origin, negative inside.
fn outside((x, y): (f32, f32), (width, height): (f32, f32), corner: f32) -> f32 {
    let a = x.abs() - width / 2.0 + corner;
    let b = y.abs() - height / 2.0 + corner;
    a.max(0.0).hypot(b.max(0.0)) + a.max(b).min(0.0) - corner
}

/// A colour lit (towards white, up to 1) or in the shade (towards black, down to −1).
fn lit(colour: [f32; 3], light: f32) -> [f32; 3] {
    let light = light.clamp(-1.0, 1.0);
    colour.map(|channel| {
        if light > 0.0 {
            lerp(channel, 255.0, light)
        } else {
            channel * (1.0 + light)
        }
    })
}

/// A pixel under layers painted one over the other.
#[derive(Default)]
struct Layers {
    colour: [f32; 3],
    alpha: f32,
}

impl Layers {
    fn paint(&mut self, colour: [f32; 3], alpha: f32) {
        let all = alpha + self.alpha * (1.0 - alpha);
        if all > 0.0 {
            let share = alpha / all;
            self.colour = std::array::from_fn(|c| lerp(self.colour[c], colour[c], share));
        }
        self.alpha = all;
    }

    fn pixel(&self) -> [u8; 4] {
        let [r, g, b] = self.colour.map(|channel| channel.round() as u8);
        [r, g, b, (self.alpha * 255.0).round() as u8]
    }
}

/// Replaces a round marker's box by an arcade button: a cap a little dished, lighter to the top
/// left with a soft shine there, its darker wall showing below, in a metal ring over a small
/// shadow. Broad shapes only: on a screen it is some twenty pixels wide.
fn draw_button(
    page: &mut RgbaImage,
    spot: &Spot,
    centre: (f32, f32),
    radius: f32,
    colour: [f32; 3],
) {
    let scale = page.width() / spot.original.width();
    let k = scale as f32;
    let covered = |distance: f32| (0.5 - distance * k).clamp(0.0, 1.0);
    // The shadow takes the marker's place whole; the button is a little smaller, up and left.
    let ring = radius - 0.2;
    let wall = ring - RING - GAP;
    let cap = wall - WALL / 2.0;
    fill_box(page, scale, &spot.glyph, |x, y| {
        let from = |dx: f32, dy: f32| (x - centre.0 - dx, y - centre.1 - dy);
        let away = |(x, y): (f32, f32)| x.hypot(y);
        // 1 towards the light at the edge of a circle, −1 on its other side.
        let facing = |(x, y): (f32, f32), radius: f32| {
            (-(x + y) * std::f32::consts::FRAC_1_SQRT_2 / radius).clamp(-1.0, 1.0)
        };
        let mut layers = Layers::default();
        layers.paint([0.0; 3], covered(away(from(0.0, 0.0)) - radius) * 0.6);
        let at = from(-0.15, -0.15);
        let metal = lit(METAL, facing(at, ring) * 0.5);
        layers.paint(metal, covered(away(at) - ring));
        layers.paint([12.0; 3], covered(away(at) - ring + RING));
        layers.paint(lit(colour, -0.55), covered(away(at) - wall));
        let at = from(-0.15, -0.15 - WALL);
        let light = facing(at, cap);
        // The shine: a crescent just inside the cap's edge.
        let shine = (1.0 - ((away(at) / cap - 0.78) / 0.24).powi(2)).max(0.0);
        let light = light * 0.3 + light.max(0.0).powi(2) * shine * 0.45;
        layers.paint(lit(colour, light), covered(away(at) - cap));
        layers.pixel()
    });
}

/// Replaces a rev counter segment's box by a key in relief: its top and left edges lit, the
/// others in the shade, on the game's dark surround.
fn draw_segment(page: &mut RgbaImage, spot: &Spot, colour: [f32; 3]) {
    let glyph = &spot.glyph;
    let most = colour.into_iter().fold(0.0, f32::max);
    let Some(ink) = ink_of(&spot.original, glyph, |[r, g, b, a]| {
        a != 0 && chroma([r, g, b]) >= CHROMA && f32::from(r.max(g).max(b)) >= most * 0.8
    }) else {
        return;
    };
    let scale = page.width() / spot.original.width();
    let k = scale as f32;
    let covered = |distance: f32| (0.5 - distance * k).clamp(0.0, 1.0);
    // The game shades a texel more to the left, above and below its plain colour.
    let left = (ink.left - glyph.left - 1).max(0) as f32;
    let right = (ink.right - glyph.left + 1) as f32;
    let top = (ink.top - glyph.top - 1).max(0) as f32;
    let bottom = (ink.bottom - glyph.top + 2).min(glyph.height()) as f32;
    let size = (right - left, bottom - top);
    let centre = (f32::midpoint(left, right), f32::midpoint(top, bottom));
    fill_box(page, scale, glyph, |x, y| {
        let at = (x - centre.0, y - centre.1);
        let edge = outside(at, size, SEGMENT_CORNER);
        let mut layers = Layers::default();
        layers.paint([10.0; 3], covered(edge - 1.0));
        // A slope from top to bottom, then the edges: the nearest side's light.
        let slope = -at.1 / size.1 * 0.35;
        let (to_left, to_right) = (x - left, right - x);
        let (to_top, to_bottom) = (y - top, bottom - y);
        let lit_side = to_left.min(to_top);
        let dark_side = to_right.min(to_bottom);
        let near = 1.0 - (lit_side.min(dark_side) / BEVEL).clamp(0.0, 1.0);
        let bevel = if lit_side < dark_side { 0.45 } else { -0.5 };
        layers.paint(lit(colour, slope + bevel * near), covered(edge));
        layers.pixel()
    });
}

/// Replaces a glyph's box of a page `scale` times as large: `pixel` gives the colour at a place
/// in the game's texels from the box's corner.
fn fill_box(
    page: &mut RgbaImage,
    scale: usize,
    glyph: &Glyph,
    pixel: impl Fn(f32, f32) -> [u8; 4],
) {
    let k = scale as f32;
    let (left, top) = (glyph.left as usize * scale, glyph.top as usize * scale);
    for y in 0..glyph.height() as usize * scale {
        for x in 0..glyph.width() as usize * scale {
            page.row_mut(top + y)[left + x] = pixel((x as f32 + 0.5) / k, (y as f32 + 0.5) / k);
        }
    }
}

fn chroma([r, g, b]: [u8; 3]) -> u8 {
    r.max(g).max(b) - r.min(g).min(b)
}

/// A round marker's middle, in texels from the corner of its box, and its radius: those of the
/// drawn texels, the disc kept inside the box; none without any.
fn disc_place(spot: &Spot) -> Option<((f32, f32), f32)> {
    let glyph = &spot.glyph;
    let texels: Vec<(f32, f32)> = (glyph.top..=glyph.bottom)
        .flat_map(|y| (glyph.left..=glyph.right).map(move |x| (x, y)))
        .filter(|&(x, y)| spot.original.get(x as usize, y as usize)[3] != 0)
        .map(|(x, y)| ((x - glyph.left) as f32 + 0.5, (y - glyph.top) as f32 + 0.5))
        .collect();
    if texels.is_empty() {
        return None;
    }
    let count = texels.len() as f32;
    let x = texels.iter().map(|t| t.0).sum::<f32>() / count;
    let y = texels.iter().map(|t| t.1).sum::<f32>() / count;
    let room = x.min(y).min(glyph.width() as f32 - x);
    let room = room.min(glyph.height() as f32 - y);
    Some(((x, y), (count / std::f32::consts::PI).sqrt().min(room)))
}

/// Redraws a word that is one glyph's picture: its box cleared, then `word` in `font`, as tall
/// as the original's letters (smaller if it would be wider than they are), centred on them, in
/// `tones`. Only the light texels are the letters: the boxes have dark lines at their
/// edges.
fn draw_word(
    page: &mut RgbaImage,
    original: &RgbaImage,
    scale: usize,
    font: &FontRef<'_>,
    word: &str,
    glyph: &Glyph,
    tones: Tones,
) {
    let light = |pixel: [u8; 4]| pixel[3] != 0 && luma([pixel[0], pixel[1], pixel[2]]) >= CORE_LUMA;
    let Some(mut ink) = ink_of(original, glyph, light) else {
        return;
    };
    // `MPH` has a light line alone at its box's right edge, which is no letter.
    let lit =
        |x: i32| (glyph.top..=glyph.bottom).any(|y| light(original.get(x as usize, y as usize)));
    if ink.right == glyph.right && ink.right > ink.left && !lit(ink.right - 1) {
        ink.right = (ink.left..ink.right)
            .rfind(|&x| lit(x))
            .unwrap_or(ink.right);
    }
    // The outlines at a size, side by side from 0 on the baseline 0.
    let outlines = |size: f32| -> Vec<ab_glyph::OutlinedGlyph> {
        let scaled = font.as_scaled(size);
        let capital = font
            .outline_glyph(font.glyph_id('H').with_scale(size))
            .map_or(0.0, |h| h.px_bounds().height());
        let mut pen = 0.0;
        let mut last = None;
        let mut out = Vec::new();
        for id in word.chars().map(|c| font.glyph_id(c)) {
            if let Some(last) = last {
                pen += scaled.kern(last, id) + capital * WORD_SPACING;
            }
            out.extend(font.outline_glyph(id.with_scale_and_position(size, point(pen, 0.0))));
            pen += scaled.h_advance(id);
            last = Some(id);
        }
        out
    };
    let extent = |outlines: &[ab_glyph::OutlinedGlyph]| {
        let bounds = outlines.iter().map(ab_glyph::OutlinedGlyph::px_bounds);
        bounds.reduce(|a, b| ab_glyph::Rect {
            min: point(a.min.x.min(b.min.x), a.min.y.min(b.min.y)),
            max: point(a.max.x.max(b.max.x), a.max.y.max(b.max.y)),
        })
    };
    let Some(reference) = extent(&outlines(REFERENCE)) else {
        return;
    };
    let k = scale as f32;
    let rim = if tones.outlined { 1.0 } else { 0.0 };
    let tall = (ink.bottom - ink.top + 1) as f32 * k;
    let room = glyph.width() as f32 - 2.0 * rim;
    let wide = room.min((ink.right - ink.left + 1) as f32) * k;
    let size = REFERENCE * (tall / reference.height()).min(wide / reference.width());
    let outlines = outlines(size);
    let Some(drawn) = extent(&outlines) else {
        return;
    };

    let (bw, bh) = (
        glyph.width() as usize * scale,
        glyph.height() as usize * scale,
    );
    // Centred on the original's letters, the rim kept inside the box.
    let place = |low: i32, high: i32, edge: i32, length: f32, room: usize| {
        let centre = (f32::midpoint(low as f32, high as f32 + 1.0) - edge as f32) * k;
        let most = (room as f32 - length - rim * k).max(0.0);
        (centre - length / 2.0).min(most).max(rim * k).round()
    };
    let left = place(ink.left, ink.right, glyph.left, drawn.width(), bw);
    let top = place(ink.top, ink.bottom, glyph.top, drawn.height(), bh);
    let mut coverage = vec![0.0f32; bw * bh];
    for outline in &outlines {
        let bounds = outline.px_bounds();
        outline.draw(|x, y, c| {
            let px = bounds.min.x - drawn.min.x + left + x as f32;
            let py = bounds.min.y - drawn.min.y + top + y as f32;
            if px >= 0.0 && py >= 0.0 && (px as usize) < bw && (py as usize) < bh {
                let covered = &mut coverage[py as usize * bw + px as usize];
                *covered = (*covered + c).clamp(0.0, 1.0);
            }
        });
    }
    paint(page, scale, glyph, &coverage, tones);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_says_that_its_cockpit_is_ready() {
        let root = std::env::temp_dir().join(format!("nitro-cockpit-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(pack_ready(&root), (false, None));
        for (text, ready) in [
            ("ready = true", true),
            ("ready = false", false),
            ("", false),
        ] {
            std::fs::write(root.join(PACK_FILE), text).unwrap();
            assert_eq!(pack_ready(&root), (ready, None));
        }
        std::fs::write(root.join(PACK_FILE), "ready = maybe").unwrap();
        let (ready, note) = pack_ready(&root);
        assert!(!ready && note.is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A box of `rows` characters: `#` the bright colour, `+` its shade, `.` a dark edge.
    fn spot(rows: &[&str], bright: [u8; 4], shade: [u8; 4]) -> Spot {
        let mut original = RgbaImage::filled(32, 32, [0; 4]);
        for (y, row) in rows.iter().enumerate() {
            for (x, texel) in row.bytes().enumerate() {
                original.row_mut(10 + y)[10 + x] = match texel {
                    b'#' => bright,
                    b'+' => shade,
                    b'.' => [30, 30, 30, 255],
                    _ => [0; 4],
                };
            }
        }
        let glyph = Glyph {
            character: b'`',
            page: 0,
            left: 10,
            top: 10,
            right: 9 + rows[0].len() as i32,
            bottom: 9 + rows.len() as i32,
        };
        Spot {
            key: (String::new(), 0),
            glyph,
            original,
        }
    }

    fn sum(pixel: [u8; 4]) -> u32 {
        pixel[..3].iter().map(|c| u32::from(*c)).sum()
    }

    /// A square blot becomes a round button of its colour: see-through at the corners, lit to
    /// the top left, darker to the bottom right, nothing touched around.
    #[test]
    fn a_blot_becomes_a_button() {
        let mut rows = vec!["..........."];
        rows.extend([".#########."; 9]);
        rows.push("...........");
        let spot = spot(&rows, [200, 0, 0, 255], [100, 0, 0, 255]);
        let (centre, radius) = disc_place(&spot).unwrap();
        assert_eq!((centre, radius), ((5.5, 5.5), 5.5));
        let (colour, _) = colours(std::iter::once(&spot)).unwrap();
        assert_eq!(colour, [200.0, 0.0, 0.0]);
        let mut page = RgbaImage::filled(128, 128, [9; 4]);
        draw_button(&mut page, &spot, centre, radius, colour);
        assert_eq!(page.get(40, 40)[3], 0);
        assert_eq!(page.get(83, 83)[3], 0);
        assert_eq!(page.get(39, 62), [9; 4]);
        let middle = page.get(61, 60);
        assert!(middle[0] > 180 && middle[1] < 30, "{middle:?}");
        let (lit, dark) = (page.get(54, 53), page.get(68, 67));
        assert!(sum(lit) > sum(middle) && sum(middle) > sum(dark));
        assert!(dark[0] > 2 * dark[1], "{dark:?} is no red");
    }

    /// A segment: its colour in the middle, lit above and to the left, in the shade below and to
    /// the right, dark around.
    #[test]
    fn a_segment_becomes_a_key() {
        let mut rows = vec![" ............ ", ".++++++++++++ "];
        rows.extend([".+###########."; 8]);
        rows.push(".++++++++++++.");
        let spot = spot(&rows, [0, 150, 0, 255], [0, 80, 0, 255]);
        let (colour, _) = colours(std::iter::once(&spot)).unwrap();
        let mut page = RgbaImage::filled(128, 128, [9; 4]);
        draw_segment(&mut page, &spot, colour);
        let middle = page.get(40 + 28, 40 + 24);
        assert!(
            middle[1].abs_diff(150) < 10 && middle[3] == 255,
            "{middle:?}"
        );
        let (above, below) = (page.get(68, 45), page.get(68, 82));
        let (left, right) = (page.get(45, 64), page.get(90, 64));
        for (lit, dark) in [(above, below), (left, right)] {
            assert!(sum(lit) > sum(middle) && sum(middle) > sum(dark));
        }
        assert_eq!(page.get(41, 64), [10, 10, 10, 255]);
        assert_eq!(page.get(39, 64), [9; 4]);
    }
}
