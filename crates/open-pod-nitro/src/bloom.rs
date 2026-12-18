// SPDX-License-Identifier: GPL-3.0-or-later
//! `[bloom]` in `nitro.toml`: a glow around the bright lights of the picture, the tunnels' neons
//! and ceiling lamps first (`docs/nitro/raytracing-study.md`, phase 2). Drawn by
//! `open_pod_render`'s `GpuBloom` over the views, under the HUD; graphics only.
//!
//! ```toml
//! [bloom]
//! enabled = true      # off: the game's picture
//! intensity = 1.0     # how strong the glow, 0 (none) to 4
//! threshold = 0.75    # from which brightness a pixel glows, 0.3 to 1
//! everywhere = false  # true: in daylight too; false: in tunnels and very dark views only
//! ```

use serde::{Deserialize, Serialize};

/// `[bloom]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BloomSettings {
    /// The glow at all. Off: the game's picture.
    pub enabled: bool,
    /// How strong, 0 (none) to 4: 1 the intended look.
    pub intensity: f32,
    /// The brightness (the brightest of a pixel's red, green and blue, 0 to 1) from which it
    /// glows, softly from a little below; 0.3 to 1.
    pub threshold: f32,
    /// Whether it glows in every view. Off: only while the watched car is in a tunnel (fading in
    /// and out) or the view is very dark, so that a bright daylight picture is not washed out.
    pub everywhere: bool,
}

impl Default for BloomSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            intensity: 1.0,
            threshold: 0.75,
            everywhere: false,
        }
    }
}

impl BloomSettings {
    /// The settings brought into range, with a note for each that was not.
    #[must_use]
    pub fn checked(mut self) -> (Self, Vec<String>) {
        let mut notes = Vec::new();
        if !(self.intensity.is_finite() && (0.0..=4.0).contains(&self.intensity)) {
            notes.push(format!(
                "bloom intensity {} not in [0, 4]: 1",
                self.intensity
            ));
            self.intensity = 1.0;
        }
        if !(self.threshold.is_finite() && (0.3..=1.0).contains(&self.threshold)) {
            notes.push(format!(
                "bloom threshold {} not in [0.3, 1]: 0.75",
                self.threshold
            ));
            self.threshold = 0.75;
        }
        (self, notes)
    }

    /// Whether anything is drawn: on, with some intensity.
    #[must_use]
    pub fn shows(&self) -> bool {
        self.enabled && self.intensity > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glow_is_on_in_tunnels_by_default() {
        let bloom = BloomSettings::default();
        assert!(bloom.shows() && !bloom.everywhere);
    }

    #[test]
    fn out_of_range_values_fall_back() {
        let bloom = BloomSettings {
            intensity: 7.0,
            threshold: 0.1,
            ..BloomSettings::default()
        };
        let (bloom, notes) = bloom.checked();
        assert_eq!(
            (bloom.intensity, bloom.threshold, notes.len()),
            (1.0, 0.75, 2)
        );
    }

    #[test]
    fn no_intensity_draws_nothing() {
        let bloom = BloomSettings {
            intensity: 0.0,
            ..BloomSettings::default()
        };
        assert!(!bloom.shows());
    }
}
