// SPDX-License-Identifier: GPL-3.0-or-later
//! raylib's textures, shaders, meshes and models: handles on what the GPU side keeps, which
//! free it as they drop.

use std::ops::{Deref, DerefMut};

use wgpu::AddressMode;

use crate::core;
use crate::error::{GenMeshError, UpdateTextureError};
use crate::ffi;
use crate::gpu::program::Location;
use crate::gpu::{MeshData, Mipmaps};
use crate::image::Image;
use crate::types::{
    Color, MaterialMapIndex, Matrix, TextureFilter, TextureWrap, Vector2, Vector3, Vector4,
};
use crate::window_handle::RaylibThread;

/// Bytes a texel.
const TEXEL: usize = 4;

/// A handle's raw struct, by reference or by its fields.
macro_rules! raw_of {
    ($handle:ty, $raw:ty) => {
        impl Deref for $handle {
            type Target = $raw;
            fn deref(&self) -> &$raw {
                &self.0
            }
        }

        impl DerefMut for $handle {
            fn deref_mut(&mut self) -> &mut $raw {
                &mut self.0
            }
        }

        impl AsRef<$raw> for $handle {
            fn as_ref(&self) -> &$raw {
                &self.0
            }
        }
    };
}

/// A texture, freed on drop.
#[derive(Debug)]
pub struct Texture2D(pub(crate) ffi::Texture2D);
raw_of!(Texture2D, ffi::Texture2D);

impl Drop for Texture2D {
    fn drop(&mut self) {
        core::try_with(|core| core.gpu.unload_texture(self.0.id));
    }
}

impl Texture2D {
    pub(crate) fn upload(image: &Image) -> Option<Self> {
        let size = (image.width as u32, image.height as u32);
        let id = core::with(|core| {
            let largest = core.gpu.largest_texture();
            if size.0 == 0 || size.1 == 0 || size.0 > largest || size.1 > largest {
                return None;
            }
            Some(core.gpu.load_texture(size, image.pixels()))
        })?;
        Some(Self(ffi::Texture2D::new(id, image.width, image.height)))
    }

    /// Replaces the texels: RGBA rows from the first.
    pub fn update_texture(&mut self, pixels: &[u8]) -> Result<(), UpdateTextureError> {
        let expect = self.0.width as usize * self.0.height as usize * TEXEL;
        if pixels.len() != expect {
            return Err(UpdateTextureError::WrongDataSize {
                expect,
                actual: pixels.len(),
            });
        }
        core::with(|core| core.gpu.write_texture(self.0.id, pixels));
        Ok(())
    }

    /// Makes the smaller levels from the largest.
    pub fn gen_texture_mipmaps(&mut self) {
        self.0.mipmaps = core::with(|core| core.gpu.generate_mipmaps(self.0.id)) as i32;
    }
}

/// How a texture is read; a render texture's as well.
pub trait RaylibTexture2D: AsRef<ffi::Texture2D> {
    fn set_texture_filter(&self, _: &RaylibThread, filter: TextureFilter) {
        let mipmaps = self.as_ref().mipmaps > 1;
        core::with(|core| {
            core.gpu.set_sampling(self.as_ref().id, |sampling| {
                // As raylib: the anisotropy leaves the filters as they are.
                let (linear, between) = match filter {
                    TextureFilter::TEXTURE_FILTER_POINT => (false, Mipmaps::Nearest),
                    TextureFilter::TEXTURE_FILTER_BILINEAR => (true, Mipmaps::Nearest),
                    TextureFilter::TEXTURE_FILTER_TRILINEAR => (true, Mipmaps::Linear),
                    TextureFilter::TEXTURE_FILTER_ANISOTROPIC_4X => {
                        sampling.anisotropy = 4;
                        return;
                    }
                    TextureFilter::TEXTURE_FILTER_ANISOTROPIC_8X => {
                        sampling.anisotropy = 8;
                        return;
                    }
                    TextureFilter::TEXTURE_FILTER_ANISOTROPIC_16X => {
                        sampling.anisotropy = 16;
                        return;
                    }
                };
                sampling.mag_linear = linear;
                sampling.min_linear = linear;
                sampling.mipmaps = if mipmaps { between } else { Mipmaps::Unread };
            });
        });
    }

    fn set_texture_wrap(&self, _: &RaylibThread, wrap: TextureWrap) {
        let mode = match wrap {
            TextureWrap::TEXTURE_WRAP_REPEAT => AddressMode::Repeat,
            TextureWrap::TEXTURE_WRAP_CLAMP => AddressMode::ClampToEdge,
            TextureWrap::TEXTURE_WRAP_MIRROR_REPEAT => AddressMode::MirrorRepeat,
        };
        core::with(|core| {
            (core.gpu).set_sampling(self.as_ref().id, |sampling| sampling.wrap = [mode; 2]);
        });
    }
}
impl<T: AsRef<ffi::Texture2D>> RaylibTexture2D for T {}

/// A texture to draw into, freed on drop.
#[derive(Debug)]
pub struct RenderTexture2D(pub(crate) ffi::RenderTexture2D);
raw_of!(RenderTexture2D, ffi::RenderTexture2D);

impl AsRef<ffi::Texture2D> for RenderTexture2D {
    fn as_ref(&self) -> &ffi::Texture2D {
        &self.0.texture
    }
}

impl RenderTexture2D {
    pub(crate) fn make(width: u32, height: u32) -> Option<Self> {
        let id = core::with(|core| {
            let largest = core.gpu.largest_texture();
            let fits = (1..=largest).contains(&width) && (1..=largest).contains(&height);
            fits.then(|| core.gpu.load_render_texture((width, height)))
        })?;
        let texture = ffi::Texture2D::new(id, width as i32, height as i32);
        Some(Self(ffi::RenderTexture2D { id, texture }))
    }

    /// The framebuffer's number.
    pub fn id(&self) -> u32 {
        self.0.id
    }
}

impl Drop for RenderTexture2D {
    fn drop(&mut self) {
        core::try_with(|core| core.gpu.unload_texture(self.0.id));
    }
}

/// A shader program, freed on drop.
#[derive(Debug)]
pub struct Shader(pub(crate) ffi::Shader);
raw_of!(Shader, ffi::Shader);

/// A value a uniform takes.
pub trait ShaderV: bytemuck::NoUninit {}

impl ShaderV for f32 {}
impl ShaderV for i32 {}
impl ShaderV for Vector2 {}
impl ShaderV for Vector3 {}
impl ShaderV for Vector4 {}
impl ShaderV for [i32; 2] {}
impl ShaderV for [i32; 3] {}
impl ShaderV for [f32; 2] {}
impl ShaderV for [f32; 3] {}
impl ShaderV for [f32; 4] {}

impl Shader {
    /// The pair compiled, raylib's default if it does not compile.
    pub(crate) fn compile(vertex: &str, fragment: &str) -> Self {
        let id = core::with(|core| {
            core.gpu
                .load_program(vertex, fragment)
                .unwrap_or_else(|error| {
                    // `init_checking`: a test, which must fail.
                    let checking = core.gpu.adapter.backend == wgpu::Backend::Noop;
                    assert!(!checking, "a shader does not compile: {error}");
                    log::error!("a shader does not compile, drawing without it: {error}");
                    core.rl.default_program
                })
        });
        Self(ffi::Shader { id })
    }

    /// Where a uniform is; -1 if the shader has none of this name.
    pub fn get_shader_location(&self, name: &str) -> i32 {
        core::with(|core| core.gpu.location(self.0.id, name)).map_or(-1, Location::number)
    }

    pub fn set_shader_value<S: ShaderV>(&mut self, location: i32, value: S) {
        self.set_shader_value_v(location, std::slice::from_ref(&value));
    }

    /// Sets an array from its first element.
    pub fn set_shader_value_v<S: ShaderV>(&mut self, location: i32, values: &[S]) {
        set_uniform(self.0.id, location, bytemuck::cast_slice(values));
    }
}

pub(crate) fn set_uniform(program: u32, location: i32, bytes: &[u8]) {
    if let Some(Location::Uniform(at)) = Location::from_number(location) {
        core::with(|core| core.gpu.set_uniform(program, at, bytes));
    }
}

impl Drop for Shader {
    fn drop(&mut self) {
        core::try_with(|core| {
            if self.0.id != core.rl.default_program {
                core.gpu.unload_program(self.0.id);
            }
        });
    }
}

/// A mesh in GPU memory, freed on drop.
#[derive(Debug)]
pub struct Mesh(ffi::Mesh);
raw_of!(Mesh, ffi::Mesh);

/// A mesh someone else frees.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub struct WeakMesh(ffi::Mesh);
raw_of!(WeakMesh, ffi::Mesh);

impl Drop for Mesh {
    fn drop(&mut self) {
        core::try_with(|core| core.gpu.unload_mesh(self.0.vaoId));
    }
}

impl Mesh {
    /// A mesh of these vertices, to give the rest and build.
    pub fn gen_mesh<'a>(vertices: &'a [Vector3], texcoords: &'a [Vector2]) -> MeshBuilder<'a> {
        MeshBuilder {
            vertices,
            texcoords,
            normals: &[],
            colors: &[],
            texcoords2: &[],
            indices: &[],
        }
    }

    /// Leaves the freeing to someone else.
    ///
    /// # Safety
    /// The mesh is freed once, by a model it is given to.
    #[allow(unsafe_code)]
    pub unsafe fn make_weak(self) -> WeakMesh {
        let weak = WeakMesh(self.0);
        std::mem::forget(self);
        weak
    }
}

pub struct MeshBuilder<'a> {
    vertices: &'a [Vector3],
    texcoords: &'a [Vector2],
    normals: &'a [Vector3],
    colors: &'a [Color],
    texcoords2: &'a [Vector2],
    indices: &'a [u16],
}

impl<'a> MeshBuilder<'a> {
    pub fn normals(&mut self, normals: &'a [Vector3]) -> &mut Self {
        self.normals = normals;
        self
    }

    pub fn colors(&mut self, colors: &'a [Color]) -> &mut Self {
        self.colors = colors;
        self
    }

    pub fn texcoords2(&mut self, texcoords2: &'a [Vector2]) -> &mut Self {
        self.texcoords2 = texcoords2;
        self
    }

    pub fn indices(&mut self, indices: &'a [u16]) -> &mut Self {
        self.indices = indices;
        self
    }

    /// Uploads the mesh.
    pub fn build(&self, _: &RaylibThread) -> Result<Mesh, GenMeshError> {
        let count = self.vertices.len();
        let fits = |len: usize| len == 0 || len == count;
        let whole = fits(self.texcoords.len())
            && fits(self.normals.len())
            && fits(self.colors.len())
            && fits(self.texcoords2.len())
            && self.indices.iter().all(|&index| usize::from(index) < count);
        if count == 0 || !whole {
            return Err(GenMeshError::InvalidMesh);
        }
        let data = MeshData {
            streams: [
                bytemuck::cast_slice(self.vertices),
                bytemuck::cast_slice(self.texcoords),
                bytemuck::cast_slice(self.normals),
                bytemuck::cast_slice(self.colors),
                bytemuck::cast_slice(self.texcoords2),
            ],
            indices: self.indices,
            vertices: count as u32,
        };
        let corners = if self.indices.is_empty() {
            count
        } else {
            self.indices.len()
        };
        Ok(Mesh(ffi::Mesh {
            vertexCount: count as i32,
            triangleCount: (corners / 3) as i32,
            vaoId: core::with(|core| core.gpu.load_mesh(&data)),
        }))
    }
}

/// A material of a model, which frees neither its textures nor its shader.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub struct WeakMaterial(ffi::Material);
raw_of!(WeakMaterial, ffi::Material);

impl WeakMaterial {
    pub fn set_material_texture(
        &mut self,
        map: MaterialMapIndex,
        texture: impl AsRef<ffi::Texture2D>,
    ) {
        self.0.maps[map as usize].texture = *texture.as_ref();
    }

    pub fn set_shader(&mut self, shader: impl AsRef<ffi::Shader>) {
        self.0.shader = *shader.as_ref();
    }
}

/// A mesh with its material and place, freed on drop.
#[derive(Debug)]
pub struct Model(ffi::Model);
raw_of!(Model, ffi::Model);

impl Model {
    /// Takes the mesh over.
    pub(crate) fn of_mesh(mesh: WeakMesh) -> Self {
        let default_program = core::with(|core| core.rl.default_program);
        Self(ffi::Model {
            transform: Matrix::identity(),
            meshCount: 1,
            materialCount: 1,
            // Both given back in `drop`.
            meshes: Box::into_raw(Box::new(mesh.0)),
            materials: Box::into_raw(Box::new(ffi::Material::new(default_program))),
        })
    }

    pub fn set_transform(&mut self, transform: &Matrix) {
        self.0.transform = *transform;
    }

    #[allow(unsafe_code)]
    pub fn materials_mut(&mut self) -> &mut [WeakMaterial] {
        // SAFETY: the one material `of_mesh` made, borrowed as this model is;
        // `WeakMaterial` is a transparent wrapper of it.
        unsafe {
            std::slice::from_raw_parts_mut(self.0.materials.cast(), self.0.materialCount as usize)
        }
    }
}

impl Drop for Model {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: made by `Box::into_raw` in `of_mesh`, given back once, here.
        let (mesh, _) = unsafe {
            (
                Box::from_raw(self.0.meshes),
                Box::from_raw(self.0.materials),
            )
        };
        core::try_with(|core| core.gpu.unload_mesh(mesh.vaoId));
    }
}
