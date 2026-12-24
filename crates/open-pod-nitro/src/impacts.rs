// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro's sparks and debris where cars hit walls and each other (`ROADMAP-NITRO.md`
//! §3, `docs/nitro/impacts.md`), on the shared [`crate::particles`] engine.
//!
//! The physics hands its contacts as [`open_pod_physics::Touch`]: where, along which normal, how
//! fast the car closes on the obstacle and how fast it slides along it. Each tick:
//!
//! - a **hit** (a closing speed) throws a burst of sparks off the obstacle, along the slide, as
//!   many and as fast as the hit is hard; a hard hit adds debris and a puff of dust;
//! - a **scrape** (a slide along the obstacle) throws a stream of sparks for as long as it lasts,
//!   trailing behind the contact.
//!
//! Visual only, like every particle: nothing here is read by the simulation.

use open_pod_physics::{TICK_DT, Touch};
use serde::{Deserialize, Serialize};

use crate::particles::{Blend, Bounce, Particles, Recipe};

/// Closing speeds below this, m/s, throw nothing: the cars brush walls all the time.
pub const HIT_FROM: f32 = 1.5;
/// Sparks per m/s of closing speed past [`HIT_FROM`].
const SPARKS_PER_MS: f32 = 6.0;
/// Most sparks a hit throws, at intensity 1.
const MOST_SPARKS: f32 = 140.0;
/// Closing speeds from which a hit is hard and throws debris, m/s (about 30 km/h).
pub const HARD_FROM: f32 = 8.0;
/// Debris per m/s past [`HARD_FROM`].
const DEBRIS_PER_MS: f32 = 2.5;
/// Most debris a hit throws, at intensity 1.
const MOST_DEBRIS: f32 = 35.0;
/// The fastest a hit throws, times the recipe's speed.
const MOST_SPEED_SCALE: f32 = 2.5;
/// Slides below this, m/s, throw no stream (about 15 km/h).
pub const SCRAPE_FROM: f32 = 4.0;
/// Stream sparks per tick per m/s of slide.
const STREAM_PER_MS: f32 = 0.3;
/// Most stream sparks per tick, at intensity 1.
const MOST_STREAM: f32 = 18.0;
/// A scrape goes on through gaps this long, ticks: a part pushed out of a wall is often clear
/// of it for a tick before it touches again.
pub const SCRAPE_GAP: u32 = 6;
/// Up, POD axes.
const UP: [f32; 3] = [0.0, 0.0, 1.0];

/// How the sparks look: the variants shown to Guillaume (`docs/nitro/impacts.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImpactStyle {
    /// A: many short, bright sparks.
    Short,
    /// B: fewer, longer sparks drawn as streaks: the default since 24 December 2026.
    #[default]
    Trails,
    /// C, the first default (16 December 2026): sparks, glowing metal shards that fall and
    /// bounce, and a flash on hard hits.
    Shards,
}

/// `[impacts]` in `nitro.toml`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ImpactSettings {
    /// Sparks and debris on hits and scrapes, in every race. Off: open-pod's look.
    pub enabled: bool,
    /// How many particles, 0 to 4: 1 the intended amount.
    pub intensity: f32,
    /// How the sparks look.
    pub style: ImpactStyle,
}

impl Default for ImpactSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            intensity: 4.0,
            style: ImpactStyle::default(),
        }
    }
}

impl ImpactSettings {
    /// The values brought into their ranges, with what was changed, for the log.
    #[must_use]
    pub fn checked(mut self) -> (Self, Vec<String>) {
        let mut notes = Vec::new();
        if !(self.intensity.is_finite() && (0.0..=4.0).contains(&self.intensity)) {
            notes.push(format!("intensity {} not in [0, 4]", self.intensity));
            self.intensity = Self::default().intensity;
        }
        (self, notes)
    }
}

/// A contact in particle terms: `f32`, POD axes, speeds in m/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    /// Where.
    pub at: [f32; 3],
    /// Unit normal from the obstacle towards the car.
    pub normal: [f32; 3],
    /// Closing speed, m/s.
    pub approach: f32,
    /// The slide along the obstacle, m/s.
    pub slide: [f32; 3],
    /// The contact point's own velocity, m/s.
    pub velocity: [f32; 3],
    /// Between two cars: the sparks fly off both.
    pub between_cars: bool,
}

impl Impact {
    /// A physics contact.
    #[must_use]
    pub fn of(touch: &Touch, between_cars: bool) -> Self {
        Self {
            at: touch.point.to_f32_array(),
            normal: touch.normal.to_f32_array(),
            approach: touch.approach.to_f32(),
            slide: touch.slide.to_f32_array(),
            velocity: touch.velocity.to_f32_array(),
            between_cars,
        }
    }

    /// How fast it slides, m/s.
    #[must_use]
    pub fn slide_speed(&self) -> f32 {
        length(self.slide)
    }
}

/// How many particles a contact throws this tick, before the stream's carry.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Amounts {
    /// The hit's burst of sparks.
    pub sparks: f32,
    /// The hit's debris (and dust).
    pub debris: f32,
    /// The scrape's sparks this tick.
    pub stream: f32,
    /// How much faster than the recipe the hit throws.
    pub speed_scale: f32,
}

/// What a contact throws at `intensity`: nothing for a brush, more and faster the harder the
/// hit, a stream as fast as the slide.
#[must_use]
pub fn amounts(approach: f32, slide: f32, intensity: f32) -> Amounts {
    let past = |speed: f32, from: f32, per: f32, most: f32| {
        ((speed - from).max(0.0) * per).min(most) * intensity
    };
    let stream = if slide >= SCRAPE_FROM {
        (slide * STREAM_PER_MS).min(MOST_STREAM) * intensity
    } else {
        0.0
    };
    Amounts {
        sparks: past(approach, HIT_FROM, SPARKS_PER_MS, MOST_SPARKS),
        debris: past(approach, HARD_FROM, DEBRIS_PER_MS, MOST_DEBRIS),
        stream,
        speed_scale: (0.6 + approach / 18.0).clamp(0.6, MOST_SPEED_SCALE),
    }
}

/// A style's recipes.
#[derive(Clone, Copy, Debug)]
struct Look {
    /// The hit's and the stream's sparks.
    spark: Recipe,
    /// Thrown with the sparks, this share of their number (the glowing shards).
    extra: Option<(Recipe, f32)>,
    /// The hard hit's debris.
    debris: Recipe,
    /// The hard hit's dust.
    dust: Recipe,
    /// The hard hit's flash at the contact, if any.
    flash: Option<Recipe>,
}

/// Gravity, units per tick per tick.
const GRAVITY: f32 = -9.81 * (1.0 / 60.0) * (1.0 / 60.0);

const SPARK_SHORT: Recipe = Recipe {
    per_tick: 0.0,
    life: (10, 20),
    speed: (0.08, 0.22),
    spread: 0.9,
    inherit: 0.7,
    drag: 0.9,
    lift: GRAVITY,
    size: (0.5, 0.12),
    color: ([255, 250, 215], [255, 130, 30]),
    opacity: 1.0,
    blend: Blend::Additive,
    streak: 0.0,
    bounce: None,
};

const SPARK_TRAIL: Recipe = Recipe {
    per_tick: 0.0,
    life: (16, 28),
    speed: (0.1, 0.26),
    spread: 0.8,
    inherit: 0.75,
    drag: 0.94,
    lift: GRAVITY * 1.5,
    size: (0.32, 0.1),
    color: ([255, 245, 200], [255, 110, 20]),
    opacity: 1.0,
    blend: Blend::Additive,
    streak: 3.0,
    bounce: None,
};

const SPARK_MIXED: Recipe = Recipe {
    life: (14, 26),
    size: (0.6, 0.14),
    streak: 1.5,
    ..SPARK_SHORT
};

/// Glowing metal shards: slower, heavier, longer lived, bouncing on the road as they cool.
const SHARD: Recipe = Recipe {
    per_tick: 0.0,
    life: (60, 95),
    speed: (0.06, 0.18),
    spread: 1.0,
    inherit: 0.7,
    drag: 0.97,
    lift: GRAVITY * 2.0,
    size: (0.5, 0.25),
    color: ([255, 215, 110], [170, 35, 0]),
    opacity: 1.0,
    blend: Blend::Additive,
    streak: 0.0,
    bounce: Some(Bounce {
        below: 0.4,
        keep: 0.5,
    }),
};

/// A flash of white-orange light where a hard hit lands, gone in a few ticks.
const FLASH: Recipe = Recipe {
    per_tick: 0.0,
    life: (6, 9),
    speed: (0.0, 0.02),
    spread: 1.5,
    inherit: 1.0,
    drag: 0.8,
    lift: 0.0,
    size: (3.0, 1.2),
    color: ([255, 240, 200], [255, 120, 30]),
    opacity: 0.9,
    blend: Blend::Additive,
    streak: 0.0,
    bounce: None,
};

/// Bits of body: thrown up, falling, bouncing.
const DEBRIS: Recipe = Recipe {
    per_tick: 0.0,
    life: (40, 60),
    speed: (0.04, 0.12),
    spread: 1.1,
    inherit: 0.6,
    drag: 0.98,
    lift: GRAVITY * 2.0,
    size: (0.35, 0.25),
    color: ([170, 160, 150], [95, 90, 85]),
    opacity: 0.95,
    blend: Blend::Alpha,
    streak: 0.0,
    bounce: Some(Bounce {
        below: 0.4,
        keep: 0.4,
    }),
};

/// A puff of grey dust at a hard hit.
const DUST: Recipe = Recipe {
    per_tick: 0.0,
    life: (25, 40),
    speed: (0.01, 0.04),
    spread: 1.4,
    inherit: 0.4,
    drag: 0.93,
    lift: 0.001,
    size: (0.6, 2.4),
    color: ([160, 155, 145], [125, 122, 115]),
    opacity: 0.5,
    blend: Blend::Alpha,
    streak: 0.0,
    bounce: None,
};

impl ImpactStyle {
    fn look(self) -> Look {
        match self {
            Self::Short => Look {
                spark: SPARK_SHORT,
                extra: None,
                debris: DEBRIS,
                dust: DUST,
                flash: None,
            },
            Self::Trails => Look {
                spark: SPARK_TRAIL,
                extra: None,
                debris: DEBRIS,
                dust: DUST,
                flash: None,
            },
            Self::Shards => Look {
                spark: SPARK_MIXED,
                extra: Some((SHARD, 0.6)),
                debris: DEBRIS,
                dust: DUST,
                flash: Some(FLASH),
            },
        }
    }
}

/// A contact that goes on: its stream's carried fraction, how long it has lasted.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scrape {
    key: u64,
    /// Ticks since it began.
    ticks: u32,
    /// Ticks since it last touched.
    since: u32,
    carry: f32,
}

/// The sparks and debris of a race: every car's contacts, every tick.
#[derive(Clone, Debug)]
pub struct Impacts {
    particles: Particles,
    look: Look,
    intensity: f32,
    scrapes: Vec<Scrape>,
    /// The longest scrape so far, ticks.
    longest: u32,
}

impl Impacts {
    /// Impacts with these settings (enabled or not: the caller decides).
    #[must_use]
    pub fn new(settings: &ImpactSettings) -> Self {
        Self {
            particles: Particles::new(),
            look: settings.style.look(),
            intensity: settings.intensity,
            scrapes: Vec::new(),
            longest: 0,
        }
    }

    /// The live particles.
    #[must_use]
    pub fn particles(&self) -> &Particles {
        &self.particles
    }

    /// The longest scrape seen, ticks (gaps of up to [`SCRAPE_GAP`] ticks included).
    #[must_use]
    pub fn longest_scrape(&self) -> u32 {
        self.longest
    }

    /// One tick: the particles move, then each of this tick's contacts throws, `key` telling
    /// which contact goes on from the last ticks (a car and its part, a pair of cars).
    pub fn step(&mut self, contacts: impl IntoIterator<Item = (u64, Impact)>) {
        self.particles.step();
        for scrape in &mut self.scrapes {
            scrape.since += 1;
        }
        for (key, impact) in contacts {
            self.throw(key, &impact);
        }
        for scrape in &mut self.scrapes {
            if scrape.since == 0 {
                scrape.ticks += 1;
                self.longest = self.longest.max(scrape.ticks);
            }
        }
        self.scrapes.retain(|s| s.since <= SCRAPE_GAP);
    }

    /// A contact's sparks, debris and stream.
    fn throw(&mut self, key: u64, impact: &Impact) {
        let slide = impact.slide_speed();
        let amounts = amounts(impact.approach, slide, self.intensity);
        let index = if let Some(i) = self.scrapes.iter().position(|s| s.key == key) {
            i
        } else {
            self.scrapes.push(Scrape {
                key,
                ticks: 0,
                since: 0,
                carry: 0.0,
            });
            self.scrapes.len() - 1
        };
        let scrape = &mut self.scrapes[index];
        scrape.since = 0;
        scrape.carry += amounts.stream;
        let stream = scrape.carry.floor();
        scrape.carry -= stream;

        let along = normalize_or_zero(impact.slide);
        // Against a wall, the contact moves along it: what the car had into the wall stays there.
        let mut velocity = impact.velocity.map(|v| v * TICK_DT.to_f32());
        if !impact.between_cars {
            let into = dot(velocity, impact.normal);
            velocity = std::array::from_fn(|i| velocity[i] - impact.normal[i] * into);
        }
        // Between cars, half the throws go off each car.
        let sides: &[f32] = if impact.between_cars {
            &[1.0, -1.0]
        } else {
            &[1.0]
        };
        let share = 1.0 / sides.len() as f32;
        let look = self.look;
        for &side in sides {
            let normal = impact.normal.map(|c| c * side);
            // A hit throws off the obstacle, forward along the slide, a little up.
            let hit_axis = combine(&[(normal, 1.0), (along, 0.4), (UP, 0.8)]);
            // A scrape's sparks stay low along the obstacle and trail behind the contact.
            let stream_axis = combine(&[(normal, 0.6), (UP, 1.0), (along, -0.4)]);
            let sparks = (amounts.sparks * share).round() as usize;
            let stream = (stream * share).ceil() as usize;
            let first = self.particles.len();
            let p = &mut self.particles;
            p.burst_scaled(
                &look.spark,
                sparks,
                impact.at,
                hit_axis,
                velocity,
                amounts.speed_scale,
            );
            p.burst(&look.spark, stream, impact.at, stream_axis, velocity);
            if let Some((extra, ratio)) = look.extra {
                let count = ((sparks + stream) as f32 * ratio).round() as usize;
                p.burst_scaled(
                    &extra,
                    count,
                    impact.at,
                    hit_axis,
                    velocity,
                    amounts.speed_scale,
                );
            }
            let debris = (amounts.debris * share).round() as usize;
            if debris > 0 {
                let up_axis = combine(&[(normal, 0.8), (UP, 1.0)]);
                p.burst_scaled(
                    &look.debris,
                    debris,
                    impact.at,
                    up_axis,
                    velocity,
                    amounts.speed_scale,
                );
                p.burst(&look.dust, debris.div_ceil(3), impact.at, up_axis, velocity);
                // One flash, two or three when the hit is very hard.
                if let Some(flash) = &look.flash {
                    let flashes = 1 + (impact.approach / 25.0) as usize;
                    p.burst(flash, flashes.min(3), impact.at, up_axis, velocity);
                }
            }
            // Nothing flies into the obstacle (the other car's side is the other throw's).
            p.reflect_since(first, normal, velocity);
        }
    }

    /// Takes every particle and scrape away.
    pub fn clear(&mut self) {
        self.particles.clear();
        self.scrapes.clear();
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn length(v: [f32; 3]) -> f32 {
    dot(v, v).sqrt()
}

fn normalize_or_zero(v: [f32; 3]) -> [f32; 3] {
    let l = length(v);
    if l > f32::EPSILON {
        v.map(|c| c / l)
    } else {
        [0.0; 3]
    }
}

/// The weighted sum of unit vectors.
fn combine(parts: &[([f32; 3], f32)]) -> [f32; 3] {
    std::array::from_fn(|i| parts.iter().map(|(v, w)| v[i] * w).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(approach: f32, slide: f32) -> Impact {
        Impact {
            at: [0.0, 0.0, 1.0],
            normal: [0.0, 1.0, 0.0],
            approach,
            slide: [slide, 0.0, 0.0],
            velocity: [slide, -approach, 0.0],
            between_cars: false,
        }
    }

    #[test]
    fn a_brush_throws_nothing() {
        let a = amounts(HIT_FROM * 0.5, SCRAPE_FROM * 0.5, 1.0);
        assert_eq!((a.sparks, a.debris, a.stream), (0.0, 0.0, 0.0));
        let mut impacts = Impacts::new(&ImpactSettings::default());
        impacts.step([(0, wall(1.0, 2.0))]);
        assert!(impacts.particles().is_empty());
    }

    #[test]
    fn harder_hits_throw_more_faster_and_debris() {
        let soft = amounts(4.0, 0.0, 1.0);
        let hard = amounts(15.0, 0.0, 1.0);
        assert!(hard.sparks > soft.sparks && soft.sparks > 0.0);
        assert!(hard.speed_scale > soft.speed_scale);
        assert_eq!(soft.debris, 0.0);
        assert!(hard.debris > 0.0);
        // Capped, however hard.
        let huge = amounts(500.0, 0.0, 1.0);
        assert_eq!((huge.sparks, huge.debris), (MOST_SPARKS, MOST_DEBRIS));
        assert_eq!(huge.speed_scale, MOST_SPEED_SCALE);
    }

    #[test]
    fn intensity_scales_every_amount() {
        let one = amounts(12.0, 30.0, 1.0);
        let two = amounts(12.0, 30.0, 2.0);
        assert_eq!(two.sparks, 2.0 * one.sparks);
        assert_eq!(two.debris, 2.0 * one.debris);
        assert_eq!(two.stream, 2.0 * one.stream);
        let off = amounts(12.0, 30.0, 0.0);
        assert_eq!((off.sparks, off.debris, off.stream), (0.0, 0.0, 0.0));
    }

    #[test]
    fn a_scrape_streams_on_every_tick_and_lasts_through_gaps() {
        // Round sprites only: a streak's tail reaches a little behind its head.
        let mut impacts = Impacts::new(&ImpactSettings {
            style: ImpactStyle::Short,
            ..ImpactSettings::default()
        });
        for tick in 0..60 {
            // Touching on two ticks out of three, as a part pushed out of the wall does.
            let touching = tick % 3 != 2;
            impacts.step(touching.then(|| (7, wall(0.0, 40.0))));
        }
        assert!(impacts.particles().len() > 20);
        assert_eq!(impacts.longest_scrape(), 40);
        // The sparks fly off the wall (y = 0), not into it.
        assert!(impacts.particles().sprites(0.0).all(|s| s.pos[1] >= 0.0));
    }

    #[test]
    fn a_scrape_ends_after_a_long_gap() {
        let mut impacts = Impacts::new(&ImpactSettings::default());
        for _ in 0..10 {
            impacts.step([(1, wall(0.0, 30.0))]);
        }
        for _ in 0..=SCRAPE_GAP {
            impacts.step([]);
        }
        assert_eq!(impacts.scrapes.len(), 0);
        impacts.step([(1, wall(0.0, 30.0))]);
        assert_eq!(impacts.scrapes[0].ticks, 1);
        assert_eq!(impacts.longest_scrape(), 10);
    }

    #[test]
    fn hits_between_cars_throw_off_both() {
        let mut impacts = Impacts::new(&ImpactSettings::default());
        let mut hit = wall(12.0, 0.0);
        hit.between_cars = true;
        hit.velocity = [0.0; 3];
        impacts.step([(3, hit)]);
        let ys: Vec<f32> = impacts.particles().sprites(1.0).map(|s| s.pos[1]).collect();
        assert!(ys.iter().any(|&y| y > 0.01) && ys.iter().any(|&y| y < -0.01));
    }

    #[test]
    fn styles_differ() {
        for style in [ImpactStyle::Short, ImpactStyle::Trails, ImpactStyle::Shards] {
            let settings = ImpactSettings {
                style,
                ..ImpactSettings::default()
            };
            let mut impacts = Impacts::new(&settings);
            impacts.step([(0, wall(12.0, 30.0))]);
            assert!(!impacts.particles().is_empty(), "{style:?}");
        }
        assert_ne!(SPARK_SHORT, SPARK_TRAIL);
    }

    #[test]
    fn shards_flash_on_hard_hits_only() {
        let flashes = |style: ImpactStyle, approach: f32| {
            let mut impacts = Impacts::new(&ImpactSettings {
                style,
                ..ImpactSettings::default()
            });
            impacts.step([(0, wall(approach, 10.0))]);
            impacts
                .particles()
                .sprites(0.0)
                .filter(|s| s.size > 2.0)
                .count()
        };
        assert_eq!(ImpactSettings::default().style, ImpactStyle::Trails);
        assert_eq!(flashes(ImpactStyle::Shards, 4.0), 0);
        assert_eq!(flashes(ImpactStyle::Shards, 20.0), 1);
        assert_eq!(flashes(ImpactStyle::Shards, 60.0), 3);
        assert_eq!(flashes(ImpactStyle::Short, 60.0), 0);
    }

    #[test]
    fn settings_read_from_nitro_toml() {
        let config = crate::NitroConfig::from_toml(
            "[impacts]\nenabled = false\nintensity = 2.5\nstyle = \"shards\"\n",
        )
        .unwrap();
        assert_eq!(
            config.impacts,
            ImpactSettings {
                enabled: false,
                intensity: 2.5,
                style: ImpactStyle::Shards,
            }
        );
        assert_eq!(
            crate::NitroConfig::default().impacts,
            ImpactSettings::default()
        );
        assert!(crate::NitroConfig::from_toml("[impacts]\nstyle = \"big\"\n").is_err());
    }

    #[test]
    fn settings_out_of_range_come_back() {
        let (settings, notes) = ImpactSettings {
            intensity: 9.0,
            ..ImpactSettings::default()
        }
        .checked();
        assert_eq!(settings, ImpactSettings::default());
        assert_eq!(notes.len(), 1);
    }
}
