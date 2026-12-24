// SPDX-License-Identifier: GPL-3.0-or-later
//! `[music]`: the player's own music, a file per track (`docs/nitro/nitro.toml.example`), in
//! place of the game's one race music. Only the choice of the file is here; the game decodes
//! and plays it. No music comes with Nitro.
//!
//! ```text
//!  [music.tracks] BELTANE ─▶ NITRO/MUSIC/BELTANE.mp3 ─▶ [music] default ─▶ the game's music
//!       named there             a file of its name        any other track
//! ```

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// The music's folder by default, in the installation: beside the program, else beside the
/// save folder.
pub const MUSIC_DIR: &str = "NITRO/MUSIC";
/// The files taken by a track's name alone, by preference. A file named in `nitro.toml` may
/// have any extension `FFmpeg` reads.
const EXTENSIONS: [&str; 6] = ["mp3", "ogg", "opus", "flac", "m4a", "wav"];
/// In place of a file: the game's music.
const ORIGINAL: &str = "original";
/// The loudest a song's own volume goes: four times its file's level.
const MAX_VOLUME: f32 = 4.0;

/// `[music]` in `nitro.toml`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MusicSettings {
    /// The player's music at all. Off: the game's only.
    pub enabled: bool,
    /// The files' folder, absolute or relative to the save folder. None: [`MUSIC_DIR`] of the
    /// installation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    /// The music of the tracks without one of their own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<MusicEntry>,
    /// The music of some tracks, by file name (case ignored).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tracks: BTreeMap<String, MusicEntry>,
}

impl Default for MusicSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            folder: None,
            default: None,
            tracks: BTreeMap::new(),
        }
    }
}

/// A track's music in the file: `"a file.mp3"`, `{ file = "a file.mp3", volume = 0.8 }` or
/// `"original"`.
#[derive(Clone, Debug, PartialEq)]
pub enum MusicEntry {
    /// The game's music, whatever else there is for the track.
    Original,
    /// A file of the player's.
    Song {
        /// In the music's folder, or absolute. None (`""` or left out): the file of the track's
        /// name, if there is one, at this volume.
        file: Option<PathBuf>,
        /// Its volume, 0 (silent) to 4, times the options' one: 1 plays the file as it is.
        volume: f32,
    },
}

/// The long form of a [`MusicEntry`].
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EntryTable {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<PathBuf>,
    #[serde(default = "full_volume")]
    volume: f32,
}

const fn full_volume() -> f32 {
    1.0
}

impl MusicEntry {
    fn named(file: &str) -> Self {
        let file = file.trim();
        if file.eq_ignore_ascii_case(ORIGINAL) {
            return Self::Original;
        }
        Self::Song {
            file: (!file.is_empty()).then(|| PathBuf::from(file)),
            volume: full_volume(),
        }
    }
}

impl Serialize for MusicEntry {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Original => serializer.serialize_str(ORIGINAL),
            Self::Song { file, volume } => EntryTable {
                file: file.clone(),
                volume: *volume,
            }
            .serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for MusicEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entry;
        impl<'de> de::Visitor<'de> for Entry {
            type Value = MusicEntry;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a file's name, \"original\" or { file = \"…\", volume = 1.0 }")
            }

            fn visit_str<E: de::Error>(self, file: &str) -> Result<MusicEntry, E> {
                Ok(MusicEntry::named(file))
            }

            fn visit_map<A: de::MapAccess<'de>>(self, map: A) -> Result<MusicEntry, A::Error> {
                let table = EntryTable::deserialize(de::value::MapAccessDeserializer::new(map))?;
                let named = table.file.as_deref().and_then(Path::to_str).unwrap_or("");
                Ok(match MusicEntry::named(named) {
                    MusicEntry::Song { file, .. } => MusicEntry::Song {
                        file,
                        volume: table.volume,
                    },
                    MusicEntry::Original => MusicEntry::Original,
                })
            }
        }
        deserializer.deserialize_any(Entry)
    }
}

/// A file of the player's to play in a race.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    /// The file.
    pub path: PathBuf,
    /// Its own volume, times the options' one.
    pub volume: f32,
}

/// `nitro.toml` names a file that is not there.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("no file {}", .0.display())]
pub struct MissingSong(pub PathBuf);

impl MusicSettings {
    /// The files' folder: a relative one is taken from `save_dir`. Unset, [`MUSIC_DIR`] beside
    /// the program (`program_dir`) if it is there, else beside `save_dir`.
    #[must_use]
    pub fn folder(&self, save_dir: &Path, program_dir: Option<&Path>) -> PathBuf {
        if let Some(folder) = &self.folder {
            return save_dir.join(folder);
        }
        program_dir
            .map(|dir| dir.join(MUSIC_DIR))
            .filter(|dir| dir.is_dir())
            .unwrap_or_else(|| save_dir.join("..").join(MUSIC_DIR))
    }

    /// The player's music for the track whose file name is `track`; `None` for the game's.
    pub fn song(&self, folder: &Path, track: &str) -> Result<Option<Song>, MissingSong> {
        if !self.enabled {
            return Ok(None);
        }
        let entry = (self.tracks.iter())
            .find(|(name, _)| name.eq_ignore_ascii_case(track))
            .map(|(_, entry)| entry);
        let own_volume = match entry {
            Some(MusicEntry::Original) => return Ok(None),
            Some(MusicEntry::Song {
                file: Some(file),
                volume,
            }) => return find(folder, file, *volume).map(Some),
            Some(MusicEntry::Song { file: None, volume }) => *volume,
            None => full_volume(),
        };
        if let Some(path) = named_after(folder, track) {
            return Ok(Some(Song {
                path,
                volume: own_volume,
            }));
        }
        match &self.default {
            Some(MusicEntry::Song {
                file: Some(file),
                volume,
            }) => find(folder, file, *volume).map(Some),
            _ => Ok(None),
        }
    }

    /// Some track may have music of the player's: a file is named, or one is in the folder.
    #[must_use]
    pub fn offers_any(&self, folder: &Path) -> bool {
        let names_a_file =
            |entry: &MusicEntry| matches!(entry, MusicEntry::Song { file: Some(_), .. });
        self.enabled
            && (self.default.iter().any(names_a_file)
                || self.tracks.values().any(names_a_file)
                || files(folder).any(|path| preference(&path).is_some()))
    }

    /// The volumes brought into range, with a note for each that was not.
    #[must_use]
    pub fn checked(mut self) -> (Self, Vec<String>) {
        let mut notes = Vec::new();
        let default = self.default.iter_mut().map(|entry| ("default", entry));
        let tracks = (self.tracks.iter_mut()).map(|(name, entry)| (name.as_str(), entry));
        for (name, entry) in default.chain(tracks) {
            if let MusicEntry::Song { volume, .. } = entry
                && !(volume.is_finite() && (0.0..=MAX_VOLUME).contains(volume))
            {
                notes.push(format!(
                    "music {name} volume {volume} not in [0, {MAX_VOLUME}]: 1"
                ));
                *volume = full_volume();
            }
        }
        (self, notes)
    }
}

/// The file named in `nitro.toml`. Its extension may be left out: Windows hides it. A name in
/// another case is found too, where the system tells them apart (Linux).
fn find(folder: &Path, file: &Path, volume: f32) -> Result<Song, MissingSong> {
    let path = folder.join(file);
    let with = |extension: &str| {
        let mut name = OsString::from(&path);
        name.push(".");
        name.push(extension);
        PathBuf::from(name)
    };
    let names: Vec<PathBuf> = std::iter::once(path.clone())
        .chain(EXTENSIONS.into_iter().map(with))
        .collect();
    let exact = names.iter().find(|path| path.is_file()).cloned();
    match exact.or_else(|| names.iter().find_map(|path| in_any_case(path))) {
        Some(path) => Ok(Song { path, volume }),
        None => Err(MissingSong(path)),
    }
}

/// The file of this name in any case, in the path's folder; the first by name if several.
fn in_any_case(path: &Path) -> Option<PathBuf> {
    let lower = |path: &Path| Some(path.file_name()?.to_str()?.to_lowercase());
    let name = lower(path)?;
    files(path.parent()?)
        .filter(|file| lower(file).as_ref() == Some(&name))
        .min()
}

/// The folder's file named after the track, in any case.
fn named_after(folder: &Path, track: &str) -> Option<PathBuf> {
    files(folder)
        .filter(|path| {
            (path.file_stem().and_then(|stem| stem.to_str()))
                .is_some_and(|stem| stem.eq_ignore_ascii_case(track))
        })
        .filter_map(|path| Some((preference(&path)?, path)))
        .min()
        .map(|(_, path)| path)
}

/// The place of the file's extension in [`EXTENSIONS`].
fn preference(path: &Path) -> Option<usize> {
    let extension = path.extension()?.to_str()?;
    (EXTENSIONS.iter()).position(|known| known.eq_ignore_ascii_case(extension))
}

fn files(folder: &Path) -> impl Iterator<Item = PathBuf> {
    (fs::read_dir(folder).into_iter().flatten())
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NitroConfig;

    /// A folder of empty files, gone at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str, files: &[&str]) -> Self {
            let dir = std::env::temp_dir().join(format!("nitro-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            for file in files {
                fs::write(dir.join(file), []).unwrap();
            }
            Self(dir)
        }

        /// The file chosen for the track, and its volume.
        fn song(&self, settings: &MusicSettings, track: &str) -> Option<(String, f32)> {
            let song = settings.song(&self.0, track).unwrap()?;
            let name = song.path.file_name().unwrap().to_str().unwrap().to_owned();
            Some((name, song.volume))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn settings(text: &str) -> MusicSettings {
        NitroConfig::from_toml(text).unwrap().music
    }

    #[test]
    fn without_settings_or_files_the_games_music_stays() {
        let empty = Folder::new("music-empty", &["notes.txt"]);
        let settings = MusicSettings::default();
        assert_eq!(empty.song(&settings, "BELTANE"), None);
        assert!(!settings.offers_any(&empty.0));
        let nowhere = empty.0.join("nowhere");
        assert_eq!(settings.song(&nowhere, "BELTANE"), Ok(None));
        assert!(!settings.offers_any(&nowhere));
    }

    /// What Linux needs, tried on every system: the names as the folder has them.
    #[test]
    fn a_name_in_another_case_is_found() {
        let folder = Folder::new("music-case", &["zed.MP3", "Été.Ogg"]);
        let found = |name: &str| {
            let path = in_any_case(&folder.0.join(name))?;
            Some(path.file_name()?.to_str()?.to_owned())
        };
        assert_eq!(found("ZED.mp3").as_deref(), Some("zed.MP3"));
        assert_eq!(found("été.ogg").as_deref(), Some("Été.Ogg"));
        assert_eq!(found("zed"), None);
        assert_eq!(found("nowhere/zed.mp3"), None);
    }

    /// The track's entry, then the file of its name, then the default.
    #[test]
    fn each_track_takes_its_music() {
        let folder = Folder::new(
            "music-order",
            &[
                "Été à Rio.mp3",
                "zed.MP3",
                "ZED.wav",
                "Arcade.ogg",
                "all.mp3",
            ],
        );
        let settings = settings(
            "[music]\ndefault = { file = \"all.mp3\", volume = 0.5 }\n\
             [music.tracks]\nBeltane = \"Été à Rio.mp3\"\n\
             ARCADE = { volume = 0.7 }\nLOON = \"original\"\nROC = \"\"\n\
             CITY = { file = \"zed\", volume = 2 }\n",
        );
        assert!(settings.offers_any(&folder.0));
        assert_eq!(
            folder.song(&settings, "BELTANE"),
            Some(("Été à Rio.mp3".to_owned(), 1.0))
        );
        assert_eq!(
            folder.song(&settings, "ZED"),
            Some(("zed.MP3".to_owned(), 1.0))
        );
        assert_eq!(
            folder.song(&settings, "ARCADE"),
            Some(("Arcade.ogg".to_owned(), 0.7))
        );
        assert_eq!(folder.song(&settings, "LOON"), None);
        assert_eq!(
            folder.song(&settings, "ROC"),
            Some(("all.mp3".to_owned(), 0.5))
        );
        assert_eq!(
            folder.song(&settings, "HQ"),
            Some(("all.mp3".to_owned(), 0.5))
        );
        // The extension left out.
        let city = folder.song(&settings, "CITY").unwrap();
        assert!(city.0.eq_ignore_ascii_case("zed.mp3"), "{city:?}");
        assert_eq!(city.1, 2.0);

        let off = MusicSettings {
            enabled: false,
            ..settings
        };
        assert_eq!(folder.song(&off, "ZED"), None);
        assert!(!off.offers_any(&folder.0));
    }

    /// A file named but not there is an error, for the log; never another file in its place.
    #[test]
    fn a_missing_file_is_reported() {
        let folder = Folder::new("music-missing", &["BELTANE.mp3"]);
        let settings =
            settings("[music]\ndefault = \"gone.mp3\"\n[music.tracks]\nBELTANE = \"typo.mp3\"\n");
        for (track, file) in [("BELTANE", "typo.mp3"), ("ZED", "gone.mp3")] {
            let missing = MissingSong(folder.0.join(file));
            assert_eq!(settings.song(&folder.0, track), Err(missing));
        }
    }

    #[test]
    fn the_folder_is_the_installations_unless_set() {
        let install = Folder::new("music-install", &[]);
        let save = install.0.join("SAVES");
        let settings = MusicSettings::default();
        let beside_saves = save.join("..").join(MUSIC_DIR);
        assert_eq!(settings.folder(&save, None), beside_saves);
        assert_eq!(settings.folder(&save, Some(&install.0)), beside_saves);
        let own = install.0.join(MUSIC_DIR);
        fs::create_dir_all(&own).unwrap();
        assert_eq!(settings.folder(&save, Some(&install.0)), own);
        let set = super::tests::settings("[music]\nfolder = \"mine\"\n");
        assert_eq!(set.folder(&save, Some(&install.0)), save.join("mine"));
    }

    #[test]
    fn the_section_reads_and_checks() {
        let text = "[music]\nfolder = \"m\"\ndefault = \"a.mp3\"\n[music.tracks]\n\
                    ZED = { file = \"b.mp3\", volume = 9.0 }\nROC = \"Original\"\n";
        let config = NitroConfig::from_toml(text).unwrap();
        assert_eq!(NitroConfig::from_toml(&config.to_toml()).unwrap(), config);
        let (checked, notes) = config.music.checked();
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert_eq!(checked.tracks["ZED"], MusicEntry::named("b.mp3"));
        assert_eq!(checked.tracks["ROC"], MusicEntry::Original);
        for bad in [
            "[music]\nfile = \"a.mp3\"\n",
            "[music.tracks]\nZED = 3\n",
            "[music.tracks]\nZED = { file = \"a.mp3\", gain = 1.0 }\n",
        ] {
            assert!(NitroConfig::from_toml(bad).is_err(), "{bad}");
        }
    }
}
