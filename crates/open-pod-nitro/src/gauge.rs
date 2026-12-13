// SPDX-License-Identifier: GPL-3.0-or-later
//! Where and how the nitro gauge is drawn: a vertical bar right of the HUD's damage outline, as
//! tall as it, in the HUD's 640 × 480 layout units, so the renderer places it as it places the
//! outline (`Hud::damage_place`). With the original layout the outline's box is 49 × 65 at
//! (569, 288), so the bar ends 13 units short of the layout's right edge.

use crate::boost::Gauge;

/// The gap between the outline and the bar.
const GAP: f32 = 3.0;
/// The bar's width.
const WIDTH: f32 = 4.0;
/// The frame's thickness.
const BORDER: f32 = 1.0;

/// An axis-aligned rectangle in layout units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// Left.
    pub x: f32,
    /// Top.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

/// The gauge's two rectangles and colours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GaugeDraw {
    /// The frame, drawn first.
    pub frame: Rect,
    /// Its colour.
    pub frame_color: [u8; 4],
    /// The fill, from the bottom up; empty when the gauge is.
    pub fill: Rect,
    /// Its colour.
    pub fill_color: [u8; 4],
}

/// Grey: the gauge waits for damage.
const LOCKED: [u8; 4] = [110, 110, 110, 200];
/// Amber: filling.
const CHARGING: [u8; 4] = [255, 170, 30, 230];
/// Cyan: full, the key fires.
const READY: [u8; 4] = [60, 220, 255, 255];
/// White: boosting.
const BOOSTING: [u8; 4] = [255, 255, 255, 255];
/// The frame.
const FRAME: [u8; 4] = [20, 20, 20, 200];

/// The gauge's draw beside the damage outline's box `outline`. While boosting, the bar shows full
/// and white; `blink` (e.g. alternating every few frames) makes a full gauge flash.
#[must_use]
pub fn gauge_draw(outline: Rect, gauge: Gauge, blink: bool) -> GaugeDraw {
    let left = outline.x + outline.width + GAP + BORDER;
    let height = outline.height - 2.0 * BORDER;
    let top = outline.y + BORDER;
    let frame = Rect {
        x: left - BORDER,
        y: top - BORDER,
        width: WIDTH + 2.0 * BORDER,
        height: height + 2.0 * BORDER,
    };
    let share = if gauge.boosting {
        1.0
    } else {
        f32::from(gauge.fill.min(1000)) / 1000.0
    };
    let filled = height * share;
    let fill = Rect {
        x: left,
        y: top + height - filled,
        width: WIDTH,
        height: filled,
    };
    let fill_color = if gauge.boosting {
        BOOSTING
    } else if gauge.ready {
        if blink { BOOSTING } else { READY }
    } else if gauge.charging {
        CHARGING
    } else {
        LOCKED
    };
    GaugeDraw {
        frame,
        frame_color: FRAME,
        fill,
        fill_color,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original layout's outline (`open-pod-hud`'s `tests/nitro.rs`).
    const OUTLINE: Rect = Rect {
        x: 569.0,
        y: 288.0,
        width: 49.0,
        height: 65.0,
    };

    #[test]
    fn the_bar_stands_beside_the_outline_on_the_layout() {
        let draw = gauge_draw(OUTLINE, Gauge::default(), false);
        assert!(draw.frame.x > OUTLINE.x + OUTLINE.width);
        assert_eq!(draw.frame.y, OUTLINE.y);
        assert_eq!(draw.frame.height, OUTLINE.height);
        assert!(draw.frame.x + draw.frame.width <= 640.0);
    }

    #[test]
    fn the_fill_grows_from_the_bottom() {
        let empty = gauge_draw(OUTLINE, Gauge::default(), false);
        assert_eq!(empty.fill.height, 0.0);
        assert_eq!(empty.fill_color, LOCKED);
        let bottom = empty.fill.y;

        let half = Gauge {
            fill: 500,
            charging: true,
            ..Gauge::default()
        };
        let half = gauge_draw(OUTLINE, half, false);
        assert_eq!(half.fill.height, (OUTLINE.height - 2.0 * BORDER) / 2.0);
        assert_eq!(half.fill.y + half.fill.height, bottom);
        assert_eq!(half.fill_color, CHARGING);
    }

    #[test]
    fn the_fill_stays_inside_the_frame() {
        let ready = Gauge {
            fill: 1000,
            ready: true,
            ..Gauge::default()
        };
        let full = gauge_draw(OUTLINE, ready, false);
        assert!(full.fill.y >= full.frame.y && full.fill.x >= full.frame.x);
        assert!(full.fill.y + full.fill.height <= full.frame.y + full.frame.height);
        assert_eq!(full.fill_color, READY);
        assert_eq!(gauge_draw(OUTLINE, ready, true).fill_color, BOOSTING);
        let boosting = Gauge {
            boosting: true,
            ..Gauge::default()
        };
        assert_eq!(
            gauge_draw(OUTLINE, boosting, false).fill.height,
            full.fill.height
        );
    }
}
