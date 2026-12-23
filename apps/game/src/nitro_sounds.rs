// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro in the game: its own sounds (`open-pod-nitro::sounds`, `docs/nitro/sounds.md`),
//! played through the race's mixer beside the game's: the nitro's rush when it fires, a crack
//! for each hit and a grind for each scrape, as the sparks fly. They are heard from the nearest
//! view's camera, placed as the game places its own; `nitro.toml`'s `[sounds]` sets their levels
//! or turns them off. Only heard: nothing goes back to the simulation.

use std::collections::HashMap;
use std::sync::Arc;

use open_pod_audio::{
    Command, Listener, Sample, VoiceId, VoiceParams, distance_gain, pan, rear_gain, stereo_gains,
};
use open_pod_data::{AssetSource, GameData};
use open_pod_nitro::sounds::{self, CRACKS, RATE, TIERS};
use open_pod_nitro::{Cue, Impact, ImpactSounds, SoundSettings};

/// Voice ids of their own, far above the game director's, which counts up from 1.
const FIRST_VOICE: u64 = 1 << 62;
/// The game's loudest event volume, and its middle pan.
const FULL: f32 = 127.0;
const MIDDLE: f32 = 64.0;
/// The rush is heard as the player's own car's, a little under the loudest.
const NOS_LEVEL: f32 = 0.8;
/// A crack at full strength, near: about the game's own crash.
const CRACK_LEVEL: f32 = 1.0;
/// A grind under the cracks.
const GRIND_LEVEL: f32 = 0.6;
/// Fake ids for the samples: they come from no bank.
const NITRO_RESOURCE: u16 = 0xF000;

/// The race's Nitro sounds.
pub(crate) struct NitroSounds {
    settings: SoundSettings,
    nos: Arc<Sample>,
    cracks: Vec<Arc<Sample>>,
    grind: Arc<Sample>,
    impacts: ImpactSounds,
    /// The grinds playing, by scrape key.
    grinds: HashMap<u64, VoiceId>,
    next_voice: u64,
    commands: Vec<Command>,
}

fn sample(resource: u16, frames: Vec<f32>, looping: bool, volume: f32) -> Arc<Sample> {
    let loop_range = looping.then_some(0..frames.len());
    Arc::new(Sample {
        resource,
        frames,
        loop_range,
        rate: RATE as f32,
        volume,
    })
}

impl NitroSounds {
    /// The race's, unless `nitro.toml` turns them off.
    pub(crate) fn for_race<S: AssetSource>(data: &GameData<S>) -> Option<Self> {
        Self::with(crate::nitro::nitro_config(data).sounds)
    }

    fn with(settings: SoundSettings) -> Option<Self> {
        if !settings.enabled {
            log::info!("Nitro: own sounds off");
            return None;
        }
        log::info!(
            "Nitro: own sounds on, nitro {} impacts {} bass {}",
            settings.nitro,
            settings.impacts,
            settings.bass
        );
        Some(Self {
            nos: sample(NITRO_RESOURCE, sounds::nos(), false, NOS_LEVEL),
            // By variant, then tier: `variant * TIERS + tier`.
            cracks: (0..CRACKS * TIERS)
                .map(|k| {
                    let frames = sounds::crack(k / TIERS, k % TIERS, settings.bass);
                    sample(NITRO_RESOURCE + 1 + k as u16, frames, false, CRACK_LEVEL)
                })
                .collect(),
            grind: sample(NITRO_RESOURCE + 0x40, sounds::scrape(), true, GRIND_LEVEL),
            settings,
            impacts: ImpactSounds::new(),
            grinds: HashMap::new(),
            next_voice: FIRST_VOICE,
            commands: Vec::new(),
        })
    }

    fn new_voice(&mut self) -> VoiceId {
        self.next_voice += 1;
        VoiceId(self.next_voice)
    }

    /// The nitro fired: its rush, heard as the player's own car's, in the middle.
    pub(crate) fn nitro_fired(&mut self) {
        if self.settings.nitro <= 0.0 {
            return;
        }
        let (left, right) = stereo_gains(
            FULL * self.nos.volume * self.settings.nitro.min(2.0),
            MIDDLE,
        );
        let id = self.new_voice();
        self.commands.push(Command::Start {
            id,
            sample: self.nos.clone(),
            params: VoiceParams {
                left,
                right,
                rate: 1.0,
                rear: 0.0,
            },
        });
    }

    /// A tick's contacts, keyed one grind a key: their cracks and grinds.
    pub(crate) fn hear(&mut self, contacts: &[(u64, Impact)], listeners: &[Listener]) {
        let level = self.settings.impacts;
        for cue in self.impacts.step(contacts) {
            match cue {
                Cue::Crack {
                    at,
                    loudness,
                    pitch,
                    variant,
                    tier,
                } => {
                    if level <= 0.0 {
                        continue;
                    }
                    let index = (variant % CRACKS) * TIERS + tier.min(TIERS - 1);
                    let sample = self.cracks[index].clone();
                    let mut params = placed(&sample, at, listeners, loudness * level, pitch);
                    // Kept in front: the Dolby mix's rear is band-limited to 100-7000 Hz and
                    // would take the boom away; a boom has no direction anyway.
                    params.rear = 0.0;
                    let id = self.new_voice();
                    self.commands.push(Command::Start { id, sample, params });
                }
                Cue::Grind {
                    key,
                    at,
                    loudness,
                    pitch,
                } => {
                    let params = placed(&self.grind, at, listeners, loudness * level, pitch);
                    if let Some(&id) = self.grinds.get(&key) {
                        self.commands.push(Command::Update { id, params });
                    } else {
                        let id = self.new_voice();
                        self.grinds.insert(key, id);
                        self.commands.push(Command::Start {
                            id,
                            sample: self.grind.clone(),
                            params,
                        });
                    }
                }
                Cue::GrindEnd { key } => {
                    if let Some(id) = self.grinds.remove(&key) {
                        self.commands.push(Command::Stop(id));
                    }
                }
            }
        }
    }

    /// The commands so far, for the race's mixer.
    pub(crate) fn drain(&mut self) -> std::vec::Drain<'_, Command> {
        self.commands.drain(..)
    }
}

/// A sound at `at` as the game places its own (`open_pod_audio`'s director): from the nearest
/// listener, fainter with distance, panned, rear for the surround.
fn placed(
    sample: &Sample,
    at: [f32; 3],
    listeners: &[Listener],
    level: f32,
    rate: f32,
) -> VoiceParams {
    let distance = |l: &&Listener| -> f32 { (0..3).map(|i| (at[i] - l.position[i]).powi(2)).sum() };
    let listener = (listeners.iter())
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .copied()
        .unwrap_or_default();
    let offset = std::array::from_fn(|i| at[i] - listener.position[i]);
    let volume = distance_gain(offset) * sample.volume * level;
    let (left, right) = stereo_gains(volume, pan(offset, listener.right));
    VoiceParams {
        left,
        right,
        rate,
        rear: rear_gain(offset, listener.forward),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contact(approach: f32, slide: f32) -> Impact {
        Impact {
            at: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            approach,
            slide: [slide, 0.0, 0.0],
            velocity: [slide, 0.0, 0.0],
            between_cars: false,
        }
    }

    #[test]
    fn off_in_nitro_toml_means_none() {
        let off = SoundSettings {
            enabled: false,
            ..SoundSettings::default()
        };
        assert!(NitroSounds::with(off).is_none());
    }

    /// A hard hit plays the deep crack, a light one the short; behind the camera, its boom
    /// stays out of the Dolby rear.
    #[test]
    fn harder_hits_play_deeper_cracks_kept_in_front() {
        let mut sounds = NitroSounds::with(SoundSettings::default()).unwrap();
        let listener = [Listener {
            forward: [1.0, 0.0, 0.0],
            right: [0.0, -1.0, 0.0],
            ..Listener::default()
        }];
        let mut behind = contact(30.0, 0.0);
        behind.at = [-20.0, 0.0, 0.0];
        sounds.hear(&[(1, contact(2.0, 0.0)), (2, behind)], &listener);
        let starts: Vec<(usize, f32)> = sounds
            .drain()
            .filter_map(|c| match c {
                Command::Start { sample, params, .. } => Some((sample.frames.len(), params.rear)),
                _ => None,
            })
            .collect();
        assert_eq!(starts.len(), 2);
        // The loudest first: the hard hit's, longer.
        assert!(starts[0].0 > starts[1].0);
        assert!(starts.iter().all(|&(_, rear)| rear == 0.0));
    }

    /// A hit starts a crack; a scrape starts one grind, moves it, then stops it.
    #[test]
    fn hits_and_scrapes_become_voices() {
        let mut sounds = NitroSounds::with(SoundSettings::default()).unwrap();
        let listener = [Listener::default()];
        sounds.nitro_fired();
        sounds.hear(&[(1, contact(10.0, 0.0))], &listener);
        let started: Vec<_> = sounds.drain().collect();
        assert_eq!(started.len(), 2);
        assert!(started.iter().all(|c| matches!(c, Command::Start { .. })));

        sounds.hear(&[(2, contact(0.0, 20.0))], &listener);
        sounds.hear(&[(2, contact(0.0, 20.0))], &listener);
        let grinding: Vec<_> = sounds.drain().collect();
        assert!(matches!(
            grinding[..],
            [Command::Start { .. }, Command::Update { .. }]
        ));
        for _ in 0..=open_pod_nitro::impacts::SCRAPE_GAP {
            sounds.hear(&[], &listener);
        }
        assert!(matches!(sounds.drain().next_back(), Some(Command::Stop(_))));
        assert!(sounds.grinds.is_empty());
    }

    /// Voices never take the game director's numbers.
    #[test]
    fn its_voices_are_its_own() {
        let mut sounds = NitroSounds::with(SoundSettings::default()).unwrap();
        sounds.nitro_fired();
        let Some(Command::Start { id, .. }) = sounds.drain().next() else {
            panic!("no start")
        };
        assert!(id.0 > FIRST_VOICE);
    }

    /// At 0 the rush and the cracks are silent; a grind still runs, silent, to keep its voice.
    #[test]
    fn level_zero_is_silent() {
        let mut sounds = NitroSounds::with(SoundSettings {
            nitro: 0.0,
            impacts: 0.0,
            ..SoundSettings::default()
        })
        .unwrap();
        sounds.nitro_fired();
        sounds.hear(&[(1, contact(10.0, 0.0))], &[Listener::default()]);
        assert_eq!(sounds.drain().count(), 0);
    }
}
