// SPDX-License-Identifier: GPL-3.0-or-later
//! Placed lights of a track, `lights.toml` (ray-tracing study, `docs/nitro/raytracing-study.md`):
//! point and spot lights drawn per pixel over the track's own baked light.
//!
//! A track's file lives in an HD texture pack, `lights/<TRACK>.toml` ([`pack_file`]); `nitro.toml`'s
//! `[lighting]` turns the lights on or off, scales them and may name another file or folder
//! ([`crate::config::LightingSettings`]). Positions are in the renderer's space (Y up, POD's
//! `(x, y, z)` is `(x, z, −y)`), in track units (about metres).
//!
//! A track without a file takes its own light lists ([`LightsFile::from_track`]: the `.lum`
//! part of the track file, the lights the game uses for decorations and cars, never for the
//! road), as `nitro-pack lights` writes them for a file to start from.

use std::path::{Path, PathBuf};

use open_pod_formats::common::{Light, LightKind};
use open_pod_formats::track::Track;
use open_pod_mesh::coords;
use serde::{Deserialize, Serialize};

mod generated {
    include!(concat!(env!("OUT_DIR"), "/track_lights.rs"));
}

/// The game's plain light: a light index of 8192 leaves a texel as painted
/// (`open_pod_render`'s `PLAIN_LIGHT`).
const PLAIN_LIGHT: f32 = 8192.0;

/// The folder of an HD texture pack holding its tracks' lights.
pub const PACK_FOLDER: &str = "lights";

/// How the game's own lights are placed ([`PlacedLight::tuned`]), as tuned on Beltane's
/// ceiling spots and Roc's wide spheres (`docs/nitro/raytracing-study.md` §5.4): a warm white,
const TRACK_LIGHT_COLOR: [f32; 3] = [1.0, 0.8, 0.55];
/// twice their reach (the game's reach is for the cars; the road lies lower), a point light's
/// no further than this unless the game's already is (its spheres and cylinders light whole
/// stretches of the cars' way),
const POINT_REACH: f32 = 20.0;
/// half as bright again,
const TRACK_LIGHT_GAIN: f32 = 1.5;
/// never brighter than this (a few of the game's lights are 7 times the plain light, which a
/// car can take but which would leave a white disc on the road),
const MAX_TRACK_LIGHT: f32 = 3.0;
/// and dimmer as they reach further than this, a point light's, so that what one lights in all
/// (its brightness by its reach squared) stays at most that of a light of this reach: else
/// Roc's spheres of 30 to 90 units would flood their stretches of road;
const POINT_SPREAD: f32 = 16.0;
/// a spot's further than this, its cone lighting less around it than a point light.
const SPOT_SPREAD: f32 = 32.0;
/// A game light dimmer than this once tuned is left out: it would hardly show, and each light
/// in view costs a shadow ray per pixel.
const MIN_TRACK_LIGHT: f32 = 0.2;

/// Where the lights of the track of file name `track` lie in the pack at `pack_dir`:
/// `lights/<TRACK>.toml`, the name in capitals as the game's files.
#[must_use]
pub fn pack_file(pack_dir: &Path, track: &str) -> PathBuf {
    folder_file(&pack_dir.join(PACK_FOLDER), track)
}

/// Where the lights of the track of file name `track` lie in a folder of lights files:
/// `<TRACK>.toml`, the name in capitals as the game's files.
#[must_use]
pub fn folder_file(folder: &Path, track: &str) -> PathBuf {
    folder.join(format!("{}.toml", track.to_ascii_uppercase()))
}

/// A track's own lights as placed lights ([`LightsFile::from_track`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackLights {
    /// The lights placed, [`PlacedLight::tuned`].
    pub file: LightsFile,
    /// The lights left out, as the game has them ([`PlacedLight::from_pod`]), and why.
    pub left_out: Vec<(PlacedLight, LeftOut)>,
}

/// Why one of the track's own lights is not placed ([`LightsFile::from_track`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeftOut {
    /// It cannot reach its sector nor a sector seen from there.
    OutOfReach,
    /// Once tuned, it adds less than a fifth of the plain light.
    TooFaint,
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
    /// The track's own lights (global list, then sector by sector), [`PlacedLight::tuned`], for
    /// the track of file name `name`.
    ///
    /// A sector's light is left out when it cannot reach the box of its sector's geometry nor
    /// that of a sector seen from there: some tracks' light files came from another track
    /// (Road 70's and Skyrace's are Bank's, part of Zed's is West's) and put lights hundreds of
    /// units from their sectors, where the game, which lights only cars with them, never shows
    /// them, but where a placed light would light whatever lies there. A light too faint once
    /// tuned is left out too.
    #[must_use]
    pub fn from_track(track: &Track, name: &str) -> TrackLights {
        let mut lights = TrackLights {
            file: Self {
                track: name.to_ascii_uppercase(),
                lights: Vec::new(),
            },
            left_out: Vec::new(),
        };
        let Some(lighting) = &track.lighting else {
            return lights;
        };
        let lists = std::iter::once((None, &lighting.global)).chain(
            lighting
                .sectors
                .iter()
                .enumerate()
                .map(|(s, l)| (Some(s), l)),
        );
        for (sector, list) in lists {
            for light in list {
                let placed = PlacedLight::from_pod(light, sector);
                let near = sector.is_none_or(|s| {
                    let seen = track.visibility.get(s).into_iter().flatten();
                    let boxes = (std::iter::once(&s).chain(seen))
                        .filter_map(|&v| track.route.sectors.get(v))
                        .map(|v| (v.bbox_min.to_f32_array(), v.bbox_max.to_f32_array()));
                    reaches(light.position.to_f32_array(), placed.radius, boxes)
                });
                match placement(&placed, near) {
                    Ok(tuned) => lights.file.lights.push(tuned),
                    Err(why) => lights.left_out.push((placed, why)),
                }
            }
        }
        lights
    }

    /// The lights Nitro comes with for the track of file name `name` (`track-lights/`): its own,
    /// with the lamps painted on its pictures ([`crate::lamp_finder`]). Numbers only.
    #[must_use]
    pub fn built_in(name: &str) -> Option<Self> {
        let (track, text) =
            (generated::TRACK_LIGHTS.iter()).find(|(track, _)| track.eq_ignore_ascii_case(name))?;
        match Self::from_toml(text) {
            Ok(file) => Some(file.checked(track)),
            Err(e) => {
                log::warn!("built-in lights of {track}: {e}");
                None
            }
        }
    }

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
                "track light ({place}), {:?} {:?}, in the game: intensity {intensity:.2}, \
                 radius {radius:.1}",
                light.kind, light.diffusion
            )),
        }
    }

    /// The light as the game's own are placed: warm, twice its reach (a point light's at most
    /// [`POINT_REACH`] unless already further), half as bright again but at most 3 times the
    /// plain light, and dimmer as it reaches far ([`POINT_SPREAD`], [`SPOT_SPREAD`]).
    #[must_use]
    pub fn tuned(self) -> Self {
        let (reach, spread) = match self.kind {
            LightShape::Spot => (self.radius * 2.0, SPOT_SPREAD),
            LightShape::Point => (
                self.radius.max((self.radius * 2.0).min(POINT_REACH)),
                POINT_SPREAD,
            ),
        };
        let spread_out = (spread / reach).powi(2).min(1.0);
        Self {
            color: TRACK_LIGHT_COLOR,
            radius: reach,
            intensity: (self.intensity * TRACK_LIGHT_GAIN).min(MAX_TRACK_LIGHT) * spread_out,
            ..self
        }
    }
}

/// What becomes of one of the track's own lights, `near` if it reaches its sector: placed,
/// [`PlacedLight::tuned`], or left out.
fn placement(light: &PlacedLight, near: bool) -> Result<PlacedLight, LeftOut> {
    let tuned = light.clone().tuned();
    if !near {
        Err(LeftOut::OutOfReach)
    } else if tuned.intensity < MIN_TRACK_LIGHT {
        Err(LeftOut::TooFaint)
    } else {
        Ok(tuned)
    }
}

/// Whether a light at `position` (the game's space) of reach `radius` reaches one of `boxes`
/// (lower and upper corners).
fn reaches(
    position: [f32; 3],
    radius: f32,
    boxes: impl IntoIterator<Item = ([f32; 3], [f32; 3])>,
) -> bool {
    boxes
        .into_iter()
        .any(|(low, high)| gap_to_box(position, low, high) < radius)
}

/// How far `point` lies outside the box of corners `low` and `high`: 0 inside.
fn gap_to_box(point: [f32; 3], low: [f32; 3], high: [f32; 3]) -> f32 {
    (0..3)
        .map(|i| (low[i] - point[i]).max(point[i] - high[i]).max(0.0).powi(2))
        .sum::<f32>()
        .sqrt()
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
    fn the_built_in_lights_read_and_all_shine() {
        assert!(LightsFile::built_in("NO SUCH TRACK").is_none());
        for (track, text) in generated::TRACK_LIGHTS {
            let file = LightsFile::from_toml(text).unwrap_or_else(|e| panic!("{track}: {e}"));
            assert!(file.is_for(track), "{track}");
            assert!(!file.lights.is_empty(), "{track}");
            assert_eq!(LightsFile::built_in(track), Some(file), "{track}");
        }
    }

    #[test]
    fn a_pack_keeps_its_lights_by_track() {
        let file = pack_file(Path::new("packs/beltane-hd"), "Beltane");
        assert_eq!(file, Path::new("packs/beltane-hd/lights/BELTANE.toml"));
    }

    #[test]
    fn a_folder_keeps_its_lights_by_track() {
        let file = folder_file(Path::new("LIGHTS"), "zed");
        assert_eq!(file, Path::new("LIGHTS/ZED.toml"));
    }

    /// The reach and intensity of a game light of shape `kind` once tuned.
    fn tuned(kind: LightShape, radius: f32, intensity: f32) -> (f32, f32) {
        let light = PlacedLight {
            kind,
            position: [1.0, 2.0, 3.0],
            color: white(),
            intensity,
            radius,
            direction: None,
            angle: None,
            sector: Some(3),
            note: None,
        };
        let tuned = light.clone().tuned();
        assert_eq!(tuned.color, TRACK_LIGHT_COLOR);
        assert_eq!(
            (tuned.position, tuned.sector),
            (light.position, light.sector)
        );
        (tuned.radius, tuned.intensity)
    }

    fn close(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
    }

    #[test]
    fn a_ceiling_spot_reaches_twice_as_far_half_as_bright_again_within_bounds() {
        // Beltane's.
        assert!(close(tuned(LightShape::Spot, 11.4, 1.43), (22.8, 2.145)));
        // Too bright for the road.
        assert!(close(
            tuned(LightShape::Spot, 10.0, 7.7),
            (20.0, MAX_TRACK_LIGHT)
        ));
        // A long one: dimmer by (32 / 100)².
        assert!(close(
            tuned(LightShape::Spot, 50.0, 1.0),
            (100.0, 1.5 * 0.1024)
        ));
    }

    #[test]
    fn a_wide_point_light_reaches_no_further_and_shines_the_less() {
        // Zed's small spheres: twice the reach, as bright as allowed.
        let dimmed = 3.0 * (16.0f32 / 16.4).powi(2);
        assert!(close(tuned(LightShape::Point, 8.2, 2.67), (16.4, dimmed)));
        // Galleria's: twice the reach up to 20.
        assert!(close(
            tuned(LightShape::Point, 15.2, 0.6),
            (20.0, 0.9 * 0.64)
        ));
        // Roc's: their own reach, and dimmer by (16 / 30.4)².
        let dimmed = 3.0 * (16.0f32 / 30.4).powi(2);
        assert!(close(tuned(LightShape::Point, 30.4, 2.03), (30.4, dimmed)));
    }

    #[test]
    fn a_light_out_of_reach_or_too_faint_is_left_out() {
        let light = |radius, intensity| PlacedLight {
            kind: LightShape::Point,
            position: [0.0; 3],
            color: white(),
            intensity,
            radius,
            direction: None,
            angle: None,
            sector: Some(0),
            note: None,
        };
        assert!(placement(&light(8.0, 2.0), true).is_ok());
        assert_eq!(placement(&light(8.0, 2.0), false), Err(LeftOut::OutOfReach));
        // Nuke's: 0.48 over 77.6 units, 0.03 once spread.
        assert_eq!(placement(&light(77.6, 0.48), true), Err(LeftOut::TooFaint));
    }

    #[test]
    fn the_gap_to_a_box_is_naught_inside_and_the_distance_outside() {
        let (low, high) = ([0.0, 0.0, 0.0], [10.0, 10.0, 10.0]);
        assert!(gap_to_box([5.0, 5.0, 5.0], low, high).abs() < 1e-6);
        assert!((gap_to_box([13.0, 5.0, 5.0], low, high) - 3.0).abs() < 1e-5);
        assert!((gap_to_box([13.0, 14.0, 5.0], low, high) - 5.0).abs() < 1e-5);
        assert!((gap_to_box([-3.0, -4.0, 5.0], low, high) - 5.0).abs() < 1e-5);
    }

    #[test]
    fn a_light_far_from_every_box_does_not_reach() {
        let boxes = [
            ([0.0, 0.0, 0.0], [10.0, 10.0, 10.0]),
            ([100.0, 0.0, 0.0], [110.0, 10.0, 10.0]),
        ];
        assert!(reaches([5.0, 5.0, 5.0], 1.0, boxes));
        assert!(reaches([120.0, 5.0, 5.0], 11.0, boxes));
        assert!(!reaches([120.0, 5.0, 5.0], 9.0, boxes));
        assert!(!reaches([2000.0, 5.0, 5.0], 50.0, boxes));
        assert!(!reaches([5.0, 5.0, 5.0], 50.0, []));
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
