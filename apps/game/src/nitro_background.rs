// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: the HD textures made while the menus show (`docs/nitro/hd-generation.md`):
//! every track's and car's of the files the graphics style lists, on a thread of their own,
//! into the cache the races read. With `[textures.generate] enabled`, it starts by itself; the
//! graphics options' HD button starts it (turning the setting on) or stops it, and shows how
//! far it is. A race stops it first ([`stop`]): the race's loading screen makes what its track
//! and cars still lack, and the menus go on afterwards. The menus never wait for it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

use open_pod_data::{DirSource, GameData, Language};
use open_pod_formats::AssetVariant;
use open_pod_menu::FrontEnd;
use open_pod_nitro::NitroConfig;
use open_pod_nitro::hd_generate::{self, GenerateError, HdCache, Progress, Report};

/// Set by the HD button: the races use and make the HD textures this launch, whatever
/// `nitro.toml` said (the button also writes it there).
static ENABLED_BY_BUTTON: AtomicBool = AtomicBool::new(false);

/// The menus' generation.
struct Background {
    /// The game's files and save folder, once the menus open.
    data: Option<GameData<DirSource>>,
    job: Option<Job>,
    /// `nitro.toml` and the save folder, read once per visit of the menus.
    config: Option<(NitroConfig, PathBuf)>,
    /// What the menus show: how the last generation ended.
    state: State,
    /// The player stopped it: not again by itself this launch.
    stopped: bool,
}

/// How the last generation ended.
#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Idle,
    /// Everything made for these files.
    Done(AssetVariant),
    /// Stopped at this fraction.
    Stopped(f32),
    /// No upscaler, or it failed.
    NoTool,
}

struct Job {
    variant: AssetVariant,
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<Progress>>,
    worker: JoinHandle<Result<Report, GenerateError>>,
}

static BACKGROUND: Mutex<Background> = Mutex::new(Background {
    data: None,
    job: None,
    config: None,
    state: State::Idle,
    stopped: false,
});

fn background() -> MutexGuard<'static, Background> {
    BACKGROUND
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether the HD button turned the HD textures on this launch.
pub(crate) fn enabled_by_button() -> bool {
    ENABLED_BY_BUTTON.load(Ordering::Relaxed)
}

/// The game's files, for the menus' generation.
pub(crate) fn set_data(data: &GameData<DirSource>) {
    background().data = Some(data.clone());
}

/// Before a race, and when the game ends: the menus' generation stops (what it made stays in the
/// cache); after a race it goes on when the menus are back.
pub(crate) fn stop() {
    let mut background = background();
    if let Some(job) = background.job.take() {
        job.cancel.store(true, Ordering::Relaxed);
        let fraction = progress_of(&job).fraction;
        let outcome = job.worker.join();
        log::info!(
            "Nitro: HD textures of the menus paused at {:.0} % (a race, or the game's end)",
            fraction * 100.0
        );
        if let Ok(Ok(_)) = outcome {
            background.state = State::Done(job.variant);
        }
    }
    background.config = None;
}

fn progress_of(job: &Job) -> Progress {
    *job.progress
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A menu frame: the HD button's press and words, the generation started, followed or ended.
pub(crate) fn menu_frame(front_end: &mut FrontEnd) {
    let mut background = background();
    let Some(data) = background.data.clone() else {
        return;
    };
    if background.config.is_none() {
        background.config = crate::nitro::config_and_dir(&data);
    }
    let Some((config, dir)) = background.config.clone() else {
        return;
    };
    let variant = crate::look::variant(front_end.settings().graphics.style);
    finish(&mut background);
    let pressed = front_end.take_hd_press();
    let enabled = config.textures.generate.enabled || enabled_by_button();
    if pressed {
        if let Some(job) = &background.job {
            job.cancel.store(true, Ordering::Relaxed);
            background.stopped = true;
        } else {
            background.stopped = false;
            crate::nitro::retry_upscaler();
            if !enabled {
                ENABLED_BY_BUTTON.store(true, Ordering::Relaxed);
                turn_on(&dir);
            }
            start(&mut background, &data, &config, &dir, variant);
        }
    } else if enabled
        && !background.stopped
        && background.job.is_none()
        && background.state != State::Done(variant)
        && background.state != State::NoTool
    {
        start(&mut background, &data, &config, &dir, variant);
    }
    let label = label(&background, front_end.settings().language);
    front_end.set_hd_label(&label);
}

/// The job ended: how.
fn finish(background: &mut Background) {
    if !background
        .job
        .as_ref()
        .is_some_and(|job| job.worker.is_finished())
    {
        return;
    }
    let job = background.job.take().expect("a job");
    let fraction = progress_of(&job).fraction;
    background.state = match job.worker.join() {
        Ok(Ok(report)) => {
            log::info!(
                "Nitro: HD textures of the menus done: {} made, {} already there",
                report.made,
                report.reused
            );
            State::Done(job.variant)
        }
        Ok(Err(GenerateError::Cancelled)) => {
            log::info!(
                "Nitro: HD textures of the menus stopped at {:.0} %",
                fraction * 100.0
            );
            State::Stopped(fraction)
        }
        Ok(Err(error)) => {
            log::warn!("Nitro: HD textures of the menus not made: {error}");
            if matches!(error, GenerateError::Upscaler(_)) {
                crate::nitro::upscaler_unusable();
                State::NoTool
            } else {
                State::Stopped(fraction)
            }
        }
        Err(_) => {
            log::warn!("Nitro: the HD textures' thread failed");
            State::Stopped(fraction)
        }
    };
}

/// Starts making every track's and car's pictures the cache lacks.
fn start(
    background: &mut Background,
    data: &GameData<DirSource>,
    config: &NitroConfig,
    dir: &Path,
    variant: AssetVariant,
) {
    let settings = &config.textures.generate;
    let Some(upscaler) = crate::nitro::upscaler(settings) else {
        background.state = State::NoTool;
        return;
    };
    let cache = HdCache::new(&settings.cache_dir(dir), &settings.model);
    let pack = (config.textures.pack_dir(dir)).and_then(|pack| {
        open_pod_nitro::TexturePack::load(&pack)
            .inspect_err(|error| log::warn!("Nitro: texture pack unusable: {error}"))
            .ok()
    });
    let cancel = Arc::new(AtomicBool::new(false));
    let progress = Arc::new(Mutex::new(Progress::default()));
    let worker = {
        let (data, cancel, progress) = (data.clone(), Arc::clone(&cancel), Arc::clone(&progress));
        std::thread::spawn(move || {
            let mut chapters = every_chapter(&data, variant, &cancel)?;
            if let Some(pack) = &pack {
                for chapter in &mut chapters {
                    chapter.skip = (pack.entries_for(&chapter.name, &chapter.atlas))
                        .into_keys()
                        .collect();
                }
            }
            let plan = cache.plan(&chapters)?;
            log::info!(
                "Nitro: the menus make {} HD pictures into {}",
                plan.pictures(),
                cache.dir().display()
            );
            let relief = hd_generate::Relief::default();
            cache.generate(plan, &upscaler, relief, &cancel, &mut |now| {
                *progress
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = now;
            })
        })
    };
    background.state = State::Idle;
    background.job = Some(Job {
        variant,
        cancel,
        progress,
        worker,
    });
}

/// Every track's and car's chapters of `variant`'s files; one that does not load is left out
/// (logged).
fn every_chapter(
    data: &GameData<DirSource>,
    variant: AssetVariant,
    cancel: &AtomicBool,
) -> Result<Vec<hd_generate::Chapter>, GenerateError> {
    let mut chapters = Vec::new();
    let tracks = data.tracks(variant).unwrap_or_default();
    for entry in &tracks {
        if cancel.load(Ordering::Relaxed) {
            return Err(GenerateError::Cancelled);
        }
        match data.load_track(entry) {
            Ok(track) => chapters.extend(hd_generate::track_chapters(&track)),
            Err(error) => log::warn!("Nitro: HD textures: track {} left out: {error}", entry.id),
        }
    }
    for entry in &data.cars(variant).unwrap_or_default() {
        match data.load_car(entry) {
            Ok(car) => chapters.extend(hd_generate::car_chapter(&car)),
            Err(error) => log::warn!("Nitro: HD textures: car {} left out: {error}", entry.id),
        }
    }
    Ok(chapters)
}

/// `[textures.generate] enabled = true` in `nitro.toml`, the rest of the file as it was; left
/// alone (logged) if the result would not read.
fn turn_on(dir: &Path) {
    let path = NitroConfig::path(dir);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let turned = enabled_text(&text);
    match NitroConfig::from_toml(&turned) {
        Ok(config) if config.textures.generate.enabled => {
            if let Err(error) = std::fs::write(&path, turned) {
                log::warn!("Nitro: {}: {error}", path.display());
            } else {
                log::info!("Nitro: HD textures turned on in {}", path.display());
            }
        }
        _ => log::warn!(
            "Nitro: {} left as it is: turn [textures.generate] enabled on by hand",
            path.display()
        ),
    }
}

/// `text` with `enabled = true` in its `[textures.generate]` table, which is added if missing.
fn enabled_text(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let header = lines
        .iter()
        .position(|line| line.trim() == "[textures.generate]");
    let Some(header) = header else {
        let mut out = text.to_owned();
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str("\n[textures.generate]\nenabled = true\n");
        return out;
    };
    let end = (lines[header + 1..].iter())
        .position(|line| line.trim_start().starts_with('['))
        .map_or(lines.len(), |k| header + 1 + k);
    let mut out: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    let key = (header + 1..end).find(|&k| {
        let line = lines[k].trim_start();
        line.starts_with("enabled") && line["enabled".len()..].trim_start().starts_with('=')
    });
    match key {
        Some(k) => "enabled = true".clone_into(&mut out[k]),
        None => out.insert(header + 1, "enabled = true".to_owned()),
    }
    out.join("\n") + "\n"
}

/// The HD button's words.
fn label(background: &Background, language: Language) -> String {
    let french = language == Language::French;
    let percent = |fraction: f32| (fraction * 100.0).round() as u32;
    match (&background.job, background.state) {
        (Some(job), _) => {
            let now = progress_of(job);
            if french {
                format!("TEXTURES HD {} % (ARRETER)", percent(now.fraction))
            } else {
                format!("HD TEXTURES {} % (STOP)", percent(now.fraction))
            }
        }
        (None, State::Done(_)) if french => "TEXTURES HD PRETES".to_owned(),
        (None, State::Done(_)) => "HD TEXTURES READY".to_owned(),
        (None, State::Stopped(f)) if french => format!("TEXTURES HD {} % (REPRENDRE)", percent(f)),
        (None, State::Stopped(f)) => format!("HD TEXTURES {} % (RESUME)", percent(f)),
        (None, State::NoTool) if french => "TEXTURES HD, OUTIL ABSENT".to_owned(),
        (None, State::NoTool) => "HD TEXTURES, NO UPSCALER".to_owned(),
        (None, State::Idle) if french => "GENERER LES TEXTURES HD".to_owned(),
        (None, State::Idle) => "MAKE THE HD TEXTURES".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_turns_generation_on_and_keeps_the_file() {
        let read = |text: &str| NitroConfig::from_toml(text).unwrap();
        // No file, or none of the table: added.
        assert!(read(&enabled_text("")).textures.generate.enabled);
        let text = "# mine\n[boost]\nenabled = false\n";
        let turned = enabled_text(text);
        assert!(turned.starts_with(text));
        let config = read(&turned);
        assert!(config.textures.generate.enabled && !config.boost.enabled);
        // Off in its table: on, the comment and the other keys kept.
        let text = "[textures.generate]\n# off for now\nenabled = false\ntool = \"x\"\n[fonts]\n";
        let turned = enabled_text(text);
        assert!(turned.contains("# off for now") && turned.contains("tool = \"x\""));
        let config = read(&turned);
        assert!(config.textures.generate.enabled);
        assert_eq!(config.textures.generate.tool, Some(PathBuf::from("x")));
        // The table without the key: given it.
        assert!(
            read(&enabled_text("[textures.generate]\nmodel = \"m\"\n"))
                .textures
                .generate
                .enabled
        );
    }

    #[test]
    fn the_button_says_how_far_the_generation_is() {
        let background = |state| Background {
            data: None,
            job: None,
            config: None,
            state,
            stopped: false,
        };
        let words = |state, language| label(&background(state), language);
        assert_eq!(
            words(State::Idle, Language::French),
            "GENERER LES TEXTURES HD"
        );
        assert_eq!(
            words(State::Stopped(0.42), Language::English),
            "HD TEXTURES 42 % (RESUME)"
        );
        assert_eq!(
            words(State::NoTool, Language::French),
            "TEXTURES HD, OUTIL ABSENT"
        );
        assert_eq!(
            words(State::Done(AssetVariant::Voodoo), Language::German),
            "HD TEXTURES READY"
        );
    }
}
