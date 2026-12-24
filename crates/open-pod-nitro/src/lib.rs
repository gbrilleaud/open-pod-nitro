// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro's own features, kept apart from the upstream open-pod crates so that merges
//! from upstream touch as little as possible (`CLAUDE.md` §5).
//!
//! - [`bloom`]: `[bloom]`, the glow around bright lights (tunnels first); graphics only.
//! - [`boost`]: the catch-up nitro of solo races, stepped with the physics.
//! - [`config`]: `nitro.toml`, Nitro's settings beside open-pod's in the save folder.
//! - [`dynamic_sky`]: the dynamic sky's parameters per track, derived from the game's sky,
//!   and its events (storms, emissions) as a pure function of a seed and the time.
//! - [`fonts`]: smoother looks for the game's bitmap fonts, menus and HUD.
//! - [`fps`]: the frame counter's figure, shown on demand in a race.
//! - [`gauge`]: the nitro gauge's place and colours on the HUD.
//! - [`hd_generate`]: HD textures made by the game itself from the player's copy, into a cache
//!   that is a texture pack.
//! - [`impacts`]: sparks and debris where cars hit walls and each other; visual only.
//! - [`lamp_finder`]: the lamps painted on a track's pictures, to write such files from.
//! - [`lights`]: placed lights of a track, `lights/<TRACK>.toml` in a texture pack, or built in.
//! - [`music`]: the player's own music, a file per track.
//! - [`particles`]: sprites that drift and fade, for the nitro's flame and smoke and the
//!   crashes' sparks and debris; visual only.
//! - [`sounds`]: Nitro's own sounds, made by synthesis: the nitro's rush, the hits' cracks and
//!   the scrapes' grind.
//! - [`sky_pack`]: a texture pack's skies, panoramic pictures in place of a track's sky plane.
//! - [`texture_pack`]: HD texture packs, matched to the game's texture pages by a manifest.
//! - [`ui_pack`]: the same packs' pictures for the interface: menus and the HUD's cockpit.
//! - [`png_io`]: the packs' PNG pictures.
//!
//! The upstream crates carry only narrow hooks: `Car::drive_boost`, `Car::geared_top_speed`,
//! and the read-only `Car::wall_touches` and `car_touch` in `open-pod-physics`.

pub mod bloom;
pub mod boost;
pub mod cockpit;
pub mod config;
pub mod dynamic_sky;
pub mod fonts;
pub mod fps;
pub mod gauge;
pub mod hd_generate;
pub mod impacts;
pub mod lamp_finder;
pub mod lights;
pub mod music;
pub mod particles;
pub mod png_io;
pub mod sky_pack;
pub mod sounds;
pub mod texture_pack;
pub mod ui_pack;

pub use bloom::BloomSettings;
pub use boost::{CatchUpBoost, Gauge, Push, damage_per_mille};
pub use config::{
    BoostTuning, ConfigError, FpsSettings, GenerateSettings, InterfaceSettings, LightingSettings,
    NitroConfig, SkyMode, SkySettings, TextureSettings,
};
pub use fonts::{FontSettings, FontStyle, font_pages, font_pages_on};
pub use fps::{FrameMeter, FrameRate};
pub use gauge::{GaugeDraw, Rect, gauge_draw};
pub use impacts::{Impact, ImpactSettings, ImpactStyle, Impacts};
pub use music::{MissingSong, MusicEntry, MusicSettings, Song};
pub use particles::{Blend, Bounce, Emitter, Particles, Recipe, Sprite, exhaust};
pub use sky_pack::{PackSky, PanoramaEntry, SkyEntry, band_hash, layered_panorama, layered_sky};
pub use sounds::{Cue, ImpactSounds, SoundSettings};
pub use texture_pack::{
    HdAtlas, Manifest, PackError, PageEntry, TexturePack, layered_hd_atlas,
    layered_track_hd_atlases, page_hash, track_atlas_chapters, track_hd_atlases,
};
