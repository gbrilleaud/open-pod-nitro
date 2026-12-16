// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro's particles: small sprites thrown from a point, that drift, grow and fade. One
//! engine for every effect, each a [`Recipe`]: the nitro's smoke and flame now, the crashes'
//! sparks and debris later (`docs/nitro/particles.md`).
//!
//! Purely visual: nothing in the simulation reads them, so they change no trajectory, replay,
//! ghost or network state. They advance with the simulation's ticks, not the frames, so an
//! effect looks the same at any frame rate. Positions are in POD axes (X forward, Y left, Z
//! up), in the game's units; speeds are per tick.

use open_pod_physics::{Car, WHEELS};

/// Most particles alive at once: a burst beyond it drops the newest.
pub const MAX_PARTICLES: usize = 2048;

/// How a particle adds to the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    /// Over what is behind it, as smoke.
    Alpha,
    /// Added to what is behind it, as light: flames, sparks.
    Additive,
}

/// What an effect throws: how many particles, how fast, how they live and look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    /// Particles per tick; a fraction carries over to the next ticks.
    pub per_tick: f32,
    /// Shortest and longest life, ticks.
    pub life: (u16, u16),
    /// Slowest and fastest throw, units per tick, along the emitter's direction.
    pub speed: (f32, f32),
    /// Half-angle of the cone of throws, radians.
    pub spread: f32,
    /// Share of the emitter's own velocity a particle keeps.
    pub inherit: f32,
    /// What each tick leaves of the velocity.
    pub drag: f32,
    /// Added to the upward speed each tick: positive rises (smoke), negative falls (debris).
    pub lift: f32,
    /// Size, units, when born and when it dies.
    pub size: (f32, f32),
    /// Colour when born and when it dies.
    pub color: ([u8; 3], [u8; 3]),
    /// Opacity when born, 0 to 1; it falls to nothing over the life.
    pub opacity: f32,
    /// How it adds to the screen.
    pub blend: Blend,
    /// Drawn as a streak this many ticks of its velocity long (sparks); 0, a round sprite.
    pub streak: f32,
    /// Bounces on the ground under where it was thrown, or falls through: debris.
    pub bounce: Option<Bounce>,
}

/// How a particle bounces: on a flat ground some way under its throw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounce {
    /// How far under the point it was thrown from the ground is, units.
    pub below: f32,
    /// What a bounce keeps of the speed.
    pub keep: f32,
}

/// Round sprites a streak is drawn with.
const STREAK_SPRITES: usize = 4;

/// The nitro's "afterburner" look (variant C, chosen by Guillaume on 13 December 2026): a long
/// blue-white flame cone…
pub const NITRO_FLAME: Recipe = Recipe {
    per_tick: 8.0,
    life: (10, 15),
    speed: (0.12, 0.2),
    spread: 0.12,
    inherit: 1.0,
    drag: 0.97,
    lift: 0.0,
    size: (0.8, 0.15),
    color: ([225, 238, 255], [60, 100, 255]),
    opacity: 1.0,
    blend: Blend::Additive,
    streak: 0.0,
    bounce: None,
};

/// … and pale smoke that clears quickly.
pub const NITRO_SMOKE: Recipe = Recipe {
    per_tick: 3.0,
    life: (30, 45),
    speed: (0.04, 0.08),
    spread: 0.5,
    inherit: 0.5,
    drag: 0.95,
    lift: 0.0015,
    size: (0.5, 2.2),
    color: ([205, 205, 215], [170, 170, 180]),
    opacity: 0.5,
    blend: Blend::Alpha,
    streak: 0.0,
    bounce: None,
};

/// One particle.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Particle {
    pos: [f32; 3],
    vel: [f32; 3],
    age: u16,
    life: u16,
    /// Height of the ground it bounces on, if it bounces.
    floor: f32,
    recipe: Recipe,
}

/// A particle to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    /// Its centre, POD axes.
    pub pos: [f32; 3],
    /// Its width and height, units.
    pub size: f32,
    /// Colour and opacity.
    pub rgba: [u8; 4],
    /// How it adds to the screen.
    pub blend: Blend,
}

/// Every live particle, and the generator that scatters them.
#[derive(Clone, Debug)]
pub struct Particles {
    live: Vec<Particle>,
    random: u32,
}

impl Default for Particles {
    fn default() -> Self {
        Self::new()
    }
}

impl Particles {
    /// None yet. The generator's seed is fixed, so a run looks the same each time.
    #[must_use]
    pub fn new() -> Self {
        Self {
            live: Vec::new(),
            random: 0x2545_F491,
        }
    }

    /// How many are alive.
    #[must_use]
    pub fn len(&self) -> usize {
        self.live.len()
    }

    /// Whether none is alive.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    /// Takes every particle away.
    pub fn clear(&mut self) {
        self.live.clear();
    }

    /// Throws `count` particles of `recipe` from `at`, around `direction` (need not be
    /// normalised), from an emitter moving at `velocity` per tick.
    pub fn burst(
        &mut self,
        recipe: &Recipe,
        count: usize,
        at: [f32; 3],
        direction: [f32; 3],
        velocity: [f32; 3],
    ) {
        self.burst_scaled(recipe, count, at, direction, velocity, 1.0);
    }

    /// [`Self::burst`] with the recipe's throws `speed_scale` times as fast: a harder hit
    /// throws further.
    pub fn burst_scaled(
        &mut self,
        recipe: &Recipe,
        count: usize,
        at: [f32; 3],
        direction: [f32; 3],
        velocity: [f32; 3],
        speed_scale: f32,
    ) {
        let axis = normalize(direction);
        let (side, up) = perpendiculars(axis);
        for _ in 0..count {
            if self.live.len() >= MAX_PARTICLES {
                return;
            }
            // A direction in the cone: an angle off the axis, and one around it.
            let off = self.uniform(0.0, recipe.spread);
            let around = self.uniform(0.0, std::f32::consts::TAU);
            let (sin_off, cos_off) = off.sin_cos();
            let (sin_around, cos_around) = around.sin_cos();
            let dir: [f32; 3] = std::array::from_fn(|i| {
                axis[i] * cos_off + (side[i] * cos_around + up[i] * sin_around) * sin_off
            });
            let speed = self.uniform(recipe.speed.0, recipe.speed.1) * speed_scale;
            let life = self.uniform(f32::from(recipe.life.0), f32::from(recipe.life.1) + 1.0);
            self.live.push(Particle {
                pos: at,
                vel: std::array::from_fn(|i| dir[i] * speed + velocity[i] * recipe.inherit),
                age: 0,
                life: (life as u16).max(1),
                floor: at[2] - recipe.bounce.map_or(0.0, |b| b.below),
                recipe: *recipe,
            });
        }
    }

    /// Particles thrown since there were `from` of them: those heading against `normal`
    /// (relative to a frame moving at `velocity` per tick) are turned back, as sparks off a
    /// wall.
    pub fn reflect_since(&mut self, from: usize, normal: [f32; 3], velocity: [f32; 3]) {
        for p in self.live.iter_mut().skip(from) {
            let relative: [f32; 3] = std::array::from_fn(|i| p.vel[i] - velocity[i]);
            let into = dot3(relative, normal);
            if into < 0.0 {
                for (v, n) in p.vel.iter_mut().zip(normal) {
                    *v -= 2.0 * into * n;
                }
            }
        }
    }

    /// One tick: every particle ages, slows, rises or falls, and moves; the old ones go.
    pub fn step(&mut self) {
        for p in &mut self.live {
            p.age += 1;
            p.vel = p.vel.map(|v| v * p.recipe.drag);
            p.vel[2] += p.recipe.lift;
            for (pos, vel) in p.pos.iter_mut().zip(p.vel) {
                *pos += vel;
            }
            if let Some(bounce) = p.recipe.bounce
                && p.pos[2] < p.floor
                && p.vel[2] < 0.0
            {
                p.pos[2] = p.floor;
                p.vel = p.vel.map(|v| v * bounce.keep);
                p.vel[2] = -p.vel[2];
            }
        }
        self.live.retain(|p| p.age < p.life);
    }

    /// What to draw `blend` ticks after the last one (between −1 and 1: a renderer that draws
    /// the cars between the last two ticks draws these a tick back), smoke first, then light.
    /// A streak is a few sprites along its velocity, smaller and fainter towards its tail.
    pub fn sprites(&self, blend: f32) -> impl Iterator<Item = Sprite> + '_ {
        let of = move |kind: Blend| {
            self.live
                .iter()
                .filter(move |p| p.recipe.blend == kind)
                .flat_map(move |p| {
                    let head = Self::sprite(p, blend, kind);
                    let parts = if p.recipe.streak > 0.0 {
                        STREAK_SPRITES
                    } else {
                        1
                    };
                    (0..parts).map(move |k| {
                        if k == 0 {
                            return head;
                        }
                        let back = p.recipe.streak * k as f32 / (STREAK_SPRITES - 1) as f32;
                        let fade = 1.0 - k as f32 / STREAK_SPRITES as f32;
                        Sprite {
                            pos: std::array::from_fn(|i| head.pos[i] - p.vel[i] * back),
                            size: head.size * (0.5 + 0.5 * fade),
                            rgba: [
                                head.rgba[0],
                                head.rgba[1],
                                head.rgba[2],
                                (f32::from(head.rgba[3]) * fade) as u8,
                            ],
                            blend: kind,
                        }
                    })
                })
        };
        of(Blend::Alpha).chain(of(Blend::Additive))
    }

    /// A particle's head sprite, `blend` ticks after the last one.
    fn sprite(p: &Particle, blend: f32, kind: Blend) -> Sprite {
        let r = &p.recipe;
        let t = ((f32::from(p.age) + blend) / f32::from(p.life)).clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t) as u8;
        let [c0, c1] = [r.color.0, r.color.1];
        Sprite {
            pos: std::array::from_fn(|i| p.pos[i] + p.vel[i] * blend),
            size: r.size.0 + (r.size.1 - r.size.0) * t,
            rgba: [
                mix(c0[0], c1[0]),
                mix(c0[1], c1[1]),
                mix(c0[2], c1[2]),
                (r.opacity * (1.0 - t) * 255.0) as u8,
            ],
            blend: kind,
        }
    }

    /// A float in `low..high`: xorshift32.
    fn uniform(&mut self, low: f32, high: f32) -> f32 {
        let mut x = self.random;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.random = x;
        low + (high - low) * ((x >> 8) as f32 / (1u32 << 24) as f32)
    }
}

/// A continuous effect: one or more recipes thrown from a moving point each tick, carrying the
/// fractions of particles from tick to tick.
#[derive(Clone, Debug)]
pub struct Emitter {
    recipes: Vec<(Recipe, f32)>,
    /// Where it was on the last tick it emitted, for its velocity.
    last: Option<[f32; 3]>,
}

impl Emitter {
    /// An emitter of these recipes.
    #[must_use]
    pub fn new(recipes: &[Recipe]) -> Self {
        Self {
            recipes: recipes.iter().map(|r| (*r, 0.0)).collect(),
            last: None,
        }
    }

    /// The nitro's: flame and smoke.
    #[must_use]
    pub fn nitro() -> Self {
        Self::new(&[NITRO_FLAME, NITRO_SMOKE])
    }

    /// One tick at `at`, throwing along `direction`; its velocity is how far it moved since the
    /// last tick it emitted.
    pub fn emit(&mut self, particles: &mut Particles, at: [f32; 3], direction: [f32; 3]) {
        let velocity = self
            .last
            .map_or([0.0; 3], |last| std::array::from_fn(|i| at[i] - last[i]));
        self.last = Some(at);
        for (recipe, carry) in &mut self.recipes {
            *carry += recipe.per_tick;
            let count = carry.floor();
            *carry -= count;
            particles.burst(recipe, count as usize, at, direction, velocity);
        }
    }

    /// A tick without emitting: the next emission starts afresh, with no velocity from a jump.
    pub fn pause(&mut self) {
        self.last = None;
    }
}

/// Where a car's exhaust is, and the way it blows (backward), POD axes: behind the rear axle's
/// middle by a wheel radius, lifted by half one. POD cars have no exhaust in their data; the
/// rear axle is the pair of wheels furthest back along the car.
#[must_use]
pub fn exhaust(car: &Car) -> ([f32; 3], [f32; 3]) {
    let [forward, _, up] = car.rot.map(open_pod_math::FixedVec3::to_f32_array);
    let wheels = &car.parts[..WHEELS];
    let mut along: Vec<(f32, [f32; 3], f32)> = wheels
        .iter()
        .map(|w| {
            let pos = w.pos.to_f32_array();
            (dot3(pos, forward), pos, w.radius.to_f32())
        })
        .collect();
    along.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (rear, radius) = (&along[..2], f32::midpoint(along[0].2, along[1].2));
    let at = std::array::from_fn(|i| {
        f32::midpoint(rear[0].1[i], rear[1].1[i]) - forward[i] * radius + up[i] * radius * 0.5
    });
    (at, forward.map(|c| -c))
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let length = v.iter().map(|c| c * c).sum::<f32>().sqrt();
    if length > f32::EPSILON {
        v.map(|c| c / length)
    } else {
        [1.0, 0.0, 0.0]
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Two unit vectors square to `axis` (a unit vector) and to each other.
fn perpendiculars(axis: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let other = if axis[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let side = normalize(cross(axis, other));
    (side, cross(axis, side))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
        a.iter().zip(b).map(|(x, y)| x * y).sum()
    }

    #[test]
    fn throws_stay_in_the_cone_and_the_speed_range() {
        let mut particles = Particles::new();
        let axis = [-1.0, 0.0, 0.0];
        particles.burst(&NITRO_FLAME, 200, [0.0; 3], axis, [0.0; 3]);
        assert_eq!(particles.len(), 200);
        for p in &particles.live {
            let speed = dot(p.vel, p.vel).sqrt();
            assert!((NITRO_FLAME.speed.0..=NITRO_FLAME.speed.1 + 1e-6).contains(&speed));
            let angle = (dot(p.vel, axis) / speed).clamp(-1.0, 1.0).acos();
            assert!(angle <= NITRO_FLAME.spread + 1e-4, "{angle}");
            assert!((NITRO_FLAME.life.0..=NITRO_FLAME.life.1).contains(&p.life));
        }
    }

    #[test]
    fn particles_die_at_the_end_of_their_life() {
        let mut particles = Particles::new();
        particles.burst(&NITRO_SMOKE, 50, [0.0; 3], [-1.0, 0.0, 0.0], [0.0; 3]);
        for _ in 0..NITRO_SMOKE.life.0 - 1 {
            particles.step();
        }
        assert_eq!(particles.len(), 50);
        for _ in NITRO_SMOKE.life.0..=NITRO_SMOKE.life.1 {
            particles.step();
        }
        assert!(particles.is_empty());
    }

    #[test]
    fn smoke_rises_slows_grows_and_fades() {
        let mut particles = Particles::new();
        let recipe = Recipe {
            spread: 0.0,
            life: (40, 40),
            ..NITRO_SMOKE
        };
        particles.burst(&recipe, 1, [0.0; 3], [-1.0, 0.0, 0.0], [0.0; 3]);
        let first = particles.sprites(0.0).next().unwrap();
        let speed = particles.live[0].vel[0].abs();
        for _ in 0..20 {
            particles.step();
        }
        let later = particles.sprites(0.0).next().unwrap();
        assert!(later.pos[2] > 0.0 && later.pos[0] < 0.0);
        assert!(particles.live[0].vel[0].abs() < speed);
        assert!(later.size > first.size);
        assert!(later.rgba[3] < first.rgba[3]);
    }

    #[test]
    fn the_emitter_carries_fractions_and_its_velocity() {
        let mut particles = Particles::new();
        let recipe = Recipe {
            per_tick: 0.5,
            inherit: 1.0,
            speed: (0.0, 0.0),
            drag: 1.0,
            ..NITRO_FLAME
        };
        let mut emitter = Emitter::new(&[recipe]);
        emitter.emit(&mut particles, [0.0; 3], [-1.0, 0.0, 0.0]);
        assert_eq!(particles.len(), 0);
        emitter.emit(&mut particles, [2.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
        assert_eq!(particles.len(), 1);
        // Thrown at the emitter's speed: it keeps up with the car.
        assert_eq!(particles.live[0].vel, [2.0, 0.0, 0.0]);
        emitter.pause();
        emitter.emit(&mut particles, [50.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
        emitter.emit(&mut particles, [50.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
        assert_eq!(particles.live[1].vel, [0.0; 3]);
    }

    #[test]
    fn smoke_draws_before_light() {
        let mut particles = Particles::new();
        particles.burst(&NITRO_FLAME, 3, [0.0; 3], [1.0, 0.0, 0.0], [0.0; 3]);
        particles.burst(&NITRO_SMOKE, 3, [0.0; 3], [1.0, 0.0, 0.0], [0.0; 3]);
        let blends: Vec<_> = particles.sprites(0.5).map(|s| s.blend).collect();
        assert_eq!(blends[..3], [Blend::Alpha; 3]);
        assert_eq!(blends[3..], [Blend::Additive; 3]);
    }

    #[test]
    fn a_burst_stops_at_the_cap() {
        let mut particles = Particles::new();
        particles.burst(
            &NITRO_SMOKE,
            MAX_PARTICLES + 10,
            [0.0; 3],
            [1.0, 0.0, 0.0],
            [0.0; 3],
        );
        assert_eq!(particles.len(), MAX_PARTICLES);
    }
}
