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
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            nitro: 1.0,
            impacts: 1.0,
        }
    }
}

impl SoundSettings {
    /// The values brought into their ranges, with what was changed, for the log.
    #[must_use]
    pub fn checked(mut self) -> (Self, Vec<String>) {
        let mut notes = Vec::new();
        for (name, level) in [("nitro", &mut self.nitro), ("impacts", &mut self.impacts)] {
            if !(level.is_finite() && (0.0..=2.0).contains(level)) {
                notes.push(format!("sounds {name} {level} not in [0, 2]: 1"));
                *level = 1.0;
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

/// A hit's crack: a click, a burst of grit and the ring of struck metal over a thud. Each
/// `variant` (taken modulo [`CRACKS`]) rings at its own pitches.
#[must_use]
pub fn crack(variant: usize) -> Vec<f32> {
    const LENGTH: f32 = 0.4;
    const MODES: [(f32, f32, f32); 5] = [
        (1130.0, 0.14, 0.35),
        (2470.0, 0.09, 0.30),
        (3890.0, 0.07, 0.25),
        (5320.0, 0.05, 0.18),
        (7150.0, 0.035, 0.12),
    ];
    let variant = variant % CRACKS;
    let n = frames_of(LENGTH);
    let mut noise = Noise::new(0xC4AC + variant as u32 * 7919);
    let shift = 1.0 + 0.09 * variant as f32 - 0.08;
    let phases: Vec<f32> = MODES
        .iter()
        .map(|_| noise.unit() * std::f32::consts::TAU)
        .collect();
    // The debris' crunch: a few ticks of grit just after the hit.
    let grit: Vec<(f32, f32)> = (0..6)
        .map(|_| (0.012 + noise.unit() * 0.1, 0.15 + noise.unit() * 0.25))
        .collect();
    let mut burst = Filter::default();
    let tau = std::f32::consts::TAU;
    let frames = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let white = noise.next();
            let click = white * (-t / 0.0015).exp();
            let bursted = burst.run(white, 1500.0, 0.7).high * (-t / 0.025).exp() * 0.7;
            let ring: f32 = MODES
                .iter()
                .zip(&phases)
                .map(|(&(f, decay, amp), phase)| {
                    (tau * f * shift * t + phase).sin() * (-t / decay).exp() * amp
                })
                .sum();
            let thud = (tau * 85.0 * shift * t * (1.0 - t)).sin() * (-t / 0.06).exp() * 0.6;
            let crunch: f32 = grit
                .iter()
                .filter(|(at, _)| t >= *at)
                .map(|(at, amp)| white * (-(t - at) / 0.002).exp() * amp)
                .sum();
            click + bursted + ring + thud + crunch
        })
        .collect();
    let mut frames = normalized(frames, 0.9);
    fade_out(&mut frames, 0.03);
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
        for (key, impact) in hits {
            if started == MOST_CRACKS {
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
                pitch: 1.0 + 0.12 * spread,
                variant: (self.tick as usize + key as usize) % CRACKS,
            });
            started += 1;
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
        for (frames, again) in [(nos(), nos()), (crack(1), crack(1)), (scrape(), scrape())] {
            assert!(frames.iter().all(|v| v.is_finite()));
            assert!(peak(&frames) <= 0.9 + 1e-6 && peak(&frames) > 0.5);
            assert_eq!(frames, again);
        }
        assert_ne!(crack(0), crack(1));
        assert_eq!(crack(CRACKS), crack(0));
        // The lead-in is silent, the one-shots end silent.
        for frames in [nos(), crack(2)] {
            assert!(frames[..frames_of(LEAD_IN)].iter().all(|v| *v == 0.0));
            assert_eq!(*frames.last().unwrap(), 0.0);
        }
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
        // A pile-up: the loudest few.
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
            ..SoundSettings::default()
        }
        .checked();
        assert_eq!(settings, SoundSettings::default());
        assert_eq!(notes.len(), 2);
    }

    /// Writes the sounds to `NITRO_SOUNDS_DIR` as WAV files, to listen to them without the game:
    /// `NITRO_SOUNDS_DIR=... cargo test -p open-pod-nitro write_wavs -- --ignored`.
    #[test]
    #[ignore = "writes files"]
    fn write_wavs() {
        let dir = std::path::PathBuf::from(std::env::var("NITRO_SOUNDS_DIR").unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        let looped: Vec<f32> = scrape().repeat(3);
        let mut sounds = vec![("nitro-nos", nos()), ("frottement-3s", looped)];
        for k in 0..CRACKS {
            sounds.push((["crack-1", "crack-2", "crack-3"][k], crack(k)));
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
