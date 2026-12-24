// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro's own sounds (`docs/nitro/sounds.md`): the nitro's gas rush, the crack of a
//! hit and the grind of a scrape. They are made here by synthesis, from seeded noise and
//! filters: no recording, nothing taken from the game or elsewhere, the same frames on every
//! machine.
//!
//! [`ImpactSounds`] turns a tick's contacts (the same [`Impact`]s that throw the sparks) into
//! [`Cue`]s: a crack for each hit, a grind that goes on for as long as a scrape lasts. The game
//! plays them through its own mixer, placed like its own sounds. Nothing here is read by the
//! simulation.

use serde::{Deserialize, Serialize};

use crate::impacts::{HIT_FROM, Impact, SCRAPE_FROM, SCRAPE_GAP};

/// The frames' rate, Hz.
pub const RATE: u32 = 44_100;
/// Different cracks, so that a run of hits does not repeat one sound.
pub const CRACKS: usize = 3;
/// A crack for a light, a medium and a hard hit: the harder, the deeper and longer.
pub const TIERS: usize = 3;

/// Silence before a one-shot's attack, s: the mixer fades every new voice in over a 60th of a
/// second, which would blunt a crack that started at once.
const LEAD_IN: f32 = 0.018;

/// `[sounds]` in `nitro.toml`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SoundSettings {
    /// Nitro's sounds at all. Off: the game's sounds only.
    pub enabled: bool,
    /// The nitro's rush, 0 (silent) to 2: 1 the intended level.
    pub nitro: f32,
    /// The cracks and grinds of the hits and scrapes, 0 (silent) to 2.
    pub impacts: f32,
    /// The hits' low end, the boom a subwoofer plays, 0 (none) to 2.
    pub bass: f32,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            nitro: 1.0,
            impacts: 1.0,
            bass: 2.0,
        }
    }
}

impl SoundSettings {
    /// The values brought into their ranges, with what was changed, for the log.
    #[must_use]
    pub fn checked(mut self) -> (Self, Vec<String>) {
        let mut notes = Vec::new();
        let defaults = Self::default();
        for (name, level, default) in [
            ("nitro", &mut self.nitro, defaults.nitro),
            ("impacts", &mut self.impacts, defaults.impacts),
            ("bass", &mut self.bass, defaults.bass),
        ] {
            if !(level.is_finite() && (0.0..=2.0).contains(level)) {
                notes.push(format!("sounds {name} {level} not in [0, 2]: {default}"));
                *level = default;
            }
        }
        (self, notes)
    }
}

/// A seeded noise, the same on every machine.
#[derive(Clone, Copy, Debug)]
struct Noise(u32);

impl Noise {
    fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    /// The next value, -1 to 1.
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// The next value, 0 to 1.
    fn unit(&mut self) -> f32 {
        self.next() * 0.5 + 0.5
    }
}

/// A state-variable filter (trapezoidal, stable at any cutoff below Nyquist).
#[derive(Clone, Copy, Debug, Default)]
struct Filter {
    ic1: f32,
    ic2: f32,
}

/// What a [`Filter`] gives for a frame.
struct Bands {
    low: f32,
    band: f32,
    high: f32,
}

impl Filter {
    fn run(&mut self, x: f32, cutoff: f32, q: f32) -> Bands {
        let g = (std::f32::consts::PI * cutoff.min(RATE as f32 * 0.45) / RATE as f32).tan();
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        Bands {
            low: v2,
            band: v1,
            high: x - k * v1 - v2,
        }
    }
}

fn frames_of(seconds: f32) -> usize {
    (seconds * RATE as f32).round() as usize
}

/// Scales the frames so that their peak is `peak`.
fn normalized(mut frames: Vec<f32>, peak: f32) -> Vec<f32> {
    let most = frames.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
    if most > 0.0 {
        for v in &mut frames {
            *v *= peak / most;
        }
    }
    frames
}

/// The last frames fade to nothing: a one-shot ends without a click.
fn fade_out(frames: &mut [f32], seconds: f32) {
    let n = frames_of(seconds).min(frames.len());
    let len = frames.len();
    for (i, v) in frames[len - n..].iter_mut().enumerate() {
        *v *= 1.0 - (i + 1) as f32 / n as f32;
    }
}

fn with_lead_in(frames: Vec<f32>) -> Vec<f32> {
    let mut out = vec![0.0; frames_of(LEAD_IN)];
    out.extend(frames);
    out
}

/// The nitro: "pfiiiuuuu", a bottle's gas let into the engine. A thump and a puff as the valve
/// opens, then a hiss whose pitch falls as the pressure goes, over a faint falling whistle.
#[must_use]
pub fn nos() -> Vec<f32> {
    const LENGTH: f32 = 1.5;
    let n = frames_of(LENGTH);
    let mut noise = Noise::new(0x4E05);
    let (mut hiss, mut air, mut body) = (Filter::default(), Filter::default(), Filter::default());
    let mut whistle = 0.0_f32;
    let tau = std::f32::consts::TAU;
    let frames = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let p = t / LENGTH;
            let white = noise.next();
            // The valve: a low thump and a puff of air.
            let thump = (tau * 70.0 * t).sin() * (-t / 0.03).exp() * 0.5;
            let puff = white * (-t / 0.006).exp() * 0.5;
            // The rush, loud at once, falling in pitch ("fiii" to "uuu") and in level.
            let rise = (t / 0.04).min(1.0);
            let level = rise * (-2.2 * p).exp() * (1.0 - p).sqrt();
            let cutoff = 7000.0 * (1.0 - p).powf(1.6) + 900.0;
            let hissed = hiss.run(white, cutoff, 2.5).band;
            let aired = air.run(white, 5000.0, 0.7).high * (-6.0 * p).exp();
            let bodied = body.run(white, 400.0 + 600.0 * (1.0 - p), 0.8).low;
            whistle += tau * (2600.0 * (1.0 - p).powf(1.3) + 500.0) / RATE as f32;
            let whistled = whistle.sin() * 0.08;
            thump + puff + level * (hissed * 1.4 + aired * 0.35 + bodied * 0.5 + whistled)
        })
        .collect();
    let mut frames = normalized(frames, 0.85);
    fade_out(&mut frames, 0.05);
    with_lead_in(frames)
}

/// How a hit's crack is made. [`crack`] plays [`CHOSEN`]; the others stay to be compared
/// (`write_wavs`, `docs/nitro/sounds.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Design {
    /// A deep thud: a sine that falls from twice its pitch to 40-55 Hz and rings a while,
    /// its octave for small speakers, a muffled knock of metal.
    Thud,
    /// A car body struck: a boom at 45 Hz under a strong thunk at 130 Hz and crumpled metal.
    Body,
    /// A rumble: a sub at 36 Hz falling from 100 Hz over low noise, like a distant blast.
    Rumble,
}

/// The crack the game plays.
pub const CHOSEN: Design = Design::Thud;

/// A hit's crack: [`CHOSEN`]'s, `variant` (modulo [`CRACKS`]) at its own pitch, `tier` (0
/// light to [`TIERS`] - 1 hard) and `bass`, the low end's level (0 to 2, 1 as made).
#[must_use]
pub fn crack(variant: usize, tier: usize, bass: f32) -> Vec<f32> {
    crack_of(CHOSEN, variant, tier, bass)
}

/// The tier of a hit's crack, by its closing speed.
#[must_use]
pub fn crack_tier(approach: f32) -> usize {
    let past = approach - HIT_FROM;
    if past < 3.0 {
        0
    } else if past < 9.0 {
        1
    } else {
        2
    }
}

/// A one-pole high-pass at 18 Hz: no offset is left in the frames, whatever the layers.
fn without_offset(frames: &mut [f32]) {
    let a = (-std::f32::consts::TAU * 18.0 / RATE as f32).exp();
    let (mut last_in, mut last_out) = (0.0, 0.0);
    for v in frames {
        let out = a * (last_out + *v - last_in);
        last_in = *v;
        last_out = out;
        *v = out;
    }
}

/// A hit's crack by a design: its low end (what `bass` scales) and the rest, each frame.
#[must_use]
pub fn crack_of(design: Design, variant: usize, tier: usize, bass: f32) -> Vec<f32> {
    let variant = variant % CRACKS;
    let strength = [0.3, 0.65, 1.0][tier.min(TIERS - 1)];
    let shift = 1.0 + 0.06 * (variant as f32 - 1.0);
    let (end, start, ring, rest_level) = match design {
        Design::Thud => (58.0 - 18.0 * strength, 2.6, 0.07 + 0.11 * strength, 1.0),
        Design::Body => (45.0, 1.6, 0.09 + 0.12 * strength, 1.2),
        Design::Rumble => (36.0, 2.8, 0.11 + 0.13 * strength, 0.7),
    };
    let (end, start) = (end * shift, end * start * shift);
    // The boom is down 28 dB by the end: 0.35 to 0.7 s, by tier.
    let length = 0.1 + 3.2 * ring;
    let n = frames_of(length);
    let mut noise = Noise::new(0xB055 + variant as u32 * 7919 + tier as u32 * 104_729);
    let grit: Vec<(f32, f32)> = (0..4)
        .map(|_| (0.01 + noise.unit() * 0.08, 0.1 + noise.unit() * 0.2))
        .collect();
    let (mut knock, mut thump, mut muffle, mut rumble) = (
        Filter::default(),
        Filter::default(),
        Filter::default(),
        Filter::default(),
    );
    let tau = std::f32::consts::TAU;
    let mut phase = 0.0_f32;
    let mut low = Vec::with_capacity(n);
    let mut rest = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        let white = noise.next();
        // The pitch falls at once from `start` to `end`: the punch of the hit.
        let pitch = end + (start - end) * (-t / 0.035).exp();
        phase += tau * pitch / RATE as f32;
        let attack = 1.0 - (-t / 0.002).exp();
        let body = attack * (-t / ring).exp();
        let sub = phase.sin() * body * strength.sqrt();
        let (low_now, mid) = match design {
            Design::Thud => (
                sub,
                (2.0 * phase).sin() * attack * (-t / (0.5 * ring)).exp() * 0.4,
            ),
            Design::Body => {
                let thunk = (tau * 130.0 * shift * t).sin() * attack * (-t / 0.12).exp() * 0.6;
                (sub * 0.9, thunk)
            }
            Design::Rumble => {
                let grumble = rumble.run(white, 90.0, 0.7).low * (-t / (0.7 * ring)).exp() * 4.0;
                (sub + grumble * strength, (2.0 * phase).sin() * body * 0.2)
            }
        };
        // The noise of the knock, muffled: no hiss, no ring of thin metal.
        let thumped = thump.run(white, 160.0, 0.7).low * (-t / 0.04).exp() * 2.0 * strength;
        let click = white * (-t / 0.002).exp() * 0.5;
        let modes: f32 = [(420.0, 0.09), (760.0, 0.07), (1250.0, 0.05)]
            .iter()
            .map(|&(f, decay)| (tau * f * shift * t).sin() * (-t / decay).exp())
            .sum::<f32>()
            * 0.08
            * (0.5 + 0.5 * strength);
        let crunch: f32 = grit
            .iter()
            .filter(|(at, _)| t >= *at)
            .map(|(at, amp)| white * (-(t - at) / 0.003).exp() * amp * strength)
            .sum();
        let crumpled = if design == Design::Body {
            knock.run(white, 900.0, 1.5).band * (-t / 0.15).exp() * 0.5 * strength
        } else {
            0.0
        };
        // The click stays sharp, to land on the frame of the hit; the rest is muffled.
        let muffled = muffle
            .run(click + modes + crunch + crumpled, 2500.0, 0.7)
            .low;
        let bright = click * 1.8 + muffled;
        // `bass` doses all of the low end, its octave for small speakers included.
        low.push(low_now + mid + thumped);
        rest.push(bright * rest_level);
    }
    without_offset(&mut low);
    without_offset(&mut rest);
    // Scaled as made, `bass` at 1, so that less bass is quieter, not louder elsewhere; more
    // bass is kept under the limiter.
    let scale = 0.9
        / low
            .iter()
            .zip(&rest)
            .fold(0.0_f32, |m, (l, r)| m.max((l + r).abs()));
    let mut frames: Vec<f32> = (low.iter().zip(&rest))
        .map(|(l, r)| (l * bass.clamp(0.0, 2.0) + r) * scale)
        .collect();
    let most = frames.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
    if most > 0.95 {
        frames = normalized(frames, 0.95);
    }
    fade_out(&mut frames, 0.04);
    with_lead_in(frames)
}

/// A scrape's grind, a loop: a wandering band of noise, roughened, with a steady crackle of
/// grit, a faint screech and a rumble. Its end runs into its start, so it can loop for as long
/// as the scrape lasts.
#[must_use]
pub fn scrape() -> Vec<f32> {
    const LENGTH: f32 = 1.2;
    const SEAM: f32 = 0.15;
    /// Crackles a second.
    const CRACKLES: f32 = 90.0;
    let (n, seam) = (frames_of(LENGTH), frames_of(SEAM));
    let mut noise = Noise::new(0x5C4A);
    let (mut band, mut rough, mut grit, mut rumble) = (
        Filter::default(),
        Filter::default(),
        Filter::default(),
        Filter::default(),
    );
    let tau = std::f32::consts::TAU;
    let (mut screech, mut crackle) = (0.0_f32, 0.0_f32);
    let made: Vec<f32> = (0..n + seam)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let white = noise.next();
            let wander = 600.0 * (0.6 * (tau * 0.7 * t).sin() + 0.4 * (tau * 1.9 * t).sin());
            let grind = band.run(white, 2600.0 + wander, 1.2).band;
            let roughness = 0.6 + 0.4 * (rough.run(noise.next(), 25.0, 0.7).low * 8.0).tanh();
            if noise.unit() < CRACKLES / RATE as f32 {
                crackle = 0.3 + noise.unit() * 0.7;
            }
            crackle *= (-1.0 / (0.0015 * RATE as f32)).exp();
            let crackled = grit.run(white * crackle, 2000.0, 0.7).high;
            screech += tau * (3300.0 + 150.0 * (tau * 0.45 * t).sin()) / RATE as f32;
            let screeched = screech.sin() * 0.06 * (0.5 + 0.5 * (tau * 1.3 * t).sin());
            let rumbled = rumble.run(white, 180.0, 0.7).low;
            grind * roughness * 1.3 + crackled * 0.8 + screeched + rumbled * 0.5
        })
        .collect();
    // The made tail fades out over the start, which fades in: past the last frame the loop
    // goes on as the sound was made.
    let mut frames = made[..n].to_vec();
    for (i, v) in frames[..seam].iter_mut().enumerate() {
        let along = i as f32 / seam as f32 * std::f32::consts::FRAC_PI_2;
        *v = *v * along.sin() + made[n + i] * along.cos();
    }
    normalized(frames, 0.8)
}

/// A sound for the game to play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cue {
    /// A hit: a [`crack`] at `at`, POD axes.
    Crack {
        /// Where.
        at: [f32; 3],
        /// 0 to 1.
        loudness: f32,
        /// Playback rate, about 1.
        pitch: f32,
        /// Which of the cracks.
        variant: usize,
        /// How hard: 0 light to [`TIERS`] - 1, the deepest.
        tier: usize,
    },
    /// A scrape goes on: its grind, started if it was not, at `at` with this level now.
    Grind {
        /// The scrape's own key: one grind each.
        key: u64,
        /// Where.
        at: [f32; 3],
        /// 0 to 1.
        loudness: f32,
        /// Playback rate, about 1.
        pitch: f32,
    },
    /// A scrape is over: its grind stops.
    GrindEnd {
        /// Which.
        key: u64,
    },
}

/// A hit is heard again from the same key only after this many ticks, unless it is louder.
const CRACK_GAP: u32 = 8;
/// So much louder than the last, a hit cracks again at once.
const LOUDER: f32 = 1.5;
/// Cracks started in a tick, the loudest first.
const MOST_CRACKS: usize = 3;
/// Cracks ringing at once (started within [`RING_TICKS`]): a pile-up does not stack booms.
const MOST_RINGING: usize = 5;
/// About how long a crack rings, ticks.
const RING_TICKS: u32 = 30;
/// A crack's pitch, ±: little enough that the boom stays low.
const PITCH_SPREAD: f32 = 0.08;
/// Grinds at once: a pile-up is not louder for more.
const MOST_GRINDS: usize = 4;
/// Closing speed for a full crack, m/s past [`HIT_FROM`].
const FULL_HIT: f32 = 12.0;
/// Sliding speed for a full grind, m/s past [`SCRAPE_FROM`].
const FULL_SCRAPE: f32 = 30.0;
/// What a grind keeps of its level each tick of a gap.
const GAP_FADE: f32 = 0.6;

#[derive(Clone, Copy, Debug)]
struct Heard {
    key: u64,
    since: u32,
    loudness: f32,
}

#[derive(Clone, Copy, Debug)]
struct Grind {
    key: u64,
    since: u32,
    at: [f32; 3],
    loudness: f32,
    pitch: f32,
}

/// How a hit sounds: louder the harder, never silent once it sparks.
#[must_use]
pub fn crack_loudness(approach: f32) -> f32 {
    0.2 + 0.8 * ((approach - HIT_FROM).max(0.0) / FULL_HIT).min(1.0).sqrt()
}

/// How a scrape sounds, its level and pitch: louder and higher the faster it slides.
#[must_use]
pub fn grind_of(slide: f32) -> (f32, f32) {
    let past = ((slide - SCRAPE_FROM).max(0.0) / FULL_SCRAPE).min(1.0);
    (0.25 + 0.75 * past, 0.85 + 0.45 * past)
}

/// The contacts' sounds, tick by tick.
#[derive(Clone, Debug, Default)]
pub struct ImpactSounds {
    cracked: Vec<Heard>,
    grinds: Vec<Grind>,
    tick: u32,
    /// The ticks the cracks still ringing started on: their booms add up.
    ringing: Vec<u32>,
}

impl ImpactSounds {
    /// None heard yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Grinds going on.
    #[must_use]
    pub fn grinding(&self) -> usize {
        self.grinds.len()
    }

    /// A tick's contacts, keyed as the game wants them grouped (one grind a key), into its
    /// cues: a crack for each hit as the sparks fly, a grind for each scrape that streams them.
    pub fn step(&mut self, contacts: &[(u64, Impact)]) -> Vec<Cue> {
        self.tick = self.tick.wrapping_add(1);
        let mut cues = Vec::new();
        for heard in &mut self.cracked {
            heard.since += 1;
        }
        self.cracked.retain(|h| h.since <= CRACK_GAP);

        let mut hits: Vec<(u64, &Impact)> = (contacts.iter())
            .filter(|(_, impact)| impact.approach >= HIT_FROM)
            .map(|(key, impact)| (*key, impact))
            .collect();
        hits.sort_by(|a, b| b.1.approach.total_cmp(&a.1.approach));
        let mut started = 0;
        let first = cues.len();
        let tick = self.tick;
        self.ringing
            .retain(|&at| tick.wrapping_sub(at) < RING_TICKS);
        for (key, impact) in hits {
            if started == MOST_CRACKS || self.ringing.len() == MOST_RINGING {
                break;
            }
            let loudness = crack_loudness(impact.approach);
            let again = self.cracked.iter().position(|h| h.key == key);
            if let Some(i) = again {
                if loudness < self.cracked[i].loudness * LOUDER {
                    continue;
                }
                self.cracked.swap_remove(i);
            }
            self.cracked.push(Heard {
                key,
                since: 0,
                loudness,
            });
            let spread = Noise::new(self.tick ^ (key as u32).rotate_left(7) ^ 0x9E37).next();
            cues.push(Cue::Crack {
                at: impact.at,
                loudness,
                pitch: 1.0 + PITCH_SPREAD * spread,
                variant: (self.tick as usize + key as usize) % CRACKS,
                tier: crack_tier(impact.approach),
            });
            self.ringing.push(tick);
            started += 1;
        }
        // Booms of one tick add up in phase: together, each is quieter.
        if started > 1 {
            let share = 1.0 / (started as f32).sqrt();
            for cue in &mut cues[first..] {
                if let Cue::Crack { loudness, .. } = cue {
                    *loudness *= share;
                }
            }
        }

        for grind in &mut self.grinds {
            grind.since += 1;
        }
        for (key, impact) in contacts {
            let slide = impact.slide_speed();
            if slide < SCRAPE_FROM {
                continue;
            }
            let (loudness, pitch) = grind_of(slide);
            let now = Grind {
                key: *key,
                since: 0,
                at: impact.at,
                loudness,
                pitch,
            };
            match self.grinds.iter().position(|g| g.key == *key) {
                // Two parts of one key scraping: the louder one is heard.
                Some(i) if self.grinds[i].since == 0 && self.grinds[i].loudness >= loudness => {}
                Some(i) => self.grinds[i] = now,
                None if self.grinds.len() < MOST_GRINDS => self.grinds.push(now),
                None => {}
            }
        }
        // A scrape goes on through short gaps, fading, as its sparks do.
        self.grinds.retain_mut(|grind| {
            if grind.since > SCRAPE_GAP {
                cues.push(Cue::GrindEnd { key: grind.key });
                return false;
            }
            if grind.since > 0 {
                grind.loudness *= GAP_FADE;
            }
            cues.push(Cue::Grind {
                key: grind.key,
                at: grind.at,
                loudness: grind.loudness,
                pitch: grind.pitch,
            });
            true
        });
        cues
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contact(approach: f32, slide: f32) -> Impact {
        Impact {
            at: [1.0, 2.0, 3.0],
            normal: [0.0, 0.0, 1.0],
            approach,
            slide: [slide, 0.0, 0.0],
            velocity: [slide, 0.0, 0.0],
            between_cars: false,
        }
    }

    fn peak(frames: &[f32]) -> f32 {
        frames.iter().fold(0.0, |m, v| m.max(v.abs()))
    }

    #[test]
    fn the_sounds_are_clean_and_the_same_each_time() {
        for (frames, again) in [
            (nos(), nos()),
            (crack(1, 2, 1.0), crack(1, 2, 1.0)),
            (scrape(), scrape()),
        ] {
            assert!(frames.iter().all(|v| v.is_finite()));
            assert!(peak(&frames) <= 0.9 + 1e-6 && peak(&frames) > 0.5);
            assert_eq!(frames, again);
        }
        assert_ne!(crack(0, 1, 1.0), crack(1, 1, 1.0));
        assert_eq!(crack(CRACKS, 1, 1.0), crack(0, 1, 1.0));
        // The lead-in is silent, the one-shots end silent.
        for frames in [nos(), crack(2, 0, 1.0)] {
            assert!(frames[..frames_of(LEAD_IN)].iter().all(|v| *v == 0.0));
            assert_eq!(*frames.last().unwrap(), 0.0);
        }
    }

    /// The share of a sound's energy under 120 Hz, through a 4th-order low-pass.
    fn low_share(frames: &[f32]) -> f32 {
        let (mut a, mut b) = (Filter::default(), Filter::default());
        let (mut low, mut all) = (0.0_f64, 0.0_f64);
        for &v in frames {
            let l = b.run(a.run(v, 120.0, 0.707).low, 120.0, 0.707).low;
            low += f64::from(l * l);
            all += f64::from(v * v);
        }
        (low / all) as f32
    }

    /// The boom is most of a hard hit, less of a light one, and `bass` doses it.
    #[test]
    fn the_hits_boom_deeper_the_harder() {
        let shares: Vec<f32> = (0..TIERS).map(|t| low_share(&crack(1, t, 1.0))).collect();
        assert!(shares[2] > 0.6, "{shares:?}");
        assert!(shares[0] < shares[1] && shares[1] < shares[2], "{shares:?}");
        assert!(low_share(&crack(1, 2, 0.0)) < 0.25 * shares[2]);
        assert!(low_share(&crack(1, 2, 2.0)) > shares[2]);
        // A hit's length grows with it, and no tier is longer than the boom rings.
        assert!(crack(1, 0, 1.0).len() < crack(1, 2, 1.0).len());
        assert!(crack(1, 2, 2.0).iter().all(|v| v.abs() <= 0.95 + 1e-6));
        // No offset: the frames sum to about nothing.
        for tier in 0..TIERS {
            let frames = crack(0, tier, 1.0);
            let mean = frames.iter().sum::<f32>() / frames.len() as f32;
            assert!(mean.abs() < 1e-3, "tier {tier}: {mean}");
        }
    }

    /// A pile-up: a few cracks at once, quieter together, and no more until some fade.
    #[test]
    fn booms_do_not_pile_up() {
        let mut sounds = ImpactSounds::new();
        let louds = |cues: &[Cue]| -> Vec<f32> {
            cues.iter()
                .filter_map(|c| match c {
                    Cue::Crack { loudness, .. } => Some(*loudness),
                    _ => None,
                })
                .collect()
        };
        let one = louds(&sounds.step(&[(1, contact(20.0, 0.0))]));
        let three: Vec<_> = (10..13).map(|k| (k, contact(20.0, 0.0))).collect();
        let together = louds(&sounds.step(&three));
        assert_eq!(together.len(), 3);
        assert!(together[0] < one[0] * 0.6);
        let more: Vec<_> = (20..23).map(|k| (k, contact(20.0, 0.0))).collect();
        assert_eq!(louds(&sounds.step(&more)).len(), MOST_RINGING - 4);
        for _ in 0..RING_TICKS {
            sounds.step(&[]);
        }
        let later: Vec<_> = (30..33).map(|k| (k, contact(20.0, 0.0))).collect();
        assert_eq!(louds(&sounds.step(&later)).len(), 3);
        assert_eq!(crack_tier(HIT_FROM), 0);
        assert_eq!(crack_tier(30.0), TIERS - 1);
    }

    /// The loop's seam is no larger a step than the sound makes anywhere else.
    #[test]
    fn the_grind_loops_without_a_click() {
        let frames = scrape();
        let seam = (frames[0] - frames[frames.len() - 1]).abs();
        let steps: Vec<f32> = frames.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
        let most = steps.iter().fold(0.0_f32, |m, v| m.max(*v));
        assert!(seam <= most, "seam {seam}, steepest {most}");
    }

    #[test]
    fn the_nitro_falls_in_pitch() {
        // Crossings of zero, a rough pitch: more at the start than at the end.
        let frames = nos();
        let crossings = |part: &[f32]| part.windows(2).filter(|w| w[0] * w[1] < 0.0).count();
        let tenth = frames.len() / 10;
        assert!(
            crossings(&frames[tenth..2 * tenth]) > 2 * crossings(&frames[7 * tenth..8 * tenth])
        );
    }

    #[test]
    fn a_hit_cracks_once_then_again_only_louder_or_later() {
        let mut sounds = ImpactSounds::new();
        let cracks = |cues: &[Cue]| {
            cues.iter()
                .filter(|c| matches!(c, Cue::Crack { .. }))
                .count()
        };
        assert_eq!(cracks(&sounds.step(&[(1, contact(1.0, 0.0))])), 0);
        assert_eq!(cracks(&sounds.step(&[(1, contact(5.0, 0.0))])), 1);
        assert_eq!(cracks(&sounds.step(&[(1, contact(5.0, 0.0))])), 0);
        assert_eq!(cracks(&sounds.step(&[(1, contact(30.0, 0.0))])), 1);
        assert_eq!(cracks(&sounds.step(&[(2, contact(5.0, 0.0))])), 1);
        for _ in 0..CRACK_GAP {
            sounds.step(&[]);
        }
        assert_eq!(cracks(&sounds.step(&[(1, contact(5.0, 0.0))])), 1);
        // A pile-up: the loudest few, once the last cracks have rung out.
        for _ in 0..RING_TICKS {
            sounds.step(&[]);
        }
        let pile: Vec<_> = (10..20).map(|k| (k, contact(k as f32, 0.0))).collect();
        assert_eq!(cracks(&sounds.step(&pile)), MOST_CRACKS);
        assert!(crack_loudness(HIT_FROM) > 0.0 && crack_loudness(100.0) <= 1.0);
    }

    #[test]
    fn a_scrape_grinds_through_gaps_then_ends() {
        let mut sounds = ImpactSounds::new();
        let scrape = [(7, contact(0.0, 20.0))];
        assert_eq!(sounds.step(&[(7, contact(0.0, 2.0))]).len(), 0);
        for _ in 0..5 {
            let cues = sounds.step(&scrape);
            assert!(matches!(cues[..], [Cue::Grind { key: 7, .. }]));
        }
        let mut loudness = 1.0;
        for _ in 0..SCRAPE_GAP {
            let cues = sounds.step(&[]);
            let Cue::Grind { loudness: now, .. } = cues[0] else {
                panic!("{cues:?}")
            };
            assert!(now < loudness);
            loudness = now;
        }
        assert_eq!(sounds.step(&[]), vec![Cue::GrindEnd { key: 7 }]);
        assert_eq!(sounds.grinding(), 0);
        let many: Vec<_> = (0..10).map(|k| (k, contact(0.0, 20.0))).collect();
        sounds.step(&many);
        assert_eq!(sounds.grinding(), MOST_GRINDS);
    }

    #[test]
    fn out_of_range_levels_are_reset() {
        let (settings, notes) = SoundSettings {
            nitro: 9.0,
            impacts: f32::NAN,
            bass: -1.0,
            ..SoundSettings::default()
        }
        .checked();
        assert_eq!(settings, SoundSettings::default());
        assert_eq!(notes.len(), 3);
    }

    /// Writes the sounds to `NITRO_SOUNDS_DIR` as WAV files, to listen to them without the game:
    /// `NITRO_SOUNDS_DIR=... cargo test -p open-pod-nitro write_wavs -- --ignored`.
    #[test]
    #[ignore = "writes files"]
    fn write_wavs() {
        let dir = std::path::PathBuf::from(std::env::var("NITRO_SOUNDS_DIR").unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        let looped: Vec<f32> = scrape().repeat(3);
        let mut sounds = vec![
            ("nitro-nos".to_owned(), nos()),
            ("frottement-3s".to_owned(), looped),
        ];
        let tiers = ["1-leger", "2-moyen", "3-fort"];
        for (design, name) in [
            (Design::Thud, "A-sourd"),
            (Design::Body, "B-carrosserie"),
            (Design::Rumble, "C-grondement"),
        ] {
            for (tier, tier_name) in tiers.iter().enumerate() {
                let frames = crack_of(design, 1, tier, 1.0);
                sounds.push((format!("impact-{name}-{tier_name}"), frames));
            }
        }
        for bass in [0.0, 2.0] {
            let frames = crack(1, TIERS - 1, bass);
            sounds.push((format!("impact-choisi-3-fort-bass-{bass}"), frames));
        }
        for (name, frames) in sounds {
            std::fs::write(dir.join(format!("{name}.wav")), wav(&frames)).unwrap();
        }
    }

    fn wav(frames: &[f32]) -> Vec<u8> {
        let data = (frames.len() * 2) as u32;
        let mut out = Vec::new();
        out.extend(b"RIFF");
        out.extend((36 + data).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16_u32.to_le_bytes());
        out.extend(1_u16.to_le_bytes());
        out.extend(1_u16.to_le_bytes());
        out.extend(RATE.to_le_bytes());
        out.extend((RATE * 2).to_le_bytes());
        out.extend(2_u16.to_le_bytes());
        out.extend(16_u16.to_le_bytes());
        out.extend(b"data");
        out.extend(data.to_le_bytes());
        for v in frames {
            out.extend(((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
        out
    }
}
