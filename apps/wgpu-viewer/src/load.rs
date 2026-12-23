// SPDX-License-Identifier: GPL-3.0-or-later
//! A POD track as [`SceneData`], with all the conversion done by the crates the game uses
//! (`open-pod-data`, `open-pod-mesh`, `open-pod-nitro`): nothing here knows the file formats.

use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use glam::Vec3;
use open_pod_data::{DirSource, GameData, locate_data_dir};
use open_pod_formats::AssetVariant;
use open_pod_formats::track::{Track, TrackDirection};
use open_pod_mesh::light::RenderProfile;
use open_pod_mesh::{FlyCamera, LayerKind, TrackMarkers, TrackScene, TriMesh};
use open_pod_nitro::TexturePack;
use open_pod_nitro::sky_pack::bake_original;

use crate::scene::{AtlasData, MeshData, Sampling, SceneData, SkyData};

/// Start view: as the track viewer's, behind and above the first grid slot.
const START_BEHIND: f32 = 12.0;
const START_ABOVE: f32 = 5.0;
const START_AHEAD: f32 = 20.0;
/// Width of the game's sky baked into a picture when no pack has one.
const BAKED_SKY_WIDTH: usize = 4096;

/// Where the track and its pictures come from.
pub(crate) struct Source<'a> {
    pub(crate) data: Option<&'a Path>,
    pub(crate) track: Option<&'a str>,
    pub(crate) variant: AssetVariant,
    /// An HD texture pack (`pack.toml`), as `[textures] pack` of `nitro.toml`.
    pub(crate) pack: Option<&'a Path>,
    /// A sky pack, as `[skies] pack`.
    pub(crate) skies: Option<&'a Path>,
}

/// A loaded track: its name, the parsed file, the scene built from it and its render profile.
pub(crate) struct Loaded {
    pub(crate) id: String,
    pub(crate) track: Track,
    pub(crate) scene: TrackScene,
    pub(crate) profile: RenderProfile,
}

/// Reads the track and builds its scene.
pub(crate) fn track_scene(source: &Source<'_>) -> Result<Loaded> {
    let root = locate_data_dir(source.data)
        .context("POD data directory not found; pass --data or set OPEN_POD_DATA_DIR")?;
    let data = GameData::new(DirSource::new(root));
    let tracks = data.tracks(source.variant)?;
    ensure!(
        !tracks.is_empty(),
        "no {:?} track files found",
        source.variant
    );
    let entry = match source.track {
        Some(name) => match tracks.iter().find(|t| t.id.eq_ignore_ascii_case(name)) {
            Some(entry) => entry,
            None => bail!("track {name} not found"),
        },
        None => &tracks[0],
    };
    let track = data.load_track(entry)?;
    let profile = match source.variant {
        AssetVariant::Software => RenderProfile::Software,
        AssetVariant::Voodoo => RenderProfile::Glide,
    };
    let scene = TrackScene::from_track(&track, profile);
    log::info!("{}: {} layers", entry.path(), scene.layers.len());
    Ok(Loaded {
        id: entry.id.clone(),
        track,
        scene,
        profile,
    })
}

/// Loads and converts the track, with the packs' pictures.
pub(crate) fn load(source: &Source<'_>) -> Result<SceneData> {
    let Loaded {
        id,
        track,
        scene,
        profile,
    } = track_scene(source)?;

    // The pack's pictures where it has some, the game's atlas elsewhere.
    let mut hd = Vec::new();
    if let Some(dir) = source.pack {
        let pack =
            TexturePack::load(dir).with_context(|| format!("texture pack {}", dir.display()))?;
        hd = open_pod_nitro::track_hd_atlases(&pack, &track)?;
    }
    let game_sampling = match profile {
        RenderProfile::Software => Sampling::Nearest,
        RenderProfile::Glide => Sampling::Bilinear,
    };
    let atlases = (scene.atlases.iter().enumerate())
        .map(|(k, atlas)| match hd.get_mut(k).and_then(Option::take) {
            Some((hd, _)) => {
                log::info!("atlas {k}: HD ×{}, pages {:?}", hd.scale, hd.replaced);
                AtlasData {
                    image: hd.color,
                    sampling: Sampling::Anisotropic,
                }
            }
            None => AtlasData {
                image: atlas.image().clone(),
                sampling: game_sampling,
            },
        })
        .collect();

    let sky = match source.skies {
        Some(dir) => {
            let pack =
                TexturePack::load(dir).with_context(|| format!("sky pack {}", dir.display()))?;
            pack.sky(&id)?.map(|sky| SkyData {
                image: sky.image,
                yaw: sky.yaw,
                brightness: sky.brightness,
            })
        }
        None => None,
    };
    // Without a pack's sky, the game's own baked into the same kind of picture.
    let sky = sky.or_else(|| {
        (scene.sky.plane.is_some() || scene.sky.panorama.is_some()).then(|| SkyData {
            image: bake_original(&scene.sky, BAKED_SKY_WIDTH, true),
            yaw: 0.0,
            brightness: 1.0,
        })
    });

    let (lo, hi) = scene.bounds().context("track has no geometry")?;
    let centre = (lo + hi) * 0.5;
    let size = (hi - lo).max_element();
    let overview = FlyCamera::looking_at(centre + Vec3::new(0.0, size * 0.65, size * 0.25), centre);
    let markers = TrackMarkers::new(&track, track.direction(TrackDirection::Forward), 0);
    let start = markers.start.map_or(overview, |s| {
        let eye = s.position - s.forward * START_BEHIND + Vec3::Y * START_ABOVE;
        FlyCamera::looking_at(eye, s.position + s.forward * START_AHEAD)
    });

    let clear = scene.sky.clear;
    Ok(SceneData {
        meshes: meshes(scene),
        atlases,
        sky,
        clear,
        glide: profile == RenderProfile::Glide,
        start,
        overview,
    })
}

/// The static geometry: road and decoration layers, the decorations that can move where they
/// stand, and the animated faces' first picture. Not drawn in this spike: the 3dfx mirror
/// faces (their own shader), the animated objects and the wrong-way sign.
fn meshes(scene: TrackScene) -> Vec<MeshData> {
    let mut meshes = Vec::new();
    for layer in scene.layers {
        if layer.kind != LayerKind::Mirror {
            meshes.push(MeshData {
                atlas: layer.atlas,
                mesh: layer.mesh,
            });
        }
    }
    for object in scene.movable_objects {
        let mut mesh = TriMesh::default();
        mesh.append(&object.mesh, object.placed);
        meshes.push(MeshData {
            atlas: object.atlas,
            mesh,
        });
    }
    for faces in scene.animated_faces {
        if let Some(first) = faces.variants.into_iter().next() {
            meshes.push(MeshData {
                atlas: faces.atlas,
                mesh: first,
            });
        }
    }
    meshes
}
