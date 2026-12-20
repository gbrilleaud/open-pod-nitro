// SPDX-License-Identifier: GPL-3.0-or-later
//! What the renderer draws, independent of where it comes from: a POD track
//! (`load.rs`, native) or the browser's test scene (`web.rs`).

use glam::{Vec2, Vec3};
use open_pod_mesh::{FlyCamera, RgbaImage, TriMesh};

/// How an atlas is sampled.
// The browser shows only the test scene, which is mipmapped.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sampling {
    /// Nearest texel: the software renderer.
    Nearest,
    /// Bilinear: the 3dfx build.
    Bilinear,
    /// Trilinear with mipmaps and ×8 anisotropy: HD pictures (Open-Pod Nitro).
    Anisotropic,
}

/// A texture atlas: pages stacked vertically, as `open_pod_mesh::TextureAtlas` lays them out
/// (an HD pack's atlas keeps that layout, each page larger).
pub(crate) struct AtlasData {
    pub(crate) image: RgbaImage,
    pub(crate) sampling: Sampling,
}

/// A mesh and the atlas it is textured with.
pub(crate) struct MeshData {
    pub(crate) atlas: usize,
    pub(crate) mesh: TriMesh,
}

/// An equirectangular sky picture (`open_pod_nitro::sky_pack`).
pub(crate) struct SkyData {
    pub(crate) image: RgbaImage,
    /// Turn in radians, clockwise seen from above.
    pub(crate) yaw: f32,
    pub(crate) brightness: f32,
}

/// Everything the renderer uploads.
pub(crate) struct SceneData {
    pub(crate) meshes: Vec<MeshData>,
    pub(crate) atlases: Vec<AtlasData>,
    pub(crate) sky: Option<SkyData>,
    /// The background where there is no sky.
    pub(crate) clear: [u8; 4],
    /// Shading of the 3dfx build (else the software renderer's).
    pub(crate) glide: bool,
    /// Where the camera starts.
    pub(crate) start: FlyCamera,
    /// A top view of the whole scene (key T).
    pub(crate) overview: FlyCamera,
}

/// A white, plainly lit test scene: a chequered floor and a few cubes. The browser build shows
/// it (it has no game data), and it needs nothing on disk.
pub(crate) fn test_scene() -> SceneData {
    let mut checker = RgbaImage::filled(64, 68, [255, 255, 255, 255]);
    for y in 0..64 {
        for (x, px) in checker.row_mut(y).iter_mut().enumerate() {
            if (x / 8 + y / 8) % 2 == 0 {
                *px = [70, 110, 160, 255];
            }
        }
    }
    let grey = [128, 128, 128, 255];
    let mut floor = TriMesh::default();
    let size = 100.0;
    for (corner, uv) in [
        (Vec3::new(-size, 0.0, -size), Vec2::new(0.0, 0.0)),
        (Vec3::new(size, 0.0, -size), Vec2::new(1.0, 0.0)),
        (Vec3::new(size, 0.0, size), Vec2::new(1.0, 0.94)),
        (Vec3::new(-size, 0.0, size), Vec2::new(0.0, 0.94)),
    ] {
        floor.positions.push(corner);
        floor.normals.push(Vec3::Y);
        floor.uvs.push(uv);
        floor.colors.push(grey);
    }
    floor.indices.extend([0, 2, 1, 0, 3, 2]);
    let mut meshes = vec![MeshData {
        atlas: 0,
        mesh: floor,
    }];
    for k in 0..5 {
        let at = Vec3::new(-40.0 + 20.0 * k as f32, 3.0, -20.0);
        meshes.push(MeshData {
            atlas: 0,
            mesh: cube(at, 3.0 + k as f32),
        });
    }
    let start = FlyCamera::looking_at(Vec3::new(0.0, 15.0, 40.0), Vec3::new(0.0, 0.0, -20.0));
    SceneData {
        meshes,
        atlases: vec![AtlasData {
            image: checker,
            sampling: Sampling::Anisotropic,
        }],
        sky: None,
        clear: [90, 130, 190, 255],
        glide: false,
        start,
        overview: FlyCamera::looking_at(Vec3::new(0.0, 150.0, 40.0), Vec3::ZERO),
    }
}

/// A cube of half size `half` around `centre`, white (the atlas's last rows), lit from above.
fn cube(centre: Vec3, half: f32) -> TriMesh {
    let mut mesh = TriMesh::default();
    let white = Vec2::new(0.5, 0.97);
    for axis in [Vec3::X, Vec3::Y, Vec3::Z, -Vec3::X, -Vec3::Y, -Vec3::Z] {
        let (u, v) = axis.any_orthonormal_pair();
        let first = mesh.positions.len() as u32;
        let shade = (95.0 + 30.0 * axis.y) as u8;
        for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            mesh.positions.push(centre + (axis + u * a + v * b) * half);
            mesh.normals.push(axis);
            mesh.uvs.push(white);
            mesh.colors.push([shade, shade, shade, 255]);
        }
        // Counter-clockwise seen from outside: u × v = axis.
        let quad = if u.cross(v).dot(axis) > 0.0 {
            [0, 1, 2, 0, 2, 3]
        } else {
            [0, 2, 1, 0, 3, 2]
        };
        mesh.indices.extend(quad.map(|i| first + i));
    }
    mesh
}
