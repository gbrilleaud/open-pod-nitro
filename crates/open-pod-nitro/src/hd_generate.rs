// SPDX-License-Identifier: GPL-3.0-or-later
//! HD textures made on the player's machine from the player's own copy of the game
//! (`docs/nitro/hd-generation.md`): the enlarged pages derive from the game's pictures, so they
//! may never ship with Nitro; the game makes them itself, once, into a cache that is an
//! ordinary texture pack ([`crate::texture_pack`]).
//!
//! - [`Upscaler`]: what enlarges the pages ×4; [`RealEsrgan`] drives the
//!   `realesrgan-ncnn-vulkan` program the player provides.
//! - [`page_pictures`]: an enlarged page made into a pack's pictures (colour key kept, relief
//!   normals and height, roughness), as `nitro-pack assemble` does.
//! - [`HdCache`]: the cache, a pack whose entries carry each page's [`page_hash`]: any track
//!   or car the player adds (POD Platinum's included) is picked up by its pages, and an
//!   interrupted generation goes on where it stopped.
//!
//! Track pages are enlarged ×4 in one pass; car pages ×8 by two ×4 passes halved (Lanczos),
//! which gives cleaner edges than one pass.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use open_pod_formats::common::TextureChapter;
use open_pod_mesh::{RgbaImage, TextureAtlas};

use crate::png_io::{PngError, read_png, write_png};
use crate::texture_pack::{
    MANIFEST, MAX_SCALE, Manifest, PageEntry, TexturePack, keep_color_key, normals_from_detail,
    page_hash, roughness_from_color, roughness_from_material,
};

/// Bumped whenever the pictures made from an enlarged page change: a cache of another recipe is
/// another folder, never mixed with this one.
pub const RECIPE: u32 = 1;
/// The model used unless the settings name another.
pub const DEFAULT_MODEL: &str = "realesrgan-x4plus";
/// The upscaling program's file name, without its extension.
pub const REAL_ESRGAN: &str = "realesrgan-ncnn-vulkan";
/// The scale of the cache's pack: the tracks'. Cars' entries carry theirs.
const PACK_SCALE: u32 = 4;
/// Pictures enlarged per run of the upscaler: what an interruption loses at most.
const BATCH: usize = 12;
/// The note written in the cache.
const NOTICE: &str = "Ces images ont ete fabriquees par Open-Pod Nitro a partir des donnees de \
votre copie de POD. Usage local uniquement : ne pas les publier, ne pas les redistribuer. \
Le dossier peut etre supprime : le jeu le refait.\n";

/// Why pictures could not be made.
#[derive(Debug, thiserror::Error)]
pub enum GenerateError {
    /// A file or folder of the cache.
    #[error("{path}: {source}")]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// The failure.
        source: std::io::Error,
    },
    /// A picture.
    #[error(transparent)]
    Png(#[from] PngError),
    /// The cache's manifest.
    #[error("{path}: {source}")]
    Manifest {
        /// The file.
        path: PathBuf,
        /// The failure.
        source: Box<toml::de::Error>,
    },
    /// The upscaler is missing or failed.
    #[error("upscaler: {0}")]
    Upscaler(String),
    /// An enlarged picture is not what the page needs.
    #[error("{path}: {width} × {height}, expected {size} × {size}")]
    Size {
        /// The picture.
        path: PathBuf,
        /// Its width.
        width: usize,
        /// Its height.
        height: usize,
        /// The side it needed.
        size: usize,
    },
    /// Stopped on request.
    #[error("cancelled")]
    Cancelled,
}

fn io_error(path: &Path) -> impl FnOnce(std::io::Error) -> GenerateError + '_ {
    move |source| GenerateError::Io {
        path: path.to_owned(),
        source,
    }
}

/// How the relief is drawn from an enlarged page: `nitro-pack assemble`'s settings, per texel of
/// the game's page whatever the enlargement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Relief {
    /// How steep, per texel of the game's page.
    pub strength: f32,
    /// Enlarged texels the height is smoothed over; none: a quarter of the enlargement.
    pub smooth: Option<usize>,
    /// Texels of the game's page over which painted light is taken out of the height.
    pub flatten: usize,
    /// How the roughness is guessed from the colour.
    pub roughness: Roughness,
}

/// How a page's roughness is guessed from its enlarged colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Roughness {
    /// Light and unsaturated texels glossy ([`roughness_from_color`]): for plain enlargements.
    #[default]
    Color,
    /// By the material the colour looks like ([`roughness_from_material`]): bare metal glossy,
    /// rust and paint matte; for richly detailed retextures.
    Material,
}

impl Default for Relief {
    fn default() -> Self {
        Self {
            strength: 6.0,
            smooth: None,
            flatten: 6,
            roughness: Roughness::Color,
        }
    }
}

/// A page's pictures for a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagePictures {
    /// Colour, the game's colour key kept.
    pub color: RgbaImage,
    /// Normals, height in alpha.
    pub normal: RgbaImage,
    /// Roughness in red.
    pub roughness: RgbaImage,
    /// How much larger than the game's page.
    pub scale: usize,
}

/// Page `page` of the chapter's atlas.
#[must_use]
pub fn page_image(atlas: &TextureAtlas, page: usize) -> RgbaImage {
    let size = atlas.image().width();
    let mut out = RgbaImage::filled(size, size, [0; 4]);
    for y in 0..size {
        for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
            *pixel = atlas.image().get(x, page * size + y);
        }
    }
    out
}

/// A chapter's name as a file name: lower case, other than letters and digits as `_`.
#[must_use]
pub fn file_stem(chapter: &str) -> String {
    let stem: String = (chapter.chars())
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    stem.to_ascii_lowercase()
}

/// The pack's pictures for the game's page `original` from its enlargement: the colour key
/// restored, normals and height drawn from the enlarged detail, roughness guessed from colour.
/// `None` if `enlarged` is not a square whole multiple of the page.
#[must_use]
pub fn page_pictures(
    original: &RgbaImage,
    enlarged: &RgbaImage,
    relief: Relief,
) -> Option<PagePictures> {
    let size = original.width();
    let scale = enlarged.width() / size.max(1);
    if scale == 0 || enlarged.width() != size * scale || enlarged.height() != enlarged.width() {
        return None;
    }
    let color = keep_color_key(enlarged, original, scale);
    // The settings are per game texel: as steep and as broad at any enlargement.
    let normal = normals_from_detail(
        &color,
        relief.strength * scale as f32,
        relief.smooth.unwrap_or((scale / 4).max(1)),
        relief.flatten * scale,
    );
    let roughness = match relief.roughness {
        Roughness::Color => roughness_from_color(&color),
        Roughness::Material => roughness_from_material(&color),
    };
    Some(PagePictures {
        color,
        normal,
        roughness,
        scale,
    })
}

/// Half the size, Lanczos (3 lobes): what makes a car's ×16 enlargement its ×8 page.
#[must_use]
pub fn halve(image: &RgbaImage) -> RgbaImage {
    const LOBES: f32 = 3.0;
    let lanczos = |x: f32| {
        if x.abs() < 1e-6 {
            1.0
        } else if x.abs() >= LOBES {
            0.0
        } else {
            let pi = std::f32::consts::PI * x;
            LOBES * pi.sin() * (pi / LOBES).sin() / (pi * pi)
        }
    };
    // The taps of output texel `i` along a side of `len` source texels: source index, weight.
    let taps = |i: usize, len: usize| -> Vec<(usize, f32)> {
        let centre = 2.0 * i as f32 + 1.0;
        let reach = (LOBES * 2.0) as isize;
        let first = 2 * i as isize + 1 - reach;
        let mut taps: Vec<(usize, f32)> = (first..first + 2 * reach)
            .map(|j| {
                let weight = lanczos((j as f32 + 0.5 - centre) / 2.0);
                (j.clamp(0, len as isize - 1) as usize, weight)
            })
            .collect();
        let total: f32 = taps.iter().map(|(_, w)| w).sum();
        for (_, weight) in &mut taps {
            *weight /= total;
        }
        taps
    };
    let (width, height) = (image.width() / 2, image.height() / 2);
    // Across first, into floats, then down.
    let mut across = vec![[0.0_f32; 4]; width * image.height()];
    let columns: Vec<_> = (0..width).map(|x| taps(x, image.width())).collect();
    for y in 0..image.height() {
        for (x, taps) in columns.iter().enumerate() {
            let sum = &mut across[y * width + x];
            for &(source, weight) in taps {
                let pixel = image.get(source, y);
                for (s, p) in sum.iter_mut().zip(pixel) {
                    *s += f32::from(p) * weight;
                }
            }
        }
    }
    let mut out = RgbaImage::filled(width, height, [0; 4]);
    for y in 0..height {
        let rows = taps(y, image.height());
        for (x, pixel) in out.row_mut(y).iter_mut().enumerate() {
            let mut sum = [0.0_f32; 4];
            for &(source, weight) in &rows {
                for (s, a) in sum.iter_mut().zip(across[source * width + x]) {
                    *s += a * weight;
                }
            }
            *pixel = sum.map(|s| s.round().clamp(0.0, 255.0) as u8);
        }
    }
    out
}

/// What a chapter's pages are enlarged for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A track's route or decoration: ×4, one pass.
    Track,
    /// A car: ×8, two ×4 passes halved.
    Car,
}

impl Kind {
    /// How much larger the pages become.
    #[must_use]
    pub const fn scale(self) -> u32 {
        match self {
            Self::Track => 4,
            Self::Car => 8,
        }
    }

    /// Runs of the ×4 upscaler.
    const fn passes(self) -> usize {
        match self {
            Self::Track => 1,
            Self::Car => 2,
        }
    }
}

/// A chapter to have HD pictures for.
#[derive(Clone, Debug)]
pub struct Chapter {
    /// The chapter's name, as faces' textures name it.
    pub name: String,
    /// The game's pages.
    pub atlas: TextureAtlas,
    /// How they are enlarged.
    pub kind: Kind,
    /// Pages left out (another pack already has them).
    pub skip: BTreeSet<usize>,
}

impl Chapter {
    /// A chapter of the game's pages.
    #[must_use]
    pub fn new(name: &str, chapter: &TextureChapter, kind: Kind) -> Self {
        Self {
            name: name.to_owned(),
            atlas: TextureAtlas::from_chapter(Some(chapter)),
            kind,
            skip: BTreeSet::new(),
        }
    }
}

/// Every chapter of a track: the route's, then each decoration's (decorations of one picture
/// are made once anyway: the cache knows their pages' hashes).
#[must_use]
pub fn track_chapters(track: &open_pod_formats::track::Track) -> Vec<Chapter> {
    crate::texture_pack::track_chapters(track)
        .filter(|(_, chapter)| chapter.page_count() > 0)
        .map(|(name, chapter)| Chapter::new(name, chapter, Kind::Track))
        .collect()
}

/// A car's chapter; none for a car without textures.
#[must_use]
pub fn car_chapter(car: &open_pod_formats::car::Car) -> Option<Chapter> {
    let chapter = car.models.textures.as_ref()?;
    (chapter.page_count() > 0).then(|| Chapter::new(&car.models.texture_name, chapter, Kind::Car))
}

/// What enlarges pages ×4.
pub trait Upscaler: Send {
    /// What it is, for the log.
    fn describe(&self) -> String;

    /// Enlarges every PNG of `input` ×4 into `output` under the same names. Stops early, with
    /// [`GenerateError::Cancelled`], once `cancel` is set. `progress` learns how many pictures
    /// are done so far.
    fn upscale(
        &self,
        input: &Path,
        output: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(usize),
    ) -> Result<(), GenerateError>;
}

/// The `realesrgan-ncnn-vulkan` program (Real-ESRGAN on the graphics card through Vulkan), with
/// its `models` folder beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RealEsrgan {
    /// The program.
    pub program: PathBuf,
    /// Its models' folder.
    pub models: PathBuf,
    /// The model's name (`realesrgan-x4plus`): `<models>/<model>.param` and `.bin`.
    pub model: String,
    /// The graphics card, by the program's numbering; none: its choice.
    pub gpu: Option<u32>,
}

impl RealEsrgan {
    /// The program's file name on this system.
    #[must_use]
    pub fn file_name() -> String {
        format!("{REAL_ESRGAN}{}", std::env::consts::EXE_SUFFIX)
    }

    /// Finds the program: `configured` (the program, or a folder holding it) if it is there,
    /// else in one of `folders` or their `realesrgan` subfolder (where the packages ship it,
    /// beside the game). Its `models` folder must hold `model`.
    pub fn find(
        configured: Option<&Path>,
        folders: &[PathBuf],
        model: &str,
    ) -> Result<Self, GenerateError> {
        let name = Self::file_name();
        let mut candidates: Vec<PathBuf> = match configured {
            Some(path) if path.is_dir() => vec![path.join(&name)],
            Some(path) => vec![path.to_owned()],
            None => Vec::new(),
        };
        candidates.extend(
            (folders.iter())
                .flat_map(|folder| [folder.join(&name), folder.join("realesrgan").join(&name)]),
        );
        let Some(program) = candidates.iter().find(|path| path.is_file()) else {
            let looked: Vec<String> = candidates.iter().map(|p| p.display().to_string()).collect();
            return Err(GenerateError::Upscaler(format!(
                "{name} not found (looked for {}); set [textures.generate] tool in nitro.toml",
                looked.join(", ")
            )));
        };
        let models = program
            .parent()
            .map_or_else(|| PathBuf::from("models"), |dir| dir.join("models"));
        for extension in ["param", "bin"] {
            let file = models.join(format!("{model}.{extension}"));
            if !file.is_file() {
                return Err(GenerateError::Upscaler(format!(
                    "model {model}: {} missing",
                    file.display()
                )));
            }
        }
        Ok(Self {
            program: program.clone(),
            models,
            model: model.to_owned(),
            gpu: None,
        })
    }
}

/// The PNG files in `dir`.
fn pictures_in(dir: &Path) -> usize {
    fs::read_dir(dir).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|e| e == "png"))
            .count()
    })
}

impl Upscaler for RealEsrgan {
    fn describe(&self) -> String {
        format!("{} ({})", self.program.display(), self.model)
    }

    fn upscale(
        &self,
        input: &Path,
        output: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(usize),
    ) -> Result<(), GenerateError> {
        fs::create_dir_all(output).map_err(io_error(output))?;
        // Its messages (a progress line per tile) go to a file: a pipe nobody reads would fill
        // and stall it.
        let log_path = output.with_extension("log");
        let log = fs::File::create(&log_path).map_err(io_error(&log_path))?;
        let mut command = Command::new(&self.program);
        command
            .arg("-i")
            .arg(input)
            .arg("-o")
            .arg(output)
            .arg("-m")
            .arg(&self.models)
            .args(["-n", &self.model, "-s", "4", "-f", "png"])
            .stdin(Stdio::null())
            .stdout(log.try_clone().map_err(io_error(&log_path))?)
            .stderr(log);
        if let Some(gpu) = self.gpu {
            command.arg("-g").arg(gpu.to_string());
        }
        #[cfg(windows)]
        {
            // No console window flashing up over the game's.
            use std::os::windows::process::CommandExt as _;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|error| {
            GenerateError::Upscaler(format!("{}: {error}", self.program.display()))
        })?;
        let status = loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(GenerateError::Cancelled);
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    progress(pictures_in(output));
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(error) => return Err(GenerateError::Upscaler(error.to_string())),
            }
        };
        let expected = pictures_in(input);
        let made = pictures_in(output);
        if !status.success() || made < expected {
            let text = fs::read_to_string(&log_path).unwrap_or_default();
            let tail: Vec<&str> = text.lines().rev().take(4).collect();
            let tail: Vec<&str> = tail.into_iter().rev().collect();
            return Err(GenerateError::Upscaler(format!(
                "{} ended with {status}, {made} of {expected} pictures: {} (no Vulkan graphics \
                 card or driver?)",
                self.program.display(),
                tail.join(" / ")
            )));
        }
        progress(made);
        Ok(())
    }
}

/// How far a generation is, for a progress bar.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    /// Pictures made, of `total`.
    pub done: usize,
    /// Pictures to make.
    pub total: usize,
    /// From 0 to 1, the batch in progress counted in.
    pub fraction: f32,
}

/// What a generation did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Pictures enlarged now.
    pub made: usize,
    /// Pages whose pictures the cache already had.
    pub reused: usize,
    /// Pages given an entry under another chapter name, their pictures already made.
    pub named: usize,
}

/// A picture to make: a game page, by its hash and scale, with every chapter page it is.
#[derive(Clone, Debug)]
struct Pending {
    hash: String,
    kind: Kind,
    original: RgbaImage,
    /// The chapters' (name, page) it serves.
    uses: Vec<(String, usize)>,
}

/// What the cache lacks for some chapters.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pending: Vec<Pending>,
    /// Entries whose pictures exist, under a name the manifest lacks.
    entries: Vec<PageEntry>,
    reused: usize,
}

impl Plan {
    /// Pictures to enlarge.
    #[must_use]
    pub fn pictures(&self) -> usize {
        self.pending.len()
    }

    /// Whether there is anything to do: pictures to make or entries to write.
    #[must_use]
    pub fn has_work(&self) -> bool {
        !(self.pending.is_empty() && self.entries.is_empty())
    }

    /// Whether the cache already has everything (perhaps but entries to write).
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.pending.is_empty()
    }
}

/// The cache of generated pictures: `<root>/<model>-r<RECIPE>`, a pack (`pack.toml`) whose
/// pictures are `pages/<hash>_x<scale>.png` (`_n` normals, `_r` roughness), one per different
/// game page, shared by every chapter name that has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HdCache {
    dir: PathBuf,
}

impl HdCache {
    /// The cache under `root` for pictures enlarged by `model`.
    #[must_use]
    pub fn new(root: &Path, model: &str) -> Self {
        Self {
            dir: root.join(format!("{}-r{RECIPE}", file_stem(model))),
        }
    }

    /// Its folder.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn manifest_path(&self) -> PathBuf {
        self.dir.join(MANIFEST)
    }

    /// The cache's manifest; an empty one if none was written yet.
    pub fn manifest(&self) -> Result<Manifest, GenerateError> {
        let path = self.manifest_path();
        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(|source| GenerateError::Manifest {
                path,
                source: Box::new(source),
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Manifest {
                name: "Open-Pod Nitro, generated HD textures".to_owned(),
                scale: PACK_SCALE,
                pages: Vec::new(),
                pictures: Vec::new(),
                glyph_pages: Vec::new(),
                skies: Vec::new(),
                panoramas: Vec::new(),
            }),
            Err(source) => Err(GenerateError::Io { path, source }),
        }
    }

    /// The cache as a pack, if it has pictures.
    pub fn pack(&self) -> Result<Option<TexturePack>, GenerateError> {
        if !self.manifest_path().is_file() {
            return Ok(None);
        }
        let manifest = self.manifest()?;
        if manifest.pages.is_empty() {
            return Ok(None);
        }
        TexturePack::new(&self.dir, manifest)
            .map(Some)
            .map_err(|error| GenerateError::Upscaler(error.to_string()))
    }

    /// A picture's three files, relative to the cache.
    fn files(hash: &str, scale: u32) -> [PathBuf; 3] {
        ["", "_n", "_r"].map(|suffix| PathBuf::from(format!("pages/{hash}_x{scale}{suffix}.png")))
    }

    /// Whether the picture's files are all there (the colour is written last).
    fn has_picture(&self, hash: &str, scale: u32) -> bool {
        Self::files(hash, scale)
            .iter()
            .all(|file| self.dir.join(file).is_file())
    }

    fn entry(name: &str, page: usize, hash: &str, scale: u32) -> PageEntry {
        let [color, normal, roughness] = Self::files(hash, scale);
        PageEntry {
            chapter: name.to_owned(),
            page,
            color: Some(color),
            normal: Some(normal),
            scale: (scale != PACK_SCALE).then_some(scale),
            roughness: Some(roughness),
            hash: Some(hash.to_owned()),
        }
    }

    /// What the cache lacks for `chapters`.
    pub fn plan(&self, chapters: &[Chapter]) -> Result<Plan, GenerateError> {
        let manifest = self.manifest()?;
        let known: BTreeSet<(String, usize, String)> = (manifest.pages.iter())
            .filter_map(|entry| {
                let hash = entry.hash.as_ref()?;
                Some((
                    entry.chapter.to_ascii_lowercase(),
                    entry.page,
                    hash.to_ascii_lowercase(),
                ))
            })
            .collect();
        let mut plan = Plan::default();
        let mut pending: BTreeMap<(String, Kind), Pending> = BTreeMap::new();
        let mut named = BTreeSet::new();
        for chapter in chapters {
            let size = chapter.atlas.image().width();
            if size == 0 || chapter.kind.scale() > MAX_SCALE {
                continue;
            }
            for page in 0..chapter.atlas.page_count() {
                if chapter.skip.contains(&page) {
                    continue;
                }
                let hash = page_hash(&chapter.atlas, page);
                let scale = chapter.kind.scale();
                let key = (chapter.name.to_ascii_lowercase(), page, hash.clone());
                if self.has_picture(&hash, scale) {
                    if known.contains(&key) {
                        plan.reused += 1;
                    } else if named.insert(key) {
                        plan.entries
                            .push(Self::entry(&chapter.name, page, &hash, scale));
                    }
                    continue;
                }
                let job = pending
                    .entry((hash.clone(), chapter.kind))
                    .or_insert_with(|| Pending {
                        hash,
                        kind: chapter.kind,
                        original: page_image(&chapter.atlas, page),
                        uses: Vec::new(),
                    });
                if !(job.uses.iter())
                    .any(|(n, p)| *p == page && n.eq_ignore_ascii_case(&chapter.name))
                {
                    job.uses.push((chapter.name.clone(), page));
                }
            }
        }
        plan.pending = pending.into_values().collect();
        Ok(plan)
    }

    /// Makes what `plan` lacks with `upscaler`, a batch at a time: each batch's pictures and
    /// their manifest entries are written before the next starts, so an interruption (`cancel`,
    /// a crash) loses one batch at most and the next generation goes on from there.
    pub fn generate(
        &self,
        plan: Plan,
        upscaler: &dyn Upscaler,
        relief: Relief,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<Report, GenerateError> {
        fs::create_dir_all(&self.dir).map_err(io_error(&self.dir))?;
        let notice = self.dir.join("LISEZMOI.txt");
        if !notice.is_file() {
            fs::write(&notice, NOTICE).map_err(io_error(&notice))?;
        }
        let mut report = Report {
            reused: plan.reused,
            named: plan.entries.len(),
            ..Report::default()
        };
        if !plan.entries.is_empty() {
            self.add_entries(plan.entries)?;
        }
        let total = plan.pending.len();
        let mut pending = plan.pending;
        // Tracks first: the race's road is what the player sees most.
        pending.sort_by_key(|job| job.kind);
        let mut done = 0;
        progress(Progress {
            done,
            total,
            fraction: 0.0,
        });
        // Work units: a pass of the upscaler per picture, then its relief.
        let units = |jobs: &[Pending]| -> usize { jobs.iter().map(|j| j.kind.passes() + 1).sum() };
        let all_units = units(&pending).max(1);
        let mut units_done = 0;
        for kind in [Kind::Track, Kind::Car] {
            let jobs: Vec<Pending> = pending.iter().filter(|j| j.kind == kind).cloned().collect();
            for batch in jobs.chunks(BATCH) {
                if cancel.load(Ordering::Relaxed) {
                    return Err(GenerateError::Cancelled);
                }
                let mut report_units = |extra: usize| {
                    progress(Progress {
                        done,
                        total,
                        fraction: ((units_done + extra) as f32 / all_units as f32).min(1.0),
                    });
                };
                let enlarged = self.enlarge(batch, kind, upscaler, cancel, &mut report_units)?;
                units_done += batch.len() * kind.passes();
                let entries = finish_batch(batch, &enlarged, relief, &self.dir)?;
                units_done += batch.len();
                self.add_entries(entries)?;
                done += batch.len();
                report.made += batch.len();
                progress(Progress {
                    done,
                    total,
                    fraction: (units_done as f32 / all_units as f32).min(1.0),
                });
            }
        }
        let _ = fs::remove_dir_all(self.dir.join("work"));
        Ok(report)
    }

    /// The batch's pages enlarged to their kind's scale, in the batch's order.
    fn enlarge(
        &self,
        batch: &[Pending],
        kind: Kind,
        upscaler: &dyn Upscaler,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(usize),
    ) -> Result<Vec<RgbaImage>, GenerateError> {
        // The cache's own scratch folder: whatever an interrupted batch left there is redone.
        let work = self.dir.join("work");
        if work.exists() {
            fs::remove_dir_all(&work).map_err(io_error(&work))?;
        }
        let mut input = work.join("in");
        for job in batch {
            write_png(&input.join(format!("{}.png", job.hash)), &job.original)?;
        }
        for pass in 0..kind.passes() {
            let output = work.join(format!("pass{pass}"));
            let before = pass * batch.len();
            upscaler.upscale(&input, &output, cancel, &mut |n| progress(before + n))?;
            input = output;
        }
        (batch.iter())
            .map(|job| {
                let path = input.join(format!("{}.png", job.hash));
                let mut picture = read_png(&path)?;
                let size = job.original.width() * 4usize.pow(kind.passes() as u32);
                if picture.width() != size || picture.height() != size {
                    return Err(GenerateError::Size {
                        path,
                        width: picture.width(),
                        height: picture.height(),
                        size,
                    });
                }
                if kind == Kind::Car {
                    picture = halve(&picture);
                }
                Ok(picture)
            })
            .collect()
    }

    /// Adds `entries` to the manifest, replacing those for the same chapter page and hash, and
    /// writes it whole under another name first: a crash never leaves half a manifest.
    fn add_entries(&self, entries: Vec<PageEntry>) -> Result<(), GenerateError> {
        let mut manifest = self.manifest()?;
        let same = |a: &PageEntry, b: &PageEntry| {
            a.chapter.eq_ignore_ascii_case(&b.chapter)
                && a.page == b.page
                && a.hash.as_deref().map(str::to_ascii_lowercase)
                    == b.hash.as_deref().map(str::to_ascii_lowercase)
        };
        manifest
            .pages
            .retain(|old| !entries.iter().any(|new| same(old, new)));
        manifest.pages.extend(entries);
        let text = toml::to_string(&manifest).expect("a manifest serializes");
        write_whole(&self.manifest_path(), text.as_bytes())
    }
}

/// Writes `bytes` to `path` through a temporary file renamed over it.
fn write_whole(path: &Path, bytes: &[u8]) -> Result<(), GenerateError> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, bytes).map_err(io_error(&temporary))?;
    fs::rename(&temporary, path).map_err(io_error(path))
}

/// The batch's pictures from their enlargements, written to the cache (several pages at a
/// time: the relief is the slow part), and their manifest entries.
fn finish_batch(
    batch: &[Pending],
    enlarged: &[RgbaImage],
    relief: Relief,
    dir: &Path,
) -> Result<Vec<PageEntry>, GenerateError> {
    let results: Vec<Result<Vec<PageEntry>, GenerateError>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (batch.iter().zip(enlarged))
            .map(|(job, picture)| scope.spawn(move || finish_page(job, picture, relief, dir)))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("a page's relief does not panic"))
            .collect()
    });
    let mut entries = Vec::new();
    for result in results {
        entries.extend(result?);
    }
    Ok(entries)
}

fn finish_page(
    job: &Pending,
    enlarged: &RgbaImage,
    relief: Relief,
    dir: &Path,
) -> Result<Vec<PageEntry>, GenerateError> {
    let scale = job.kind.scale();
    let pictures = page_pictures(&job.original, enlarged, relief).ok_or_else(|| {
        GenerateError::Upscaler(format!("page {}: enlargement of the wrong size", job.hash))
    })?;
    let [color, normal, roughness] = HdCache::files(&job.hash, scale);
    // Colour last: its file says the picture is whole.
    for (file, picture) in [
        (normal, &pictures.normal),
        (roughness, &pictures.roughness),
        (color, &pictures.color),
    ] {
        let path = dir.join(&file);
        let temporary = path.with_extension("png.tmp");
        write_png(&temporary, picture)?;
        fs::rename(&temporary, &path).map_err(io_error(&path))?;
    }
    Ok((job.uses.iter())
        .map(|(name, page)| HdCache::entry(name, *page, &job.hash, scale))
        .collect())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::AtomicUsize;

    use open_pod_formats::common::ColorFormat;

    use super::*;
    use crate::texture_pack::enlarge;

    /// A chapter of `pages` 4 × 4 RGB565 pages, page `p` all of grey level `p + seed`.
    fn chapter(pages: usize, seed: u16) -> TextureChapter {
        TextureChapter {
            regions: vec![Vec::new(); pages],
            format: ColorFormat::Rgb565,
            page_size: 4,
            pages: (0..pages)
                .map(|p| {
                    let v = p as u16 + seed;
                    (v << 11 | v << 6 | v).to_le_bytes().repeat(16)
                })
                .collect(),
        }
    }

    fn cache_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("open-pod-nitro-hd-generate-{name}"));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    /// Enlarges by repeating texels, and counts its runs; fails or cancels when asked.
    #[derive(Default)]
    struct Fake {
        runs: AtomicUsize,
        pictures: AtomicUsize,
        fail: bool,
        /// Sets the flag at this run (from 1).
        cancel_at: Option<usize>,
        cancel: Option<&'static AtomicBool>,
        seen: Mutex<Vec<usize>>,
    }

    impl Upscaler for Fake {
        fn describe(&self) -> String {
            "fake".to_owned()
        }

        fn upscale(
            &self,
            input: &Path,
            output: &Path,
            cancel: &AtomicBool,
            progress: &mut dyn FnMut(usize),
        ) -> Result<(), GenerateError> {
            let run = self.runs.fetch_add(1, Ordering::Relaxed) + 1;
            if self.fail {
                return Err(GenerateError::Upscaler("no Vulkan".to_owned()));
            }
            if self.cancel_at == Some(run) {
                self.cancel.expect("a flag").store(true, Ordering::Relaxed);
            }
            if cancel.load(Ordering::Relaxed) {
                return Err(GenerateError::Cancelled);
            }
            let mut n = 0;
            for entry in fs::read_dir(input).unwrap() {
                let path = entry.unwrap().path();
                let picture = read_png(&path).unwrap();
                write_png(
                    &output.join(path.file_name().unwrap()),
                    &enlarge(&picture, 4),
                )?;
                n += 1;
                progress(n);
            }
            self.pictures.fetch_add(n, Ordering::Relaxed);
            self.seen.lock().unwrap().push(n);
            Ok(())
        }
    }

    fn run(cache: &HdCache, chapters: &[Chapter], fake: &Fake) -> Result<Report, GenerateError> {
        let plan = cache.plan(chapters)?;
        let cancel = fake.cancel.unwrap_or(&NEVER);
        cache.generate(plan, fake, Relief::default(), cancel, &mut |_| {})
    }

    static NEVER: AtomicBool = AtomicBool::new(false);

    #[test]
    fn a_generated_cache_is_a_pack_that_the_game_reads_and_reuses() {
        let cache = HdCache::new(&cache_root("reuse"), DEFAULT_MODEL);
        let track = Chapter::new("N_BELTAN", &chapter(3, 1), Kind::Track);
        let car = Chapter::new("AV1", &chapter(2, 9), Kind::Car);
        let chapters = [track.clone(), car.clone()];
        let fake = Fake::default();
        let report = run(&cache, &chapters, &fake).unwrap();
        assert_eq!(report.made, 5);
        // One pass for the track's pages, two for the car's.
        assert_eq!(fake.runs.load(Ordering::Relaxed), 3);
        let pack = cache.pack().unwrap().expect("a pack");
        let road = pack.hd_atlas("N_BELTAN", &track.atlas).unwrap().unwrap();
        assert_eq!((road.scale, road.replaced.clone()), (4, vec![0, 1, 2]));
        assert!(road.normals);
        assert_eq!(road.color.width(), 16);
        let body = pack.hd_atlas("av1", &car.atlas).unwrap().unwrap();
        assert_eq!((body.scale, body.color.width()), (8, 32));
        // The next launch: nothing to make.
        let plan = cache.plan(&chapters).unwrap();
        assert!(plan.is_ready() && !plan.has_work());
        let again = Fake::default();
        let report = run(&cache, &chapters, &again).unwrap();
        assert_eq!((report.made, report.reused), (0, 5));
        assert_eq!(again.runs.load(Ordering::Relaxed), 0);
        assert!(!cache.dir().join("work").exists());
    }

    #[test]
    fn pages_are_matched_by_their_texels_not_their_names() {
        let cache = HdCache::new(&cache_root("hashes"), DEFAULT_MODEL);
        let gold = Chapter::new("N_BELTAN", &chapter(2, 1), Kind::Track);
        run(&cache, std::slice::from_ref(&gold), &Fake::default()).unwrap();
        // Another track's chapter of the same name but other pictures (POD Platinum's ARCANE):
        // made anew, and each keeps its own.
        let platinum = Chapter::new("N_BELTAN", &chapter(2, 20), Kind::Track);
        let fake = Fake::default();
        let report = run(&cache, std::slice::from_ref(&platinum), &fake).unwrap();
        assert_eq!(report.made, 2);
        let pack = cache.pack().unwrap().unwrap();
        let ours = pack.hd_atlas("N_BELTAN", &gold.atlas).unwrap().unwrap();
        let theirs = pack.hd_atlas("N_BELTAN", &platinum.atlas).unwrap().unwrap();
        assert_ne!(ours.color, theirs.color);
        // The same pictures under another name: entries only, nothing enlarged.
        let renamed = Chapter::new("lepano", &chapter(2, 1), Kind::Track);
        let fake = Fake::default();
        let report = run(&cache, std::slice::from_ref(&renamed), &fake).unwrap();
        assert_eq!((report.made, report.named), (0, 2));
        assert_eq!(fake.runs.load(Ordering::Relaxed), 0);
        let pack = cache.pack().unwrap().unwrap();
        assert!(pack.hd_atlas("LEPANO", &renamed.atlas).unwrap().is_some());
        // Two chapters with one page in common within one generation: it is made once.
        let cache = HdCache::new(&cache_root("hashes-shared"), DEFAULT_MODEL);
        let fake = Fake::default();
        let report = run(&cache, &[gold.clone(), renamed], &fake).unwrap();
        assert_eq!(report.made, 2);
        assert_eq!(fake.pictures.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn an_interrupted_generation_goes_on_where_it_stopped() {
        static CANCEL: AtomicBool = AtomicBool::new(false);
        let cache = HdCache::new(&cache_root("resume"), DEFAULT_MODEL);
        // Two batches of track pages, then a car.
        let chapters = [
            Chapter::new("BIG", &chapter(BATCH + 3, 1), Kind::Track),
            Chapter::new("CAR", &chapter(1, 30), Kind::Car),
        ];
        let fake = Fake {
            cancel_at: Some(2),
            cancel: Some(&CANCEL),
            ..Fake::default()
        };
        let error = run(&cache, &chapters, &fake).unwrap_err();
        assert!(matches!(error, GenerateError::Cancelled), "{error}");
        // The first batch is kept, with its entries.
        let pack = cache.pack().unwrap().unwrap();
        assert_eq!(pack.manifest().pages.len(), BATCH);
        CANCEL.store(false, Ordering::Relaxed);
        let plan = cache.plan(&chapters).unwrap();
        assert_eq!(plan.pictures(), 4);
        let fake = Fake::default();
        let report = run(&cache, &chapters, &fake).unwrap();
        assert_eq!((report.made, report.reused), (4, BATCH));
        // The rest of the track's in one run, the car's two passes.
        assert_eq!(*fake.seen.lock().unwrap(), vec![3, 1, 1]);
        assert_eq!(
            cache.pack().unwrap().unwrap().manifest().pages.len(),
            BATCH + 4
        );
    }

    #[test]
    fn a_half_written_picture_is_made_again() {
        let cache = HdCache::new(&cache_root("half"), DEFAULT_MODEL);
        let chapters = [Chapter::new("ROAD", &chapter(2, 1), Kind::Track)];
        run(&cache, &chapters, &Fake::default()).unwrap();
        let hash = page_hash(&chapters[0].atlas, 1);
        let [color, _, _] = HdCache::files(&hash, 4);
        fs::remove_file(cache.dir().join(color)).unwrap();
        let plan = cache.plan(&chapters).unwrap();
        assert_eq!((plan.pictures(), plan.reused), (1, 1));
    }

    #[test]
    fn without_an_upscaler_nothing_is_written_and_the_game_keeps_its_textures() {
        let root = cache_root("failing");
        let cache = HdCache::new(&root, DEFAULT_MODEL);
        let chapters = [Chapter::new("ROAD", &chapter(2, 1), Kind::Track)];
        let fake = Fake {
            fail: true,
            ..Fake::default()
        };
        let error = run(&cache, &chapters, &fake).unwrap_err();
        assert!(error.to_string().contains("no Vulkan"), "{error}");
        assert!(cache.pack().unwrap().is_none());
        // A program that is not there: a clear message.
        let error = RealEsrgan::find(None, &[root.join("nowhere")], DEFAULT_MODEL).unwrap_err();
        assert!(error.to_string().contains(REAL_ESRGAN), "{error}");
        let error =
            RealEsrgan::find(Some(&root.join("missing.exe")), &[], DEFAULT_MODEL).unwrap_err();
        assert!(error.to_string().contains("missing.exe"), "{error}");
    }

    #[test]
    fn a_program_without_its_model_is_refused() {
        let root = cache_root("model");
        fs::create_dir_all(root.join("models")).unwrap();
        let program = root.join(RealEsrgan::file_name());
        fs::write(&program, b"").unwrap();
        let error = RealEsrgan::find(Some(&root), &[], "realesrgan-x4plus").unwrap_err();
        assert!(
            error.to_string().contains("realesrgan-x4plus.param"),
            "{error}"
        );
        fs::write(root.join("models/realesrgan-x4plus.param"), b"").unwrap();
        fs::write(root.join("models/realesrgan-x4plus.bin"), b"").unwrap();
        let found =
            RealEsrgan::find(None, std::slice::from_ref(&root), "realesrgan-x4plus").unwrap();
        assert_eq!(
            (found.program, found.models),
            (program.clone(), root.join("models"))
        );
        // A configured program that is not there: the one shipped beside the game.
        let missing = root.join("elsewhere.exe");
        let found = RealEsrgan::find(
            Some(&missing),
            std::slice::from_ref(&root),
            "realesrgan-x4plus",
        )
        .unwrap();
        assert_eq!(found.program, program);
    }

    #[test]
    fn skipped_pages_are_left_to_the_other_pack() {
        let cache = HdCache::new(&cache_root("skip"), DEFAULT_MODEL);
        let mut road = Chapter::new("ROAD", &chapter(3, 1), Kind::Track);
        road.skip.insert(1);
        let report = run(&cache, &[road], &Fake::default()).unwrap();
        assert_eq!(report.made, 2);
    }

    #[test]
    fn halving_keeps_flat_colours_and_halves_the_size() {
        let flat = RgbaImage::filled(8, 6, [10, 200, 30, 255]);
        let half = halve(&flat);
        assert_eq!((half.width(), half.height()), (4, 3));
        assert!((0..3).all(|y| (0..4).all(|x| half.get(x, y) == [10, 200, 30, 255])));
        // A sharp edge stays where it was.
        let mut edge = RgbaImage::filled(16, 2, [0, 0, 0, 255]);
        for y in 0..2 {
            for pixel in &mut edge.row_mut(y)[8..] {
                *pixel = [255; 4];
            }
        }
        let half = halve(&edge);
        assert!(half.get(1, 0)[0] < 20 && half.get(6, 0)[0] > 235);
    }

    #[test]
    fn page_pictures_need_a_whole_enlargement() {
        let page = RgbaImage::filled(4, 4, [50, 60, 70, 255]);
        let pictures = page_pictures(&page, &enlarge(&page, 4), Relief::default()).unwrap();
        assert_eq!((pictures.scale, pictures.normal.width()), (4, 16));
        assert!(
            page_pictures(&page, &RgbaImage::filled(10, 10, [0; 4]), Relief::default()).is_none()
        );
    }
}
