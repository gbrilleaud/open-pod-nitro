// SPDX-License-Identifier: GPL-3.0-or-later
//! Placed lights of a track, `lights.toml` (ray-tracing study, `docs/nitro/raytracing-study.md`):
//! point and spot lights drawn per pixel over the track's own baked light.
//!
//! A track's file lives in an HD texture pack, `lights/<TRACK>.toml` ([`pack_file`]); `nitro.toml`'s
//! `[lighting]` turns the lights on or off, scales them and may name another file
//! ([`crate::config::LightingSettings`]). Positions are in the renderer's space (Y up, POD's
//! `(x, y, z)` is `(x, z, −y)`), in track units (about metres).
//!
//! `nitro-pack lights` writes a first draft from the track's own light lists (`.lum` part of
//! the track file: the lights the game uses for decorations and cars, never for the road).

use std::path::{Path, PathBuf};

use open_pod_formats::common::{Light, LightKind};
use open_pod_mesh::coords;
use serde::{Deserialize, Serialize};

/// The game's plain light: a light index of 8192 leaves a texel as painted
/// (`open_pod_render`'s `PLAIN_LIGHT`).
const PLAIN_LIGHT: f32 = 8192.0;

/// The folder of an HD texture pack holding its tracks' lights.
pub const PACK_FOLDER: &str = "lights";

/// Where the lights of the track of file name `track` lie in the pack at `pack_dir`:
/// `lights/<TRACK>.toml`, the name in capitals as the game's files.
#[must_use]
pub fn pack_file(pack_dir: &Path, track: &str) -> PathBuf {
    pack_dir
        .join(PACK_FOLDER)
        .join(format!("{}.toml", track.to_ascii_uppercase()))
}

/// A `lights.toml` file: the track it is for and its lights.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LightsFile {
    /// The track's file name (`BELTANE`); the lights are only used on it.
    pub track: String,
    /// The lights, `[[light]]` tables.
    #[serde(default, rename = "light")]
    pub lights: Vec<PlacedLight>,
}

/// The shape of a placed light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LightShape {
    /// All around.
    #[default]
    Point,
    /// A cone along `direction`.
    Spot,
}

/// One placed light.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PlacedLight {
    /// Point or spot.
    #[serde(default)]
    pub kind: LightShape,
    /// Where, in renderer space.
    pub position: [f32; 3],
    /// Its colour, 0 to 1 per channel.
    #[serde(default = "white")]
    pub color: [f32; 3],
    /// How much light it adds at its centre: 1 lights a texel as much again as the plain light.
    #[serde(default = "one")]
    pub intensity: f32,
    /// Where its light ends, in units.
    pub radius: f32,
    /// A spot's axis, in renderer space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<[f32; 3]>,
    /// A spot's half angle, in degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<f32>,
    /// The route sector it stands in: it shines only when that sector is drawn (as the game's
    /// lights of a sector), so it does not light the far side of a wall. None: always.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sector: Option<usize>,
    /// Where it comes from, for the reader: free text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn white() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn one() -> f32 {
    1.0
}

/// Why a `lights.toml` was not read.
#[derive(Debug, thiserror::Error)]
pub enum LightsError {
    /// The file could not be read.
    #[error("reading {path}: {source}")]
    Read {
        /// The file.
        path: String,
        /// The cause.
        source: std::io::Error,
    },
    /// The file is not a valid lights file.
    #[error("{path}: {source}")]
    Parse {
        /// The file.
        path: String,
        /// The cause.
        source: toml::de::Error,
    },
}

impl LightsFile {
    /// Reads a `lights.toml`, dropping (with a warning) the lights that cannot shine: radius or
    /// intensity not above 0, or not finite.
    pub fn load(path: &Path) -> Result<Self, LightsError> {
        let shown = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|source| LightsError::Read {
            path: shown.clone(),
            source,
        })?;
        let file = Self::from_toml(&text).map_err(|source| LightsError::Parse {
            path: shown.clone(),
            source,
        })?;
        Ok(file.checked(&shown))
    }

    /// Parses the text of a `lights.toml`.
    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// The file as TOML text.
    pub fn to_toml(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// Whether these lights are for the track of file name `track`.
    pub fn is_for(&self, track: &str) -> bool {
        self.track.eq_ignore_ascii_case(track)
    }

    fn checked(mut self, path: &str) -> Self {
        self.lights.retain(|light| {
            let fine = light.radius.is_finite()
                && light.radius > 0.0
                && light.intensity.is_finite()
                && light.intensity > 0.0
                && light.position.iter().all(|v| v.is_finite());
            if !fine {
                log::warn!(
                    "{path}: a light at {:?} cannot shine, dropped",
                    light.position
                );
            }
            fine
        });
        self
    }
}

impl PlacedLight {
    /// A first draft of a light from one of the track's own (`sector`: its list's sector,
    /// `None` the global list). The game adds the intensity to a light index, so it maps to
    /// this file's scale by the plain light. A cylinder becomes a point light (no placed light
    /// has that shape). Colour white: the game's lights have none.
    pub fn from_pod(light: &Light, sector: Option<usize>) -> Self {
        let position = coords::to_render(light.position).to_array();
        let intensity = light.intensity.raw() as f32 / PLAIN_LIGHT;
        let radius = light.radius.to_f32();
        let (kind, direction, angle) = match light.kind {
            LightKind::Cone => (
                LightShape::Spot,
                Some(
                    coords::to_render(light.rotation.rows[2])
                        .normalize_or_zero()
                        .to_array(),
                ),
                Some(light.angle.to_f32().to_degrees()),
            ),
            _ => (LightShape::Point, None, None),
        };
        let place = sector.map_or_else(|| "global list".to_owned(), |s| format!("sector {s}"));
        Self {
            kind,
            position,
            color: white(),
            intensity,
            radius,
            direction,
            angle,
            sector,
            note: Some(format!(
                "track light ({place}), {:?} {:?}",
                light.kind, light.diffusion
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_file_reads_with_its_defaults() {
        let file = LightsFile::from_toml(
            r#"
track = "BELTANE"

[[light]]
position = [1.0, 2.0, 3.0]
radius = 12.0

[[light]]
kind = "spot"
position = [0.0, 5.0, 0.0]
color = [1.0, 0.8, 0.6]
intensity = 1.5
radius = 20.0
direction = [0.0, -1.0, 0.0]
angle = 40.0
"#,
        )
        .unwrap();
        assert!(file.is_for("beltane"));
        assert_eq!(file.lights.len(), 2);
        assert_eq!(file.lights[0].kind, LightShape::Point);
        assert_eq!(file.lights[0].color, [1.0; 3]);
        assert_eq!(file.lights[0].intensity, 1.0);
        assert_eq!(file.lights[1].kind, LightShape::Spot);
        assert_eq!(file.lights[1].angle, Some(40.0));
        assert_eq!(file.lights[0].sector, None);
    }

    #[test]
    fn a_pack_keeps_its_lights_by_track() {
        let file = pack_file(Path::new("packs/beltane-hd"), "Beltane");
        assert_eq!(file, Path::new("packs/beltane-hd/lights/BELTANE.toml"));
    }

    #[test]
    fn an_unknown_key_is_an_error() {
        let text = "track = \"X\"\n[[light]]\nposition = [0.0, 0.0, 0.0]\nradius = 1.0\nsize = 2\n";
        assert!(LightsFile::from_toml(text).is_err());
    }

    #[test]
    fn lights_that_cannot_shine_are_dropped() {
        let text = "track = \"X\"\n[[light]]\nposition = [0.0, 0.0, 0.0]\nradius = 0.0\n\
                    [[light]]\nposition = [0.0, 0.0, 0.0]\nradius = 3.0\n";
        let file = LightsFile::from_toml(text).unwrap().checked("test");
        assert_eq!(file.lights.len(), 1);
    }

    #[test]
    fn a_written_file_reads_back() {
        let file = LightsFile {
            track: "BELTANE".into(),
            lights: vec![PlacedLight {
                kind: LightShape::Spot,
                position: [1.0, 2.0, 3.0],
                color: [0.5, 0.6, 0.7],
                intensity: 2.0,
                radius: 9.0,
                direction: Some([0.0, -1.0, 0.0]),
                angle: Some(30.0),
                sector: Some(4),
                note: Some("test".into()),
            }],
        };
        assert_eq!(LightsFile::from_toml(&file.to_toml()).unwrap(), file);
    }
}
