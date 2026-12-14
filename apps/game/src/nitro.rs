// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro in the game: the catch-up nitro of solo single races (`open-pod-nitro`), its
//! key and its gauge beside the HUD's damage outline. The race keeps it in
//! [`Session::nitro`](crate::session::Session); without it a race is open-pod's. Also the HD
//! texture pack of `nitro.toml`'s `[textures]`, for every race ([`hd_pack`]): the track's and
//! the cars' pictures. And the look of the game's fonts, `nitro.toml`'s `[fonts]`
//! ([`glyph_pages`]). And the interface's HD pictures of `[interface]`: the menus' pictures
//! ([`hd_pictures`]) and the fonts' pages, the HUD's cockpit among them ([`glyph_pages`]).

use std::path::{Path, PathBuf};

use open_pod_data::{AssetSource, DirSource, GameData};
use open_pod_formats::hud::FontFile;
use open_pod_formats::track::Track;
use open_pod_hud::{Hud, Players, RaceState};
use open_pod_input::Key;
use open_pod_mesh::TextureAtlas;
use open_pod_mesh::coords::from_pod_f32;
use open_pod_nitro::{
    Blend, CatchUpBoost, Emitter, Gauge, NitroConfig, Particles, Rect, TexturePack, exhaust,
    gauge_draw,
};
use open_pod_physics::{Car, RunKind};
use open_pod_render::{
    GlyphPages, HdPictures, HdTextures, HdTrack, ParticleSprite, ReliefLook, Viewport,
};
use raylib::prelude::*;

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

/// The glyph pages of a font file: the interface pack's (`[interface]`), in `nitro.toml`'s
/// look (`[fonts]`); none for the game's (the default). Pages that cannot be made keep the
/// game's (logged).
pub(crate) fn glyph_pages<S: AssetSource>(data: &GameData<S>, file: &FontFile) -> GlyphPages {
    let (config, dir) = load_config(data);
    let mut base = open_pod_nitro::fonts::Pages::new();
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
        base = pages;
    }
    let (pages, notes) = open_pod_nitro::font_pages_on(file, &config.fonts, base);
    for note in notes {
        log::warn!("Nitro: fonts: {note}");
    }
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

/// `nitro.toml`'s texture pack for a race: the track's HD pictures, and the pack for the cars'.
#[derive(Debug, Default)]
pub(crate) struct HdPack {
    /// The track's atlases.
    pub(crate) track: HdTrack,
    /// The pack, if one loaded.
    pack: Option<TexturePack>,
}

impl HdPack {
    /// The HD pictures of the car whose texture chapter is `chapter`, for its scene's `atlas`
    /// (which may hold a chrome page after the car's); none if the pack has none.
    pub(crate) fn car(&self, chapter: &str, atlas: &TextureAtlas) -> Option<HdTextures> {
        let pack = self.pack.as_ref()?;
        match pack.hd_atlas(chapter, atlas) {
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

/// How `nitro.toml` wants the relief maps shown.
fn relief_look(settings: &open_pod_nitro::TextureSettings) -> ReliefLook {
    ReliefLook {
        relief: settings.relief,
        parallax: settings.parallax,
        cavity: settings.cavity,
        shine: settings.shine,
    }
}

/// `nitro.toml`'s texture pack, with the HD pictures for `track`'s atlases; none without a
/// pack, or when it cannot be read (logged: the race keeps the game's textures).
pub(crate) fn hd_pack(data: &GameData<DirSource>, track: &Track) -> HdPack {
    let (config, dir) = load_config(data);
    let mut hd = HdPack {
        track: HdTrack {
            atlases: Vec::new(),
            relief: relief_look(&config.textures),
        },
        pack: None,
    };
    let Some(pack_dir) = dir.and_then(|dir| config.textures.pack_dir(&dir)) else {
        return hd;
    };
    let pack = match TexturePack::load(&pack_dir) {
        Ok(pack) => pack,
        Err(error) => {
            log::warn!(
                "Nitro: texture pack {} unusable: {error}",
                pack_dir.display()
            );
            return hd;
        }
    };
    let atlases = open_pod_nitro::track_hd_atlases(&pack, track);
    hd.pack = Some(pack);
    match atlases {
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
        Err(error) => log::warn!(
            "Nitro: texture pack {}: track unusable: {error}",
            pack_dir.display()
        ),
    }
    hd
}

/// Ticks a full gauge's blink lasts.
const BLINK_TICKS: u32 = 15;

/// Player 1's nitro in a solo single race.
#[derive(Clone, Debug)]
pub(crate) struct SoloNitro {
    boost: CatchUpBoost,
    /// The key that fires it.
    key: Key,
    /// The key went down since the last tick.
    fire: bool,
    /// The flame and smoke at the exhaust while the nitro runs: visual only.
    exhaust: Emitter,
    particles: Particles,
}

impl SoloNitro {
    /// The nitro for a race, if the race is one: a single race (not a test drive, Time Attack,
    /// championship, network or split screen race), with the nitro on in `nitro.toml`. `car` is
    /// player 1's, set up and on the grid.
    pub(crate) fn for_race(
        data: &GameData<DirSource>,
        setup: &RaceSetup,
        views: usize,
        car: &Car,
    ) -> Option<Self> {
        let solo = setup.mode == RaceMode::Race
            && setup.kind == RunKind::Race
            && setup.championship.is_none()
            && setup.network.is_none()
            && setup.second.is_none()
            && setup.players == Players::One
            && views == 1;
        if !solo {
            return None;
        }
        let tuning = load_config(data).0.boost;
        if !tuning.enabled {
            return None;
        }
        let Some(top) = car.geared_top_speed() else {
            log::warn!("Nitro: the car has no gears; no nitro");
            return None;
        };
        let boost = CatchUpBoost::new(&tuning, top, car.damage.mode);
        log::info!(
            "Nitro: catch-up nitro on {} ({:.0} km/h geared top speed: full in {} ticks), from \
             {} % damage",
            tuning.key,
            top * 3.6,
            boost.ticks_to_full(),
            tuning.damage_threshold
        );
        Some(Self {
            boost,
            key: tuning.key,
            fire: false,
            exhaust: Emitter::nitro(),
            particles: Particles::new(),
        })
    }

    /// Reads the nitro key this frame; a press waits for the next tick.
    pub(crate) fn poll(&mut self, rl: &RaylibHandle) {
        let key = raylib::core::input::key_from_i32(i32::from(self.key.code()));
        if key.is_some_and(|key| rl.is_key_pressed(key)) {
            self.fire = true;
        }
    }

    /// Before player 1's tick: the nitro's tick, its drive share into the car. Nothing charges
    /// or fires before the start. While it runs, the exhaust throws flame and smoke; the
    /// particles move on every tick, so they clear once it stops.
    pub(crate) fn step(&mut self, car: &mut Car, started: bool) {
        let fire = std::mem::take(&mut self.fire);
        car.drive_boost = if started {
            self.boost.step(fire, &car.damage)
        } else {
            open_pod_math::Fixed::ZERO
        };
        if car.drive_boost > open_pod_math::Fixed::ZERO {
            let (at, blow) = exhaust(car);
            self.exhaust.emit(&mut self.particles, at, blow);
        } else {
            self.exhaust.pause();
        }
        self.particles.step();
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

    /// Draws the gauge beside player 1's damage outline, while the outline shows; `ticks`, the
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
