// SPDX-License-Identifier: GPL-3.0-or-later
//! `nitro.toml`: Open-Pod Nitro's own settings, beside open-pod's `settings.toml` in the save
//! folder. A file of its own because open-pod's files refuse unknown keys: a Nitro key in them
//! would reset an open-pod build sharing the folder to its defaults.
//!
//! ```toml
//! [boost]
//! enabled = true
//! damage_threshold = 0         # percent of the car's damage from which the gauge fills (0: at once)
//! charge_without_damage = true # races without damage: the gauge fills from the start
//! charge_seconds = 8.0         # empty to full at reference_kmh …
//! reference_kmh = 300.0        # … in proportion to the car's top speed
//! boost_seconds = 2.0
//! torque_gain = 0.5            # +50 % engine drive while boosting
//! thrust_kmh_per_s = 25.0      # a push of its own, past the top speed too
//! kick_kmh = 35.0              # speed added at once as it fires
//! key = "Space"
//! pad_button = "B"            # a gamepad's button too (Xbox names; "none": no button)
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
//! [lighting]                   # the placed lights of the pack's `lights/<TRACK>.toml`
//! enabled = true               # off: the game's light only
//! intensity = 1.0              # all of them brighter or dimmer (0 to 4)
//! cars = true                  # they light the cars too
//! shadows = true               # ray-traced shadows (`nitro-gl43` build only; else no effect)
//! game_lights = true           # a track without a file: its own lights, from the game's file
//! file = "my-lights.toml"      # another file, or a folder of `<TRACK>.toml`, relative to the
//!                              # save folder [default: the pack's]
//! shapes = false               # races start in the shapes view: all white, light only
//! shapes_key = "F10"           # the key that switches it
//!
//! [bloom]                      # a glow around bright lights
//! enabled = true               # off: the game's picture
//! intensity = 1.0              # 0 (none) to 4
//! threshold = 0.75             # from which brightness a pixel glows, 0.3 to 1
//! everywhere = false           # false: in tunnels and very dark views only
//!
//! [skies]
//! pack = "packs/skies"         # a pack of skies only, ahead of [textures]'s pack for the skies
//! mode = "pack"                # every track: "original", "pack" (a pack's picture if any) or
//!                              # "dynamic" (the procedural sky)
//! dynamic = "dynamic-skies"    # the player's dynamic sky files, relative to the save folder
//! panorama_hd = true           # the packs' HD bands of scenery ([[panorama]]) where they have one
//! panorama_smooth = true       # the game's band with a smooth skyline (false: as before)
//!
//! [skies.tracks]               # some tracks otherwise
//! BELTANE = "dynamic"
//! ARCANE = "original"
//!
//! [fonts]
//! style = "vector"             # the game's fonts redrawn from a vector font ("original": as is)
//! scale = 4                    # vector pages this many times as large as the game's (2 to 8)
//!
//! [impacts]
//! enabled = true               # sparks and debris on hits and scrapes, every race
//! intensity = 1.0              # how many, 0 to 4
//! style = "shards"             # "shards" (sparks, shards, flash), "short" or "trails"
//!
//! [sounds]
//! enabled = true               # Nitro's own sounds: the nitro's rush, the hits' cracks
//! nitro = 1.0                  # the nitro's rush, 0 (silent) to 2
//! impacts = 1.0                # the cracks and grinds of the hits and scrapes, 0 to 2
//! bass = 2.0                   # the hits' boom, for a subwoofer, 0 (none) to 2
//!
//! [music]                      # the player's own music, a file per track
//! enabled = true
//! folder = "../NITRO/MUSIC"    # relative to the save folder [default: the installation's]
//! default = "a song.mp3"       # the tracks without their own; else the game's music
//!
//! [music.tracks]               # by track; without a line, a file of the track's name
//! BELTANE = "another song.mp3"
//! ZED = { file = "loud.mp3", volume = 0.6 }
//! ARCADE = "original"          # the game's
//!
//! [fps]                        # the frame counter, in races
//! shown = false                # races start with it
//! key = "F11"                  # the key that shows and hides it
//! pad_button = "RS"            # a gamepad's button too ("Back": Select; "none": no button)
//!
//! [render]                     # read once, as the game starts
//! engine = "opengl"            # "vulkan": the wgpu build, open-pod-vulkan beside open-pod;
//!                              # back to what `opengl` says without it
//! opengl = "3.3"               # "4.3": the OpenGL 4.3 build, open-pod-gl43 beside open-pod,
//!                              # with the placed lights' shadows; back to 3.3 without it
//! hardware_rays = false        # Vulkan: those shadows by the card's own ray tracing
//! ```
//!
//! Every key is optional; a missing file or key takes the default.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use open_pod_input::{Key, PadButton};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::bloom::BloomSettings;
use crate::fonts::FontSettings;
use crate::impacts::ImpactSettings;
use crate::music::MusicSettings;
use crate::sounds::SoundSettings;

/// The file's name in the save folder.
pub const FILE_NAME: &str = "nitro.toml";
/// The nitro key by default.
const DEFAULT_KEY: Key = Key::from_code(32);
/// Enter: player 2's nitro.
const DEFAULT_KEY_PLAYER2: Key = Key::from_code(257);
/// The shapes view's key by default: F10, which neither the race nor the menus use.
const DEFAULT_SHAPES_KEY: Key = Key::from_code(299);
/// The frame counter's key by default: F11, which neither the race nor the menus use, and the
/// next ones if another setting has it.
const FPS_KEYS: [Key; 3] = [Key::from_code(300), DEFAULT_SHAPES_KEY, Key::from_code(301)];
/// The frame counter's pad button by default: a click of the right stick, which nothing else
/// uses. Back (Select) changes the camera.
const DEFAULT_FPS_BUTTON: PadButton = PadButton::RightStick;
/// The nitro's pad button by default: B, the right face button. No driving control is bound to
/// a pad by default; B is the one the right thumb reaches without letting go of RT (the usual
/// throttle), and the one least likely to be bound for driving: a player who mirrors the
/// keyboard's A / Z gears puts them on A / X, or on the bumpers. Back and Start are the race's.
const DEFAULT_PAD_BUTTON: PadButton = PadButton::B;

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
    /// The tracks' placed lights (`docs/nitro/raytracing-study.md`).
    pub lighting: LightingSettings,
    /// Sparks and debris of the hits and scrapes.
    pub impacts: ImpactSettings,
    /// A pack of skies of its own, whatever the textures' pack.
    pub skies: SkySettings,
    /// Nitro's own sounds: the nitro's rush, the cracks and grinds of the hits.
    pub sounds: SoundSettings,
    /// The player's own music, by track.
    pub music: MusicSettings,
    /// A glow around the bright lights, the tunnels' first.
    pub bloom: BloomSettings,
    /// The frame counter.
    pub fps: FpsSettings,
    /// The engine, and the OpenGL, the game draws with.
    pub render: RenderSettings,
}

/// `[render]`: what the game draws with. A build has one, chosen as it is compiled: `open-pod`
/// draws with OpenGL 3.3, as open-pod does; `open-pod-gl43`, built with the `nitro-gl43` feature,
/// with OpenGL 4.3 and the placed lights' shadows; `open-pod-vulkan` with Vulkan, through wgpu,
/// and those shadows too. Read once as the game starts ([`RenderSettings::load`]): asked for
/// another, `open-pod` runs it in its place (`docs/nitro/vulkan.md` §3,
/// `docs/nitro/raytracing-study.md` §5.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RenderSettings {
    /// The engine asked for.
    pub engine: Engine,
    /// The OpenGL asked for, with that engine or for want of the other.
    pub opengl: OpenGl,
    /// Vulkan: the placed lights' shadows (`[lighting] shadows`) traced by the graphics card's
    /// ray tracing instead of the shader, if it has any. Off: wgpu calls it experimental.
    pub hardware_rays: bool,
}

/// What draws the game, `"opengl"` or `"vulkan"` in the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    /// raylib on OpenGL, open-pod's.
    #[default]
    OpenGl,
    /// wgpu on Vulkan: the `open-pod-vulkan` program.
    Vulkan,
}

impl RenderSettings {
    /// `[render]` alone, from `nitro.toml` in `save_dir`: the defaults without the file or the
    /// section. The other sections are not read: this runs before the game, which reads them.
    pub fn load(save_dir: &Path) -> Result<Self, ConfigError> {
        let path = NitroConfig::path(save_dir);
        match fs::read_to_string(&path) {
            Ok(text) => Self::from_toml(&text).map_err(|source| ConfigError::Toml {
                path,
                source: Box::new(source),
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(ConfigError::Io { path, source }),
        }
    }

    /// `[render]` alone, from a file's text, whatever the other sections hold.
    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct RenderOnly {
            render: RenderSettings,
        }
        Ok(toml::from_str::<RenderOnly>(text)?.render)
    }
}

/// An OpenGL a Nitro build draws with, `"3.3"` or `"4.3"` in the file (a bare `3.3` or `4.3`
/// too).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenGl {
    /// OpenGL 3.3, open-pod's: a build without the `nitro-gl43` feature.
    #[default]
    V3_3,
    /// OpenGL 4.3: the build with the `nitro-gl43` feature, the placed lights' shadows with it.
    V4_3,
}

impl OpenGl {
    /// Its name in the file.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::V3_3 => "3.3",
            Self::V4_3 => "4.3",
        }
    }

    /// The version named, spaces around it ignored.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim() {
            "3.3" => Some(Self::V3_3),
            "4.3" => Some(Self::V4_3),
            _ => None,
        }
    }
}

impl fmt::Display for OpenGl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl Serialize for OpenGl {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for OpenGl {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Version;
        impl de::Visitor<'_> for Version {
            type Value = OpenGl;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("\"3.3\" or \"4.3\"")
            }

            fn visit_str<E: de::Error>(self, name: &str) -> Result<OpenGl, E> {
                OpenGl::from_name(name)
                    .ok_or_else(|| E::invalid_value(de::Unexpected::Str(name), &self))
            }

            // `opengl = 4.3`, unquoted: a TOML float.
            fn visit_f64<E: de::Error>(self, number: f64) -> Result<OpenGl, E> {
                [OpenGl::V3_3, OpenGl::V4_3]
                    .into_iter()
                    .find(|version| (version.name().parse::<f64>().ok()) == Some(number))
                    .ok_or_else(|| E::invalid_value(de::Unexpected::Float(number), &self))
            }
        }
        deserializer.deserialize_any(Version)
    }
}

/// `[lighting]`: the placed lights of a track ([`crate::lights`]), drawn per pixel over its baked
/// light. They come from `file` (a file, or a folder's `<TRACK>.toml`) when it is there and for
/// the track, else from the texture pack's `lights/<TRACK>.toml`, else, with `game_lights`, from
/// the track's own lights ([`crate::lights::LightsFile::from_track`]); else the track is lit as
/// the game lights it.
// Four independent switches of the player's file, each a `true`/`false` key there.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LightingSettings {
    /// Whether placed lights are drawn at all.
    pub enabled: bool,
    /// Their brightness, all together, 0 (none) to 4.
    pub intensity: f32,
    /// Whether they light the cars too (per vertex, as the game's own lights do).
    pub cars: bool,
    /// Whether the track casts their shadows, a ray per lamp and pixel through its triangles
    /// (`docs/nitro/raytracing-study.md` §5.2). Only in a build with the `nitro-gl43` feature
    /// (OpenGL 4.3); elsewhere it does nothing.
    pub shadows: bool,
    /// Whether a track without a lights file takes the one Nitro comes with, if there is one:
    /// its own lights and the lamps painted on its pictures.
    pub built_in: bool,
    /// Whether a track without any lights file takes its own lights, those the game lights its
    /// cars with.
    pub game_lights: bool,
    /// A lights file of the player's, or a folder of them named `<TRACK>.toml`, absolute or
    /// relative to the save folder, used over the pack's; a file holds the track it is for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<PathBuf>,
    /// Whether races start in the shapes view: everything in one white, without pictures, lit by
    /// the sky and the lamps (`docs/nitro/raytracing-study.md` §5.6).
    pub shapes: bool,
    /// The key that switches the shapes view in a race.
    pub shapes_key: Key,
}

impl Default for LightingSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            intensity: 1.0,
            cars: true,
            shadows: true,
            built_in: true,
            game_lights: true,
            file: None,
            shapes: false,
            shapes_key: DEFAULT_SHAPES_KEY,
        }
    }
}

impl LightingSettings {
    /// The player's file, a relative one taken from `save_dir`.
    #[must_use]
    pub fn file_path(&self, save_dir: &Path) -> Option<PathBuf> {
        self.file.as_ref().map(|file| save_dir.join(file))
    }

    /// The settings brought into range, with a note for each that was not.
    #[must_use]
    pub fn checked(mut self) -> (Self, Vec<String>) {
        let mut notes = Vec::new();
        if !(self.intensity.is_finite() && (0.0..=4.0).contains(&self.intensity)) {
            notes.push(format!(
                "lighting intensity {} not in [0, 4]: 1",
                self.intensity
            ));
            self.intensity = 1.0;
        }
        if self.shapes_key.is_reserved() {
            notes.push(format!(
                "shapes_key {} is a race key: {DEFAULT_SHAPES_KEY}",
                self.shapes_key
            ));
            self.shapes_key = DEFAULT_SHAPES_KEY;
        }
        (self, notes)
    }
}

/// `[skies]`: a pack whose `[[sky]]` entries (`docs/nitro/skies.md`) pass before those of
/// `[textures]`'s pack, so that skies need not be copied into every texture pack; and which
/// sky each track takes: the game's, a pack's picture or the dynamic sky
/// (`docs/nitro/dynamic-sky.md`), never two at once. And how the game's band of scenery, the
/// panorama, is drawn in front of whichever sky (`docs/nitro/skies.md`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// The packs' HD panorama bands (`[[panorama]]`) in place of the game's, where they have the
    /// track.
    pub panorama_hd: bool,
    /// The game's band, where no HD band replaces it, filtered with its skyline redrawn sharp
    /// and smooth rather than in blocks. Off: drawn exactly as before.
    pub panorama_smooth: bool,
}

impl Default for SkySettings {
    fn default() -> Self {
        Self {
            pack: None,
            mode: SkyMode::default(),
            tracks: BTreeMap::new(),
            dynamic: None,
            panorama_hd: true,
            panorama_smooth: true,
        }
    }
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
    /// Whether the cockpit's words and round markers are redrawn over the pack's
    /// ([`crate::cockpit`]). None: unless the pack says that its own are ready.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redraw_cockpit: Option<bool>,
}

impl InterfaceSettings {
    /// Whether to redraw the cockpit's words and markers over a pack that says its own are
    /// `ready`: the player's word goes first.
    #[must_use]
    pub fn redraws_cockpit(&self, ready: bool) -> bool {
        self.redraw_cockpit.unwrap_or(!ready)
    }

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
    /// The nitro in races for one player or two on a split screen. Off, races are open-pod's.
    pub enabled: bool,
    /// Damage, in percent of the car's, from which the gauge fills (0–100): 0, from the start,
    /// intact or not.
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
    /// The key that fires player 2's, on a split screen.
    pub key_player2: Key,
    /// The pad button that fires it too, on the player's pads, by the names of `controls.toml`: `A`, `B`,
    /// `X`, `Y`, `LB`, `RB`, `LT`, `RT`, `LS`, `RS`, `Up`, `Down`, `Left`, `Right`; `none`, no
    /// button. Not `Back` nor `Start`, the race's.
    #[serde(with = "pad_button_name")]
    pub pad_button: Option<PadButton>,
}

/// `pad_button` in the file: a button's name or `none`.
mod pad_button_name {
    use open_pod_input::PadButton;
    use serde::de::IntoDeserializer;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    const NONE: &str = "none";

    #[expect(
        clippy::ref_option,
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's `with` hands the field by reference"
    )]
    pub(super) fn serialize<S: Serializer>(
        button: &Option<PadButton>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match button {
            Some(button) => button.serialize(serializer),
            None => serializer.serialize_str(NONE),
        }
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<PadButton>, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.eq_ignore_ascii_case(NONE) {
            return Ok(None);
        }
        PadButton::deserialize(text.as_str().into_deserializer()).map(Some)
    }
}

impl Default for BoostTuning {
    fn default() -> Self {
        Self {
            enabled: true,
            damage_threshold: 0,
            charge_without_damage: true,
            charge_seconds: 8.0,
            reference_kmh: 300.0,
            boost_seconds: 2.0,
            torque_gain: 0.5,
            thrust_kmh_per_s: 25.0,
            kick_kmh: 35.0,
            key: DEFAULT_KEY,
            key_player2: DEFAULT_KEY_PLAYER2,
            pad_button: Some(DEFAULT_PAD_BUTTON),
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
        if self.key_player2.is_reserved() || self.key_player2 == self.key {
            let fallback = [DEFAULT_KEY_PLAYER2, DEFAULT_KEY]
                .into_iter()
                .find(|&key| key != self.key)
                .unwrap_or(DEFAULT_KEY);
            notes.push(format!(
                "key_player2 {} is a race key or player 1's: {fallback}",
                self.key_player2
            ));
            self.key_player2 = fallback;
        }
        if let Some(button @ (PadButton::Back | PadButton::Start)) = self.pad_button {
            notes.push(format!(
                "pad_button {button:?} is a race button: {DEFAULT_PAD_BUTTON:?}"
            ));
            self.pad_button = Some(DEFAULT_PAD_BUTTON);
        }
        (self, notes)
    }
}

/// `[fps]`: the frame counter of the races.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FpsSettings {
    /// Whether the game's first race starts with it; the player's choice then stands until the
    /// game closes.
    pub shown: bool,
    /// The key that shows and hides it.
    pub key: Key,
    /// The pad button that does too, on any pad, by the names of `[boost]`'s: `Back` (Select)
    /// as well, which then changes no camera. Not `Start`, the pause.
    #[serde(with = "pad_button_name")]
    pub pad_button: Option<PadButton>,
}

impl Default for FpsSettings {
    fn default() -> Self {
        Self {
            shown: false,
            key: FPS_KEYS[0],
            pad_button: Some(DEFAULT_FPS_BUTTON),
        }
    }
}

impl FpsSettings {
    /// The settings with a key of the race's or of `taken`, those of the other settings, and the
    /// pause's button replaced, with a note for each.
    #[must_use]
    pub fn checked(mut self, taken: &[Key]) -> (Self, Vec<String>) {
        let mut notes = Vec::new();
        if self.key.is_reserved() || taken.contains(&self.key) {
            let free = (FPS_KEYS.into_iter())
                .find(|key| !taken.contains(key))
                .unwrap_or(FPS_KEYS[0]);
            notes.push(format!(
                "[fps] key {} is a race key or another setting's: {free}",
                self.key
            ));
            self.key = free;
        }
        if self.pad_button == Some(PadButton::Start) {
            notes.push(format!(
                "[fps] pad_button Start is the pause's: {DEFAULT_FPS_BUTTON:?}"
            ));
            self.pad_button = Some(DEFAULT_FPS_BUTTON);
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
            Ok(text) => {
                let (config, notes) =
                    Self::from_toml_lenient(&text).map_err(|source| ConfigError::Toml {
                        path,
                        source: Box::new(source),
                    })?;
                for note in notes {
                    log::warn!("{FILE_NAME}: {note}");
                }
                Ok(config)
            }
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
        let (lighting, lighting_notes) = config.lighting.checked();
        notes.extend(lighting_notes);
        let (impacts, impact_notes) = config.impacts.checked();
        notes.extend(impact_notes);
        let (sounds, sound_notes) = config.sounds.checked();
        notes.extend(sound_notes);
        let (music, music_notes) = config.music.checked();
        notes.extend(music_notes);
        let (bloom, bloom_notes) = config.bloom.checked();
        notes.extend(bloom_notes);
        let taken = [boost.key, boost.key_player2, lighting.shapes_key];
        let (fps, fps_notes) = config.fps.checked(&taken);
        notes.extend(fps_notes);
        for note in notes {
            log::warn!("{FILE_NAME}: {note}");
        }
        Self {
            boost,
            textures,
            fonts,
            interface: config.interface,
            lighting,
            impacts,
            skies: config.skies,
            sounds,
            music,
            bloom,
            fps,
            render: config.render,
        }
    }

    /// The settings from a file's text.
    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// The settings from a file's text, a section at a time: a section this build does not
    /// know (one from a newer build, say) or cannot read takes its defaults alone, with a note,
    /// and the others stand. Only text that is not TOML at all fails.
    pub fn from_toml_lenient(text: &str) -> Result<(Self, Vec<String>), toml::de::Error> {
        let table: toml::Table = toml::from_str(text)?;
        if let Ok(config) = toml::Value::Table(table.clone()).try_into::<Self>() {
            return Ok((config, Vec::new()));
        }
        let mut kept = toml::Table::new();
        let mut notes = Vec::new();
        for (key, value) in table {
            let alone = toml::Table::from_iter([(key.clone(), value.clone())]);
            match toml::Value::Table(alone).try_into::<Self>() {
                Ok(_) => {
                    kept.insert(key, value);
                }
                Err(error) => notes.push(format!(
                    "[{key}] ignored, its defaults taken: {}",
                    error.message()
                )),
            }
        }
        let config = toml::Value::Table(kept).try_into::<Self>()?;
        Ok((config, notes))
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
    fn placed_lights_are_on_with_a_file_and_in_range() {
        let config = NitroConfig::from_toml("").unwrap();
        let lighting = &config.lighting;
        assert!(lighting.enabled && lighting.cars && lighting.shadows && lighting.game_lights);
        assert_eq!(config.lighting.file_path(Path::new("save")), None);
        let config = NitroConfig::from_toml(
            "[lighting]\nenabled = false\nintensity = 9.0\nshadows = false\n\
             game_lights = false\nfile = \"l.toml\"\n",
        )
        .unwrap();
        let lighting = &config.lighting;
        assert!(!lighting.enabled && !lighting.shadows && !lighting.game_lights);
        let path = config.lighting.file_path(Path::new("save"));
        assert_eq!(path, Some(Path::new("save").join("l.toml")));
        let (lighting, notes) = config.lighting.checked();
        assert_eq!((lighting.intensity, notes.len()), (1.0, 1));
        // The shapes view: off, on F10; a race key falls back.
        let read = |text| NitroConfig::from_toml(text).unwrap().lighting.checked();
        let (lighting, _) = read("");
        assert!(!lighting.shapes);
        assert_eq!(lighting.shapes_key.to_string(), "F10");
        let (lighting, notes) = read("[lighting]\nshapes = true\nshapes_key = \"F2\"\n");
        assert!(lighting.shapes);
        assert_eq!((lighting.shapes_key, notes.len()), (DEFAULT_SHAPES_KEY, 1));
    }

    #[test]
    fn an_empty_file_takes_the_defaults() {
        assert_eq!(NitroConfig::from_toml("").unwrap(), NitroConfig::default());
        assert_eq!(
            NitroConfig::from_toml("[boost]\n").unwrap(),
            NitroConfig::default()
        );
    }

    #[test]
    fn the_players_nitro_keys_differ() {
        let read = |text| NitroConfig::from_toml(text).unwrap().boost.checked();
        let (boost, notes) = read("[boost]\nkey = \"Enter\"\n");
        assert_eq!(
            (boost.key, boost.key_player2),
            (DEFAULT_KEY_PLAYER2, DEFAULT_KEY)
        );
        assert_eq!(notes.len(), 1);
        let (boost, notes) = read("[boost]\nkey_player2 = \"N\"\n");
        assert_eq!(
            (boost.key, boost.key_player2),
            (DEFAULT_KEY, Key::from_code(78))
        );
        assert_eq!(notes.len(), 0);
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

    /// `pad_button`: B by default, any button by its `controls.toml` name, `none` for none; a
    /// name that is not a button is an error, Back and Start fall back to B.
    #[test]
    fn the_pad_button_reads_by_name() {
        let button =
            |text: &str| NitroConfig::from_toml(text).map(|config| config.boost.pad_button);
        assert_eq!(NitroConfig::default().boost.pad_button, Some(PadButton::B));
        assert_eq!(button("[boost]\n").unwrap(), Some(PadButton::B));
        assert_eq!(
            button("[boost]\npad_button = \"RB\"\n").unwrap(),
            Some(PadButton::RightBumper)
        );
        assert_eq!(
            button("[boost]\npad_button = \"Up\"\n").unwrap(),
            Some(PadButton::DPadUp)
        );
        assert_eq!(button("[boost]\npad_button = \"none\"\n").unwrap(), None);
        assert_eq!(button("[boost]\npad_button = \"None\"\n").unwrap(), None);
        for bad in ["\"Z\"", "\"b\"", "\"RightBumper\"", "\"\"", "3"] {
            assert!(
                button(&format!("[boost]\npad_button = {bad}\n")).is_err(),
                "{bad}"
            );
        }
        for reserved in [PadButton::Back, PadButton::Start] {
            let tuning = BoostTuning {
                pad_button: Some(reserved),
                ..BoostTuning::default()
            };
            let (checked, notes) = tuning.checked();
            assert_eq!(checked.pad_button, Some(PadButton::B));
            assert_eq!(notes.len(), 1, "{notes:?}");
        }
        for pad_button in [None, Some(PadButton::LeftTrigger)] {
            let mut config = NitroConfig::default();
            config.boost.pad_button = pad_button;
            assert_eq!(NitroConfig::from_toml(&config.to_toml()).unwrap(), config);
            assert_eq!(config.boost.checked().1, Vec::<String>::new());
        }
    }

    /// `[fps]`: hidden, on F11 and the right stick's click; Back may be chosen, Start not.
    #[test]
    fn the_frame_counter_has_a_key_and_a_button() {
        let read = |text: &str| NitroConfig::from_toml(text).unwrap().fps.checked(&[]);
        let (fps, notes) = read("");
        assert_eq!((fps.shown, fps.key.to_string()), (false, "F11".to_owned()));
        assert_eq!(fps.pad_button, Some(PadButton::RightStick));
        assert!(!fps.key.is_reserved() && notes.is_empty());

        let (fps, notes) = read("[fps]\nshown = true\nkey = \"P\"\npad_button = \"Back\"\n");
        assert!(fps.shown && notes.is_empty());
        assert_eq!(fps.key, Key::from_code(80));
        assert_eq!(fps.pad_button, Some(PadButton::Back));
        assert_eq!(read("[fps]\npad_button = \"none\"\n").0.pad_button, None);

        let (fps, notes) = read("[fps]\nkey = \"F2\"\npad_button = \"Start\"\n");
        assert_eq!((fps, notes.len()), (FpsSettings::default(), 2));
        assert!(NitroConfig::from_toml("[fps]\npad_button = \"Select\"\n").is_err());
    }

    /// A key another setting has is left to it.
    #[test]
    fn the_frame_counters_key_gives_way() {
        let key = |code| Key::from_code(code);
        let (fps, notes) = FpsSettings::default().checked(&[key(32), key(300)]);
        assert_eq!((fps.key, notes.len()), (DEFAULT_SHAPES_KEY, 1));
        let (fps, _) = FpsSettings::default().checked(&[key(300), DEFAULT_SHAPES_KEY]);
        assert_eq!(fps.key, key(301));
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

    /// Guillaume's defaults (24 December 2026), and the commented file shipped with the releases,
    /// which must give them.
    #[test]
    fn the_shipped_example_gives_the_defaults() {
        let config = NitroConfig::default();
        assert_eq!(config.boost.damage_threshold, 0);
        assert_eq!(config.boost.kick_kmh, 35.0);
        assert_eq!(config.impacts.style, crate::ImpactStyle::Trails);
        assert_eq!(config.impacts.intensity, 4.0);
        assert_eq!(config.sounds.bass, 2.0);
        let example = include_str!("../../../docs/nitro/nitro.toml.example");
        assert_eq!(NitroConfig::from_toml(example).unwrap(), config);
    }

    /// `[fonts]`: the vector font by default, the original look when asked; the file round
    /// trips and an unknown look is refused.
    #[test]
    fn fonts_take_the_vector_look_unless_asked() {
        use crate::fonts::FontStyle;
        assert_eq!(NitroConfig::default().fonts.style, FontStyle::Vector);
        let config = NitroConfig::from_toml("[fonts]\nstyle = \"original\"\n").unwrap();
        assert_eq!(config.fonts.style, FontStyle::Original);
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

    /// `[interface] redraw_cockpit`: without it, a pack that is ready is left as it is and any
    /// other redrawn; with it, the player's choice whatever the pack.
    #[test]
    fn the_player_decides_before_the_pack_who_draws_the_cockpit() {
        let unset = NitroConfig::default().interface;
        assert!(unset.redraws_cockpit(false) && !unset.redraws_cockpit(true));
        for wanted in [true, false] {
            let text = format!("[interface]\nredraw_cockpit = {wanted}\n");
            let config = NitroConfig::from_toml(&text).unwrap();
            assert_eq!(config.interface.redraws_cockpit(false), wanted);
            assert_eq!(config.interface.redraws_cockpit(true), wanted);
            assert_eq!(NitroConfig::from_toml(&config.to_toml()).unwrap(), config);
        }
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
        // The panorama: HD bands and the smoothed band by default, each switched off alone.
        assert!(default.panorama_hd && default.panorama_smooth);
        let config = NitroConfig::from_toml("[skies]\npanorama_smooth = false\n").unwrap();
        assert!(config.skies.panorama_hd && !config.skies.panorama_smooth);
        let config = NitroConfig::from_toml("[skies]\npanorama_hd = false\n").unwrap();
        assert!(!config.skies.panorama_hd && config.skies.panorama_smooth);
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

    /// A section this build does not know, or a bad key in one, costs only that section.
    #[test]
    fn an_unknown_section_leaves_the_others_standing() {
        let text = "[fonts]\nstyle = \"original\"\n\n[future]\npack = \"x\"\n\n\
                    [boost]\nkick_kmh = 50.0\nnot_a_key = 1\n";
        assert!(NitroConfig::from_toml(text).is_err());
        let (config, notes) = NitroConfig::from_toml_lenient(text).unwrap();
        assert_eq!(config.fonts.style, crate::FontStyle::Original);
        assert_eq!(config.boost, BoostTuning::default());
        assert_eq!(notes.len(), 2);
        assert!(notes.iter().any(|n| n.starts_with("[future]")));
        assert!(notes.iter().any(|n| n.starts_with("[boost]")));
        assert!(NitroConfig::from_toml_lenient("[fonts").is_err());
        let good = NitroConfig::default().to_toml();
        assert_eq!(
            NitroConfig::from_toml_lenient(&good).unwrap(),
            (NitroConfig::default(), Vec::new())
        );
    }

    /// `[render] opengl`: 3.3 by default, 4.3 quoted or not; another version costs the section.
    #[test]
    fn the_opengl_is_3_3_unless_4_3_is_asked() {
        assert_eq!(NitroConfig::default().render.opengl, OpenGl::V3_3);
        for text in ["[render]\nopengl = \"4.3\"\n", "[render]\nopengl = 4.3\n"] {
            let config = NitroConfig::from_toml(text).unwrap();
            assert_eq!(config.render.opengl, OpenGl::V4_3, "{text}");
        }
        let config = NitroConfig::from_toml("[render]\nopengl = 3.3\n").unwrap();
        assert_eq!(config.render.opengl, OpenGl::V3_3);
        assert_eq!(OpenGl::from_name(" 4.3 "), Some(OpenGl::V4_3));
        for bad in ["\"4.6\"", "4.6", "43", "\"vulkan\""] {
            let text = format!("[render]\nopengl = {bad}\n");
            assert!(NitroConfig::from_toml(&text).is_err(), "{bad}");
            let (config, notes) = NitroConfig::from_toml_lenient(&text).unwrap();
            assert_eq!(
                (config.render.opengl, notes.len()),
                (OpenGl::V3_3, 1),
                "{bad}"
            );
        }
        assert!(NitroConfig::from_toml("[render]\nvulkan = true\n").is_err());
        let asked = NitroConfig {
            render: RenderSettings {
                engine: Engine::Vulkan,
                opengl: OpenGl::V4_3,
                hardware_rays: true,
            },
            ..NitroConfig::default()
        };
        assert!(asked.to_toml().contains("opengl = \"4.3\""));
        assert!(asked.to_toml().contains("engine = \"vulkan\""));
        assert_eq!(NitroConfig::from_toml(&asked.to_toml()).unwrap(), asked);
    }

    /// `[render] engine`: OpenGL by default, whatever its version; Vulkan by its name only.
    #[test]
    fn the_engine_is_opengl_unless_vulkan_is_asked() {
        assert_eq!(NitroConfig::default().render.engine, Engine::OpenGl);
        let read = |text: &str| NitroConfig::from_toml(text).map(|config| config.render);
        let render = read("[render]\nopengl = \"4.3\"\n").unwrap();
        assert_eq!(render.engine, Engine::OpenGl);
        let render = read("[render]\nengine = \"vulkan\"\n").unwrap();
        assert_eq!(
            (render.engine, render.opengl),
            (Engine::Vulkan, OpenGl::V3_3)
        );
        let render = read("[render]\nengine = \"opengl\"\n").unwrap();
        assert_eq!(render, RenderSettings::default());
        assert!(!render.hardware_rays);
        for bad in ["\"Vulkan\"", "\"wgpu\"", "4.3", "true"] {
            assert!(
                read(&format!("[render]\nengine = {bad}\n")).is_err(),
                "{bad}"
            );
        }
    }

    /// At start `[render]` is read alone: the other sections, even unreadable ones, do not count.
    #[test]
    fn the_opengl_is_read_alone_at_start() {
        let text = "[boost]\nnot_a_key = 1\n\n[future]\nx = 1\n\n[render]\nopengl = \"4.3\"\n";
        let render = RenderSettings::from_toml(text).unwrap();
        assert_eq!(render.opengl, OpenGl::V4_3);
        assert_eq!(
            RenderSettings::from_toml("").unwrap(),
            RenderSettings::default()
        );
        assert!(RenderSettings::from_toml("[render]\nopengl = \"2.1\"\n").is_err());
        assert!(RenderSettings::from_toml("[render").is_err());
        let dir = std::env::temp_dir().join("open-pod-nitro-config-test-missing");
        assert_eq!(
            RenderSettings::load(&dir).unwrap(),
            RenderSettings::default()
        );
    }

    #[test]
    fn a_missing_file_takes_the_defaults() {
        let dir = std::env::temp_dir().join("open-pod-nitro-config-test-missing");
        assert_eq!(NitroConfig::load(&dir).unwrap(), NitroConfig::default());
    }
}
