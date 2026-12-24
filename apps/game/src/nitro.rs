// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro in the game: the catch-up nitro of solo single races (`open-pod-nitro`), its
//! key and its gauge beside the HUD's damage outline. The race keeps it in
//! [`Session::nitro`](crate::session::Session); without it a race is open-pod's. Also the HD
//! texture pack of `nitro.toml`'s `[textures]`, for every race ([`hd_pack`]): the track's and
//! the cars' pictures, with those the game makes itself while the race loads
//! (`[textures.generate]`, `docs/nitro/hd-generation.md`). And the look of the game's fonts,
//! `nitro.toml`'s `[fonts]` ([`glyph_pages`]). And the interface's HD pictures of `[interface]`:
//! the menus' pictures ([`hd_pictures`]) and the fonts' pages, the HUD's cockpit among them
//! ([`glyph_pages`]).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use open_pod_data::{AssetSource, DirSource, GameData};
use open_pod_formats::hud::FontFile;
use open_pod_formats::track::Track;
use open_pod_hud::{Hud, Players, RaceState};
use open_pod_input::{Bindings, Key, Pad, PadButton, Player};
use open_pod_mesh::TextureAtlas;
use open_pod_mesh::coords::from_pod_f32;
use open_pod_nitro::hd_generate::{self, GenerateError, HdCache, Progress, RealEsrgan};
use open_pod_nitro::{
    Blend, CatchUpBoost, Emitter, Gauge, NitroConfig, Particles, Push, Rect, TexturePack, exhaust,
    gauge_draw,
};
use open_pod_physics::{Car, RunKind};
use open_pod_render::{
    GlyphPages, HdPictures, HdTextures, HdTrack, ParticleSprite, ReliefLook, Viewport,
};
use raylib::prelude::*;

use crate::pads::Pads;
use crate::{RaceMode, RaceSetup};

/// `nitro.toml` in the save folder, and that folder; the defaults without one.
fn load_config<S: AssetSource>(data: &GameData<S>) -> (NitroConfig, Option<PathBuf>) {
    let dir = data
        .save_path(open_pod_nitro::config::FILE_NAME)
        .and_then(|path| path.parent().map(Path::to_path_buf));
    match dir {
        Some(dir) => (NitroConfig::load_or_default(&dir), Some(dir)),
        None => (NitroConfig::default(), None),
    }
}

/// `[bloom]` for a race: none when off (logged when on).
pub(crate) fn bloom_look<S: AssetSource>(data: &GameData<S>) -> Option<open_pod_render::BloomLook> {
    let bloom = load_config(data).0.bloom;
    if !bloom.shows() {
        return None;
    }
    log::info!(
        "Nitro: bloom at {} from {}{}",
        bloom.intensity,
        bloom.threshold,
        if bloom.everywhere {
            ", everywhere"
        } else {
            ", in tunnels and dark views"
        }
    );
    Some(open_pod_render::BloomLook {
        intensity: bloom.intensity,
        threshold: bloom.threshold,
        everywhere: bloom.everywhere,
    })
}

/// The player's own music (`[music]`) for a race on the track; none for the game's (logged when
/// a file is missing).
pub(crate) fn race_song<S: AssetSource>(
    data: &GameData<S>,
    track: &str,
) -> Option<open_pod_nitro::Song> {
    let (music, folder) = music_folder(data)?;
    music.song(&folder, track).unwrap_or_else(|missing| {
        log::warn!("Nitro: music of {track}: {missing}; the game's music instead");
        None
    })
}

/// Whether some track may have the player's own music.
pub(crate) fn offers_songs<S: AssetSource>(data: &GameData<S>) -> bool {
    music_folder(data).is_some_and(|(music, folder)| music.offers_any(&folder))
}

/// `[music]` and its files' folder; none without a save folder.
fn music_folder<S: AssetSource>(
    data: &GameData<S>,
) -> Option<(open_pod_nitro::MusicSettings, PathBuf)> {
    let (config, dir) = load_config(data);
    let program = std::env::current_exe().ok();
    let folder = (config.music).folder(&dir?, program.as_deref().and_then(Path::parent));
    Some((config.music, folder))
}

/// `nitro.toml`, the defaults without one.
pub(crate) fn nitro_config<S: AssetSource>(data: &GameData<S>) -> NitroConfig {
    load_config(data).0
}

/// The glyph pages of a font file: the interface pack's (`[interface]`), in `nitro.toml`'s
/// look (`[fonts]`); none for the game's (the default). Pages that cannot be made keep the
/// game's (logged).
pub(crate) fn glyph_pages<S: AssetSource>(data: &GameData<S>, file: &FontFile) -> GlyphPages {
    let (config, dir) = load_config(data);
    let mut base = open_pod_nitro::fonts::Pages::new();
    // The pack's pages whose words and round markers are to be redrawn.
    let mut redrawn = Vec::new();
    if let Some(pack) = interface_pack(&config, dir.as_deref()) {
        let (pages, notes) = pack.hd_glyph_pages(file);
        for note in notes {
            log::warn!("Nitro: interface pack: {note}");
        }
        if !pages.is_empty() {
            let mut keys: Vec<String> = (pages.keys())
                .map(|(name, page)| format!("{name} {page}"))
                .collect();
            keys.sort();
            log::info!("Nitro: interface pack glyph pages: {}", keys.join(", "));
        }
        let (ready, note) = open_pod_nitro::cockpit::pack_ready(pack.root());
        if let Some(note) = note {
            log::warn!("Nitro: interface pack: {note}");
        }
        if config.interface.redraws_cockpit(ready) {
            redrawn.extend(pages.keys().cloned());
        }
        base = pages;
    }
    let (mut pages, notes) = open_pod_nitro::font_pages_on(file, &config.fonts, base);
    for note in notes {
        log::warn!("Nitro: fonts: {note}");
    }
    open_pod_nitro::cockpit::redraw(file, config.fonts.style, &redrawn, &mut pages);
    if !pages.is_empty() {
        log::info!(
            "Nitro: fonts {:?}, {} pages replaced",
            config.fonts.style,
            pages.len()
        );
    }
    GlyphPages { pages }
}

/// `nitro.toml`'s interface pack, if one is set and has interface pictures; problems logged.
fn interface_pack(config: &NitroConfig, save_dir: Option<&Path>) -> Option<TexturePack> {
    let pack_dir = config.interface.pack_dir(save_dir?)?;
    match TexturePack::load(&pack_dir) {
        Ok(pack) if pack.has_interface() => Some(pack),
        Ok(_) => {
            log::warn!(
                "Nitro: interface pack {} has no [[picture]] nor [[glyph_page]]",
                pack_dir.display()
            );
            None
        }
        Err(error) => {
            log::warn!(
                "Nitro: interface pack {} unusable: {error}",
                pack_dir.display()
            );
            None
        }
    }
}

/// The menus' HD pictures of `nitro.toml`'s interface pack; none without one. A picture the
/// pack cannot give keeps the game's (logged).
pub(crate) fn hd_pictures<S: AssetSource>(data: &GameData<S>) -> Option<HdPictures> {
    let (config, dir) = load_config(data);
    let pack = interface_pack(&config, dir.as_deref())?;
    if pack.manifest().pictures.is_empty() {
        return None;
    }
    log::info!(
        "Nitro: interface pack {}: {} menu pictures",
        pack.manifest().name,
        pack.manifest().pictures.len()
    );
    Some(Box::new(move |picture| match pack.hd_picture(picture) {
        Ok(image) => image,
        Err(error) => {
            log::warn!("Nitro: interface pack: picture {}: {error}", picture.id);
            None
        }
    }))
}

/// The shapes view (`[lighting] shapes`): whether races start with it, and its key.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ShapesView {
    pub(crate) on: bool,
    pub(crate) key: Option<KeyboardKey>,
}

/// `nitro.toml`'s shapes view.
pub(crate) fn shapes_view<S: AssetSource>(data: &GameData<S>) -> ShapesView {
    let settings = load_config(data).0.lighting;
    ShapesView {
        on: settings.shapes,
        key: raylib::core::input::key_from_i32(i32::from(settings.shapes_key.code())),
    }
}

/// `nitro.toml`'s frame counter.
pub(crate) fn fps_settings<S: AssetSource>(data: &GameData<S>) -> open_pod_nitro::FpsSettings {
    load_config(data).0.fps
}

/// A track's placed lights for a race, as `nitro.toml`'s `[lighting]` wants them.
#[derive(Debug, Default)]
pub(crate) struct PlacedLights {
    /// The lights, their colour scaled by `[lighting]`'s intensity.
    pub(crate) lamps: Vec<open_pod_render::PlacedLamp>,
    /// Whether they light the cars too.
    pub(crate) cars: bool,
    /// Whether the track casts their shadows (`[lighting] shadows`; OpenGL 4.3 builds only).
    pub(crate) shadows: bool,
}

/// The placed lights of `track`, of file name `name` (`docs/nitro/raytracing-study.md`): the
/// first lights file for it among `[lighting]`'s (a file, or a folder's `<TRACK>.toml`) and the
/// race's packs' `lights/<TRACK>.toml`, then Nitro's own (`built_in`); else, with `game_lights`, the track's own
/// lights. None with `[lighting]` off, or without either: the track keeps the game's light. A
/// file of another track, or an unreadable one (logged), is passed over.
pub(crate) fn placed_lamps<S: AssetSource>(
    data: &GameData<S>,
    hd: &HdPack,
    track: &Track,
    name: &str,
) -> PlacedLights {
    use open_pod_nitro::lights::{self, LightShape, LightsFile};

    let (config, dir) = load_config(data);
    let settings = &config.lighting;
    if !settings.enabled || settings.intensity <= 0.0 {
        return PlacedLights::default();
    }
    let theirs = (dir.as_deref())
        .and_then(|dir| settings.file_path(dir))
        .map(|path| {
            if path.is_dir() {
                lights::folder_file(&path, name)
            } else {
                path
            }
        });
    let packs = (hd.packs.iter()).map(|pack| lights::pack_file(pack.root(), name));
    let found = (theirs.into_iter().chain(packs))
        .filter(|path| path.is_file())
        .find_map(|path| match LightsFile::load(&path) {
            Ok(file) if file.is_for(name) => Some((file, path.display().to_string())),
            Ok(file) => {
                log::info!(
                    "Nitro: placed lights of {} are for {}, not {name}",
                    path.display(),
                    file.track
                );
                None
            }
            Err(e) => {
                log::warn!("Nitro: placed lights not used: {e}");
                None
            }
        });
    let (file, source) = match found {
        Some(found) => found,
        None if let Some(file) = (settings.built_in)
            .then(|| LightsFile::built_in(name))
            .flatten() =>
        {
            (file, "Nitro's own file".to_owned())
        }
        None if settings.game_lights => {
            let own = LightsFile::from_track(track, name);
            if !own.left_out.is_empty() {
                let faint = (own.left_out.iter())
                    .filter(|(_, why)| *why == lights::LeftOut::TooFaint)
                    .count();
                log::info!(
                    "Nitro: {} of {name}'s own lights left out: {} out of their sectors' reach, \
                     {faint} too faint",
                    own.left_out.len(),
                    own.left_out.len() - faint
                );
            }
            (own.file, "the track's own lights".to_owned())
        }
        None => return PlacedLights::default(),
    };
    if file.lights.is_empty() {
        log::info!("Nitro: no placed lights on {name} ({source})");
        return PlacedLights::default();
    }
    let lamps: Vec<_> = (file.lights.iter())
        .map(|light| open_pod_render::PlacedLamp {
            position: glam::Vec3::from_array(light.position),
            color: glam::Vec3::from_array(light.color) * (light.intensity * settings.intensity),
            radius: light.radius,
            spot: match (light.kind, light.direction, light.angle) {
                (LightShape::Spot, Some(axis), Some(angle)) => Some((
                    glam::Vec3::from_array(axis).normalize_or(glam::Vec3::NEG_Y),
                    angle.clamp(1.0, 89.0).to_radians(),
                )),
                _ => None,
            },
            sector: light.sector,
        })
        .collect();
    log::info!(
        "Nitro: {} placed lights on {name} from {source}",
        lamps.len()
    );
    PlacedLights {
        lamps,
        cars: settings.cars,
        shadows: settings.shadows,
    }
}

/// `nitro.toml`'s texture pack for a race: the track's HD pictures, and the pack for the cars'.
#[derive(Debug, Default)]
pub(crate) struct HdPack {
    /// The track's atlases.
    pub(crate) track: HdTrack,
    /// The packs, first served first: `[textures]`'s pack, then the generated textures' cache.
    packs: Vec<TexturePack>,
    /// `[skies]`'s pack, whose skies pass before the packs'.
    skies: Option<TexturePack>,
    /// `[skies]`: which sky each track takes.
    sky_settings: open_pod_nitro::SkySettings,
    /// The save folder, for the player's dynamic sky files.
    save_dir: Option<PathBuf>,
}

impl HdPack {
    /// The HD pictures of the car whose texture chapter is `chapter`, for its scene's `atlas`
    /// (which may hold a chrome page after the car's); none if the pack has none.
    pub(crate) fn car(&self, chapter: &str, atlas: &TextureAtlas) -> Option<HdTextures> {
        if self.packs.is_empty() {
            return None;
        }
        // The packs page by page: `[textures]`'s keeps its pages over the generated cache's.
        let found = open_pod_nitro::layered_hd_atlas(&self.packs, chapter, atlas);
        match found {
            Ok(Some(hd)) => {
                let normals = hd.normals;
                log::info!(
                    "Nitro: HD textures for car {chapter} ×{}: pages {:?}{}",
                    hd.scale,
                    hd.replaced,
                    if normals { ", with relief" } else { "" }
                );
                let relief = normals.then(|| hd.relief_map());
                Some(HdTextures {
                    color: hd.color,
                    relief,
                })
            }
            Ok(None) => None,
            Err(error) => {
                log::warn!("Nitro: HD textures for car {chapter} unusable: {error}");
                None
            }
        }
    }
}

impl HdPack {
    /// Open-Pod Nitro: the sky `[skies]` gives the track whose file name is `track_id`, in place
    /// of the track's sky plane: the packs' picture (`[[sky]]` of `pack.toml`,
    /// `docs/nitro/skies.md`) or the dynamic sky (`docs/nitro/dynamic-sky.md`), never both. The
    /// game's sky stays for `"original"`, without a picture, or when the sky cannot be made
    /// (logged).
    pub(crate) fn use_sky(
        &self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        track_id: &str,
        sky: &mut open_pod_render::GpuSky,
    ) {
        match self.sky_settings.mode_for(track_id) {
            open_pod_nitro::SkyMode::Original => {}
            open_pod_nitro::SkyMode::Pack => self.use_pack_sky(rl, thread, track_id, sky),
            open_pod_nitro::SkyMode::Dynamic => self.use_dynamic_sky(rl, thread, track_id, sky),
        }
    }

    /// Open-Pod Nitro: the panorama of the track whose file name is `track_id`, once its sky is
    /// in place (`use_sky`) and if that sky keeps it: the packs' HD band (`[[panorama]]`,
    /// `docs/nitro/skies.md`) if `[skies] panorama_hd` and one has the track, else the game's band,
    /// smooth if `[skies] panorama_smooth`.
    pub(crate) fn use_panorama(
        &self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        track_id: &str,
        view: &open_pod_mesh::sky::SkyView,
        style: open_pod_mesh::sky::SkyStyle,
        sky: &mut open_pod_render::GpuSky,
    ) {
        let Some(panorama) = view.panorama.as_ref().filter(|_| sky.has_panorama()) else {
            return;
        };
        if self.sky_settings.panorama_hd
            && self.use_hd_panorama(rl, thread, track_id, panorama, style, sky)
        {
            return;
        }
        sky.smooth_panorama(self.sky_settings.panorama_smooth);
    }

    /// The packs' HD band for `track_id` in place of the game's: whether one was put in.
    fn use_hd_panorama(
        &self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        track_id: &str,
        panorama: &open_pod_mesh::sky::Panorama,
        style: open_pod_mesh::sky::SkyStyle,
        sky: &mut open_pod_render::GpuSky,
    ) -> bool {
        // `[skies]`'s pack first, then the textures' packs.
        let packs = self.skies.iter().chain(&self.packs);
        let band = match open_pod_nitro::layered_panorama(packs, track_id, &panorama.band()) {
            Ok(Some(band)) => band,
            Ok(None) => return false,
            Err(error) => {
                log::warn!("Nitro: HD panorama for {track_id} unusable: {error}");
                return false;
            }
        };
        let premultiplied = open_pod_nitro::sky_pack::premultiplied(&band);
        match sky.use_hd_panorama(rl, thread, panorama, &premultiplied, style) {
            Ok(()) => {
                log::info!(
                    "Nitro: HD panorama for {track_id}: {} × {}",
                    band.width(),
                    band.height()
                );
                true
            }
            Err(error) => {
                log::warn!("Nitro: HD panorama for {track_id} unusable: {error}");
                false
            }
        }
    }

    /// The dynamic sky of `track_id`: its built-in parameters with the player's file over them.
    fn use_dynamic_sky(
        &self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        track_id: &str,
        sky: &mut open_pod_render::GpuSky,
    ) {
        use open_pod_nitro::dynamic_sky;
        let dir = (self.save_dir.as_deref()).map(|d| self.sky_settings.dynamic_dir(d));
        let (params, notes) = match dynamic_sky::for_track(track_id, dir.as_deref()) {
            Ok(found) => found,
            Err(error) => {
                log::warn!("Nitro: dynamic sky for {track_id}: {error}; built-in one used");
                match dynamic_sky::for_track(track_id, None) {
                    Ok(found) => found,
                    Err(error) => {
                        log::warn!("Nitro: dynamic sky for {track_id} unusable: {error}");
                        return;
                    }
                }
            }
        };
        for note in notes {
            log::warn!("Nitro: dynamic sky for {track_id}: {note}");
        }
        let look = dynamic_look(&params);
        let events = params.events;
        // Rendering only: the events follow the race's render clock and the track's seed (the
        // hook for a session's shared seed and clock, later).
        let seed = dynamic_sky::track_seed(track_id);
        let moment_at = Box::new(move |seconds: f32| {
            let m = dynamic_sky::moment(&events, seed, f64::from(seconds));
            open_pod_render::SkyMoment {
                storm: m.storm,
                emission: m.emission,
                pulse: m.pulse,
                flash: m.flash,
                bolt: dynamic_sky::direction(m.bolt_azimuth, 0.0),
                bolt_shape: m.bolt_shape,
            }
        });
        match sky.use_dynamic(rl, thread, &look, moment_at, params.panorama) {
            Ok(()) => log::info!(
                "Nitro: dynamic sky for {track_id}: {} cloud layer(s), events {:?}{}",
                params.clouds.len(),
                params.events.kind,
                if params.panorama {
                    ", game's panorama in front"
                } else {
                    ""
                }
            ),
            Err(error) => log::warn!("Nitro: dynamic sky for {track_id} unusable: {error}"),
        }
    }

    /// The packs' picture for `track_id`, if one has it.
    fn use_pack_sky(
        &self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        track_id: &str,
        sky: &mut open_pod_render::GpuSky,
    ) {
        // `[skies]`'s pack first, then the textures' packs.
        let packs = self.skies.iter().chain(&self.packs);
        let found = match open_pod_nitro::layered_sky(packs, track_id) {
            Ok(found) => found,
            Err(error) => {
                log::warn!("Nitro: sky for {track_id} unusable: {error}");
                return;
            }
        };
        let Some(pack_sky) = found else {
            return;
        };
        let image = &pack_sky.image;
        match sky.use_picture(
            rl,
            thread,
            image,
            pack_sky.yaw,
            pack_sky.brightness,
            pack_sky.panorama,
        ) {
            Ok(()) => log::info!(
                "Nitro: sky for {track_id}: {} × {}{}",
                image.width(),
                image.height(),
                if pack_sky.panorama {
                    ", game's panorama in front"
                } else {
                    ""
                }
            ),
            Err(error) => log::warn!("Nitro: sky for {track_id} unusable: {error}"),
        }
    }
}

/// The dynamic sky's parameters as the renderer takes them.
fn dynamic_look(sky: &open_pod_nitro::dynamic_sky::DynamicSky) -> open_pod_render::DynamicLook {
    use open_pod_nitro::dynamic_sky::{EventKind, Rgb, direction};
    let rgb = |c: Rgb| glam::Vec3::from_array(c.unit());
    let clouds = (sky.clouds.iter())
        .map(|layer| {
            let wind = direction(layer.wind, 0.0);
            open_pod_render::CloudLook {
                coverage: layer.coverage,
                density: layer.density,
                scale: layer.scale,
                velocity: glam::Vec2::new(wind.x, wind.z) * layer.speed,
                color: rgb(layer.color),
                shade: rgb(layer.shade),
            }
        })
        .collect();
    open_pod_render::DynamicLook {
        zenith: rgb(sky.gradient.zenith),
        middle: rgb(sky.gradient.middle),
        horizon: rgb(sky.gradient.horizon),
        ground: rgb(sky.gradient.ground),
        sun: sky.sun_direction(),
        sun_color: rgb(sky.sun.color),
        sun_radius: if sky.sun.visible {
            sky.sun.size.to_radians()
        } else {
            0.0
        },
        sun_glow: sky.sun.glow,
        clouds,
        haze: rgb(sky.haze.color),
        haze_amount: sky.haze.amount,
        stars: sky.stars.density,
        star_brightness: sky.stars.brightness,
        event_color: rgb(sky.events.color),
        event_glow: rgb(sky.events.glow),
        storm_flashes: sky.events.kind == EventKind::Storm,
        animation_speed: sky.animation_speed,
        creatures: sky.creatures.count,
        creature_color: rgb(sky.creatures.color),
        creature_size: sky.creatures.size.to_radians() / 2.0,
        creature_speed: sky.creatures.speed,
    }
}

/// How `nitro.toml` wants the relief maps shown.
fn relief_look(settings: &open_pod_nitro::TextureSettings) -> ReliefLook {
    ReliefLook {
        relief: settings.relief,
        parallax: settings.parallax,
        cavity: settings.cavity,
        shine: settings.shine,
        detail: settings.detail,
    }
}

/// `nitro.toml`'s texture pack and the generated textures' cache, with the HD pictures for
/// `track`'s atlases; none without either, or when they cannot be read (logged: the race keeps
/// the game's textures). With `[textures.generate]` on, the pictures the cache lacks for the
/// track and `cars` are made first, `wait` called meanwhile with the progress (it draws the
/// loading screen; false stops the making, the rest waits for the next race).
pub(crate) fn hd_pack(
    data: &GameData<DirSource>,
    track: &Track,
    cars: &[&open_pod_formats::car::Car],
    wait: &mut dyn FnMut(&Progress) -> bool,
) -> HdPack {
    let (config, dir) = load_config(data);
    let mut hd = HdPack {
        track: HdTrack {
            atlases: Vec::new(),
            relief: relief_look(&config.textures),
        },
        packs: Vec::new(),
        skies: None,
        sky_settings: config.skies.clone(),
        save_dir: dir.clone(),
    };
    let Some(dir) = dir else {
        return hd;
    };
    if let Some(sky_dir) = config.skies.pack_dir(&dir) {
        match TexturePack::load(&sky_dir) {
            Ok(pack) => hd.skies = Some(pack),
            Err(error) => log::warn!("Nitro: sky pack {} unusable: {error}", sky_dir.display()),
        }
    }
    if let Some(pack_dir) = config.textures.pack_dir(&dir) {
        match TexturePack::load(&pack_dir) {
            Ok(pack) => hd.packs.push(pack),
            Err(error) => log::warn!(
                "Nitro: texture pack {} unusable: {error}",
                pack_dir.display()
            ),
        }
    }
    let settings = &config.textures.generate;
    if settings.enabled || crate::nitro_background::enabled_by_button() {
        let cache = HdCache::new(&settings.cache_dir(&dir), &settings.model);
        make_missing(&cache, settings, hd.packs.first(), track, cars, wait);
        match cache.pack() {
            Ok(Some(pack)) => hd.packs.push(pack),
            Ok(None) => {}
            Err(error) => log::warn!(
                "Nitro: generated textures {} unusable: {error}",
                cache.dir().display()
            ),
        }
    }
    if hd.packs.is_empty() {
        return hd;
    }
    // The packs page by page: `[textures]`'s keeps its pages over the generated cache's.
    match open_pod_nitro::layered_track_hd_atlases(&hd.packs, track) {
        Ok(atlases) => {
            for (k, atlas) in atlases.iter().enumerate() {
                if let Some((atlas, normals)) = atlas {
                    log::info!(
                        "Nitro: HD textures for atlas {k} ×{}: pages {:?}{}",
                        atlas.scale,
                        atlas.replaced,
                        if *normals { ", with relief" } else { "" }
                    );
                }
            }
            hd.track.atlases = atlases
                .into_iter()
                .map(|atlas| {
                    atlas.map(|(atlas, normals)| HdTextures {
                        relief: normals.then(|| atlas.relief_map()),
                        color: atlas.color,
                    })
                })
                .collect();
        }
        Err(error) => log::warn!("Nitro: HD textures: track unusable: {error}"),
    }
    hd
}

/// Open-Pod Nitro: the HD pictures of the menus' car whose texture chapter is `chapter`, from the
/// packs a race reads (`[textures]`'s, then the generated textures' cache as it stands: nothing is
/// made here), and how `nitro.toml` wants their relief shown. A pack that cannot be read is left
/// out, logged.
pub(crate) fn menu_car<S: AssetSource>(
    data: &GameData<S>,
    chapter: &str,
    atlas: &TextureAtlas,
) -> (Option<HdTextures>, ReliefLook) {
    let (config, dir) = load_config(data);
    let mut hd = HdPack::default();
    let Some(dir) = dir else {
        return (None, relief_look(&config.textures));
    };
    if let Some(pack_dir) = config.textures.pack_dir(&dir) {
        match TexturePack::load(&pack_dir) {
            Ok(pack) => hd.packs.push(pack),
            Err(error) => log::warn!(
                "Nitro: texture pack {} unusable: {error}",
                pack_dir.display()
            ),
        }
    }
    let settings = &config.textures.generate;
    if settings.enabled || crate::nitro_background::enabled_by_button() {
        match HdCache::new(&settings.cache_dir(&dir), &settings.model).pack() {
            Ok(pack) => hd.packs.extend(pack),
            Err(error) => log::warn!("Nitro: generated textures unusable: {error}"),
        }
    }
    (hd.car(chapter, atlas), relief_look(&config.textures))
}

/// Set once the upscaler is missing or failed: later races of this launch do not try again.
static UPSCALER_UNUSABLE: AtomicBool = AtomicBool::new(false);

/// The folders the upscaler is looked for in by default: the game program's.
fn beside_game() -> Vec<PathBuf> {
    (std::env::current_exe().ok())
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .into_iter()
        .collect()
}

/// Makes what `cache` lacks for the track's and the cars' pages (but those `pack` already has)
/// on a thread of its own, calling `wait` while it works.
fn make_missing(
    cache: &HdCache,
    settings: &open_pod_nitro::GenerateSettings,
    pack: Option<&TexturePack>,
    track: &Track,
    cars: &[&open_pod_formats::car::Car],
    wait: &mut dyn FnMut(&Progress) -> bool,
) {
    let mut chapters = hd_generate::track_chapters(track);
    chapters.extend(cars.iter().filter_map(|car| hd_generate::car_chapter(car)));
    if let Some(pack) = pack {
        for chapter in &mut chapters {
            chapter.skip = pack
                .entries_for(&chapter.name, &chapter.atlas)
                .into_keys()
                .collect();
        }
    }
    let plan = match cache.plan(&chapters) {
        Ok(plan) => plan,
        Err(error) => {
            log::warn!("Nitro: generated textures: {error}");
            return;
        }
    };
    if !plan.has_work() {
        return;
    }
    let pictures = plan.pictures();
    let Ok(upscaler) = find_upscaler(settings, pictures) else {
        return;
    };
    if pictures > 0 {
        log::info!(
            "Nitro: making {pictures} HD pictures into {} (Escape: later)",
            cache.dir().display()
        );
    }
    let started = Instant::now();
    let cancel = Arc::new(AtomicBool::new(false));
    let (sender, receiver) = mpsc::channel();
    let worker = {
        let (cache, cancel) = (cache.clone(), Arc::clone(&cancel));
        std::thread::spawn(move || {
            let upscaler: Box<dyn hd_generate::Upscaler> = match upscaler {
                Some(upscaler) => Box::new(upscaler),
                None => Box::new(NoUpscaler),
            };
            let relief = hd_generate::Relief::default();
            cache.generate(plan, upscaler.as_ref(), relief, &cancel, &mut |progress| {
                let _ = sender.send(progress);
            })
        })
    };
    let mut latest = Progress {
        total: pictures,
        ..Progress::default()
    };
    let mut logged = 0;
    loop {
        match receiver.recv_timeout(Duration::from_millis(30)) {
            Ok(progress) => latest = progress,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let tenth = (latest.fraction * 10.0) as usize;
        if pictures > 0 && tenth > logged {
            logged = tenth;
            log::info!(
                "Nitro: HD pictures {} / {} ({} %)",
                latest.done,
                latest.total,
                tenth * 10
            );
        }
        if pictures > 0 && !wait(&latest) {
            cancel.store(true, Ordering::Relaxed);
        }
    }
    log_outcome(worker.join(), pictures, &latest, started);
}

/// The upscaler for `pictures` to make: none for none; an error (logged) without one.
fn find_upscaler(
    settings: &open_pod_nitro::GenerateSettings,
    pictures: usize,
) -> Result<Option<RealEsrgan>, ()> {
    if pictures == 0 {
        // Only entries to add, if any: no upscaler needed.
        return Ok(None);
    }
    upscaler(settings).map(Some).ok_or(())
}

/// The upscaler `settings` name, else the one beside the game; none (logged once) without one
/// or after it failed this launch.
pub(crate) fn upscaler(settings: &open_pod_nitro::GenerateSettings) -> Option<RealEsrgan> {
    if UPSCALER_UNUSABLE.load(Ordering::Relaxed) {
        return None;
    }
    match RealEsrgan::find(settings.tool.as_deref(), &beside_game(), &settings.model) {
        Ok(mut upscaler) => {
            upscaler.gpu = settings.gpu;
            Some(upscaler)
        }
        Err(error) => {
            log::warn!("Nitro: no HD textures made, the game's are kept: {error}");
            upscaler_unusable();
            None
        }
    }
}

/// The upscaler is missing or failed: not tried again this launch, unless the player asks.
pub(crate) fn upscaler_unusable() {
    UPSCALER_UNUSABLE.store(true, Ordering::Relaxed);
}

/// The player asks again (the HD button): the upscaler is looked for anew.
pub(crate) fn retry_upscaler() {
    UPSCALER_UNUSABLE.store(false, Ordering::Relaxed);
}

/// `nitro.toml` and the save folder; none without a save folder.
pub(crate) fn config_and_dir<S: AssetSource>(data: &GameData<S>) -> Option<(NitroConfig, PathBuf)> {
    let (config, dir) = load_config(data);
    dir.map(|dir| (config, dir))
}

/// How the making ended, for the log.
fn log_outcome(
    outcome: std::thread::Result<Result<hd_generate::Report, GenerateError>>,
    pictures: usize,
    latest: &Progress,
    started: Instant,
) {
    let seconds = started.elapsed().as_secs_f32();
    match outcome {
        Ok(Ok(report)) if pictures > 0 || report.named > 0 => log::info!(
            "Nitro: {} HD pictures made in {seconds:.1} s ({} already made, {} pages named anew)",
            report.made,
            report.reused,
            report.named
        ),
        Ok(Ok(_)) => {}
        Ok(Err(GenerateError::Cancelled)) => log::info!(
            "Nitro: HD pictures stopped after {seconds:.1} s, {} of {} made; the rest next race",
            latest.done,
            latest.total
        ),
        Ok(Err(error)) => {
            log::warn!("Nitro: HD pictures not made, the game's textures are kept: {error}");
            if matches!(error, GenerateError::Upscaler(_)) {
                UPSCALER_UNUSABLE.store(true, Ordering::Relaxed);
            }
        }
        Err(_) => log::warn!("Nitro: the HD pictures' thread failed"),
    }
}

/// The upscaler of a plan with nothing to enlarge.
struct NoUpscaler;

impl hd_generate::Upscaler for NoUpscaler {
    fn describe(&self) -> String {
        "none".to_owned()
    }

    fn upscale(
        &self,
        _: &Path,
        _: &Path,
        _: &AtomicBool,
        _: &mut dyn FnMut(usize),
    ) -> Result<(), GenerateError> {
        Err(GenerateError::Upscaler("nothing to enlarge".to_owned()))
    }
}

/// The line shown while HD pictures are made.
fn progress_note(progress: &Progress) -> String {
    format!(
        "Textures HD  {} / {}  ({:.0} %)    Esc",
        progress.done,
        progress.total,
        progress.fraction * 100.0
    )
}

/// Draws `note` across the bottom of the screen, over what is there.
pub(crate) fn draw_note(d: &mut RaylibDrawHandle<'_>, note: &str) {
    let (width, height) = (d.get_screen_width(), d.get_screen_height());
    let size = (height / 24).max(12);
    let x = (width - d.measure_text(note, size)) / 2;
    let y = height - size * 3;
    d.draw_rectangle(0, y - size / 2, width, size * 2, Color::new(0, 0, 0, 170));
    d.draw_text(note, x, y, size, Color::WHITE);
}

/// [`hd_pack`] for a race: the track and the cars shown (humans', rivals'), the HD pictures
/// made on the loading screen (a black one without the menus).
// `run_race` holds them so, and has no line to spare.
#[expect(clippy::ref_option)]
pub(crate) fn race_hd_pack(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    data: &GameData<DirSource>,
    track: &Track,
    cars: &crate::race_render::Cars<'_, '_>,
    menus: &mut Option<&mut crate::menus::Menus>,
    loading: &Option<crate::menus::Loading>,
) -> HdPack {
    // The menus' generation gives way: the race makes what it lacks itself.
    crate::nitro_background::stop();
    let shown: Vec<&open_pod_formats::car::Car> =
        cars.humans.iter().chain(cars.rivals).copied().collect();
    let loading = loading.as_ref();
    hd_pack(data, track, &shown, &mut |progress| {
        generation_screen(rl, thread, menus.as_deref_mut(), loading, progress)
    })
}

/// While HD pictures are made: the loading screen (or a black one without the menus) with the
/// progress. False once the player presses Escape or closes the window.
pub(crate) fn generation_screen(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    menus: Option<&mut crate::menus::Menus>,
    loading: Option<&crate::menus::Loading>,
    progress: &Progress,
) -> bool {
    let note = progress_note(progress);
    if let (Some(menus), Some(loading)) = (menus, loading) {
        menus.draw_loading_note(rl, thread, loading, &note);
    } else {
        let mut d = rl.begin_drawing(thread);
        d.clear_background(Color::BLACK);
        draw_note(&mut d, &note);
    }
    !(rl.window_should_close() || rl.is_key_pressed(KeyboardKey::KEY_ESCAPE))
}

/// Whether the nitro's pad `button`, gone down on `pressed` pads, fires `player`'s: on a pad where
/// no driving action is bound to it: a button bound to drive stays the driving's (said in the log
/// at debug level, on each press). Of two `players` each has their own pad's, a pad nobody drives
/// with being player 1's; alone, player 1 has every pad's.
fn pad_fires(
    button: PadButton,
    pressed: &[Pad],
    bindings: &Bindings,
    player: Player,
    players: usize,
) -> bool {
    pressed.iter().any(|&pad| {
        let owner = bindings.player_of_pad(pad).unwrap_or(Player::One);
        if players > 1 && owner != player {
            return false;
        }
        let drives = crate::input::pad_button_drives(pad, button, bindings);
        if drives {
            log::debug!("Nitro: pad {pad} {button:?} drives: no nitro from it");
        }
        !drives
    })
}

/// Ticks a full gauge's blink lasts.
const BLINK_TICKS: u32 = 15;

/// A player's nitro, in a race for the players at the screen.
#[derive(Clone, Debug)]
pub(crate) struct PlayerNitro {
    boost: CatchUpBoost,
    /// Whose it is.
    player: Player,
    /// How many players race on this machine.
    players: usize,
    /// The key that fires it; players 3 and 4 have none.
    key: Option<Key>,
    /// The pad button that fires it too, on the player's pads that do not drive with it.
    pad_button: Option<PadButton>,
    /// The key or the pad button went down since the last tick.
    fire: bool,
    /// The flame and smoke at the exhaust while the nitro runs: visual only.
    exhaust: Emitter,
    particles: Particles,
    /// It ran on the last tick.
    boosting: bool,
    /// It started on the last tick: its rush is heard.
    fired: bool,
}

impl PlayerNitro {
    /// The players' nitros for a race, player 1's first: in a single race or a championship race
    /// for the players at the screen (not a test drive, Time Attack or a network race),
    /// with the nitro on in `nitro.toml`; none otherwise. `cars` are the players', set up and on
    /// the grid. All or none: a race with nitro has it for everyone at the screen.
    pub(crate) fn for_race(
        data: &GameData<DirSource>,
        setup: &RaceSetup,
        cars: &[Car],
    ) -> Vec<Self> {
        let race = setup.mode == RaceMode::Race
            && setup.kind == RunKind::Race
            && setup.network.is_none()
            && setup.players == Players::One;
        if !race {
            return Vec::new();
        }
        let tuning = load_config(data).0.boost;
        if !tuning.enabled {
            return Vec::new();
        }
        let nitros: Option<Vec<Self>> = (Player::ALL.into_iter().zip(cars))
            .map(|(player, car)| Self::new(&tuning, player, cars.len(), car))
            .collect();
        nitros.unwrap_or_default()
    }

    /// `player`'s nitro in `car`; none for a car without gears (logged).
    fn new(
        tuning: &open_pod_nitro::BoostTuning,
        player: Player,
        players: usize,
        car: &Car,
    ) -> Option<Self> {
        let key = match player {
            Player::One => Some(tuning.key),
            Player::Two => Some(tuning.key_player2),
            Player::Three | Player::Four => None,
        };
        let Some(top) = car.geared_top_speed() else {
            log::warn!("Nitro: the car has no gears; no nitro");
            return None;
        };
        let boost = CatchUpBoost::new(tuning, top, car.damage.mode);
        log::info!(
            "Nitro: player {}'s catch-up nitro on {} ({:.0} km/h geared top speed: full in {} ticks), from \
             {} % damage; {} s of +{:.0} % drive, +{} km/h/s push, {} km/h kick",
            player.index() + 1,
            (key.map(|key| key.to_string()).into_iter())
                .chain(tuning.pad_button.map(|button| format!("pad {button:?}")))
                .collect::<Vec<_>>()
                .join(" and "),
            top * 3.6,
            boost.ticks_to_full(),
            tuning.damage_threshold,
            tuning.boost_seconds,
            tuning.torque_gain * 100.0,
            tuning.thrust_kmh_per_s,
            tuning.kick_kmh
        );
        Some(Self {
            boost,
            player,
            players,
            key,
            pad_button: tuning.pad_button,
            fire: false,
            exhaust: Emitter::nitro(),
            particles: Particles::new(),
            boosting: false,
            fired: false,
        })
    }

    /// The pad button that fires it.
    pub(crate) fn pad_button(&self) -> Option<PadButton> {
        self.pad_button
    }

    /// Reads the nitro key and pad button this frame (`pads` polled); a press waits for the next
    /// tick. A pad whose nitro button drives (`bindings`) keeps it for driving.
    pub(crate) fn poll(&mut self, rl: &RaylibHandle, pads: &Pads, bindings: &Bindings) {
        let key =
            (self.key).and_then(|key| raylib::core::input::key_from_i32(i32::from(key.code())));
        if key.is_some_and(|key| rl.is_key_pressed(key)) {
            self.fire = true;
        }
        if let Some(button) = self.pad_button
            && pad_fires(
                button,
                &pads.pads_pressed(button),
                bindings,
                self.player,
                self.players,
            )
        {
            log::info!(
                "Nitro: player {}'s pad {button:?} pressed",
                self.player.index() + 1
            );
            self.fire = true;
        }
    }

    /// Before the player's car's tick: the nitro's tick, its drive share into the car. Nothing charges
    /// or fires before the start. While it runs, the exhaust throws flame and smoke; the
    /// particles move on every tick, so they clear once it stops.
    pub(crate) fn step(&mut self, car: &mut Car, started: bool) {
        let fire = std::mem::take(&mut self.fire);
        let push = if started {
            self.boost.step(fire, &car.damage)
        } else {
            Push::default()
        };
        push.apply(car);
        self.fired = push.boosting() && !self.boosting;
        self.boosting = push.boosting();
        if push.boosting() {
            let (at, blow) = exhaust(car);
            self.exhaust.emit(&mut self.particles, at, blow);
        } else {
            self.exhaust.pause();
        }
        self.particles.step();
    }

    /// The nitro started on the last tick: the moment its rush is heard.
    pub(crate) fn fired(&self) -> bool {
        self.fired
    }

    /// The flame and smoke to draw, in renderer space, `blend` of the way between the last two
    /// ticks as the cars are drawn. They were thrown before the last tick and moved with it, a
    /// tick ahead of the car drawn at `blend`, hence the step back.
    pub(crate) fn sprites(&self, blend: f32) -> impl Iterator<Item = ParticleSprite> + '_ {
        self.particles
            .sprites(blend - 1.0)
            .map(|sprite| ParticleSprite {
                center: from_pod_f32(sprite.pos),
                size: sprite.size,
                rgba: sprite.rgba,
                additive: sprite.blend == Blend::Additive,
            })
    }

    /// The gauge's state with the car's damage.
    pub(crate) fn gauge(&self, car: &Car) -> Gauge {
        self.boost.gauge(&car.damage)
    }

    /// Draws the gauge beside the player's damage outline, while the outline shows; `ticks`, the
    /// race's, time the full gauge's blink.
    pub(crate) fn draw(
        &self,
        d: &mut impl RaylibDraw,
        viewport: Viewport,
        hud: &Hud,
        race: &RaceState,
        car: &Car,
        ticks: u32,
    ) {
        let Some(place) = hud.damage_place(race) else {
            return;
        };
        let (x0, y0, scale) =
            open_pod_render::layout_placement(viewport, hud.seat(), place.anchor, place.edge);
        let outline = Rect {
            x: place.x as f32,
            y: (place.y - place.height) as f32,
            width: place.width as f32,
            height: place.height as f32,
        };
        let blink = (ticks / BLINK_TICKS) % 2 == 1;
        let draw = gauge_draw(outline, self.gauge(car), blink);
        for (rect, [r, g, b, a]) in [(draw.frame, draw.frame_color), (draw.fill, draw.fill_color)] {
            if rect.height <= 0.0 {
                continue;
            }
            let screen = Rectangle::new(
                x0 + rect.x * scale,
                y0 + rect.y * scale,
                rect.width * scale,
                rect.height * scale,
            );
            d.draw_rectangle_rec(screen, Color::new(r, g, b, a));
        }
    }
}

#[cfg(test)]
mod tests {
    use open_pod_input::{Action, Source};

    use super::*;

    const PAD: Pad = Pad {
        uuid: [7; 16],
        number: 1,
    };
    const OTHER: Pad = Pad {
        uuid: [7; 16],
        number: 2,
    };

    /// Alone, the nitro's pad button fires from any pad, except one that drives with that button.
    #[test]
    fn a_pad_button_fires_unless_it_drives() {
        let alone =
            |button, pads: &[Pad], bindings: &_| pad_fires(button, pads, bindings, Player::One, 1);
        let free = Bindings::default();
        assert!(alone(PadButton::B, &[PAD], &free));
        assert!(!alone(PadButton::B, &[], &free));

        let mut driving = Bindings::default();
        driving.bind(
            Player::One,
            Action::GearUp,
            Source::PadButton {
                pad: PAD,
                button: PadButton::B,
            },
        );
        assert!(!alone(PadButton::B, &[PAD], &driving));
        assert!(alone(PadButton::B, &[PAD, OTHER], &driving));
        assert!(alone(PadButton::Y, &[PAD], &driving));
    }

    /// On a split screen each player has their own pad's button; a pad nobody drives with is
    /// player 1's.
    #[test]
    fn two_players_fire_from_their_own_pads() {
        let mut bindings = Bindings::default();
        bindings.bind(
            Player::One,
            Action::Accelerate,
            Source::PadButton {
                pad: PAD,
                button: PadButton::RightTrigger,
            },
        );
        bindings.bind(
            Player::Two,
            Action::Accelerate,
            Source::PadButton {
                pad: OTHER,
                button: PadButton::RightTrigger,
            },
        );
        let fires = |pad, player| pad_fires(PadButton::B, &[pad], &bindings, player, 2);
        assert!(fires(PAD, Player::One) && !fires(PAD, Player::Two));
        assert!(fires(OTHER, Player::Two) && !fires(OTHER, Player::One));

        let free = Bindings::default();
        assert!(pad_fires(PadButton::B, &[OTHER], &free, Player::One, 2));
        assert!(!pad_fires(PadButton::B, &[OTHER], &free, Player::Two, 2));
    }
}
