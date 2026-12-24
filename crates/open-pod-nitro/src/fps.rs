// SPDX-License-Identifier: GPL-3.0-or-later
//! The frame counter's figure (`[fps]`): the frames of the last half second, renewed four times
//! a second, so that it can be read while it still follows the game.
//!
//! ```text
//!  frames  ││││ │││││││ ││││││ │││││ │││…
//!  steps   ├─ 250 ms ─┼─ 250 ms ─┤        the figure at ┤: both steps' frames over their time
//! ```

use std::time::Duration;

/// How often the figure is renewed.
const STEP: Duration = Duration::from_millis(250);

/// Frames and the time they took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Frames {
    count: u32,
    time: Duration,
}

/// What the counter shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameRate {
    /// Frames a second.
    pub fps: f64,
    /// The mean time of a frame, milliseconds.
    pub frame_ms: f64,
}

impl FrameRate {
    /// The rate alone: `144 FPS`.
    #[must_use]
    pub fn short(&self) -> String {
        format!("{:.0} FPS", self.fps)
    }

    /// The rate and the frame's time: `144 FPS  6.9 ms`.
    #[must_use]
    pub fn long(&self) -> String {
        format!("{}  {:.1} ms", self.short(), self.frame_ms)
    }
}

/// Counts frames into a [`FrameRate`].
#[derive(Clone, Debug, Default)]
pub struct FrameMeter {
    /// The last whole step, and the one under way.
    last: Frames,
    current: Frames,
    rate: Option<FrameRate>,
    /// The next frame's time is not a frame's: the race stood still before it.
    skip: bool,
}

impl FrameMeter {
    /// Takes a frame that lasted `time`.
    pub fn frame(&mut self, time: Duration) {
        if std::mem::take(&mut self.skip) {
            return;
        }
        self.current.count += 1;
        self.current.time += time;
        if self.current.time < STEP {
            return;
        }
        let seconds = (self.last.time + self.current.time).as_secs_f64();
        let count = f64::from(self.last.count + self.current.count);
        self.rate = Some(FrameRate {
            fps: count / seconds,
            frame_ms: seconds * 1000.0 / count,
        });
        self.last = std::mem::take(&mut self.current);
    }

    /// The frames were interrupted (a pause, a race's start): counts afresh after the next one,
    /// the figure standing until then.
    pub fn interrupt(&mut self) {
        self.last = Frames::default();
        self.current = Frames::default();
        self.skip = true;
    }

    /// The figure; none before the first quarter of a second.
    #[must_use]
    pub fn rate(&self) -> Option<FrameRate> {
        self.rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    /// The figure after `count` frames of `time` each.
    fn after(meter: &mut FrameMeter, count: u32, time: Duration) -> Option<FrameRate> {
        for _ in 0..count {
            meter.frame(time);
        }
        meter.rate()
    }

    #[test]
    fn steady_frames_give_their_rate() {
        let mut meter = FrameMeter::default();
        assert_eq!(after(&mut meter, 24, 10 * MS), None);
        let rate = after(&mut meter, 1, 10 * MS).expect("a quarter of a second");
        assert!((rate.fps - 100.0).abs() < 1e-9);
        assert!((rate.frame_ms - 10.0).abs() < 1e-9);
        assert_eq!(rate.long(), "100 FPS  10.0 ms");
        assert_eq!(rate.short(), "100 FPS");
    }

    /// The figure holds between two renewals, and takes half a second to follow a new pace.
    #[test]
    fn the_figure_is_smoothed_and_renewed_by_steps() {
        let mut meter = FrameMeter::default();
        let steady = after(&mut meter, 50, 10 * MS);
        assert_eq!(after(&mut meter, 4, 50 * MS), steady);
        // 25 frames in 250 ms, then 5 in 250 ms.
        let mixed = after(&mut meter, 1, 50 * MS).unwrap();
        assert!((mixed.fps - 60.0).abs() < 1e-9, "{mixed:?}");
        let slow = after(&mut meter, 5, 50 * MS).unwrap();
        assert!((slow.fps - 20.0).abs() < 1e-9, "{slow:?}");
    }

    /// A frame longer than a step is its own figure's share, not lost.
    #[test]
    fn a_very_long_frame_counts() {
        let mut meter = FrameMeter::default();
        let rate = after(&mut meter, 1, 500 * MS).unwrap();
        assert!((rate.fps - 2.0).abs() < 1e-9);
    }

    #[test]
    fn a_pause_is_not_a_frame() {
        let mut meter = FrameMeter::default();
        let steady = after(&mut meter, 50, 10 * MS);
        meter.interrupt();
        assert_eq!(after(&mut meter, 1, 9000 * MS), steady);
        let rate = after(&mut meter, 25, 10 * MS).unwrap();
        assert!((rate.fps - 100.0).abs() < 1e-9);
    }
}
