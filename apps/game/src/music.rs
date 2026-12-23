// SPDX-License-Identifier: GPL-3.0-or-later
//! The race music: the CD's track 2, which GOG's release plays from `Track02.mp3`. A thread decodes
//! the file ahead into a queue the device plays; at the file's end it starts again, as the CD
//! sequence loops. Open-Pod Nitro: a race may have the player's own music instead (`[music]` in
//! `nitro.toml`), chosen as it starts; one that cannot be read gives way to the game's.
//!
//! ```text
//!  race's start ─ song or none ─▶ ┐
//!  director ─ Music::Play/Stop ─▶ decoder thread ─ frames ─▶ queue ─▶ device (music volume)
//! ```

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use open_pod_audio::Music;
use open_pod_nitro::Song;
use open_pod_video::Music as MusicFile;

use crate::speakers::OUTPUT_RATE;

/// Interleaved stereo.
const CHANNELS: usize = 2;
/// Decoded ahead of the device: half a second.
const LEAD_FRAMES: usize = OUTPUT_RATE as usize / 2;
/// How long the thread sleeps with the queue full or nothing to play.
const IDLE: Duration = Duration::from_millis(20);

/// Whether the race music plays, when the game folder has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Playback {
    On,
    Off,
}

/// Where the music comes from.
#[derive(Clone, Debug, Default)]
pub(crate) struct MusicSources {
    /// The game's, if its folder has it.
    pub(crate) original: Option<PathBuf>,
    /// Open-Pod Nitro: some races may have the player's own.
    pub(crate) songs: bool,
}

/// What the decoder thread is asked.
enum Request {
    /// The next music played: the player's, or the game's.
    Choose(Option<Song>),
    Music(Music),
}

/// The music's way to the device. Without a file it stays silent.
#[derive(Clone, Default)]
pub(crate) struct MusicSound {
    queue: Arc<Mutex<VecDeque<f32>>>,
    /// To the decoder thread.
    requests: Option<Sender<Request>>,
    /// There is music to play, as far as is known at the start.
    present: bool,
}

impl MusicSound {
    /// Starts the decoder thread.
    pub(crate) fn decode(&mut self, sources: MusicSources) {
        let (requests, incoming) = mpsc::channel();
        let queue = self.queue.clone();
        let present = sources.original.is_some() || sources.songs;
        let spawned = thread::Builder::new()
            .name("music".into())
            .spawn(move || decode(Player::new(sources.original), &incoming, &queue));
        match spawned {
            Ok(_) => {
                self.requests = Some(requests);
                self.present = present;
            }
            Err(error) => log::warn!("no music: {error}"),
        }
    }

    /// There is music to play.
    pub(crate) fn present(&self) -> bool {
        self.present
    }

    /// The decoder thread runs: music can be chosen.
    pub(crate) fn running(&self) -> bool {
        self.requests.is_some()
    }

    /// The music played from the next [`Music::Play`] on: the player's, or the game's.
    pub(crate) fn choose(&self, song: Option<Song>) {
        self.send(Request::Choose(song));
    }

    /// Plays from the start, or stops.
    pub(crate) fn request(&self, music: Music) {
        self.send(Request::Music(music));
    }

    /// Only fails when the thread has gone: then there is no music anyway.
    fn send(&self, request: Request) {
        if let Some(requests) = &self.requests {
            let _ = requests.send(request);
        }
    }

    /// The device's side: adds what is queued, up to a block, at `gain`.
    pub(crate) fn play(&self, block: &mut [f32], gain: f32) {
        let mut queue = self.lock();
        let count = block.len().min(queue.len());
        for (out, sample) in block.iter_mut().zip(queue.drain(..count)) {
            *out += sample * gain;
        }
    }

    #[cfg(test)]
    pub(crate) fn queue(&self, frames: &[f32]) {
        self.lock().extend(frames);
    }

    fn lock(&self) -> MutexGuard<'_, VecDeque<f32>> {
        lock(&self.queue)
    }
}

fn lock(queue: &Mutex<VecDeque<f32>>) -> MutexGuard<'_, VecDeque<f32>> {
    queue.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The decoder thread: follows the requests, keeps the queue [`LEAD_FRAMES`] ahead, and
/// opens the file again at its end. Ends with the speakers.
fn decode(mut player: Player, requests: &Receiver<Request>, queue: &Mutex<VecDeque<f32>>) {
    loop {
        // Waits for a request only with nothing to decode.
        let busy = player.playing.is_some() && lock(queue).len() / CHANNELS < LEAD_FRAMES;
        let request = if busy {
            match requests.try_recv() {
                Ok(request) => Some(request),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return,
            }
        } else {
            match requests.recv_timeout(IDLE) {
                Ok(request) => Some(request),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        match request {
            Some(Request::Choose(song)) => player.song = song,
            Some(Request::Music(music)) => {
                lock(queue).clear();
                match music {
                    Music::Play => player.play(),
                    Music::Stop => player.playing = None,
                }
            }
            None if busy => {
                if let Some(frames) = player.next() {
                    lock(queue).extend(frames);
                }
            }
            None => {}
        }
    }
}

/// The decoder thread's music.
struct Player {
    /// The game's.
    original: Option<PathBuf>,
    /// The player's, chosen for the race.
    song: Option<Song>,
    playing: Option<Playing>,
}

/// A file being played.
struct Playing {
    file: MusicFile,
    path: PathBuf,
    /// Its own volume, before the options' one.
    volume: f32,
    /// It gave some sound: one that gives none is not started over for ever.
    heard: bool,
}

impl Player {
    fn new(original: Option<PathBuf>) -> Self {
        Self {
            original,
            song: None,
            playing: None,
        }
    }

    /// From the start: the player's music, else the game's.
    fn play(&mut self) {
        self.playing = None;
        while self.playing.is_none() {
            let (path, volume) = match (&self.song, &self.original) {
                (Some(song), _) => (song.path.clone(), song.volume),
                (None, Some(path)) => (path.clone(), 1.0),
                (None, None) => return,
            };
            match open(&path) {
                Ok(file) => {
                    log::info!("music: playing {} at volume {volume}", path.display());
                    self.playing = Some(Playing {
                        file,
                        path,
                        volume,
                        heard: false,
                    });
                }
                Err(error) => {
                    log::warn!("music {} not played: {error}", path.display());
                    // The game's in its place, unless that was it.
                    if self.song.take().is_none() {
                        return;
                    }
                }
            }
        }
    }

    /// The next frames, at the file's volume; none while it starts over or gives way.
    fn next(&mut self) -> Option<Vec<f32>> {
        let playing = self.playing.as_mut()?;
        let error = match playing.file.decode() {
            Ok(Some(mut frames)) => {
                playing.heard |= !frames.is_empty();
                for sample in &mut frames {
                    *sample *= playing.volume;
                }
                return Some(frames);
            }
            Ok(None) if playing.heard => match open(&playing.path) {
                Ok(file) => {
                    log::debug!("music: {} from its start again", playing.path.display());
                    playing.file = file;
                    return None;
                }
                Err(error) => error,
            },
            Ok(None) => "no sound in the file".to_owned(),
            Err(error) => error.to_string(),
        };
        log::warn!("music {} stopped: {error}", playing.path.display());
        self.playing = None;
        if self.song.take().is_some() {
            self.play();
        }
        None
    }
}

fn open(path: &Path) -> Result<MusicFile, String> {
    // FFmpeg takes its paths as UTF-8.
    if path.to_str().is_none() {
        return Err("its path is not Unicode".to_owned());
    }
    MusicFile::open(path, OUTPUT_RATE).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use open_pod_data::{DirSource, GameData};

    use super::*;

    /// The GOG release's game folder in this repository.
    const GOG_DATA: &str = "context/POD2_0_GOG/DATA";
    const PATIENCE: Duration = Duration::from_secs(5);

    fn gog_music() -> Option<PathBuf> {
        let cwd = std::env::current_dir().ok()?;
        let found = cwd
            .ancestors()
            .map(|dir| dir.join(GOG_DATA))
            .find(|dir| dir.is_dir())
            .and_then(|dir| GameData::new(DirSource::new(dir)).music_path());
        if found.is_none() {
            eprintln!("GOG data not found; skipping real-data test");
        }
        found
    }

    fn waits_for(sound: &MusicSound, done: impl Fn(usize) -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < PATIENCE {
            if done(sound.lock().len()) {
                return true;
            }
            thread::sleep(IDLE);
        }
        false
    }

    /// Played, the thread decodes ahead and no further; stopped, the queue empties.
    #[test]
    fn the_thread_decodes_ahead_and_stops() {
        let Some(path) = gog_music() else { return };
        let mut sound = MusicSound::default();
        sound.decode(MusicSources {
            original: Some(path),
            songs: false,
        });
        assert!(sound.present());
        thread::sleep(IDLE * 3);
        assert_eq!(sound.lock().len(), 0, "nothing before it is asked");

        sound.request(Music::Play);
        assert!(waits_for(&sound, |queued| queued / CHANNELS >= LEAD_FRAMES));
        thread::sleep(IDLE * 3);
        // Ahead by a lead and the last decoded piece at most.
        assert!(sound.lock().len() / CHANNELS < LEAD_FRAMES * 2);

        sound.request(Music::Stop);
        assert!(waits_for(&sound, |queued| queued == 0));
    }

    /// Where the test's sounds are, gone at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("pod-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        /// A 16-bit stereo wave file of `count` frames, all at `level`.
        fn wave(&self, name: &str, level: f32, count: u32) -> PathBuf {
            const RATE: u32 = 48_000;
            let mut bytes = Vec::from(*b"RIFF");
            bytes.extend((36 + count * 4).to_le_bytes());
            bytes.extend(b"WAVEfmt ");
            bytes.extend(16_u32.to_le_bytes());
            bytes.extend([1, 0, 2, 0]);
            bytes.extend(RATE.to_le_bytes());
            bytes.extend((RATE * 4).to_le_bytes());
            bytes.extend([4, 0, 16, 0]);
            bytes.extend(b"data");
            bytes.extend((count * 4).to_le_bytes());
            let sample = (level * f32::from(i16::MAX)) as i16;
            bytes.extend((0..count * 2).flat_map(|_| sample.to_le_bytes()));
            let path = self.0.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn song(path: PathBuf, volume: f32) -> Song {
        Song { path, volume }
    }

    /// The level of the first frames after the resampler has settled, over `pieces` decoded;
    /// `None` when nothing plays.
    fn level(player: &mut Player, pieces: usize) -> Option<f32> {
        let frames: Vec<f32> = (0..pieces)
            .filter_map(|_| player.next())
            .flatten()
            .collect();
        frames.get(frames.len() / 2).copied()
    }

    fn near(level: Option<f32>, wanted: f32) -> bool {
        level.is_some_and(|level| (level - wanted).abs() < 0.02)
    }

    /// The player's music in the game's place, at its own volume, and the game's back.
    #[test]
    fn a_race_takes_its_own_music() {
        let folder = Folder::new("songs");
        let mut player = Player::new(Some(folder.wave("original.wav", 0.8, 48_000)));
        player.play();
        assert!(near(level(&mut player, 4), 0.8));
        player.song = Some(song(folder.wave("Été à Rio.wav", 0.4, 48_000), 0.5));
        player.play();
        assert!(near(level(&mut player, 4), 0.2), "at its volume");
        player.song = None;
        player.play();
        assert!(near(level(&mut player, 4), 0.8));
    }

    /// Missing, not a sound file, or without any sound: the game's plays, or nothing.
    #[test]
    fn unreadable_music_gives_way_to_the_games() {
        let folder = Folder::new("unreadable");
        let original = folder.wave("original.wav", 0.8, 48_000);
        let text = folder.0.join("text.mp3");
        std::fs::write(&text, "not music at all\n".repeat(500)).unwrap();
        let hollow = folder.0.join("hollow.mp3");
        std::fs::write(&hollow, []).unwrap();
        let silent = folder.wave("nothing.wav", 0.4, 0);
        for bad in [folder.0.join("gone.mp3"), text, hollow, silent] {
            let mut player = Player::new(Some(original.clone()));
            player.song = Some(song(bad.clone(), 1.0));
            player.play();
            assert!(near(level(&mut player, 200), 0.8), "{}", bad.display());

            let mut player = Player::new(None);
            player.song = Some(song(bad.clone(), 1.0));
            player.play();
            assert_eq!(level(&mut player, 200), None, "{}", bad.display());
            assert!(player.playing.is_none());
        }
    }

    /// At the file's end it starts again.
    #[test]
    fn music_loops() {
        let folder = Folder::new("loop");
        let mut player = Player::new(None);
        player.song = Some(song(folder.wave("short.wav", 0.5, 4_800), 1.0));
        player.play();
        // A tenth of a second, asked for a whole one.
        let mut frames = 0;
        for _ in 0..1_000 {
            frames += player.next().map_or(0, |piece| piece.len() / CHANNELS);
            if frames >= OUTPUT_RATE as usize {
                return;
            }
        }
        panic!("ended after {frames} frames");
    }

    /// Through the thread: without the game's music, the player's is there and plays; none
    /// chosen, silence.
    #[test]
    fn songs_play_without_the_games_music() {
        let folder = Folder::new("thread");
        let mut sound = MusicSound::default();
        sound.decode(MusicSources {
            original: None,
            songs: true,
        });
        assert!(sound.present() && sound.running());
        sound.request(Music::Play);
        thread::sleep(IDLE * 3);
        assert_eq!(sound.lock().len(), 0);
        sound.choose(Some(song(folder.wave("song.wav", 0.5, 96_000), 1.0)));
        sound.request(Music::Play);
        assert!(waits_for(&sound, |queued| queued / CHANNELS >= LEAD_FRAMES));
        sound.request(Music::Stop);
        assert!(waits_for(&sound, |queued| queued == 0));
    }
}
