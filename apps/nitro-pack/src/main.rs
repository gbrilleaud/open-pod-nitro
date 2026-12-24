// SPDX-License-Identifier: GPL-3.0-or-later
//! `nitro-pack`: Open-Pod Nitro's tool for HD texture packs (`ROADMAP-NITRO.md` §1).
//!
//! - `chapters`: a track's texture chapters, their pages and named regions.
//! - `tunnel`: the route sectors at a track's tunnel beacons and the pages they use.
//! - `lights`: the track's own light sources, written as a first `lights.toml` (ray-tracing study).
//! - `export`: a chapter's pages as PNG files, the artists' starting point, with a manifest
//!   template.
//! - `reference`: a test pack: the pages enlarged smoothly ("agrandissement HD de référence")
//!   and normals guessed from their brightness. Not artwork: a test resource made from the
//!   player's own copy of the game, never to be shared.
//!
//! - `assemble`: a pack from pages enlarged by another tool (an AI upscaler such as
//!   Real-ESRGAN, run locally on `export`'s pages): the game's colour key restored, relief
//!   normals drawn from the enlarged detail.
//! - `catalog`: every texture chapter of every track and car, with its pages' hashes and the
//!   names that several different pictures share: what a pack of the whole game is made from.
//! - `generate`: what the game does itself while a race loads (`[textures.generate]`), for
//!   chosen tracks and cars or the whole game ahead of time: pages enlarged by
//!   `realesrgan-ncnn-vulkan` into the same cache (`open_pod_nitro::hd_generate`).
//! - `export-mesh`: a car or a stretch of track as an OBJ whose texture coordinates point into
//!   its pages laid out in one picture, for painting in a 3D tool; `split-atlas` cuts the
//!   painted picture back into the pages `assemble --from` reads (`mesh_export`).
//!
//! - `skies` / `sky`: every track's sky as the game draws it, and one track's sky pages with
//!   the equirectangular picture of its sky for a pack's `[[sky]]`, from the game's pages or
//!   from enlarged copies (`sky`).
//!
//! - `dynamic-skies`: every track's dynamic sky parameters, derived from its sky's colours
//!   (numbers only: these files may be versioned, unlike everything else written here).
//!
//! - `panoramas` / `panorama-assemble`: every track's band of scenery unrolled for an
//!   enlarger, and the HD bands for a pack's `[[panorama]]` from the enlarged copies
//!   (`panorama`).
//!
//! - `interface-export` / `interface-assemble`: the menus' pictures and the fonts' glyph pages
//!   (the HUD's cockpit among them) for an interface pack, enlarged by another tool in between
//!   (`interface`).
//!
//! Everything written comes from the game's data: keep it out of the repository and of any
//! release.

mod interface;
mod sky;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use glam::Mat4;
use open_pod_data::{DirSource, GameData, locate_data_dir};
use open_pod_formats::AssetVariant;
use open_pod_formats::car::DamageState;
use open_pod_formats::common::{FaceFill, TextureChapter};
use open_pod_formats::track::Track;
use open_pod_math::FixedVec3;
use open_pod_mesh::light::RenderProfile;
use open_pod_mesh::{LayerKind, PartKind, TextureAtlas, TrackScene, VehicleScene};
use open_pod_nitro::hd_generate::{self, HdCache, RealEsrgan, file_stem, page_image};
use open_pod_nitro::lamp_finder::{Picture, painted_lamps};
use open_pod_nitro::lights::{LeftOut, PlacedLight};
use open_pod_nitro::png_io::write_png;
use open_pod_nitro::texture_pack::{MANIFEST, MAX_SCALE, Manifest, PageEntry, page_hash};

mod mesh_export;
mod panorama;

/// Event types that open and close a tunnel in the track's beacon chains.
const TUNNEL_EVENTS: [&str; 2] = ["Tunnel Entree", "Tunnel Sortie"];
/// How far around a beacon's centre a sector's box still counts, in track units.
const TUNNEL_MARGIN: f32 = 5.0;
/// The note written beside every export.
pub(crate) const NOTICE: &str = "Ces fichiers proviennent des donnees de votre copie de POD. Usage local \
uniquement : ne pas les versionner, ne pas les publier, ne pas les redistribuer.\n";

/// Open-Pod Nitro: texture pages for HD packs.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    // Plain help string instead of a doc comment: clap prints it verbatim, so no Markdown.
    #[arg(
        long,
        value_name = "DIR",
        global = true,
        help = "The game's DATA directory [default: $OPEN_POD_DATA_DIR, else DATA beside the program or in the current directory]"
    )]
    data: Option<PathBuf>,

    /// The track's files: bl4 (3dfx, the game's default) or bl3 (Software).
    #[arg(long, value_enum, default_value = "bl4", global = true)]
    variant: Variant,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// List a track's texture chapters.
    Chapters {
        /// Track, by file name (BELTANE).
        #[arg(long, default_value = "BELTANE")]
        track: String,
    },
    /// List the route sectors at the track's tunnel beacons and the pages they use.
    Tunnel {
        /// Track, by file name.
        #[arg(long, default_value = "BELTANE")]
        track: String,
    },
    /// List the track's own light sources and write them as a `lights.toml` to start from: as
    /// the game places them on a track without a file.
    Lights(LightsArgs),
    /// Write a chapter's pages as PNG files, with a manifest template.
    Export {
        /// A car, by file name (`AV1`…), whose texture chapter to take instead of a track's.
        #[arg(long, conflicts_with = "chapter")]
        car: Option<String>,
        /// A track's atlas, by number as `catalog` lists them (0 the route, then one per
        /// decoration), instead of a chapter's name, which several may share.
        #[arg(long, conflicts_with_all = ["car", "chapter"])]
        atlas: Option<usize>,
        /// Track, by file name.
        #[arg(long, default_value = "BELTANE")]
        track: String,
        /// Chapter, by name [default: the route's].
        #[arg(long)]
        chapter: Option<String>,
        /// Folder to write to.
        #[arg(long)]
        out: PathBuf,
    },
    /// Write a test pack: pages enlarged smoothly, normals from their brightness.
    Reference {
        /// Track, by file name.
        #[arg(long, default_value = "BELTANE")]
        track: String,
        /// Chapter, by name [default: the route's].
        #[arg(long)]
        chapter: Option<String>,
        /// Pages, from 0 [default: the tunnel's pages for the route, else every page].
        #[arg(long, value_delimiter = ',')]
        pages: Vec<usize>,
        /// How much larger: 2, 4 or 8.
        #[arg(long, default_value_t = 4)]
        scale: u32,
        /// How steep the guessed relief is.
        #[arg(long, default_value_t = 2.0)]
        strength: f32,
        /// Folder to write the pack to.
        #[arg(long)]
        out: PathBuf,
    },
    /// Make a pack from enlarged pages (`NN.png`, as `export` names them), with relief normals.
    Assemble {
        /// A car, by file name (`AV1`…), whose texture chapter to take instead of a track's.
        #[arg(long, conflicts_with = "chapter")]
        car: Option<String>,
        /// A track's atlas, by number as `catalog` lists them (0 the route, then one per
        /// decoration), instead of a chapter's name, which several may share.
        #[arg(long, conflicts_with_all = ["car", "chapter"])]
        atlas: Option<usize>,
        /// Track, by file name.
        #[arg(long, default_value = "BELTANE")]
        track: String,
        /// Chapter, by name [default: the route's].
        #[arg(long)]
        chapter: Option<String>,
        /// Folder of the enlarged pages; pages missing there keep the game's.
        #[arg(long)]
        from: PathBuf,
        /// How steep the relief is, per texel of the game's page (whatever the enlargement).
        #[arg(long, default_value_t = 6.0)]
        strength: f32,
        /// Enlarged texels the height is smoothed over (noise), 0 for none [default: a quarter
        /// of the enlargement, at least 1].
        #[arg(long)]
        smooth: Option<usize>,
        /// Texels of the game's page over which the light painted in the pages is taken out of
        /// the height; 0 keeps it.
        #[arg(long, default_value_t = 6)]
        flatten: usize,
        /// How to guess the roughness: `color` (light, unsaturated texels glossy) or `material`
        /// (bare metal glossy, rust and paint matte: for detailed retextures).
        #[arg(long, value_enum, default_value = "color")]
        roughness: RoughnessArg,
        /// Folder to write the pack to.
        #[arg(long)]
        out: PathBuf,
    },
    /// List every chapter of every track and car, tab-separated: `track` or `car`, the file,
    /// the atlas number, the chapter, its pages, their size and their hashes; then the names
    /// that different pictures share.
    Catalog,
    /// List every track's sky, tab-separated: its kind, plane height, zoom, wind, distance
    /// shading, texture chapter and page size, its panorama's chapter and band (degrees above
    /// the horizon), and where its sun stands in a pack sky picture (`u,v`).
    Skies,
    /// Write a track's sky pages (`sky.png`, `panorama.png`) and its sky as an
    /// equirectangular picture (`equirect.png`) for a pack's `[[sky]]`, with the entry
    /// (`sky.toml`).
    Sky(sky::SkyArgs),
    /// Derive every track's dynamic sky parameters (`<TRACK>.toml`) from the colours of its
    /// sky: numbers only, no picture. A file already in `out` is kept unless `--replace`.
    DynamicSkies {
        /// Folder to write the files to.
        #[arg(long)]
        out: PathBuf,
        /// What the files' header calls the data's edition.
        #[arg(long, default_value = "POD")]
        origin: String,
        /// Replace the files already there.
        #[arg(long)]
        replace: bool,
    },
    /// Write every track's band of scenery (its panorama) unrolled, 1024 × 64, with its colours
    /// (holes filled) and its mask padded for an enlarger: `<TRACK>/band.png`, `color.png`,
    /// `mask.png`, and `panoramas.tsv`.
    Panoramas {
        /// Folder to write to.
        #[arg(long)]
        out: PathBuf,
        /// Columns of the band's other end put on each side, so the enlarged turn closes.
        #[arg(long, default_value_t = 32)]
        pad: usize,
    },
    /// Make the HD bands (8192 × 512) and their `[[panorama]]` entries from `panoramas`' folder
    /// once its colours and masks are enlarged; no game data needed.
    PanoramaAssemble(panorama::AssembleArgs),
    /// Write every menu picture and every glyph page (menus' and HUD's fonts) as PNG files for
    /// an interface pack: `pictures/`, `glyphs/` (see-through texels bled), `glyph-alpha/`
    /// (their coverage), and `interface.toml`.
    InterfaceExport {
        /// Folder to write to.
        #[arg(long)]
        out: PathBuf,
    },
    /// Make an interface pack from `interface-export`'s folder and its enlargement (the same
    /// folders, the pictures `scale` times larger); a pack already there keeps its track pages.
    InterfaceAssemble {
        /// `interface-export`'s folder.
        #[arg(long)]
        export: PathBuf,
        /// The enlarged copy: `pictures/`, `glyphs/` and, optionally, `glyph-alpha/`.
        #[arg(long)]
        from: PathBuf,
        /// How much larger the enlarged pictures are: 2, 4 or 8.
        #[arg(long, default_value_t = 4)]
        scale: u32,
        /// How much steeper than the enlarged coverage the glyph pages' edges are (1 keeps it).
        #[arg(long, default_value_t = 2.0)]
        sharpness: f32,
        /// The most an enlarged picture, reduced back, may differ from the game's (mean colour
        /// difference, 0 to 1) to be taken: beyond, the enlarger's output is broken and the
        /// picture keeps the game's.
        #[arg(long, default_value_t = 0.08)]
        max_deviation: f32,
        /// Folder to write the pack to.
        #[arg(long)]
        out: PathBuf,
    },
    /// Make HD textures into the game's cache (`[textures.generate]`), as races do while they
    /// load: for the tracks and cars named, or every one with --all.
    Generate(GenerateArgs),
    /// Write a car, or a track's route or decoration, as a Wavefront OBJ textured with its pages
    /// laid out in one picture, with `mesh.toml` for `split-atlas`.
    ExportMesh(ExportMeshArgs),
    /// Cut a picture baked onto `export-mesh`'s texture coordinates into pages (`NN.png`) for
    /// `assemble --from`.
    SplitAtlas(SplitAtlasArgs),
}

/// `export-mesh`'s arguments.
#[derive(Debug, Args)]
struct ExportMeshArgs {
    /// A car, by file name (`AV1`…): its intact body and its wheels.
    #[arg(long)]
    car: Option<String>,
    /// Track, by file name.
    #[arg(long, default_value = "BELTANE")]
    track: String,
    /// A track's atlas, by number as `catalog` lists them: 0 the route, then one per
    /// decoration.
    #[arg(long, default_value_t = 0, conflicts_with = "car")]
    atlas: usize,
    /// Route sectors to take, as `3,10-25` [default: every one].
    #[arg(long, value_delimiter = ',', conflicts_with = "car")]
    sectors: Vec<String>,
    /// How much larger the picture to bake into is: 2, 4 or 8.
    #[arg(long, default_value_t = 4)]
    bake_scale: usize,
    /// With --car: also write every textured triangle of every damage state and of the wheels
    /// to this file, tab-separated (part, page, then the three corners in texels of the
    /// page), to find the pictures a page is made of.
    #[arg(long, requires = "car")]
    faces: Option<PathBuf>,
    /// Folder to write to.
    #[arg(long)]
    out: PathBuf,
}

/// `split-atlas`'s arguments.
#[derive(Debug, Args)]
struct SplitAtlasArgs {
    /// `export-mesh`'s `mesh.toml`, or its folder.
    #[arg(long)]
    layout: PathBuf,
    /// The baked picture (PNG), in the grid's proportions.
    #[arg(long)]
    image: PathBuf,
    /// How much larger than the game's the pages are: 2, 4 or 8 [default: the bake's].
    #[arg(long)]
    scale: Option<usize>,
    /// Every page, also those the mesh does not paint.
    #[arg(long)]
    all_pages: bool,
    /// Folder to write the pages to.
    #[arg(long)]
    out: PathBuf,
}

/// `generate`'s arguments.
#[derive(Debug, Args)]
struct GenerateArgs {
    /// Tracks, by file name.
    #[arg(long, value_delimiter = ',')]
    track: Vec<String>,
    /// Cars, by file name.
    #[arg(long, value_delimiter = ',')]
    car: Vec<String>,
    /// Every track and car.
    #[arg(long, conflicts_with_all = ["track", "car"])]
    all: bool,
    /// The cache's root folder: the save folder's `hd-cache` for the game to find it.
    #[arg(long)]
    cache: PathBuf,
    /// realesrgan-ncnn-vulkan, or its folder [default: beside this program].
    #[arg(long)]
    tool: Option<PathBuf>,
    /// The upscaler's model.
    #[arg(long, default_value = hd_generate::DEFAULT_MODEL)]
    model: String,
    /// The graphics card, by the upscaler's numbering.
    #[arg(long)]
    gpu: Option<u32>,
}

/// `assemble --roughness`.
#[derive(Clone, Copy, Debug, ValueEnum)]
enum RoughnessArg {
    Color,
    Material,
}

impl From<RoughnessArg> for hd_generate::Roughness {
    fn from(arg: RoughnessArg) -> Self {
        match arg {
            RoughnessArg::Color => Self::Color,
            RoughnessArg::Material => Self::Material,
        }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Variant {
    Bl3,
    Bl4,
}

impl From<Variant> for AssetVariant {
    fn from(variant: Variant) -> Self {
        match variant {
            Variant::Bl3 => Self::Software,
            Variant::Bl4 => Self::Voodoo,
        }
    }
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let cli = Cli::parse();
    if let Some(done) = without_data(&cli.command) {
        return done;
    }
    let root = locate_data_dir(cli.data.as_deref())
        .context("POD data directory not found: pass --data or set OPEN_POD_DATA_DIR")?;
    let data = GameData::new(DirSource::new(root.clone()));
    let variant = cli.variant.into();
    match cli.command {
        Command::Chapters { track } => list_chapters(&load_track(&data, variant, &track)?),
        Command::Tunnel { track } => print_tunnel(&load_track(&data, variant, &track)?),
        Command::Lights(args) => lights(&data, variant, &args)?,
        Command::Export {
            car,
            atlas,
            track,
            chapter,
            out,
        } => {
            let (name, chapter) = source(
                &data,
                variant,
                car.as_deref(),
                &track,
                Chapter::pick(atlas, chapter.as_deref()),
            )?;
            export(&name, &chapter, &out)?;
        }
        Command::Reference {
            track,
            chapter,
            pages,
            scale,
            strength,
            out,
        } => {
            if !(scale.is_power_of_two() && (2..=MAX_SCALE).contains(&scale)) {
                bail!("--scale {scale}: 2, 4 or 8");
            }
            let track = load_track(&data, variant, &track)?;
            let (name, chapter_data) = pick(&track, chapter.as_deref())?;
            let pages = if !pages.is_empty() {
                pages
            } else if chapter.is_none() {
                let tunnel = tunnel_pages(&tunnel_sectors(&track));
                if tunnel.is_empty() {
                    (0..chapter_data.page_count()).collect()
                } else {
                    tunnel
                }
            } else {
                (0..chapter_data.page_count()).collect()
            };
            reference(&name, chapter_data, &pages, scale, strength, &out)?;
        }
        Command::Assemble {
            car,
            atlas,
            track,
            chapter,
            from,
            strength,
            smooth,
            flatten,
            roughness,
            out,
        } => {
            let (name, chapter) = source(
                &data,
                variant,
                car.as_deref(),
                &track,
                Chapter::pick(atlas, chapter.as_deref()),
            )?;
            let relief = relief_of(strength, smooth, flatten, roughness);
            assemble(&name, &chapter, &from, relief, &out)?;
        }
        Command::Catalog => catalog(&data, variant)?,
        Command::Skies => sky::list(&data, variant)?,
        Command::Sky(args) => sky::export(&data, variant, &args)?,
        Command::DynamicSkies {
            out,
            origin,
            replace,
        } => sky::dynamic_skies(&data, variant, &out, &origin, replace)?,
        Command::Generate(args) => generate(&data, variant, &args)?,
        Command::InterfaceExport { out } => interface::export(&data, &root, &out)?,
        Command::Panoramas { out, pad } => panorama::export(&data, variant, &out, pad)?,
        Command::PanoramaAssemble(_) => unreachable!("assembled before the data is looked for"),
        Command::InterfaceAssemble { .. } => {
            unreachable!("assembled before the data is looked for")
        }
        Command::ExportMesh(args) => export_mesh(&data, variant, &args)?,
        Command::SplitAtlas(args) => split_atlas(&args)?,
    }
    Ok(())
}

/// Prints the tunnel sectors of a track and the route pages they use.
fn print_tunnel(track: &Track) {
    let sectors = tunnel_sectors(track);
    if sectors.is_empty() {
        println!("no tunnel beacons");
    }
    for (sector, pages) in &sectors {
        println!("sector {sector}: pages {pages:?}");
    }
    println!("route pages in the tunnel: {:?}", tunnel_pages(&sectors));
}

/// The commands made from files alone, which need no game data; none for the others.
fn without_data(command: &Command) -> Option<Result<()>> {
    if let Command::PanoramaAssemble(args) = command {
        return Some(panorama::assemble(args));
    }
    let Command::InterfaceAssemble {
        export,
        from,
        scale,
        sharpness,
        max_deviation,
        out,
    } = command
    else {
        return None;
    };
    let edges = interface::Edges {
        sharpness: *sharpness,
        max_deviation: *max_deviation,
    };
    Some(interface::assemble(export, from, *scale, edges, out))
}

/// `chapters`: the track's chapters, their pages and named regions.
fn list_chapters(track: &Track) {
    for (name, chapter) in chapters(track) {
        println!(
            "{name}: {} pages of {} texels",
            chapter.page_count(),
            chapter.page_size
        );
        for (page, regions) in chapter.regions.iter().enumerate() {
            let names: Vec<_> = regions.iter().map(|r| r.name.as_str()).collect();
            println!("  page {page}: {}", names.join(", "));
        }
    }
}

/// Which of a track's chapters: by atlas number, by name, or the route's.
#[derive(Clone, Copy, Debug)]
enum Chapter<'a> {
    Atlas(usize),
    Name(&'a str),
    Route,
}

impl<'a> Chapter<'a> {
    fn pick(atlas: Option<usize>, name: Option<&'a str>) -> Self {
        match (atlas, name) {
            (Some(atlas), _) => Self::Atlas(atlas),
            (None, Some(name)) => Self::Name(name),
            (None, None) => Self::Route,
        }
    }
}

/// One line of `catalog`, and the summary of the names different pictures share.
fn catalog(data: &GameData<DirSource>, variant: AssetVariant) -> Result<()> {
    // Lower-case name → its different pictures (page hashes) → where they are.
    let mut names: BTreeMap<String, BTreeMap<Vec<String>, Vec<String>>> = BTreeMap::new();
    let mut line = |kind: &str, owner: &str, atlas: usize, name: &str, chapter: &TextureChapter| {
        let game = TextureAtlas::from_chapter(Some(chapter));
        let hashes: Vec<String> = (0..game.page_count())
            .map(|page| page_hash(&game, page))
            .collect();
        println!(
            "{kind}\t{owner}\t{atlas}\t{name}\t{}\t{}\t{}",
            game.page_count(),
            chapter.page_size,
            hashes.join(",")
        );
        (names.entry(name.to_ascii_lowercase()).or_default())
            .entry(hashes)
            .or_default()
            .push(format!("{owner}#{atlas} {name}"));
    };
    for entry in data.tracks(variant).context("track list")? {
        let track = (data.load_track(&entry)).with_context(|| format!("loading {}", entry.id))?;
        for (atlas, (name, chapter)) in atlases(&track).into_iter().enumerate() {
            line("track", &entry.id, atlas, name, chapter);
        }
    }
    for entry in data.cars(variant).context("car list")? {
        let car = (data.load_car(&entry)).with_context(|| format!("loading {}", entry.id))?;
        match &car.models.textures {
            Some(chapter) => line("car", &entry.id, 0, &car.models.texture_name, chapter),
            None => println!("# car {} has no textures", entry.id),
        }
    }
    let pictures: usize = names.values().map(BTreeMap::len).sum();
    let pages: usize = (names.values().flat_map(BTreeMap::keys))
        .map(Vec::len)
        .sum();
    println!(
        "# {} chapter names, {pictures} different chapters, {pages} pages",
        names.len()
    );
    for (name, different) in names.iter().filter(|(_, different)| different.len() > 1) {
        println!("# {name}: {} different pictures", different.len());
        for owners in different.values() {
            println!("#   {}", owners.join(", "));
        }
    }
    Ok(())
}

/// Every atlas of a track's scene, by number: the route's chapter, then each decoration's
/// (`open_pod_nitro::track_atlas_chapters`' order).
fn atlases(track: &Track) -> Vec<(&str, &TextureChapter)> {
    let descriptors = track.environment.iter().flat_map(|env| &env.descriptors);
    std::iter::once((track.route.texture_name.as_str(), &track.route.textures))
        .chain(descriptors.map(|d| (d.texture_name.as_str(), &d.textures)))
        .collect()
}

pub(crate) fn load_track(
    data: &GameData<DirSource>,
    variant: AssetVariant,
    id: &str,
) -> Result<Track> {
    let tracks = data.tracks(variant).context("track list")?;
    let entry = (tracks.iter())
        .find(|t| t.id.eq_ignore_ascii_case(id))
        .with_context(|| format!("no track {id} in this variant's files"))?;
    data.load_track(entry)
        .with_context(|| format!("loading {}", entry.id))
}

/// The chapter to work on and its name: `car`'s if given, else `track`'s `chapter`.
fn source(
    data: &GameData<DirSource>,
    variant: AssetVariant,
    car: Option<&str>,
    track: &str,
    chapter: Chapter<'_>,
) -> Result<(String, TextureChapter)> {
    if let Some(id) = car {
        let cars = data.cars(variant).context("car list")?;
        let entry = (cars.iter())
            .find(|c| c.id.eq_ignore_ascii_case(id))
            .with_context(|| format!("no car {id} in this variant's files"))?;
        let car = data
            .load_car(entry)
            .with_context(|| format!("loading {}", entry.id))?;
        let textures = (car.models.textures)
            .with_context(|| format!("{id} has no textures (Gouraud only)"))?;
        return Ok((car.models.texture_name, textures));
    }
    let track = load_track(data, variant, track)?;
    let (name, chapter) = match chapter {
        Chapter::Atlas(k) => {
            let all = atlases(&track);
            let count = all.len();
            let (name, chapter) = (all.into_iter().nth(k))
                .with_context(|| format!("{count} atlases: no atlas {k}"))?;
            (name.to_owned(), chapter)
        }
        Chapter::Name(name) => pick(&track, Some(name))?,
        Chapter::Route => pick(&track, None)?,
    };
    Ok((name, chapter.clone()))
}

/// The track's chapters by name: the route's first, then the decorations'.
fn chapters(track: &Track) -> Vec<(String, &TextureChapter)> {
    let mut out = vec![(track.route.texture_name.clone(), &track.route.textures)];
    if let Some(environment) = &track.environment {
        for descriptor in &environment.descriptors {
            if !out.iter().any(|(name, _)| *name == descriptor.texture_name) {
                out.push((descriptor.texture_name.clone(), &descriptor.textures));
            }
        }
    }
    out
}

fn pick<'a>(track: &'a Track, name: Option<&str>) -> Result<(String, &'a TextureChapter)> {
    let all = chapters(track);
    match name {
        None => Ok(all.into_iter().next().expect("the route's chapter")),
        Some(name) => (all.into_iter())
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .with_context(|| format!("no chapter {name}; `chapters` lists them")),
    }
}

/// A beacon's centre.
fn centre(corners: &[FixedVec3; 4]) -> [f32; 3] {
    let mut c = [0.0; 3];
    for corner in corners {
        c[0] += corner.x.to_f32() / 4.0;
        c[1] += corner.y.to_f32() / 4.0;
        c[2] += corner.z.to_f32() / 4.0;
    }
    c
}

/// The route sectors whose box holds a tunnel beacon's centre, with the route pages each one's
/// faces use.
fn tunnel_sectors(track: &Track) -> BTreeMap<usize, Vec<usize>> {
    let mut out = BTreeMap::new();
    let Some(beacons) = &track.forward.beacons else {
        return out;
    };
    let is_tunnel = |kind: usize| {
        (track.event_types.get(kind)).is_some_and(|name| {
            TUNNEL_EVENTS
                .iter()
                .any(|t| name.trim().eq_ignore_ascii_case(t))
        })
    };
    for beacon in &beacons.beacons {
        let mut next = beacon.event_forward;
        let mut tunnel = false;
        let mut steps = 0;
        while let Some(index) = next
            && steps < beacons.events.len()
        {
            let Some(event) = beacons.events.get(index) else {
                break;
            };
            tunnel |= is_tunnel(event.kind);
            next = event.next;
            steps += 1;
        }
        if !tunnel {
            continue;
        }
        let at = centre(&beacon.corners);
        for (s, sector) in track.route.sectors.iter().enumerate() {
            let (lo, hi) = (sector.bbox_min, sector.bbox_max);
            let inside = [(lo.x, hi.x), (lo.y, hi.y), (lo.z, hi.z)]
                .iter()
                .zip(at)
                .all(|(&(lo, hi), v)| {
                    v >= lo.to_f32() - TUNNEL_MARGIN && v <= hi.to_f32() + TUNNEL_MARGIN
                });
            if inside {
                let mut pages: Vec<usize> = (sector.mesh.faces.iter())
                    .filter_map(|face| match face.fill {
                        FaceFill::Texture { page, .. } => Some(page as usize),
                        FaceFill::Color(_) => None,
                    })
                    .collect();
                pages.sort_unstable();
                pages.dedup();
                out.insert(s, pages);
            }
        }
    }
    out
}

/// What `lights` takes.
#[derive(clap::Args, Debug)]
struct LightsArgs {
    /// Track, by file name.
    #[arg(long, default_value = "BELTANE", conflicts_with = "all")]
    track: String,
    /// Every track of the game, each written to `<TRACK>.toml` in the folder `--out` names.
    #[arg(long)]
    all: bool,
    /// Add the lamps painted on the track's pictures: small bright patches on dark walls.
    /// To be looked over: a guess.
    #[arg(long)]
    find: bool,
    /// With --find, a list of the pictures that do hold lamps, one a line, `TRACK atlas page
    /// x y` (the texel): only these give lamps. Without it, each lamp's note says its picture.
    #[arg(long, requires = "find")]
    pictures: Option<PathBuf>,
    /// File (with --all: folder) to write the lights to [default: only list them].
    #[arg(long)]
    out: Option<PathBuf>,
}

/// Which lamps painted on the pictures `lights` adds.
enum Find {
    No,
    All,
    /// Those of the pictures this list names, `TRACK atlas page x y` a line.
    Only(String),
}

impl Find {
    /// As `--find` and `--pictures` ask.
    fn wanted(find: bool, pictures: Option<&Path>) -> Result<Self> {
        Ok(match (find, pictures) {
            (false, _) => Self::No,
            (true, None) => Self::All,
            (true, Some(path)) => Self::Only(
                std::fs::read_to_string(path)
                    .with_context(|| format!("reading {}", path.display()))?,
            ),
        })
    }
}

/// `lights`: [`write_lights`] for a track, or for all [`all_lights`].
fn lights(data: &GameData<DirSource>, variant: AssetVariant, args: &LightsArgs) -> Result<()> {
    let find = Find::wanted(args.find, args.pictures.as_deref())?;
    let out = args.out.as_deref();
    if args.all {
        return all_lights(data, variant, &find, out);
    }
    let name = args.track.to_uppercase();
    write_lights(&load_track(data, variant, &args.track)?, &name, &find, out).map(drop)
}

/// `lights --all`: [`write_lights`] for every track, to `<TRACK>.toml` in the folder `out`
/// for those with lights (`find`: painted ones too); then one line per track.
fn all_lights(
    data: &GameData<DirSource>,
    variant: AssetVariant,
    find: &Find,
    out: Option<&Path>,
) -> Result<()> {
    if let Some(out) = out {
        std::fs::create_dir_all(out).with_context(|| format!("creating {}", out.display()))?;
    }
    let mut lines = Vec::new();
    for entry in data.tracks(variant).context("track list")? {
        let track = (data.load_track(&entry)).with_context(|| format!("loading {}", entry.id))?;
        let name = entry.id.to_uppercase();
        println!("== {name}");
        let file = out.map(|out| open_pod_nitro::lights::folder_file(out, &name));
        let placed = write_lights(&track, &name, find, file.as_deref())?;
        lines.push(format!("{name:<10} {placed:>3} placed"));
    }
    println!("== every track");
    for line in lines {
        println!("{line}");
    }
    Ok(())
}

/// Lists the track's light sources (global list, then per sector), as the game has them, and
/// writes them, with `out`, as a `lights.toml` as the game places them on a track without a
/// file (`open_pod_nitro::lights::LightsFile::from_track`: tuned, those that cannot reach their
/// sector left out); with `find`, also the lamps painted on its pictures. Gives how many.
fn write_lights(track: &Track, name: &str, find: &Find, out: Option<&Path>) -> Result<usize> {
    let mut own = open_pod_nitro::lights::LightsFile::from_track(track, name);
    if let Some(lighting) = &track.lighting {
        list_lights(track, lighting, &own);
    } else {
        println!("no light part");
    }
    if !matches!(find, Find::No) {
        let scene = TrackScene::from_track(track, RenderProfile::Software);
        let line = |picture: Picture| {
            let Picture { atlas, page, texel } = picture;
            format!("{name} {atlas} {page} {} {}", texel[0], texel[1])
        };
        let wanted = |picture| match find {
            Find::Only(list) => list.lines().any(|l| l.trim() == line(picture)),
            _ => true,
        };
        let found = painted_lamps(&scene, &driven_way(track), &own.file.lights, wanted);
        println!("{} lamps found on the pictures", found.len());
        own.file
            .lights
            .extend(found.into_iter().map(|(lamp, picture)| PlacedLight {
                note: matches!(find, Find::All).then(|| line(picture)),
                ..lamp
            }));
    }
    let placed = own.file.lights.len();
    if let Some(out) = out.filter(|_| placed > 0) {
        std::fs::write(out, own.file.to_toml())
            .with_context(|| format!("writing {}", out.display()))?;
        println!("written to {}", out.display());
    }
    Ok(placed)
}

/// Points of the cars' way in renderer space: every driving line of `track`, both directions,
/// a point every few units.
fn driven_way(track: &Track) -> Vec<glam::Vec3> {
    let levels = (std::iter::once(&track.forward).chain(&track.reverse))
        .flat_map(|direction| &direction.difficulties);
    let mut way: Vec<glam::Vec3> = Vec::new();
    for lines in levels.filter_map(|level| level.driving_lines.as_ref()) {
        for &point in &lines.positions {
            let at = open_pod_mesh::coords::to_render(point);
            if way.iter().all(|w| w.distance(at) > 4.0) {
                way.push(at);
            }
        }
    }
    way
}

/// Lists `lighting`, `track`'s light part: `own` says which lights are placed.
fn list_lights(
    track: &Track,
    lighting: &open_pod_formats::track::TrackLighting,
    own: &open_pod_nitro::lights::TrackLights,
) {
    println!(
        "ambient {}, tunnel level {}, direction {:?}",
        lighting.object_ambient,
        lighting.object_tunnel,
        lighting.direction.to_f32_array()
    );
    let tunnel = tunnel_sectors(track);
    let lists = std::iter::once((None, &lighting.global)).chain(
        lighting
            .sectors
            .iter()
            .enumerate()
            .map(|(s, l)| (Some(s), l)),
    );
    for (sector, list) in lists {
        for light in list {
            let placed = open_pod_nitro::lights::PlacedLight::from_pod(light, sector);
            let in_tunnel = sector.is_some_and(|s| tunnel.contains_key(&s));
            let left_out = (own.left_out.iter())
                .find(|(light, _)| *light == placed)
                .map(|(_, why)| why);
            println!(
                "{:>10} {:?} {:?} at {:?} radius {:.1} intensity {:.2}{}{}",
                sector.map_or_else(|| "global".to_owned(), |s| format!("sector {s}")),
                light.kind,
                light.diffusion,
                placed.position.map(|v| (v * 10.0).round() / 10.0),
                placed.radius,
                placed.intensity,
                if in_tunnel { " (tunnel)" } else { "" },
                match left_out {
                    Some(LeftOut::OutOfReach) => " LEFT OUT: cannot reach its sector",
                    Some(LeftOut::TooFaint) => " LEFT OUT: too faint once placed",
                    None => "",
                }
            );
        }
    }
    println!(
        "{} lights, {} placed",
        own.file.lights.len() + own.left_out.len(),
        own.file.lights.len()
    );
}

fn tunnel_pages(sectors: &BTreeMap<usize, Vec<usize>>) -> Vec<usize> {
    let mut pages: Vec<usize> = sectors.values().flatten().copied().collect();
    pages.sort_unstable();
    pages.dedup();
    pages
}

/// The folders the upscaler is looked for in by default: this program's.
fn beside_program() -> Vec<PathBuf> {
    (std::env::current_exe().ok())
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .into_iter()
        .collect()
}

/// The chapters of the tracks and cars named, or of every one.
fn generation_chapters(
    data: &GameData<DirSource>,
    variant: AssetVariant,
    tracks: &[String],
    cars: &[String],
    all: bool,
) -> Result<Vec<hd_generate::Chapter>> {
    if !all && tracks.is_empty() && cars.is_empty() {
        bail!("name --track, --car or --all");
    }
    let mut chapters = Vec::new();
    for entry in data.tracks(variant).context("track list")? {
        if all || tracks.iter().any(|t| t.eq_ignore_ascii_case(&entry.id)) {
            let track = data
                .load_track(&entry)
                .with_context(|| format!("loading {}", entry.id))?;
            chapters.extend(hd_generate::track_chapters(&track));
        }
    }
    for entry in data.cars(variant).context("car list")? {
        if all || cars.iter().any(|c| c.eq_ignore_ascii_case(&entry.id)) {
            let car = data
                .load_car(&entry)
                .with_context(|| format!("loading {}", entry.id))?;
            chapters.extend(hd_generate::car_chapter(&car));
        }
    }
    if chapters.is_empty() {
        bail!("no such track or car in this variant's files");
    }
    Ok(chapters)
}

/// `generate`: what the cache lacks for the chapters asked for, made with the upscaler.
fn generate(data: &GameData<DirSource>, variant: AssetVariant, args: &GenerateArgs) -> Result<()> {
    let chapters = generation_chapters(data, variant, &args.track, &args.car, args.all)?;
    let mut upscaler = RealEsrgan::find(args.tool.as_deref(), &beside_program(), &args.model)?;
    upscaler.gpu = args.gpu;
    let upscaler = &upscaler;
    let cache = HdCache::new(&args.cache, &args.model);
    let plan = cache.plan(&chapters)?;
    log::info!(
        "{} pictures to make into {} with {}",
        plan.pictures(),
        cache.dir().display(),
        hd_generate::Upscaler::describe(upscaler)
    );
    let started = Instant::now();
    let mut shown = usize::MAX;
    let report = cache.generate(
        plan,
        upscaler,
        hd_generate::Relief::default(),
        &AtomicBool::new(false),
        &mut |progress| {
            if progress.done != shown {
                shown = progress.done;
                log::info!("{} / {} pictures", progress.done, progress.total);
            }
        },
    )?;
    log::info!(
        "{} pictures made, {} already there, {} named anew, in {:.1} s",
        report.made,
        report.reused,
        report.named,
        started.elapsed().as_secs_f32()
    );
    Ok(())
}

/// The relief settings of `assemble`, out of `main` to keep it short.
fn relief_of(
    strength: f32,
    smooth: Option<usize>,
    flatten: usize,
    roughness: RoughnessArg,
) -> hd_generate::Relief {
    hd_generate::Relief {
        strength,
        smooth,
        flatten,
        roughness: roughness.into(),
    }
}

/// `export-mesh`: the car's intact body and wheels, or the track's atlas `atlas` (route sectors
/// or decorations), as an OBJ textured with the chapter's pages in a grid.
fn export_mesh(
    data: &GameData<DirSource>,
    variant: AssetVariant,
    args: &ExportMeshArgs,
) -> Result<()> {
    let bake_scale = args.bake_scale;
    if !(bake_scale.is_power_of_two() && (2..=8).contains(&bake_scale)) {
        bail!("--bake-scale {bake_scale}: 2, 4 or 8");
    }
    let profile = match variant {
        AssetVariant::Voodoo => RenderProfile::Glide,
        AssetVariant::Software => RenderProfile::Software,
    };
    let sectors = mesh_export::parse_sectors(&args.sectors)?;
    let layout = |kind: &str, source: &str, atlas: usize, chapter: &str, game: &TextureAtlas| {
        mesh_export::Layout {
            kind: kind.to_owned(),
            source: source.to_owned(),
            atlas,
            chapter: chapter.to_owned(),
            sectors: sectors.clone(),
            obj: PathBuf::new(),
            picture: PathBuf::new(),
            bake_picture: PathBuf::new(),
            bake_scale,
            grid: mesh_export::Grid::new(game.page_count(), game.image().width()),
            pages: Vec::new(),
        }
    };
    let written = if let Some(id) = &args.car {
        let cars = data.cars(variant).context("car list")?;
        let entry = (cars.iter())
            .find(|c| c.id.eq_ignore_ascii_case(id))
            .with_context(|| format!("no car {id} in this variant's files"))?;
        let car = (data.load_car(entry)).with_context(|| format!("loading {}", entry.id))?;
        if car.models.textures.is_none() {
            bail!("{id} has no textures (Gouraud only)");
        }
        let scene = VehicleScene::from_car(&car, profile);
        if let Some(path) = &args.faces {
            std::fs::create_dir_all(&args.out)?;
            std::fs::write(path, car_faces(&scene))
                .with_context(|| format!("writing {}", path.display()))?;
        }
        let layout = layout("car", &entry.id, 0, &car.models.texture_name, &scene.atlas);
        mesh_export::write_export(&args.out, layout, &car_parts(&scene), &scene.atlas)?
    } else {
        let tracks = data.tracks(variant).context("track list")?;
        let entry = (tracks.iter())
            .find(|t| t.id.eq_ignore_ascii_case(&args.track))
            .with_context(|| format!("no track {} in this variant's files", args.track))?;
        let track = (data.load_track(entry)).with_context(|| format!("loading {}", entry.id))?;
        let names = atlases(&track);
        let atlas = args.atlas;
        let (chapter, _) = *(names.get(atlas))
            .with_context(|| format!("{} atlases: no atlas {atlas}", names.len()))?;
        let scene = TrackScene::from_track(&track, profile);
        let parts = track_parts(&scene, atlas, &sectors);
        if parts.is_empty() {
            bail!("nothing of atlas {atlas} ({chapter}) in those sectors");
        }
        let game = &scene.atlases[atlas];
        let layout = layout("track", &entry.id, atlas, chapter, game);
        mesh_export::write_export(&args.out, layout, &parts, game)?
    };
    std::fs::write(args.out.join("LISEZMOI.txt"), NOTICE)?;
    let (w, h) = written.grid.picture_size(written.bake_scale);
    for page in written.pages.iter().filter(|u| u.covered > 0) {
        log::info!(
            "page {:02}: {} texels painted, {} of them more than once, {} once the _shared objects are left out",
            page.page,
            page.covered,
            page.shared,
            page.shared_baked
        );
    }
    log::info!(
        "{} written to {}: bake into {} ({w}×{h}), then split-atlas --layout {}",
        written.obj.display(),
        args.out.display(),
        written.bake_picture.display(),
        args.out.join(mesh_export::LAYOUT).display()
    );
    Ok(())
}

/// A car's intact body pieces and wheels. The damaged bodies use the same pages as the intact
/// one, the simplified models too with coarser coordinates: painting these paints them all.
fn car_parts(scene: &VehicleScene) -> Vec<mesh_export::Part<'_>> {
    (scene.parts.iter())
        .filter_map(|part| {
            let name = match part.kind {
                PartKind::Chassis {
                    damage: DamageState::Intact,
                    piece,
                } => format!("body_{piece:?}"),
                PartKind::Wheel(wheel) => format!("wheel_{wheel:?}"),
                _ => return None,
            };
            Some(mesh_export::Part {
                name,
                mesh: &part.mesh,
                transform: part.transform,
            })
        })
        .collect()
}

/// Every textured triangle of the car's bodies (all damage states) and wheels, one per line:
/// the part, the page, then its corners in texels of the page (x right, y down).
fn car_faces(scene: &VehicleScene) -> String {
    let size = scene.atlas.image().width() as f32;
    let mut out = String::from("part\tpage\tx0\ty0\tx1\ty1\tx2\ty2\n");
    for part in &scene.parts {
        let name = match part.kind {
            PartKind::Chassis { damage, piece } => format!("body_{piece:?}_{damage:?}"),
            PartKind::Wheel(wheel) => format!("wheel_{wheel:?}"),
            _ => continue,
        };
        for tri in part.mesh.indices.as_chunks::<3>().0 {
            let corners =
                tri.map(|i| mesh_export::page_of(&scene.atlas, part.mesh.uvs[i as usize]));
            let [Some((page, a)), Some((p1, b)), Some((p2, c))] = corners else {
                continue;
            };
            if page != p1 || page != p2 {
                continue;
            }
            let _ = write!(out, "{name}\t{page}");
            for [u, v] in [a, b, c] {
                let _ = write!(out, "\t{:.2}\t{:.2}", u * size, v * size);
            }
            out.push('\n');
        }
    }
    out
}

/// A track's geometry drawn with atlas `atlas`, in the sectors given (all if empty). The
/// decorations that move when hit belong to no sector: they come only with every sector.
fn track_parts<'a>(
    scene: &'a TrackScene,
    atlas: usize,
    sectors: &[usize],
) -> Vec<mesh_export::Part<'a>> {
    let wanted = |sector: usize| sectors.is_empty() || sectors.binary_search(&sector).is_ok();
    let layers = (scene.layers.iter())
        .filter(|layer| layer.atlas == atlas && layer.kind != LayerKind::Mirror)
        .filter(|layer| wanted(layer.sector))
        .map(|layer| mesh_export::Part {
            name: format!("{:?}_{}", layer.kind, layer.sector).to_ascii_lowercase(),
            mesh: &layer.mesh,
            transform: Mat4::IDENTITY,
        });
    let movable = (scene.movable_objects.iter().enumerate())
        .filter(|(_, object)| sectors.is_empty() && object.atlas == atlas)
        .map(|(k, object)| mesh_export::Part {
            name: format!("movable_{k}"),
            mesh: &object.mesh,
            transform: Mat4::IDENTITY,
        });
    layers.chain(movable).collect()
}

/// `split-atlas`: the baked picture cut into pages for `assemble --from`.
fn split_atlas(args: &SplitAtlasArgs) -> Result<()> {
    let layout = mesh_export::read_layout(&args.layout)?;
    let scale = args.scale.unwrap_or(layout.bake_scale);
    let written = mesh_export::split(&layout, &args.image, scale, args.all_pages, &args.out)?;
    let source = if layout.kind == "car" {
        format!("--car {}", layout.source)
    } else {
        format!("--track {} --atlas {}", layout.source, layout.atlas)
    };
    log::info!(
        "{written} pages of {} ×{scale} written to {}; next: nitro-pack assemble {source} --from {}",
        layout.chapter,
        args.out.display(),
        args.out.display()
    );
    Ok(())
}

fn export(name: &str, chapter: &TextureChapter, out: &Path) -> Result<()> {
    let atlas = TextureAtlas::from_chapter(Some(chapter));
    let stem = file_stem(name);
    let mut template = format!(
        "# Pages de {name} : {} pages de {} texels.\n# Pour un pack, reprendre ce fichier, \
         fixer scale et pointer color/normal/roughness sur les images HD.\nname = \"{name}\"\n\
         scale = 4\n",
        atlas.page_count(),
        atlas.image().width()
    );
    for page in 0..atlas.page_count() {
        let file = format!("{stem}/{page:02}.png");
        write_png(&out.join(&file), &page_image(&atlas, page))?;
        let regions: Vec<_> = (chapter.regions.get(page).into_iter().flatten())
            .map(|r| {
                format!(
                    "{} ({},{})-({},{})",
                    r.name, r.left, r.top, r.right, r.bottom
                )
            })
            .collect();
        let _ = write!(
            template,
            "\n# {file}: {}\n# [[page]]\n# chapter = \"{name}\"\n# page = {page}\n\
             # color = \"hd/{stem}/{page:02}.png\"\n# normal = \"hd/{stem}/{page:02}_n.png\"\n",
            regions.join("; ")
        );
    }
    std::fs::write(out.join("pack.template.toml"), template)?;
    std::fs::write(out.join("LISEZMOI.txt"), NOTICE)?;
    log::info!(
        "{} pages of {name} written to {}",
        atlas.page_count(),
        out.display()
    );
    Ok(())
}

fn reference(
    name: &str,
    chapter: &TextureChapter,
    pages: &[usize],
    scale: u32,
    strength: f32,
    out: &Path,
) -> Result<()> {
    let atlas = TextureAtlas::from_chapter(Some(chapter));
    let stem = file_stem(name);
    let mut manifest = Manifest {
        name: format!("{name}, reference x{scale} (test)"),
        scale,
        pages: Vec::new(),
        pictures: Vec::new(),
        glyph_pages: Vec::new(),
        skies: Vec::new(),
        panoramas: Vec::new(),
    };
    for &page in pages {
        if page >= atlas.page_count() {
            bail!("{name} has {} pages: no page {page}", atlas.page_count());
        }
        let color =
            open_pod_nitro::texture_pack::smooth_enlarge(&page_image(&atlas, page), scale as usize);
        let normal = open_pod_nitro::texture_pack::normals_from_brightness(&color, strength);
        let (color_file, normal_file) = (
            PathBuf::from(format!("{stem}/{page:02}.png")),
            PathBuf::from(format!("{stem}/{page:02}_n.png")),
        );
        write_png(&out.join(&color_file), &color)?;
        write_png(&out.join(&normal_file), &normal)?;
        manifest.pages.push(PageEntry {
            chapter: name.to_owned(),
            page,
            color: Some(color_file),
            normal: Some(normal_file),
            scale: None,
            roughness: None,
            hash: None,
        });
    }
    std::fs::write(out.join(MANIFEST), toml::to_string(&manifest)?)?;
    std::fs::write(out.join("LISEZMOI.txt"), NOTICE)?;
    log::info!(
        "test pack of {} pages of {name} written to {}",
        pages.len(),
        out.display()
    );
    Ok(())
}

/// Whether `assemble`'s pages for the chapter `name`, of the game's `atlas`, replace a pack's
/// `entry`: one of that name for one of its pages, or without a hash (it would match them too).
/// Another picture's pages of the same name stay.
fn replaced(entry: &PageEntry, name: &str, atlas: &TextureAtlas) -> bool {
    entry.chapter.eq_ignore_ascii_case(name)
        && entry.hash.as_ref().is_none_or(|hash| {
            entry.page < atlas.page_count()
                && page_hash(atlas, entry.page).eq_ignore_ascii_case(hash)
        })
}

fn assemble(
    name: &str,
    chapter: &TextureChapter,
    from: &Path,
    relief: hd_generate::Relief,
    out: &Path,
) -> Result<()> {
    let atlas = TextureAtlas::from_chapter(Some(chapter));
    let size = atlas.image().width();
    let stem = file_stem(name);
    let mut scale = None;
    let mut pages = Vec::new();
    for page in 0..atlas.page_count() {
        let source = from.join(format!("{page:02}.png"));
        if !source.is_file() {
            continue;
        }
        let enlarged = open_pod_nitro::png_io::read_png(&source)
            .with_context(|| format!("reading {}", source.display()))?;
        let page_scale = enlarged.width() / size;
        if enlarged.width() != size * page_scale || enlarged.height() != enlarged.width() {
            bail!(
                "{}: {}×{} is not a square multiple of {size}",
                source.display(),
                enlarged.width(),
                enlarged.height()
            );
        }
        if *scale.get_or_insert(page_scale) != page_scale {
            bail!("{}: every page must be enlarged as much", source.display());
        }
        let original = page_image(&atlas, page);
        let pictures = hd_generate::page_pictures(&original, &enlarged, relief)
            .context("an enlargement of the page's shape")?;
        // Named after the game's page too: chapters of one name do not overwrite each other.
        let hash = page_hash(&atlas, page);
        let (color_file, normal_file, roughness_file) = (
            PathBuf::from(format!("{stem}/{page:02}_{hash}.png")),
            PathBuf::from(format!("{stem}/{page:02}_{hash}_n.png")),
            PathBuf::from(format!("{stem}/{page:02}_{hash}_r.png")),
        );
        write_png(&out.join(&color_file), &pictures.color)?;
        write_png(&out.join(&normal_file), &pictures.normal)?;
        write_png(&out.join(&roughness_file), &pictures.roughness)?;
        pages.push(PageEntry {
            chapter: name.to_owned(),
            page,
            color: Some(color_file),
            normal: Some(normal_file),
            scale: None,
            roughness: Some(roughness_file),
            hash: Some(hash),
        });
    }
    let Some(scale) = scale else {
        bail!("no enlarged page (00.png, 01.png…) in {}", from.display());
    };
    let page_count = pages.len();
    let scale = u32::try_from(scale)?;
    if !(scale.is_power_of_two() && (2..=MAX_SCALE).contains(&scale)) {
        bail!("pages enlarged ×{scale}: 2, 4 or 8");
    }
    // Another chapter's pages already in the pack stay: a track and its cars share one pack.
    let mut manifest = Manifest {
        name: format!("{name}, enlarged x{scale}"),
        scale,
        pages: Vec::new(),
        pictures: Vec::new(),
        glyph_pages: Vec::new(),
        skies: Vec::new(),
        panoramas: Vec::new(),
    };
    if let Ok(text) = std::fs::read_to_string(out.join(MANIFEST)) {
        let existing: Manifest = toml::from_str(&text)
            .with_context(|| format!("reading {}", out.join(MANIFEST).display()))?;
        // Pages of another scale than the pack's say theirs.
        if existing.scale != scale {
            for entry in &mut pages {
                entry.scale = Some(scale);
            }
        }
        manifest.scale = existing.scale;
        manifest.name = format!("{} + {name}", existing.name);
        manifest.pages = (existing.pages.into_iter())
            .filter(|entry| !replaced(entry, name, &atlas))
            .collect();
        // The interface's pictures, if the pack has them, stay.
        manifest.pictures = existing.pictures;
        manifest.glyph_pages = existing.glyph_pages;
    }
    manifest.pages.extend(pages);
    std::fs::write(out.join(MANIFEST), toml::to_string(&manifest)?)?;
    std::fs::write(out.join("LISEZMOI.txt"), NOTICE)?;
    log::info!(
        "{} pages of {name} written to the pack in {}",
        page_count,
        out.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use open_pod_formats::common::ColorFormat;

    use super::*;

    /// A chapter of one 2 × 2 RGB565 page, all of `value`.
    fn chapter(value: u16) -> TextureChapter {
        TextureChapter {
            regions: vec![Vec::new()],
            format: ColorFormat::Rgb565,
            page_size: 2,
            pages: vec![value.to_le_bytes().repeat(4)],
        }
    }

    fn entry(name: &str, page: usize, hash: Option<String>) -> PageEntry {
        PageEntry {
            chapter: name.to_owned(),
            page,
            color: None,
            normal: None,
            scale: None,
            roughness: None,
            hash,
        }
    }

    #[test]
    fn assembling_a_chapter_keeps_another_picture_of_its_name() {
        let ours = TextureAtlas::from_chapter(Some(&chapter(1)));
        let theirs = TextureAtlas::from_chapter(Some(&chapter(2)));
        let ours_hash = Some(page_hash(&ours, 0));
        let theirs_hash = Some(page_hash(&theirs, 0));
        assert!(replaced(&entry("LEPANO", 0, ours_hash), "lepano", &ours));
        assert!(!replaced(&entry("lepano", 0, theirs_hash), "lepano", &ours));
        assert!(!replaced(&entry("bus", 0, None), "lepano", &ours));
        // Without a hash an entry would also take our page: ours replaces it.
        assert!(replaced(&entry("lepano", 0, None), "lepano", &ours));
        // A page beyond ours is another picture's.
        assert!(!replaced(
            &entry("lepano", 3, Some("0".repeat(16))),
            "lepano",
            &ours
        ));
    }
}
