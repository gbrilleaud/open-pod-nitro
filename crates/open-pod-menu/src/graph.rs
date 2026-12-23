// SPDX-License-Identifier: GPL-3.0-or-later
//! The setup menu's star: one point per value, each a centre triangle and a spike that grow with
//! it. The full star is first wiped in the panel's dark red, then the values' star is filled in
//! green, both on every other row.
//!
//! ```text
//!            speed
//!              /\
//!   accel ____/  \____ handling
//!         \   centre  /
//!          \  /\  /\ /
//!   brakes /_/  \/  \_\ grip
//! ```

use open_pod_formats::car::CarSettings;

use open_pod_frame::Span;

/// The graph panel's corner on the screen.
const ORIGIN: (i32, i32) = (267, 67);
/// The panel's dark red.
const WIPE: [u8; 3] = [20, 1, 1];
/// Green.
const GREEN: [u8; 3] = [17, 136, 33];
const FULL: i32 = 100;

type Point = (i32, i32);
type Triangle = [Point; 3];

/// The full star: five centre triangles, then five spikes.
const WIPED: [Triangle; 10] = [
    [(165, 107), (143, 85), (187, 85)],
    [(174, 114), (189, 88), (202, 130)],
    [(171, 128), (202, 133), (166, 159)],
    [(160, 128), (163, 159), (128, 133)],
    [(156, 114), (141, 88), (128, 130)],
    [(165, 9), (143, 85), (187, 85)],
    [(267, 88), (189, 88), (202, 130)],
    [(228, 206), (202, 133), (166, 159)],
    [(100, 205), (163, 159), (128, 133)],
    [(63, 88), (141, 88), (128, 130)],
];

/// A value's point: its centre, the offsets of its base corners and of its tip at 100.
struct Point5 {
    centre: Point,
    base: [Point; 2],
    tip: Point,
}

/// Speed, handling, grip, brakes, accelerate: the game's order.
const POINTS: [Point5; 5] = [
    Point5 {
        centre: (165, 107),
        base: [(-22, -22), (22, -22)],
        tip: (0, -98),
    },
    Point5 {
        centre: (174, 114),
        base: [(15, -26), (28, 16)],
        tip: (93, -26),
    },
    Point5 {
        centre: (171, 128),
        base: [(31, 5), (-5, 31)],
        tip: (57, 78),
    },
    Point5 {
        centre: (160, 128),
        base: [(3, 31), (-32, 5)],
        tip: (-60, 77),
    },
    Point5 {
        centre: (156, 114),
        base: [(-15, -26), (-28, 16)],
        tip: (-93, -26),
    },
];

/// The rows of the graph for a setup.
pub(crate) fn spans(settings: &CarSettings) -> Vec<Span> {
    let values = [
        settings.speed,
        settings.handling,
        settings.grip,
        settings.brakes,
        settings.accelerate,
    ]
    .map(|v| v.min(FULL));
    let scaled = |centre: Point, offset: Point, value: i32| {
        (
            centre.0 + offset.0 * value / FULL,
            centre.1 + offset.1 * value / FULL,
        )
    };

    let mut spans = Vec::new();
    for triangle in WIPED {
        fill(&mut spans, triangle, WIPE);
    }
    let grown: Vec<(Triangle, Triangle)> = POINTS
        .iter()
        .zip(values)
        .map(|(point, value)| {
            let base = point.base.map(|offset| scaled(point.centre, offset, value));
            let tip = scaled(point.centre, point.tip, value);
            ([point.centre, base[0], base[1]], [tip, base[0], base[1]])
        })
        .collect();
    for (centre, _) in &grown {
        fill(&mut spans, *centre, GREEN);
    }
    for (_, spike) in &grown {
        fill(&mut spans, *spike, GREEN);
    }
    spans
}

/// Fills a triangle's odd rows *(the row ends are rounded as the edges' integer steps; the
/// game's exact walk is not reproduced)*.
fn fill(spans: &mut Vec<Span>, triangle: Triangle, color: [u8; 3]) {
    let corners = triangle.map(|(x, y)| (x + ORIGIN.0, y + ORIGIN.1));
    let top = corners.iter().map(|c| c.1).min().unwrap_or(0);
    let bottom = corners.iter().map(|c| c.1).max().unwrap_or(0);
    let edges = [
        (corners[0], corners[1]),
        (corners[1], corners[2]),
        (corners[2], corners[0]),
    ];
    for y in top..=bottom {
        if y % 2 == 0 {
            continue;
        }
        let crossings = edges.iter().filter_map(|&((x0, y0), (x1, y1))| {
            let (low, high) = (y0.min(y1), y0.max(y1));
            (low != high && low <= y && y <= high).then(|| x0 + (x1 - x0) * (y - y0) / (y1 - y0))
        });
        let (left, right) = crossings.fold((i32::MAX, i32::MIN), |(l, r), x| (l.min(x), r.max(x)));
        if left <= right {
            spans.push(Span {
                y,
                left,
                right,
                color,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn green_rows(settings: &CarSettings) -> Vec<Span> {
        spans(settings)
            .into_iter()
            .filter(|s| s.color == GREEN)
            .collect()
    }

    #[test]
    fn rows_are_odd_and_in_the_panel() {
        let full = CarSettings {
            accelerate: 100,
            brakes: 100,
            grip: 100,
            handling: 100,
            speed: 100,
        };
        let rows = spans(&full);
        assert!(rows.iter().all(|s| s.y % 2 == 1));
        // The panel: 267,67 to 578,279.
        assert!(rows.iter().all(|s| (267..=578).contains(&s.left)
            && (267..=578).contains(&s.right)
            && (67..=279).contains(&s.y)));
    }

    #[test]
    fn the_speed_spike_reaches_the_top_at_100() {
        let mut settings = CarSettings {
            accelerate: 0,
            brakes: 0,
            grip: 0,
            handling: 0,
            speed: 100,
        };
        let top = |s: &CarSettings| green_rows(s).iter().map(|r| r.y).min();
        // Only odd rows are filled: the tip's row 76 is even.
        assert_eq!(top(&settings), Some((ORIGIN.1 + 9) | 1));
        settings.speed = 50;
        assert_eq!(top(&settings), Some(ORIGIN.1 + 107 - 49));
    }
}
