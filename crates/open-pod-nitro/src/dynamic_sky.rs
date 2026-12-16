// SPDX-License-Identifier: GPL-3.0-or-later
//! The dynamic sky: a procedural sky drawn by a shader, in place of a track's sky plane
//! (`docs/nitro/dynamic-sky.md`). A lighter alternative to a pack's equirectangular picture
//! ([`crate::sky_pack`]): no texture at all, only a few dozen numbers per track.
//!
//! Each track has its parameters in a TOML file, `dynamic-skies/<TRACK>.toml` in this crate,
//! built into the program ([`embedded`]); `nitro-pack dynamic-skies` derives them from the
//! colours of the track's own sky ([`derive`]). The player may override any key in a file of
//! the same name in `[skies] dynamic`'s folder ([`for_track`]):
//!
//! ```toml
//! panorama = true            # keep the game's scenery band in front
//! animation_speed = 1.0      # clouds' pace
//!
//! [gradient]
//! zenith = "#20406a"
//! middle = "#4a74a0"
//! horizon = "#9ab4c8"
//! ground = "#3a3c40"
//!
//! [sun]
//! visible = true
//! azimuth = 135.0            # degrees from the track's +x, clockwise seen from above
//! elevation = 35.0           # degrees above the horizon
//! color = "#fff2d0"
//! size = 2.0                 # the disc's radius, degrees
//! glow = 0.4                 # the halo's strength
//!
//! [[clouds]]                 # one or two layers
//! coverage = 0.5             # share of the sky covered, 0 to 1
//! density = 0.8              # opacity of the thickest clouds
//! scale = 1.5                # features per plane height: larger, smaller clouds
//! speed = 0.02               # plane heights per second
//! wind = 45.0                # degrees, the way they drift
//! color = "#ffffff"
//! shade = "#8090a0"
//!
//! [haze]
//! color = "#b0c0d0"
//! amount = 0.4
//!
//! [stars]
//! density = 0.0
//! brightness = 1.0
//!
//! [creatures]                # far creatures over the horizon
//! count = 3                  # 0 to 8
//! color = "#101014"
//! size = 0.6                 # wingspan, degrees
//! speed = 1.0
//!
//! [events]                   # storms or emissions, now and then
//! kind = "emission"          # "none", "storm" or "emission"
//! every = 180.0              # seconds: one chance of an event in each such slot
//! chance = 0.6               # the chance of it
//! duration = 60.0            # seconds it lasts
//! intensity = 1.0
//! color = "#6a1208"          # the sky's colour at its height
//! glow = "#ff6a1a"           # the clouds' glow, from below
//! lightning = 12.0           # flashes per minute at its height
//! pulse = 4.0                # seconds between two pulses of the glow
//! ```
//!
//! Rendering only: the sky's time is the race's render clock, and its events a pure function
//! of that time and a seed ([`moment`]). Nothing here touches the simulation.
//!
//! *Online sync (later, not implemented):* every machine of a session would compute the same
//! events from the same `seed` (shared by the host with the race's setup, instead of
//! [`track_seed`]) and the race's own clock (ticks since the start, rather than each machine's
//! render clock), so that an emission starts at the same race time everywhere. The parameters
//! would travel the same way, as the host's file. [`moment`] already takes both as arguments and
//! keeps no state, which is all such a sync needs.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use glam::Vec3;
use open_pod_mesh::sky::SkyView;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::sky_pack::{bake_original, equirect_direction};

mod generated {
    include!(concat!(env!("OUT_DIR"), "/dynamic_skies.rs"));
}

/// The most cloud layers the shader draws.
pub const MAX_CLOUD_LAYERS: usize = 2;

/// An sRGB colour, `"#rrggbb"` in the files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    /// The colour from 0–1 channels, rounded.
    #[must_use]
    pub fn from_unit(c: [f32; 3]) -> Self {
        Self(c.map(|x| (x * 255.0).round().clamp(0.0, 255.0) as u8))
    }

    /// The channels from 0 to 1.
    #[must_use]
    pub fn unit(self) -> [f32; 3] {
        self.0.map(|x| f32::from(x) / 255.0)
    }

    /// Relative luminance of the sRGB values, 0 to 1 (Rec. 709 weights, without linearising).
    #[must_use]
    pub fn luma(self) -> f32 {
        let [r, g, b] = self.unit();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

impl std::str::FromStr for Rgb {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let hex = s.strip_prefix('#').unwrap_or(s);
        if hex.len() != 6 || !hex.is_ascii() {
            return Err(format!("colour {s:?}: \"#rrggbb\" expected"));
        }
        let channel = |k: usize| {
            u8::from_str_radix(&hex[2 * k..2 * k + 2], 16)
                .map_err(|_| format!("colour {s:?}: \"#rrggbb\" expected"))
        };
        Ok(Self([channel(0)?, channel(1)?, channel(2)?]))
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// A track's dynamic sky.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DynamicSky {
    /// Whether the game's scenery band (the panorama) stays in front of the sky.
    pub panorama: bool,
    /// The clouds' pace: 1 as derived, 0 still.
    pub animation_speed: f32,
    /// The sky's colours from the zenith down.
    pub gradient: Gradient,
    /// The sun (or moon).
    pub sun: Sun,
    /// Cloud layers, the higher first; at most [`MAX_CLOUD_LAYERS`].
    pub clouds: Vec<CloudLayer>,
    /// The haze along the horizon.
    pub haze: Haze,
    /// Stars, where the sky is dark enough.
    pub stars: Stars,
    /// Storms or emissions, now and then.
    pub events: Events,
    /// Far creatures flying over the horizon.
    pub creatures: Creatures,
}

/// `[creatures]`: far, fictional flying creatures, dark silhouettes over the horizon.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Creatures {
    /// How many, 0 to 8.
    pub count: u32,
    /// Their colour.
    pub color: Rgb,
    /// Their wingspan, degrees.
    pub size: f32,
    /// Their pace: 1 glides slowly, beating their wings now and then.
    pub speed: f32,
}

impl Default for Creatures {
    fn default() -> Self {
        Self {
            count: 0,
            color: Rgb([0x10, 0x10, 0x14]),
            size: 0.6,
            speed: 1.0,
        }
    }
}

/// `[gradient]`: the sky's colour by elevation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Gradient {
    /// Straight up.
    pub zenith: Rgb,
    /// Around 30° elevation.
    pub middle: Rgb,
    /// Just above the horizon.
    pub horizon: Rgb,
    /// Below the horizon, where the track does not cover it.
    pub ground: Rgb,
}

/// `[sun]`: a disc and its halo.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sun {
    /// Whether the disc shows.
    pub visible: bool,
    /// Degrees from the track's +x axis, clockwise seen from above.
    pub azimuth: f32,
    /// Degrees above the horizon.
    pub elevation: f32,
    /// The disc's colour.
    pub color: Rgb,
    /// The disc's radius, degrees.
    pub size: f32,
    /// The halo's strength, 0 to 2.
    pub glow: f32,
}

/// `[[clouds]]`: one layer of clouds on a plane above the eye.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CloudLayer {
    /// Share of the sky covered, 0 to 1.
    pub coverage: f32,
    /// Opacity of the thickest clouds, 0 to 1.
    pub density: f32,
    /// Features per plane height: larger, smaller clouds.
    pub scale: f32,
    /// Plane heights per second.
    pub speed: f32,
    /// Degrees from the track's +x, clockwise seen from above, the way the clouds drift.
    pub wind: f32,
    /// The lit side's colour.
    pub color: Rgb,
    /// The thick parts' colour.
    pub shade: Rgb,
}

/// `[haze]`: a band of colour along the horizon.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Haze {
    /// Its colour.
    pub color: Rgb,
    /// How much it covers the sky and clouds near the horizon, 0 to 1.
    pub amount: f32,
}

/// `[stars]`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Stars {
    /// How many, 0 (none) to 1.
    pub density: f32,
    /// How bright, 0 to 2.
    pub brightness: f32,
}

/// What kind of event a track's sky has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    /// A calm sky.
    #[default]
    None,
    /// Dark clouds closing in, lightning.
    Storm,
    /// A *S.T.A.L.K.E.R.*-like emission: the sky turns red, a glow pulses under the clouds,
    /// lightning everywhere.
    Emission,
}

/// `[events]`: storms or emissions, now and then.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Events {
    /// What they are.
    pub kind: EventKind,
    /// Seconds of a slot: each slot holds at most one event.
    pub every: f32,
    /// The chance of an event in a slot, 0 to 1.
    pub chance: f32,
    /// Seconds an event lasts (at most `every`).
    pub duration: f32,
    /// How strong, 0 to 1.
    pub intensity: f32,
    /// The sky's colour at an event's height.
    pub color: Rgb,
    /// The clouds' glow from below (emission) or the flashes' colour (storm).
    pub glow: Rgb,
    /// Flashes per minute at an event's height.
    pub lightning: f32,
    /// Seconds between two pulses of an emission's glow.
    pub pulse: f32,
}

impl Default for DynamicSky {
    fn default() -> Self {
        Self {
            panorama: true,
            animation_speed: 1.0,
            gradient: Gradient::default(),
            sun: Sun::default(),
            clouds: vec![CloudLayer::default()],
            haze: Haze::default(),
            stars: Stars::default(),
            events: Events::default(),
            creatures: Creatures::default(),
        }
    }
}

impl Default for Gradient {
    fn default() -> Self {
        Self {
            zenith: Rgb([0x2a, 0x4a, 0x7a]),
            middle: Rgb([0x5a, 0x80, 0xac]),
            horizon: Rgb([0xa8, 0xbc, 0xcc]),
            ground: Rgb([0x40, 0x40, 0x44]),
        }
    }
}

impl Default for Sun {
    fn default() -> Self {
        Self {
            visible: false,
            azimuth: 135.0,
            elevation: 35.0,
            color: Rgb([0xff, 0xf2, 0xd8]),
            size: 1.5,
            glow: 0.4,
        }
    }
}

impl Default for CloudLayer {
    fn default() -> Self {
        Self {
            coverage: 0.45,
            density: 0.8,
            scale: 1.5,
            speed: 0.01,
            wind: 45.0,
            color: Rgb([0xf0, 0xf0, 0xf0]),
            shade: Rgb([0x80, 0x88, 0x98]),
        }
    }
}

impl Default for Haze {
    fn default() -> Self {
        Self {
            color: Rgb([0xb0, 0xbc, 0xc8]),
            amount: 0.4,
        }
    }
}

impl Default for Stars {
    fn default() -> Self {
        Self {
            density: 0.0,
            brightness: 1.0,
        }
    }
}

impl Default for Events {
    fn default() -> Self {
        Self {
            kind: EventKind::None,
            every: 180.0,
            chance: 0.5,
            duration: 60.0,
            intensity: 1.0,
            color: Rgb([0x6a, 0x12, 0x08]),
            glow: Rgb([0xff, 0x6a, 0x1a]),
            lightning: 10.0,
            pulse: 4.0,
        }
    }
}

/// Why a track's dynamic sky could not be read.
#[derive(Debug, thiserror::Error)]
pub enum DynamicSkyError {
    /// The player's file exists but could not be read.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The failure.
        source: io::Error,
    },
    /// A file is not TOML, or not these parameters.
    #[error("{name}: {message}")]
    Toml {
        /// The file, or the built-in track's name.
        name: String,
        /// The failure.
        message: String,
    },
}

/// The built-in parameters of `track` (its file name, case ignored), as their file's text.
#[must_use]
pub fn embedded(track: &str) -> Option<&'static str> {
    generated::DYNAMIC_SKIES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(track))
        .map(|(_, text)| *text)
}

/// The names of the tracks with built-in parameters.
pub fn embedded_tracks() -> impl Iterator<Item = &'static str> {
    generated::DYNAMIC_SKIES.iter().map(|(name, _)| *name)
}

/// `track`'s dynamic sky: its built-in parameters (the defaults for a track without), every key
/// of the player's `<TRACK>.toml` in `dir` over them, then brought into range; the notes say
/// what was changed. A missing file is no error.
pub fn for_track(
    track: &str,
    dir: Option<&Path>,
) -> Result<(DynamicSky, Vec<String>), DynamicSkyError> {
    let mut value = match embedded(track) {
        Some(text) => parse_value(text, track)?,
        None => toml::Table::new(),
    };
    if let Some(dir) = dir
        && let Some((path, text)) = player_file(dir, track)?
    {
        let over = parse_value(&text, &path.display().to_string())?;
        merge(&mut value, over);
    }
    let sky: DynamicSky =
        toml::Value::Table(value)
            .try_into()
            .map_err(|error: toml::de::Error| DynamicSkyError::Toml {
                name: track.to_owned(),
                message: error.to_string(),
            })?;
    Ok(sky.checked())
}

/// The player's file for `track` in `dir`: `<TRACK>.toml`, upper, lower or as given.
fn player_file(dir: &Path, track: &str) -> Result<Option<(PathBuf, String)>, DynamicSkyError> {
    for name in [
        track.to_ascii_uppercase(),
        track.to_ascii_lowercase(),
        track.to_owned(),
    ] {
        let path = dir.join(format!("{name}.toml"));
        match fs::read_to_string(&path) {
            Ok(text) => return Ok(Some((path, text))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(source) => return Err(DynamicSkyError::Io { path, source }),
        }
    }
    Ok(None)
}

fn parse_value(text: &str, name: &str) -> Result<toml::Table, DynamicSkyError> {
    text.parse::<toml::Table>()
        .map_err(|error| DynamicSkyError::Toml {
            name: name.to_owned(),
            message: error.to_string(),
        })
}

/// `over`'s keys into `base`, tables key by key; anything else (arrays among them) replaced.
fn merge(base: &mut toml::Table, over: toml::Table) {
    for (key, value) in over {
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(inner)), toml::Value::Table(value)) => merge(inner, value),
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

impl DynamicSky {
    /// The parameters from a file's text, the defaults for missing keys (unchecked).
    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// The parameters as a file's text.
    #[must_use]
    pub fn to_toml(&self) -> String {
        toml::to_string(self).expect("dynamic sky serializes")
    }

    /// The values brought into range, with a note for each that was not.
    #[must_use]
    pub fn checked(mut self) -> (Self, Vec<String>) {
        let mut notes = Vec::new();
        let mut range = |name: &str, value: &mut f32, min: f32, max: f32, default: f32| {
            if !(value.is_finite() && (min..=max).contains(value)) {
                notes.push(format!("{name} {value} not in [{min}, {max}]: {default}"));
                *value = default;
            }
        };
        let d = Self::default();
        range(
            "animation_speed",
            &mut self.animation_speed,
            0.0,
            20.0,
            d.animation_speed,
        );
        let sun = &mut self.sun;
        range(
            "sun.azimuth",
            &mut sun.azimuth,
            -360.0,
            720.0,
            d.sun.azimuth,
        );
        range(
            "sun.elevation",
            &mut sun.elevation,
            -90.0,
            90.0,
            d.sun.elevation,
        );
        range("sun.size", &mut sun.size, 0.0, 20.0, d.sun.size);
        range("sun.glow", &mut sun.glow, 0.0, 2.0, d.sun.glow);
        let c = CloudLayer::default();
        for (k, layer) in self.clouds.iter_mut().enumerate() {
            let name = |key: &str| format!("clouds[{k}].{key}");
            range(&name("coverage"), &mut layer.coverage, 0.0, 1.0, c.coverage);
            range(&name("density"), &mut layer.density, 0.0, 1.0, c.density);
            range(&name("scale"), &mut layer.scale, 0.05, 20.0, c.scale);
            range(&name("speed"), &mut layer.speed, -2.0, 2.0, c.speed);
            range(&name("wind"), &mut layer.wind, -360.0, 720.0, c.wind);
        }
        range(
            "haze.amount",
            &mut self.haze.amount,
            0.0,
            1.0,
            d.haze.amount,
        );
        range("stars.density", &mut self.stars.density, 0.0, 1.0, 0.0);
        range(
            "stars.brightness",
            &mut self.stars.brightness,
            0.0,
            2.0,
            1.0,
        );
        let e = &mut self.events;
        let de = Events::default();
        range("events.every", &mut e.every, 5.0, 3600.0, de.every);
        range("events.chance", &mut e.chance, 0.0, 1.0, de.chance);
        range("events.duration", &mut e.duration, 1.0, 3600.0, de.duration);
        range("events.intensity", &mut e.intensity, 0.0, 1.0, de.intensity);
        range(
            "events.lightning",
            &mut e.lightning,
            0.0,
            120.0,
            de.lightning,
        );
        range("events.pulse", &mut e.pulse, 0.2, 60.0, de.pulse);
        let creatures = &mut self.creatures;
        range("creatures.size", &mut creatures.size, 0.05, 10.0, 0.6);
        range("creatures.speed", &mut creatures.speed, 0.0, 10.0, 1.0);
        let e = &mut self.events;
        if e.duration > e.every {
            notes.push(format!(
                "events.duration {} longer than events.every {}: {}",
                e.duration, e.every, e.every
            ));
            e.duration = e.every;
        }
        let c = &mut self.creatures;
        if c.count > 8 {
            notes.push(format!("creatures.count {} > 8: 8", c.count));
            c.count = 8;
        }
        if self.clouds.len() > MAX_CLOUD_LAYERS {
            notes.push(format!(
                "{} cloud layers: the first {MAX_CLOUD_LAYERS} kept",
                self.clouds.len()
            ));
            self.clouds.truncate(MAX_CLOUD_LAYERS);
        }
        (self, notes)
    }

    /// Direction towards the sun, renderer axes (y up, POD `(x, y)` = `(x, −z)`).
    #[must_use]
    pub fn sun_direction(&self) -> Vec3 {
        direction(self.sun.azimuth, self.sun.elevation)
    }
}

/// The unit direction `azimuth` degrees clockwise from +x seen from above, `elevation` up,
/// renderer axes.
#[must_use]
pub fn direction(azimuth: f32, elevation: f32) -> Vec3 {
    let (a, e) = (azimuth.to_radians(), elevation.to_radians());
    // Clockwise seen from above: POD heading −a, POD (x, y) = renderer (x, −z).
    Vec3::new(a.cos() * e.cos(), e.sin(), a.sin() * e.cos())
}

/// The azimuth and elevation, degrees, of a renderer-axes direction ([`direction`]'s inverse).
#[must_use]
pub fn azimuth_elevation(d: Vec3) -> (f32, f32) {
    let d = d.normalize_or_zero();
    let azimuth = d.z.atan2(d.x).to_degrees().rem_euclid(360.0);
    (azimuth, d.y.clamp(-1.0, 1.0).asin().to_degrees())
}

/// The seed of `track`'s events: FNV-1a of its upper-case name, the same on every machine.
#[must_use]
pub fn track_seed(track: &str) -> u64 {
    track
        .to_ascii_uppercase()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
}

/// What the sky's events do at one moment, for the shader.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkyMoment {
    /// How far a storm has closed in, 0 to 1.
    pub storm: f32,
    /// How far an emission has gone, 0 to 1.
    pub emission: f32,
    /// The emission's glow pulse, 0 to 1.
    pub pulse: f32,
    /// A lightning flash's light, 0 to 1.
    pub flash: f32,
    /// The bolt's azimuth, degrees ([`direction`]'s), while it flashes.
    pub bolt_azimuth: f32,
    /// A number from 0 to 1 that shapes the bolt.
    pub bolt_shape: f32,
}

/// A well-mixed 64-bit hash of `seed` and `k` (`SplitMix64`'s finaliser).
fn mix(seed: u64, k: u64) -> u64 {
    let mut z = seed ^ k.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A number in `[0, 1)` from a hash.
fn unit(h: u64) -> f64 {
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// How far into its event the sky is at `seconds`: 0 outside, rising over the first fifth,
/// falling over the last quarter; and the event's start.
fn envelope(events: &Events, seed: u64, seconds: f64) -> (f64, f64) {
    let every = f64::from(events.every);
    let duration = f64::from(events.duration).min(every);
    if events.kind == EventKind::None || events.chance <= 0.0 || seconds < 0.0 {
        return (0.0, 0.0);
    }
    let slot = (seconds / every).floor();
    let h = mix(seed, slot as u64);
    if unit(h) >= f64::from(events.chance) {
        return (0.0, 0.0);
    }
    // The first slot's event waits a little: a race does not start in a storm.
    let earliest = if slot == 0.0 { every * 0.25 } else { 0.0 };
    let room = (every - duration - earliest).max(0.0);
    let start = slot * every + earliest + unit(mix(h, 1)) * room;
    let t = (seconds - start) / duration;
    let rise = (t / 0.2).clamp(0.0, 1.0);
    let fall = ((1.0 - t) / 0.25).clamp(0.0, 1.0);
    let level = if (0.0..1.0).contains(&t) {
        let s = rise.min(fall);
        s * s * (3.0 - 2.0 * s)
    } else {
        0.0
    };
    (level, start)
}

/// The sky's events at `seconds` of the race's clock, for `seed`: a pure function of both, so
/// that machines sharing them see the same sky (see the module's note on online sync).
#[must_use]
pub fn moment(events: &Events, seed: u64, seconds: f64) -> SkyMoment {
    let (level, start) = envelope(events, seed, seconds);
    let mut out = SkyMoment::default();
    if level <= 0.0 {
        return out;
    }
    let intensity = f64::from(events.intensity);
    let level = level * intensity;
    match events.kind {
        EventKind::None => return out,
        EventKind::Storm => out.storm = level as f32,
        EventKind::Emission => {
            out.emission = level as f32;
            // Pulses quicken as the emission peaks.
            let period = f64::from(events.pulse) / (0.6 + 0.8 * level);
            let phase = ((seconds - start) / period).fract();
            out.pulse = (0.5 - 0.5 * (phase * std::f64::consts::TAU).cos()).powi(3) as f32;
        }
    }
    // Lightning: slots of the mean gap between flashes, one flash at most in each, only past
    // the event's first rise.
    if events.lightning > 0.0 && level > 0.3 * intensity {
        let gap = 60.0 / f64::from(events.lightning);
        let slot = (seconds / gap).floor();
        let h = mix(seed ^ 0x5bd1_e995, slot as u64);
        if unit(h) < level {
            let at = slot * gap + unit(mix(h, 2)) * gap * 0.7;
            let age = seconds - at;
            if age >= 0.0 {
                // Two quick strokes, then the afterglow.
                let strokes = (-age / 0.06).exp() + 0.7 * (-(age - 0.18).abs() / 0.05).exp();
                out.flash = (strokes.min(1.0) * level.min(1.0)) as f32;
                out.bolt_azimuth = (unit(mix(h, 3)) * 360.0) as f32;
                out.bolt_shape = unit(mix(h, 4)) as f32;
            }
        }
    }
    out
}

/// The parameters of a track's dynamic sky derived from the game's own sky: the gradient
/// from the baked sky plane at three heights, the clouds from the plane's page (its light and
/// dark parts, their share, the game's wind and repeat), the haze from the panorama, the sun
/// where the track's light comes from, stars on a dark sky, and the kind of events that suit
/// the colours (an emission on a red sky, a storm on a grey one). `light` is the direction
/// towards the track's light (renderer axes), if it has one.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "one reading of the sky, step by step"
)]
pub fn derive(view: &SkyView, light: Option<Vec3>) -> DynamicSky {
    let mut sky = DynamicSky::default();
    let Some(plane) = &view.plane else {
        // A closed track: a dark, still sky, should it show at all.
        sky.gradient = Gradient {
            zenith: Rgb([0x0c, 0x0c, 0x10]),
            middle: Rgb([0x18, 0x18, 0x1e]),
            horizon: Rgb([0x28, 0x28, 0x2e]),
            ground: Rgb([0x10, 0x10, 0x12]),
        };
        sky.clouds[0].coverage = 0.2;
        sky.clouds[0].color = Rgb([0x40, 0x40, 0x48]);
        sky.clouds[0].shade = Rgb([0x18, 0x18, 0x1c]);
        sky.haze.color = Rgb([0x20, 0x20, 0x24]);
        sky.stars.density = 0.3;
        sky.panorama = view.panorama.is_some();
        return sky;
    };
    let baked = bake_original(view, 256, false);
    let band = |low: f32, high: f32| band_average(&baked, low, high);
    let zenith = band(60.0, 90.0);
    let middle = band(25.0, 40.0);
    let horizon = band(11.0, 16.0);
    let panorama = view.panorama.as_ref().map(|p| opaque_average(&p.image));
    // The page's light and dark parts: the clouds and what lies between them.
    let mut lumas: Vec<([f32; 3], f32)> = (0..plane.image.height())
        .flat_map(|y| (0..plane.image.width()).map(move |x| (x, y)))
        .map(|(x, y)| {
            let p = plane.image.get(x, y);
            let c = [p[0], p[1], p[2]].map(|v| f32::from(v) / 255.0);
            (c, 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2])
        })
        .collect();
    lumas.sort_by(|a, b| a.1.total_cmp(&b.1));
    let n = lumas.len().max(1);
    let part = |from: f32, to: f32| {
        let (a, b) = (
            (from * n as f32) as usize,
            ((to * n as f32) as usize).max(1),
        );
        mean(lumas[a.min(n - 1)..b.min(n)].iter().map(|(c, _)| *c))
    };
    let dark = part(0.05, 0.3);
    let light_part = part(0.93, 1.0);
    // The baked bands are the page's average, shaded with the distance: the sky between the
    // clouds is its dark part, shaded the same.
    let between =
        (luma(dark) / luma(mean(lumas.iter().map(|(c, _)| *c))).max(1e-3)).clamp(0.3, 1.0);
    let (zenith, middle, horizon) = (
        scale(zenith, between),
        scale(middle, between),
        scale(horizon, between),
    );
    sky.gradient = Gradient {
        zenith: Rgb::from_unit(zenith),
        middle: Rgb::from_unit(middle),
        horizon: Rgb::from_unit(horizon),
        ground: Rgb::from_unit(scale(horizon, 0.35)),
    };
    let (dark_luma, light_luma) = (luma(dark), luma(light_part));
    let contrast = light_luma - dark_luma;
    let threshold = f32::midpoint(dark_luma, light_luma);
    let above = lumas.iter().filter(|(_, l)| *l > threshold).count() as f32 / n as f32;
    let layer = &mut sky.clouds[0];
    layer.coverage = above.clamp(0.15, 0.85);
    layer.density = (0.35 + contrast * 2.0).clamp(0.35, 0.95);
    layer.color = Rgb::from_unit(light_part);
    layer.shade = Rgb::from_unit(mix_rgb(dark, light_part, 0.35));
    // The game's page repeats every 256 / texels_per_unit units, at `height` above the eye
    // (roughly: the eye is near the ground); about four clouds across a page.
    let height = plane.height.abs().max(1.0);
    let page_units = 256.0 / plane.texels_per_unit.max(1e-6);
    layer.scale = (4.0 * height / page_units).clamp(0.3, 8.0);
    // The game's drift, along both page axes: 45° in POD axes, so −45° clockwise. Half as fast
    // as the game's, which races overhead (BELTANE's, a fifth of a height a second).
    layer.speed = (0.5 * plane.scroll_per_second * std::f32::consts::SQRT_2
        / plane.texels_per_unit.max(1e-6)
        / height)
        .clamp(0.0, 0.1);
    layer.wind = 315.0;
    if plane.scroll_per_second == 0.0 {
        // A still sky in the game: a slow drift all the same, for a living sky.
        layer.speed = 0.004;
    }
    // A higher, thinner veil, the same tones.
    let mut veil = *layer;
    veil.coverage = (layer.coverage * 0.6).clamp(0.1, 0.6);
    veil.density = (layer.density * 0.45).clamp(0.15, 0.5);
    veil.scale = (layer.scale * 0.45).clamp(0.2, 4.0);
    veil.speed = layer.speed * 0.6;
    veil.wind = layer.wind + 25.0;
    sky.clouds = vec![veil, *layer];
    sky.haze.color = Rgb::from_unit(match panorama {
        Some(band) => mix_rgb(horizon, band, 0.3),
        None => horizon,
    });
    sky.haze.amount = 0.35;
    sky.panorama = view.panorama.is_some();
    // The sun: the track's own if it shows one, else where its light comes from, unseen.
    if let Some(d) = view.sun.or(light) {
        let (azimuth, elevation) = azimuth_elevation(d);
        sky.sun.azimuth = (azimuth * 10.0).round() / 10.0;
        sky.sun.elevation = ((elevation.clamp(8.0, 75.0)) * 10.0).round() / 10.0;
    }
    sky.sun.visible = view.sun.is_some();
    let sky_luma = luma(zenith).max(luma(middle));
    if sky_luma < 0.12 {
        sky.stars.density = 0.6;
        sky.sun.color = Rgb([0xdc, 0xe4, 0xf0]);
    }
    // A few far creatures, dark against the horizon.
    sky.creatures.count = 3;
    sky.creatures.color = Rgb::from_unit(scale(horizon, 0.3));
    // Events that suit the colours.
    let average = mean([zenith, middle, horizon, light_part].into_iter());
    let [r, g, b] = average;
    let saturation = {
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        if max > 0.0 { (max - min) / max } else { 0.0 }
    };
    let events = &mut sky.events;
    if r > g * 2.0 && r > b * 2.0 {
        events.kind = EventKind::Emission;
        events.chance = 0.7;
    } else if saturation < 0.25 && luma(average) < 0.45 && luma(average) >= 0.08 {
        events.kind = EventKind::Storm;
        events.chance = 0.5;
        events.color = Rgb::from_unit(scale(average, 0.35));
        events.glow = Rgb([0xdc, 0xe0, 0xff]);
        events.lightning = 8.0;
    }
    for layer in &mut sky.clouds {
        for value in [
            &mut layer.coverage,
            &mut layer.density,
            &mut layer.scale,
            &mut layer.speed,
            &mut layer.wind,
        ] {
            *value = round3(*value);
        }
    }
    sky
}

/// `x` to three decimals, for files that read well.
fn round3(x: f32) -> f32 {
    (x * 1000.0).round() / 1000.0
}

/// Mean colour, 0–1, of the rows of an equirectangular picture between two elevations.
fn band_average(image: &open_pod_mesh::RgbaImage, low: f32, high: f32) -> [f32; 3] {
    let (w, h) = (image.width(), image.height());
    let mut colours = Vec::new();
    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        let elevation = equirect_direction(0.5, v, 0.0).y.asin().to_degrees();
        if (low..=high).contains(&elevation) {
            colours.extend((0..w).map(|x| {
                let p = image.get(x, y);
                [p[0], p[1], p[2]].map(|c| f32::from(c) / 255.0)
            }));
        }
    }
    mean(colours.into_iter())
}

/// Mean colour, 0–1, of a picture's opaque texels.
fn opaque_average(image: &open_pod_mesh::RgbaImage) -> [f32; 3] {
    mean(
        (0..image.height())
            .flat_map(|y| (0..image.width()).map(move |x| (x, y)))
            .map(|(x, y)| image.get(x, y))
            .filter(|p| p[3] > 127)
            .map(|p| [p[0], p[1], p[2]].map(|c| f32::from(c) / 255.0)),
    )
}

fn mean(colours: impl Iterator<Item = [f32; 3]>) -> [f32; 3] {
    let (mut sum, mut n) = ([0.0f64; 3], 0usize);
    for c in colours {
        for k in 0..3 {
            sum[k] += f64::from(c[k]);
        }
        n += 1;
    }
    sum.map(|s| (s / n.max(1) as f64) as f32)
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn scale(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|x| x * k)
}

fn mix_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// A track's parameters as a file: a header saying where they come from, then the keys.
#[must_use]
pub fn file_text(track: &str, origin: &str, sky: &DynamicSky) -> String {
    format!(
        "# Open-Pod Nitro: {track}'s dynamic sky (docs/nitro/dynamic-sky.md).\n\
         # Derived by `nitro-pack dynamic-skies` from the colours of the track's sky in {origin}:\n\
         # numbers only, no picture of the game. Override any key in the save folder's\n\
         # dynamic-skies/{track}.toml.\n\n{}",
        sky.to_toml()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_read_and_write_as_hex() {
        let c: Rgb = "#1a2B3c".parse().unwrap();
        assert_eq!(c, Rgb([0x1a, 0x2b, 0x3c]));
        assert_eq!(c.to_string(), "#1a2b3c");
        assert!("#12345".parse::<Rgb>().is_err());
        assert!("#gg0000".parse::<Rgb>().is_err());
        assert_eq!("00ff00".parse::<Rgb>().unwrap(), Rgb([0, 255, 0]));
    }

    #[test]
    fn an_empty_file_takes_the_defaults_and_round_trips() {
        assert_eq!(DynamicSky::from_toml("").unwrap(), DynamicSky::default());
        let mut sky = DynamicSky::default();
        sky.events.kind = EventKind::Emission;
        sky.clouds.push(CloudLayer {
            coverage: 0.2,
            ..CloudLayer::default()
        });
        assert_eq!(DynamicSky::from_toml(&sky.to_toml()).unwrap(), sky);
    }

    #[test]
    fn misspelt_keys_and_kinds_are_errors() {
        assert!(DynamicSky::from_toml("[sun]\nazimut = 3.0\n").is_err());
        assert!(DynamicSky::from_toml("[events]\nkind = \"blowout\"\n").is_err());
        assert!(DynamicSky::from_toml("[gradient]\nzenith = \"blue\"\n").is_err());
    }

    #[test]
    fn out_of_range_values_fall_back() {
        let text = "animation_speed = -1.0\n[events]\nevery = 30.0\nduration = 90.0\nchance = 2.0\n\
                    [[clouds]]\ncoverage = 3.0\n[[clouds]]\n[[clouds]]\n";
        let (sky, notes) = DynamicSky::from_toml(text).unwrap().checked();
        assert_eq!(notes.len(), 5, "{notes:?}");
        assert_eq!(sky.animation_speed, 1.0);
        assert_eq!(sky.events.duration, 30.0);
        assert_eq!(sky.events.chance, 0.5);
        assert_eq!(sky.clouds.len(), MAX_CLOUD_LAYERS);
        assert_eq!(sky.clouds[0].coverage, CloudLayer::default().coverage);
    }

    #[test]
    fn every_built_in_file_reads_cleanly() {
        let mut count = 0;
        for track in embedded_tracks() {
            let text = embedded(track).unwrap();
            let sky = DynamicSky::from_toml(text).unwrap_or_else(|e| panic!("{track}: {e}"));
            let (_, notes) = sky.checked();
            assert!(notes.is_empty(), "{track}: {notes:?}");
            count += 1;
        }
        assert!(count >= 33, "only {count} built-in skies");
        assert!(embedded("beltane").is_some());
    }

    #[test]
    fn an_unknown_track_takes_the_defaults() {
        let (sky, notes) = for_track("NO-SUCH-TRACK", None).unwrap();
        assert_eq!(sky, DynamicSky::default());
        assert_eq!(notes, Vec::<String>::new());
    }

    #[test]
    fn the_players_file_overrides_key_by_key() {
        let dir = std::env::temp_dir().join(format!("nitro-dynamic-sky-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let built_in = for_track("BELTANE", None).unwrap().0;
        // A missing file: the built-in sky.
        assert_eq!(for_track("BELTANE", Some(&dir)).unwrap().0, built_in);
        fs::write(
            dir.join("BELTANE.toml"),
            "[events]\nkind = \"emission\"\n[gradient]\nzenith = \"#000000\"\n",
        )
        .unwrap();
        let (sky, _) = for_track("beltane", Some(&dir)).unwrap();
        assert_eq!(sky.events.kind, EventKind::Emission);
        assert_eq!(sky.gradient.zenith, Rgb([0, 0, 0]));
        // The other keys stay the track's own.
        assert_eq!(sky.gradient.horizon, built_in.gradient.horizon);
        assert_eq!(sky.clouds, built_in.clouds);
        assert_eq!(sky.events.every, built_in.events.every);
        // A broken file is an error, for the caller to fall back on.
        fs::write(dir.join("BELTANE.toml"), "[events\n").unwrap();
        assert!(for_track("BELTANE", Some(&dir)).is_err());
        fs::write(dir.join("BELTANE.toml"), "[sun]\nsise = 2.0\n").unwrap();
        assert!(for_track("BELTANE", Some(&dir)).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn directions_turn_clockwise_from_x() {
        let east = direction(0.0, 0.0);
        assert!((east - Vec3::X).length() < 1e-6);
        // Clockwise seen from above: POD −y, renderer +z.
        let right = direction(90.0, 0.0);
        assert!((right - Vec3::Z).length() < 1e-6);
        let up = direction(10.0, 90.0);
        assert!((up - Vec3::Y).length() < 1e-6);
        let (a, e) = azimuth_elevation(direction(250.0, 30.0));
        assert!((a - 250.0).abs() < 1e-3 && (e - 30.0).abs() < 1e-3);
    }

    fn emission() -> Events {
        Events {
            kind: EventKind::Emission,
            every: 100.0,
            chance: 1.0,
            duration: 40.0,
            ..Events::default()
        }
    }

    #[test]
    fn events_depend_only_on_seed_and_time() {
        let events = emission();
        let seed = track_seed("BELTANE");
        assert_eq!(seed, track_seed("beltane"));
        let a: Vec<_> = (0..4000)
            .map(|k| moment(&events, seed, f64::from(k) * 0.1))
            .collect();
        // Out of order, as another machine might ask: the same answers.
        for k in (0..4000).rev().step_by(7) {
            assert_eq!(moment(&events, seed, f64::from(k) * 0.1), a[k as usize]);
        }
        // Every slot has its emission (chance 1), never in the first quarter of the race's
        // first slot.
        assert!(a.iter().any(|m| m.emission > 0.99));
        assert!(a[..250].iter().all(|m| m.emission == 0.0));
        for slot in 0..4 {
            let inside = &a[slot * 1000..(slot + 1) * 1000];
            assert!(inside.iter().any(|m| m.emission > 0.5), "slot {slot}");
            assert!(inside.iter().any(|m| m.emission == 0.0), "slot {slot}");
        }
        assert!(a.iter().any(|m| m.flash > 0.5));
        assert!(a.iter().all(|m| (0.0..=1.0).contains(&m.pulse)));
        // Another seed: another timing.
        let other: Vec<_> = (0..4000)
            .map(|k| moment(&events, track_seed("ARCANE"), f64::from(k) * 0.1))
            .collect();
        assert_ne!(a, other);
    }

    #[test]
    fn a_calm_sky_has_no_events() {
        let seed = track_seed("X");
        let calm = Events::default();
        assert!((0..2000).all(|k| moment(&calm, seed, f64::from(k)) == SkyMoment::default()));
        let never = Events {
            chance: 0.0,
            ..emission()
        };
        assert!((0..2000).all(|k| moment(&never, seed, f64::from(k)) == SkyMoment::default()));
    }

    #[test]
    fn storms_darken_without_glow() {
        let storm = Events {
            kind: EventKind::Storm,
            ..emission()
        };
        let moments: Vec<_> = (0..1000)
            .map(|k| moment(&storm, 7, f64::from(k) * 0.1))
            .collect();
        assert!(moments.iter().any(|m| m.storm > 0.9));
        assert!(moments.iter().all(|m| m.emission == 0.0 && m.pulse == 0.0));
    }
}
