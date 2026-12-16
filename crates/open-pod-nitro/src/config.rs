// SPDX-License-Identifier: GPL-3.0-or-later
//! `nitro.toml`: Open-Pod Nitro's own settings, beside open-pod's `settings.toml` in the save
//! folder. A file of its own because open-pod's files refuse unknown keys: a Nitro key in them
//! would reset an open-pod build sharing the folder to its defaults.
//!
//! ```toml
//! [boost]
//! enabled = true
//! damage_threshold = 10        # percent of the car's damage from which the gauge fills
//! charge_without_damage = true # races without damage: the gauge fills from the start
//! charge_seconds = 8.0         # empty to full at reference_kmh …
//! reference_kmh = 300.0        # … in proportion to the car's top speed
//! boost_seconds = 2.0
//! torque_gain = 0.5            # +50 % engine drive while boosting
//! thrust_kmh_per_s = 25.0      # a push of its own, past the top speed too
//! kick_kmh = 15.0              # speed added at once as it fires
//! key = "Space"
//!
//! [textures]
//! pack = "packs/beltane-hd"    # an HD texture pack's folder, relative to the save folder
//! relief = 1.0                 # how strongly the pack's normal maps shade (0: flat)
//! parallax = 1.0               # how deep the heights look as the view moves (0: none)
//! cavity = 1.0                 # how much the hollows darken (0: none)
//! shine = 1.0                  # how bright the reflections on glossy texels (0: none)
//! detail = 1.0                 # how strongly a fine grain shows on the track close up (0: none)
//!
//! [textures.generate]          # HD textures made by the game from the player's copy
//! enabled = true               # off by default
//! tool = "C:/tools/realesrgan" # realesrgan-ncnn-vulkan, or its folder [default: beside the game]
//! model = "realesrgan-x4plus"  # its model, in its `models` folder
//! cache = "hd-cache"           # the cache's folder, relative to the save folder
//! gpu = 0                      # the graphics card, by the program's numbering [default: its choice]
//!
//! [skies]
//! pack = "packs/skies"         # a pack of skies only, ahead of [textures]'s pack for the skies
//! mode = "pack"                # every track: "original", "pack" (a pack's picture if any) or
//!                              # "dynamic" (the procedural sky)
//! dynamic = "dynamic-skies"    # the player's dynamic sky files, relative to the save folder
//!
//! [skies.tracks]               # some tracks otherwise
//! BELTANE = "dynamic"
//! ARCANE = "original"
//!
//! [fonts]
//! style = "vector"             # the game's fonts redrawn from a vector font ("original": as is)
//! scale = 4                    # vector pages this many times as large as the game's (2 to 8)
//! ```
//!
//! Every key is optional; a missing file or key takes the default.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use open_pod_input::Key;
use serde::{Deserialize, Serialize};

use crate::fonts::FontSettings;

/// The file's name in the save folder.
pub const FILE_NAME: &str = "nitro.toml";
/// The nitro key by default.
const DEFAULT_KEY: Key = Key::from_code(32);

/// Why `nitro.toml` could not be read.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The file exists but could not be read.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The failure.
        source: io::Error,
    },
    /// The file is not valid TOML for these settings.
    #[error("{path}: {source}")]
    Toml {
        /// The file.
        path: PathBuf,
        /// The failure.
        source: Box<toml::de::Error>,
    },
}

/// All of Nitro's settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NitroConfig {
    /// The catch-up nitro.
    pub boost: BoostTuning,
    /// HD texture packs.
    pub textures: TextureSettings,
    /// The look of the game's fonts.
    pub fonts: FontSettings,
    /// The interface's HD pictures: menus and the HUD's cockpit.
    pub interface: InterfaceSettings,
    /// A pack of skies of its own, whatever the textures' pack.
    pub skies: SkySettings,
}

/// `[skies]`: a pack whose `[[sky]]` entries (`docs/nitro/skies.md`) pass before those of
/// `[textures]`'s pack, so that skies need not be copied into every texture pack; and which
/// sky each track takes: the game's, a pack's picture or the dynamic sky
/// (`docs/nitro/dynamic-sky.md`), never two at once.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SkySettings {
    /// The pack's folder (with its `pack.toml`), absolute or relative to the save folder. None:
    /// the skies of `[textures]`'s pack only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pack: Option<PathBuf>,
    /// The sky of every track not in `tracks`.
    pub mode: SkyMode,
    /// The sky of some tracks, by file name (case ignored), over `mode`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tracks: BTreeMap<String, SkyMode>,
    /// The folder of the player's dynamic sky files (`<TRACK>.toml`, any key over the built-in
    /// ones), absolute or relative to the save folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamic: Option<PathBuf>,
}

/// Which sky a track takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkyMode {
    /// The game's sky, even where a pack has a picture.
    Original,
    /// A pack's picture where one has the track, else the game's sky: open-pod's sky without a
    /// pack.
    #[default]
    Pack,
    /// The dynamic sky, procedural and animated, even where a pack has a picture.
    Dynamic,
}

/// The dynamic skies' folder by default, in the save folder.
pub const DYNAMIC_SKIES_DIR: &str = "dynamic-skies";

impl SkySettings {
    /// The pack's folder, a relative one taken from `save_dir`.
    #[must_use]
    pub fn pack_dir(&self, save_dir: &Path) -> Option<PathBuf> {
        self.pack.as_ref().map(|pack| save_dir.join(pack))
    }

    /// The sky of the track whose file name is `track`.
    #[must_use]
    pub fn mode_for(&self, track: &str) -> SkyMode {
        (self.tracks.iter())
            .find(|(name, _)| name.eq_ignore_ascii_case(track))
            .map_or(self.mode, |(_, mode)| *mode)
    }

    /// The folder of the player's dynamic sky files, taken from `save_dir`.
    #[must_use]
    pub fn dynamic_dir(&self, save_dir: &Path) -> PathBuf {
        save_dir.join(
            self.dynamic
                .as_deref()
                .unwrap_or(Path::new(DYNAMIC_SKIES_DIR)),
        )
    }
}

/// The interface's HD pictures (`docs/nitro/interface-hd.md`): a pack with `[[picture]]` and
/// `[[glyph_page]]` entries ([`crate::ui_pack`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InterfaceSettings {
    /// The pack's folder (with its `pack.toml`), absolute or relative to the save folder. None:
    /// the game's pictures.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pack: Option<PathBuf>,
}

impl InterfaceSettings {
    /// The pack's folder, a relative one taken from `save_dir`.
    #[must_use]
    pub fn pack_dir(&self, save_dir: &Path) -> Option<PathBuf> {
        self.pack.as_ref().map(|pack| save_dir.join(pack))
    }
}

/// HD texture packs (`ROADMAP-NITRO.md` §1, `docs/nitro/hd-texture-packs.md`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TextureSettings {
    /// The pack's folder (with its `pack.toml`), absolute or relative to the save folder. None:
    /// the game's textures.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pack: Option<PathBuf>,
    /// How strongly the pack's normal maps shade the light, 0 (flat) to 4.
    pub relief: f32,
    /// How deep the pack's heights look as the view moves (parallax), 0 (none) to 4.
    pub parallax: f32,
    /// How much the hollows of the pack's heights darken, 0 (none) to 4.
    pub cavity: f32,
    /// How bright the reflections on the pack's glossy texels, 0 (none) to 4.
    pub shine: f32,
    /// How strongly the detail grain shows on the track's HD surfaces close up, 0 (none) to 4.
    pub detail: f32,
    /// HD textures made by the game itself (`docs/nitro/hd-generation.md`).
    pub generate: GenerateSettings,
}

/// `[textures.generate]`: HD textures the game makes from the player's own copy, once, into a
/// cache (`hd_generate`). A pack set in `[textures]` keeps its pages; the cache fills the rest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GenerateSettings {
    /// Whether races make the HD textures they lack while they load. Off by default.
    pub enabled: bool,
    /// `realesrgan-ncnn-vulkan`, or the folder holding it; none: beside the game's program (or
    /// in its `realesrgan` folder).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<PathBuf>,
    /// The upscaler's model, in its `models` folder.
    pub model: String,
    /// The cache's folder, absolute or relative to the save folder.
    pub cache: PathBuf,
    /// The graphics card, by the upscaler's numbering; none: its choice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<u32>,
}

impl Default for GenerateSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            tool: None,
            model: crate::hd_generate::DEFAULT_MODEL.to_owned(),
            cache: PathBuf::from("hd-cache"),
            gpu: None,
        }
    }
}

impl GenerateSettings {
    /// The cache's folder, a relative one taken from `save_dir`.
    #[must_use]
    pub fn cache_dir(&self, save_dir: &Path) -> PathBuf {
        save_dir.join(&self.cache)
    }
}

impl Default for TextureSettings {
    fn default() -> Self {
        Self {
            pack: None,
            relief: 1.0,
            parallax: 1.0,
            cavity: 1.0,
            shine: 1.0,
            detail: 1.0,
            generate: GenerateSettings::default(),
        }
    }
}

impl TextureSettings {
    /// The pack's folder, a relative one taken from `save_dir`.
    #[must_use]
    pub fn pack_dir(&self, save_dir: &Path) -> Option<PathBuf> {
        self.pack.as_ref().map(|pack| save_dir.join(pack))
    }

    /// The relief's settings brought into range, with a note for each that was not.
    #[must_use]
    pub fn checked(mut self) -> (Self, Vec<String>) {
        let mut notes = Vec::new();
        for (name, value) in [
            ("relief", &mut self.relief),
            ("parallax", &mut self.parallax),
            ("cavity", &mut self.cavity),
            ("shine", &mut self.shine),
            ("detail", &mut self.detail),
        ] {
            if !(value.is_finite() && (0.0..=4.0).contains(value)) {
                notes.push(format!("{name} {value} not in [0, 4]: 1"));
                *value = 1.0;
            }
        }
        (self, notes)
    }
}

/// The catch-up nitro's tuning (`ROADMAP-NITRO.md` §2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BoostTuning {
    /// The nitro in solo single races. Off, races are open-pod's.
    pub enabled: bool,
    /// Damage, in percent of the car's, from which the gauge fills (0–100).
    pub damage_threshold: u8,
    /// In a race without damage (easy, damage off), whether the gauge fills from the start.
    pub charge_without_damage: bool,
    /// Seconds from empty to full for a car whose top speed is `reference_kmh`.
    pub charge_seconds: f64,
    /// The top speed the charge time is given for.
    pub reference_kmh: f64,
    /// Seconds a boost lasts.
    pub boost_seconds: f64,
    /// The share of the engine's drive a boost adds: 0.5 is half as much again.
    pub torque_gain: f64,
    /// A push of the boost's own, outside the engine (so past the top speed too): km/h gained
    /// per second of boost, on top of the engine's (0–200).
    pub thrust_kmh_per_s: f64,
    /// Speed added at once as the boost fires, km/h (0–200).
    pub kick_kmh: f64,
    /// The key that fires the nitro (player 1).
    pub key: Key,
}

impl Default for BoostTuning {
    fn default() -> Self {
        Self {
            enabled: true,
            damage_threshold: 10,
            charge_without_damage: true,
            charge_seconds: 8.0,
            reference_kmh: 300.0,
            boost_seconds: 2.0,
            torque_gain: 0.5,
            thrust_kmh_per_s: 25.0,
            kick_kmh: 15.0,
            key: DEFAULT_KEY,
        }
    }
}

impl BoostTuning {
    /// The values brought into their ranges, with what was changed, for the log.
    #[must_use]
    pub fn checked(mut self) -> (Self, Vec<String>) {
        let mut notes = Vec::new();
        let defaults = Self::default();
        if self.damage_threshold > 100 {
            notes.push(format!("damage_threshold {} > 100", self.damage_threshold));
            self.damage_threshold = 100;
        }
        for (name, value, default, max) in [
            (
                "charge_seconds",
                &mut self.charge_seconds,
                defaults.charge_seconds,
                600.0,
            ),
            (
                "reference_kmh",
                &mut self.reference_kmh,
                defaults.reference_kmh,
                2000.0,
            ),
            (
                "boost_seconds",
                &mut self.boost_seconds,
                defaults.boost_seconds,
                60.0,
            ),
        ] {
            if !(value.is_finite() && *value > 0.0 && *value <= max) {
                notes.push(format!("{name} {value} not in (0, {max}]: {default}"));
                *value = default;
            }
        }
        if !(self.torque_gain.is_finite() && (0.0..=4.0).contains(&self.torque_gain)) {
            notes.push(format!(
                "torque_gain {} not in [0, 4]: {}",
                self.torque_gain, defaults.torque_gain
            ));
            self.torque_gain = defaults.torque_gain;
        }
        for (name, value, default) in [
            (
                "thrust_kmh_per_s",
                &mut self.thrust_kmh_per_s,
                defaults.thrust_kmh_per_s,
            ),
            ("kick_kmh", &mut self.kick_kmh, defaults.kick_kmh),
        ] {
            if !(value.is_finite() && (0.0..=200.0).contains(value)) {
                notes.push(format!("{name} {value} not in [0, 200]: {default}"));
                *value = default;
            }
        }
        if self.key.is_reserved() {
            notes.push(format!("key {} is a race key: {}", self.key, DEFAULT_KEY));
            self.key = DEFAULT_KEY;
        }
        (self, notes)
    }
}

impl NitroConfig {
    /// `nitro.toml` in `save_dir`.
    #[must_use]
    pub fn path(save_dir: &Path) -> PathBuf {
        save_dir.join(FILE_NAME)
    }

    /// Reads `nitro.toml` from `save_dir`: the defaults without it.
    pub fn load(save_dir: &Path) -> Result<Self, ConfigError> {
        let path = Self::path(save_dir);
        match fs::read_to_string(&path) {
            Ok(text) => Self::from_toml(&text).map_err(|source| ConfigError::Toml {
                path,
                source: Box::new(source),
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(ConfigError::Io { path, source }),
        }
    }

    /// Reads `nitro.toml` from `save_dir`, falling back to the defaults on an error and bringing
    /// values into range; problems go to the log.
    #[must_use]
    pub fn load_or_default(save_dir: &Path) -> Self {
        let config = Self::load(save_dir).unwrap_or_else(|error| {
            log::warn!("Nitro settings unreadable, defaults used: {error}");
            Self::default()
        });
        let (boost, mut notes) = config.boost.checked();
        let (textures, texture_notes) = config.textures.checked();
        notes.extend(texture_notes);
        let (fonts, font_notes) = config.fonts.checked();
        notes.extend(font_notes);
        for note in notes {
            log::warn!("{FILE_NAME}: {note}");
        }
        Self {
            boost,
            textures,
            fonts,
            interface: config.interface,
            skies: config.skies,
        }
    }

    /// The settings from a file's text.
    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// The settings as a file's text.
    #[must_use]
    pub fn to_toml(&self) -> String {
        toml::to_string(self).expect("Nitro settings serialize")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_file_takes_the_defaults() {
        assert_eq!(NitroConfig::from_toml("").unwrap(), NitroConfig::default());
        assert_eq!(
            NitroConfig::from_toml("[boost]\n").unwrap(),
            NitroConfig::default()
        );
    }

    #[test]
    fn keys_override_the_defaults() {
        let config = NitroConfig::from_toml(
            "[boost]\nenabled = false\ndamage_threshold = 25\nkey = \"Left shift\"\n",
        )
        .unwrap();
        assert!(!config.boost.enabled);
        assert_eq!(config.boost.damage_threshold, 25);
        assert_eq!(config.boost.key, Key::from_code(340));
        assert_eq!(config.boost.charge_seconds, 8.0);
    }

    #[test]
    fn a_misspelt_key_is_an_error() {
        assert!(NitroConfig::from_toml("[boost]\ntorque = 1.0\n").is_err());
    }

    #[test]
    fn written_settings_read_back() {
        let mut config = NitroConfig::default();
        config.boost.torque_gain = 0.75;
        config.boost.key = Key::from_code(340);
        assert_eq!(NitroConfig::from_toml(&config.to_toml()).unwrap(), config);
    }

    #[test]
    fn out_of_range_values_fall_back() {
        let tuning = BoostTuning {
            damage_threshold: 150,
            charge_seconds: -1.0,
            boost_seconds: f64::NAN,
            torque_gain: 9.0,
            key: Key::from_code(256),
            ..BoostTuning::default()
        };
        let (checked, notes) = tuning.checked();
        assert_eq!(notes.len(), 5, "{notes:?}");
        assert_eq!(
            checked,
            BoostTuning {
                damage_threshold: 100,
                ..BoostTuning::default()
            }
        );
    }

    #[test]
    fn a_texture_pack_reads_relative_to_the_save_folder() {
        let config =
            NitroConfig::from_toml("[textures]\npack = \"packs/hd\"\nrelief = 9.0\n").unwrap();
        let save = Path::new("save");
        assert_eq!(config.textures.pack_dir(save), Some(save.join("packs/hd")));
        let (checked, notes) = config.textures.checked();
        assert_eq!((checked.relief, notes.len()), (1.0, 1));
        assert_eq!(NitroConfig::default().textures.pack_dir(save), None);
        // The detail grain: on by default, a value out of range falls back to 1, 0 is off.
        assert!((NitroConfig::default().textures.detail - 1.0).abs() < f32::EPSILON);
        let grain = |text: &str| {
            NitroConfig::from_toml(text)
                .unwrap()
                .textures
                .checked()
                .0
                .detail
        };
        assert!((grain("[textures]\ndetail = -2.0\n") - 1.0).abs() < f32::EPSILON);
        assert!(grain("[textures]\ndetail = 0.0\n").abs() < f32::EPSILON);
        assert_eq!(
            NitroConfig::from_toml(&config_with_pack().to_toml()).unwrap(),
            config_with_pack()
        );
    }

    /// `[fonts]`: the original look by default, the vector font when asked; the file round
    /// trips and an unknown look is refused.
    #[test]
    fn fonts_take_the_original_look_unless_asked() {
        use crate::fonts::FontStyle;
        assert_eq!(NitroConfig::default().fonts.style, FontStyle::Original);
        let config = NitroConfig::from_toml("[fonts]\nstyle = \"vector\"\n").unwrap();
        assert_eq!(config.fonts.style, FontStyle::Vector);
        assert_eq!(config.fonts.scale, 4);
        assert_eq!(NitroConfig::from_toml(&config.to_toml()).unwrap(), config);
        assert!(NitroConfig::from_toml("[fonts]\nstyle = \"comic\"\n").is_err());
        assert!(NitroConfig::from_toml("[fonts]\nsize = 4\n").is_err());
    }

    #[test]
    fn generation_is_off_unless_asked() {
        assert!(!NitroConfig::default().textures.generate.enabled);
        let config = NitroConfig::from_toml(
            "[textures.generate]\nenabled = true\ntool = \"tools/realesrgan\"\ngpu = 1\n",
        )
        .unwrap();
        let generate = &config.textures.generate;
        assert!(generate.enabled);
        assert_eq!(generate.model, "realesrgan-x4plus");
        assert_eq!(generate.gpu, Some(1));
        let save = Path::new("save");
        assert_eq!(generate.cache_dir(save), save.join("hd-cache"));
        assert_eq!(NitroConfig::from_toml(&config.to_toml()).unwrap(), config);
        assert!(NitroConfig::from_toml("[textures.generate]\nmodle = \"x\"\n").is_err());
    }

    /// `[interface]`: no pack by default; a relative pack from the save folder, apart from the
    /// textures' pack.
    #[test]
    fn an_interface_pack_is_apart_from_the_textures() {
        let save = Path::new("save");
        assert_eq!(NitroConfig::default().interface.pack_dir(save), None);
        let config = NitroConfig::from_toml("[interface]\npack = \"packs/ui-hd\"\n").unwrap();
        assert_eq!(
            config.interface.pack_dir(save),
            Some(save.join("packs/ui-hd"))
        );
        assert_eq!(config.textures.pack_dir(save), None);
        assert_eq!(NitroConfig::from_toml(&config.to_toml()).unwrap(), config);
        assert!(NitroConfig::from_toml("[interface]\nscale = 4\n").is_err());
    }

    /// `[skies]`: no pack by default; a relative pack from the save folder, apart from the
    /// textures' pack.
    #[test]
    fn a_sky_pack_is_apart_from_the_textures() {
        let save = Path::new("save");
        assert_eq!(NitroConfig::default().skies.pack_dir(save), None);
        let config = NitroConfig::from_toml("[skies]\npack = \"packs/skies\"\n").unwrap();
        assert_eq!(config.skies.pack_dir(save), Some(save.join("packs/skies")));
        assert_eq!(config.textures.pack_dir(save), None);
        assert_eq!(NitroConfig::from_toml(&config.to_toml()).unwrap(), config);
        assert!(NitroConfig::from_toml("[skies]\nyaw = 4\n").is_err());
    }

    /// `[skies] mode`: a pack's picture where there is one by default (open-pod's sky without a
    /// pack); per track over it, case ignored; an unknown mode is refused.
    #[test]
    fn each_track_takes_one_sky() {
        let save = Path::new("save");
        let default = NitroConfig::default().skies;
        assert_eq!(default.mode_for("BELTANE"), SkyMode::Pack);
        assert_eq!(default.dynamic_dir(save), save.join("dynamic-skies"));
        let config = NitroConfig::from_toml(
            "[skies]\nmode = \"dynamic\"\ndynamic = \"mine\"\n\
             [skies.tracks]\nArcane = \"original\"\nPOMPEII = \"pack\"\n",
        )
        .unwrap();
        let skies = &config.skies;
        assert_eq!(skies.mode_for("BELTANE"), SkyMode::Dynamic);
        assert_eq!(skies.mode_for("ARCANE"), SkyMode::Original);
        assert_eq!(skies.mode_for("pompeii"), SkyMode::Pack);
        assert_eq!(skies.dynamic_dir(save), save.join("mine"));
        assert_eq!(NitroConfig::from_toml(&config.to_toml()).unwrap(), config);
        assert!(NitroConfig::from_toml("[skies]\nmode = \"stalker\"\n").is_err());
        assert!(NitroConfig::from_toml("[skies.tracks]\nBELTANE = \"both\"\n").is_err());
    }

    fn config_with_pack() -> NitroConfig {
        NitroConfig {
            textures: TextureSettings {
                pack: Some(PathBuf::from("hd")),
                relief: 0.5,
                parallax: 2.0,
                ..TextureSettings::default()
            },
            ..NitroConfig::default()
        }
    }

    #[test]
    fn a_missing_file_takes_the_defaults() {
        let dir = std::env::temp_dir().join("open-pod-nitro-config-test-missing");
        assert_eq!(NitroConfig::load(&dir).unwrap(), NitroConfig::default());
    }
}
