// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro in the game: sparks and debris where the cars hit walls and each other
//! (`open-pod-nitro::impacts`, `docs/nitro/impacts.md`), in every race, split screen and
//! network races included: they are only drawn, never read by the simulation. The race keeps
//! them in [`Session::impacts`](crate::session::Session); `nitro.toml`'s `[impacts]` turns them
//! off.

use open_pod_data::{AssetSource, GameData};
use open_pod_mesh::coords::from_pod_f32;
use open_pod_nitro::{Blend, Impact, ImpactSettings, Impacts};
use open_pod_physics::{Car, car_touch};
use open_pod_render::ParticleSprite;

/// A car-to-car contact's key, apart from the walls' (a car's index and its part's).
const PAIR: u64 = 1 << 40;

/// The race's sparks and debris.
#[derive(Clone, Debug)]
pub(crate) struct RaceImpacts {
    impacts: Impacts,
    /// This tick's car-to-car contacts, taken before the collisions push the cars apart.
    cars: Vec<(u64, Impact)>,
    /// This tick's contacts for the sounds: one grind a car on the walls, one a pair.
    heard: Vec<(u64, Impact)>,
    /// The most particles alive at once, for the log.
    peak: usize,
    /// Contacts thrown so far: walls, between cars.
    counts: (u32, u32),
    /// Ticks run, for the log.
    ticks: u32,
}

impl RaceImpacts {
    /// The race's, unless `nitro.toml` turns them off.
    pub(crate) fn for_race<S: AssetSource>(data: &GameData<S>) -> Option<Self> {
        let settings = crate::nitro::nitro_config(data).impacts;
        Self::with(&settings)
    }

    fn with(settings: &ImpactSettings) -> Option<Self> {
        if !settings.enabled {
            log::info!("Nitro: impacts off");
            return None;
        }
        log::info!(
            "Nitro: impacts on, {:?} sparks at intensity {}",
            settings.style,
            settings.intensity
        );
        Some(Self {
            impacts: Impacts::new(settings),
            cars: Vec::new(),
            heard: Vec::new(),
            peak: 0,
            counts: (0, 0),
            ticks: 0,
        })
    }

    /// Before the collisions: where the cars touch, every pair once as the collisions take them.
    pub(crate) fn note_car_touches(&mut self, cars: &[Car]) {
        self.cars.clear();
        for (i, a) in cars.iter().enumerate() {
            for (j, b) in cars.iter().enumerate().skip(i + 1) {
                if let Some(touch) = car_touch(a, b) {
                    let key = PAIR | (i as u64) << 16 | j as u64;
                    self.cars.push((key, Impact::of(&touch, true)));
                }
            }
        }
    }

    /// After the race's tick: the particles move, and this tick's contacts throw theirs. A tick
    /// run again (a network race's rollback) throws nothing and moves nothing: its first run
    /// did.
    pub(crate) fn step(&mut self, cars: &[Car], first_run: bool) {
        let pairs = std::mem::take(&mut self.cars);
        self.heard.clear();
        if !first_run {
            return;
        }
        self.ticks += 1;
        let walls = cars.iter().enumerate().flat_map(|(i, car)| {
            (car.wall_touches()).map(move |(part, touch)| {
                ((i as u64) << 8 | part as u64, Impact::of(&touch, false))
            })
        });
        let walls: Vec<_> = walls.collect();
        for (key, impact) in walls.iter().chain(&pairs) {
            log::debug!(
                "Nitro: tick {}, contact {key:#x}: {:.1} m/s in, {:.1} m/s along, normal {:.2?}, \
                 at {:.2?}, {} particles",
                self.ticks,
                impact.approach,
                impact.slide_speed(),
                impact.normal,
                impact.at,
                self.impacts.particles().len()
            );
        }
        self.heard
            .extend(walls.iter().map(|&(key, impact)| (key >> 8, impact)));
        self.heard.extend(&pairs);
        self.counts.0 += walls.len() as u32;
        self.counts.1 += pairs.len() as u32;
        self.impacts.step(walls.into_iter().chain(pairs));
        self.peak = self.peak.max(self.impacts.particles().len());
    }

    /// This tick's contacts, keyed for the sounds (`crate::nitro_sounds`): a car's walls
    /// together, each pair of cars apart. Empty on a tick run again.
    pub(crate) fn heard(&self) -> &[(u64, Impact)] {
        &self.heard
    }

    /// The sparks and debris to draw, in renderer space, `blend` of the way between the last two
    /// ticks as the cars are drawn: they moved with the last tick, hence a tick back.
    pub(crate) fn sprites(&self, blend: f32) -> impl Iterator<Item = ParticleSprite> + '_ {
        self.impacts
            .particles()
            .sprites(blend - 1.0)
            .map(|sprite| ParticleSprite {
                center: from_pod_f32(sprite.pos),
                size: sprite.size,
                rgba: sprite.rgba,
                additive: sprite.blend == Blend::Additive,
            })
    }
}

/// A spark or debris seen from the hood camera at `eye`: they fly right past it, and a burst
/// against the lens would blind the player, so it fades out as it comes near.
pub(crate) fn faded_near(sprite: ParticleSprite, eye: glam::Vec3) -> ParticleSprite {
    /// Units from the eye where a sprite is gone, and from where it is whole.
    const GONE: f32 = 1.5;
    const WHOLE: f32 = 6.0;
    let share = ((sprite.center.distance(eye) - GONE) / (WHOLE - GONE)).clamp(0.0, 1.0);
    let [red, green, blue, alpha] = sprite.rgba;
    let alpha = (f32::from(alpha) * share * share) as u8;
    ParticleSprite {
        rgba: [red, green, blue, alpha],
        ..sprite
    }
}

impl Drop for RaceImpacts {
    /// What the race threw, for tuning.
    fn drop(&mut self) {
        log::info!(
            "Nitro: impacts: {} wall and {} car contact ticks, longest scrape {} ticks, at most \
             {} particles",
            self.counts.0,
            self.counts.1,
            self.impacts.longest_scrape(),
            self.peak
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_in_nitro_toml_means_none() {
        let off = ImpactSettings {
            enabled: false,
            ..ImpactSettings::default()
        };
        assert!(RaceImpacts::with(&off).is_none());
        assert!(RaceImpacts::with(&ImpactSettings::default()).is_some());
    }

    /// From the hood, a spark against the lens is gone, a far one whole.
    #[test]
    fn sparks_fade_near_the_hood_camera() {
        let at = |x: f32| ParticleSprite {
            center: glam::Vec3::new(x, 0.0, 0.0),
            size: 0.1,
            rgba: [255, 200, 100, 200],
            additive: true,
        };
        let alpha = |x: f32| faded_near(at(x), glam::Vec3::ZERO).rgba[3];
        assert_eq!((alpha(1.0), alpha(6.0), alpha(50.0)), (0, 200, 200));
        assert!(alpha(3.0) > 0 && alpha(3.0) < alpha(5.0));
    }
}
