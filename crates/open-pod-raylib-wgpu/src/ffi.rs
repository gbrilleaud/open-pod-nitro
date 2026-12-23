// SPDX-License-Identifier: GPL-3.0-or-later
//! The C functions of raylib and rlgl the renderer calls past raylib-rs, with their names,
//! types and constants.
//!
//! They are `unsafe` as raylib-rs declares them, so the same callers compile; here they check
//! what they are given, but for the pointers.
//!
//! # Safety
//! Those without a section on it have nothing to ask of their caller.
#![allow(
    unsafe_code,
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    reason = "C's signatures"
)]

use std::ffi::{CString, c_char, c_int, c_void};
use std::sync::Mutex;

use glam::Mat4;

pub use crate::audio::{
    AudioStream, CloseAudioDevice, InitAudioDevice, IsAudioDeviceReady, IsAudioStreamProcessed,
    LoadAudioStream, PlayAudioStream, SetAudioStreamBufferSizeDefault, UnloadAudioStream,
    UpdateAudioStream,
};
use crate::core::{self, Edited};
use crate::gpu::program::Location;
use crate::gpu::{UVS, WINDOW};
use crate::resources::set_uniform;
use crate::shapes;
pub use crate::types::{
    BlendMode, Camera2D, Camera3D, Color, Matrix, Rectangle, Vector2, Vector3, Vector4,
};
use crate::types::{FAR, NEAR, frustum};

pub type Camera = Camera3D;

pub const RL_PROJECTION: u32 = 0x1701;
pub const RL_MODELVIEW: u32 = 0x1700;
pub const RL_ZERO: u32 = 0;
pub const RL_SRC_ALPHA: u32 = 0x0302;
pub const RL_ONE_MINUS_SRC_ALPHA: u32 = 0x0303;
pub const RL_FUNC_ADD: u32 = 0x8006;
pub const RL_READ_FRAMEBUFFER: u32 = 0x8CA8;
pub const RL_DRAW_FRAMEBUFFER: u32 = 0x8CA9;
pub const RL_TEXTURE_WRAP_S: u32 = 0x2802;
pub const RL_TEXTURE_WRAP_T: u32 = 0x2803;
pub const RL_TEXTURE_WRAP_REPEAT: u32 = 0x2901;
pub const RL_TEXTURE_WRAP_CLAMP: u32 = 0x812F;

/// rlgl's blend modes, numbered as raylib's.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum rlBlendMode {
    RL_BLEND_ALPHA = 0,
    RL_BLEND_ADDITIVE = 1,
    RL_BLEND_MULTIPLIED = 2,
    RL_BLEND_ADD_COLORS = 3,
    RL_BLEND_SUBTRACT_COLORS = 4,
    RL_BLEND_ALPHA_PREMULTIPLY = 5,
    RL_BLEND_CUSTOM = 6,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderUniformDataType {
    SHADER_UNIFORM_FLOAT = 0,
    SHADER_UNIFORM_VEC2 = 1,
    SHADER_UNIFORM_VEC3 = 2,
    SHADER_UNIFORM_VEC4 = 3,
    SHADER_UNIFORM_INT = 4,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Texture2D {
    pub id: u32,
    pub width: i32,
    pub height: i32,
    pub mipmaps: i32,
}

impl Texture2D {
    pub(crate) fn new(id: u32, width: i32, height: i32) -> Self {
        Self {
            id,
            width,
            height,
            mipmaps: 1,
        }
    }
}

impl AsRef<Self> for Texture2D {
    fn as_ref(&self) -> &Self {
        self
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderTexture2D {
    /// The framebuffer's number: its texture's.
    pub id: u32,
    pub texture: Texture2D,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shader {
    pub id: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mesh {
    pub vertexCount: i32,
    pub triangleCount: i32,
    pub vaoId: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaterialMap {
    pub texture: Texture2D,
    pub color: Color,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Material {
    pub shader: Shader,
    /// By `MaterialMapIndex`.
    pub maps: [MaterialMap; 3],
}

impl Material {
    /// raylib's default: white, the white texture as its first.
    pub(crate) fn new(program: u32) -> Self {
        let mut maps = [MaterialMap {
            texture: Texture2D::default(),
            color: Color::WHITE,
        }; 3];
        maps[0].texture = Texture2D::new(crate::gpu::WHITE, 1, 1);
        Self {
            shader: Shader { id: program },
            maps,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub transform: Matrix,
    pub meshCount: i32,
    pub materialCount: i32,
    pub meshes: *mut Mesh,
    pub materials: *mut Material,
}

/// Replaces a vertex attribute of a mesh (0 positions, 1 texture coordinates, 3 colours) or its
/// indices (6), from the first; the texture coordinates from any (`offset`, in bytes).
///
/// # Safety
/// `data` holds `size` bytes.
pub unsafe fn UpdateMeshBuffer(
    mesh: Mesh,
    index: c_int,
    data: *const c_void,
    size: c_int,
    offset: c_int,
) {
    const SIZES: [usize; 4] = [12, 8, 12, 4];
    const INDICES: usize = 6;
    if size == 0 && index as usize != INDICES {
        return;
    }
    let bytes: &[u8] = if size == 0 {
        &[]
    } else {
        // SAFETY: the caller's word.
        unsafe { std::slice::from_raw_parts(data.cast::<u8>(), size as usize) }
    };
    let (attribute, from) = (index as usize, offset as usize);
    if attribute == INDICES && from == 0 {
        core::with(|core| core.gpu.write_indices(mesh.vaoId, bytes));
        return;
    }
    let all = SIZES
        .get(attribute)
        .map(|size| size * mesh.vertexCount as usize);
    let fits = if attribute == UVS {
        all.is_some_and(|all| from + bytes.len() <= all)
    } else {
        from == 0 && all == Some(bytes.len())
    };
    if !fits {
        log::error!("mesh buffer {index}: {size} bytes at {offset} do not fit it");
        return;
    }
    core::with(|core| core.gpu.write_mesh(mesh.vaoId, attribute, bytes, from));
}

/// The faces culling leaves out, as rlgl numbers them.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum rlCullMode {
    RL_CULL_FACE_FRONT = 0,
    RL_CULL_FACE_BACK = 1,
}

pub unsafe fn rlSetCullFace(mode: c_int) {
    let front = mode == rlCullMode::RL_CULL_FACE_FRONT as c_int;
    core::with(|core| core.rl.cull_front = front);
}

/// The program [`rlSetUniformMatrices`] writes to.
pub unsafe fn rlEnableShader(id: u32) {
    core::with(|core| core.rl.enabled = id);
}

/// Sets an array of matrices of the program enabled.
///
/// # Safety
/// `matrices` holds `count`.
pub unsafe fn rlSetUniformMatrices(location: c_int, matrices: *const Matrix, count: c_int) {
    // SAFETY: the caller's word.
    let matrices = unsafe { std::slice::from_raw_parts(matrices, count as usize) };
    let program = core::with(|core| core.rl.enabled);
    set_uniform(program, location, bytemuck::cast_slice(matrices));
}

pub unsafe fn rlDrawRenderBatchActive() {
    core::with(core::Core::flush);
}

pub unsafe fn rlSetBlendMode(mode: c_int) {
    core::with(|core| core.set_blend_mode(mode));
}

pub unsafe fn rlSetBlendFactors(source: c_int, target: c_int, equation: c_int) {
    core::with(|core| core.set_blend_factors(source, target, equation));
}

pub unsafe fn rlEnableBackfaceCulling() {
    core::with(|core| core.rl.cull = true);
}

pub unsafe fn rlDisableBackfaceCulling() {
    core::with(|core| core.rl.cull = false);
}

pub unsafe fn rlEnableDepthTest() {
    core::with(|core| core.rl.depth_test = true);
}

pub unsafe fn rlDisableDepthTest() {
    core::with(|core| core.rl.depth_test = false);
}

pub unsafe fn rlEnableDepthMask() {
    core::with(|core| core.rl.depth_write = true);
}

pub unsafe fn rlDisableDepthMask() {
    core::with(|core| core.rl.depth_write = false);
}

pub unsafe fn rlViewport(x: c_int, y: c_int, width: c_int, height: c_int) {
    core::with(|core| core.rl.viewport = [x, y, width, height]);
}

pub unsafe fn rlMatrixMode(mode: c_int) {
    core::with(|core| {
        core.rl.edited = if mode as u32 == RL_PROJECTION {
            Edited::Projection
        } else {
            Edited::Modelview
        };
    });
}

pub unsafe fn rlLoadIdentity() {
    core::with(|core| *core.rl.edited() = Mat4::IDENTITY);
}

pub unsafe fn rlFrustum(left: f64, right: f64, bottom: f64, top: f64, near: f64, far: f64) {
    let by = frustum(left, right, bottom, top, near, far);
    core::with(|core| {
        let matrix = core.rl.edited();
        *matrix *= by;
    });
}

pub unsafe fn rlGetCullDistanceNear() -> f64 {
    NEAR
}

pub unsafe fn rlGetCullDistanceFar() -> f64 {
    FAR
}

/// Sets how a texture is read past its edges, across or down.
pub unsafe fn rlTextureParameters(id: u32, parameter: c_int, value: c_int) {
    let mode = if value as u32 == RL_TEXTURE_WRAP_CLAMP {
        wgpu::AddressMode::ClampToEdge
    } else {
        wgpu::AddressMode::Repeat
    };
    let axis = match parameter as u32 {
        RL_TEXTURE_WRAP_S => 0,
        RL_TEXTURE_WRAP_T => 1,
        _ => {
            log::error!("texture parameter {parameter:#x} not supported");
            return;
        }
    };
    core::with(|core| (core.gpu).set_sampling(id, |sampling| sampling.wrap[axis] = mode));
}

pub unsafe fn rlBindFramebuffer(target: u32, framebuffer: u32) {
    core::with(|core| {
        core.rl.framebuffers[usize::from(target == RL_DRAW_FRAMEBUFFER)] = framebuffer;
    });
}

/// Copies the window's picture into a render texture of its size: the only blit Open-Pod makes.
pub unsafe fn rlBlitFramebuffer(
    _source_x: c_int,
    _source_y: c_int,
    _source_width: c_int,
    _source_height: c_int,
    _target_x: c_int,
    _target_y: c_int,
    _target_width: c_int,
    _target_height: c_int,
    _mask: c_int,
) {
    core::with(|core| {
        let [from, to] = core.rl.framebuffers;
        if from == WINDOW && to != WINDOW {
            core.gpu.copy_window(to);
        } else {
            log::error!("blit from framebuffer {from} to {to} not supported");
        }
    });
}

pub unsafe fn BeginTextureMode(target: RenderTexture2D) {
    core::with(|core| core.begin_texture(target.id));
}

pub unsafe fn EndTextureMode() {
    core::with(core::Core::end_texture);
}

pub unsafe fn BeginBlendMode(mode: c_int) {
    core::with(|core| core.set_blend_mode(mode));
}

pub unsafe fn EndBlendMode() {
    core::with(|core| core.set_blend_mode(core::BLEND_ALPHA));
}

pub unsafe fn BeginShaderMode(shader: Shader) {
    core::with(|core| core.set_program(shader.id));
}

pub unsafe fn EndShaderMode() {
    core::with(|core| core.set_program(core.rl.default_program));
}

/// Sets a uniform.
///
/// # Safety
/// `value` points to a value of the kind `kind` says (`ShaderUniformDataType`).
pub unsafe fn SetShaderValue(shader: Shader, location: c_int, value: *const c_void, kind: c_int) {
    let size = match kind {
        0 | 4 => 4,
        1 => 8,
        2 => 12,
        3 => 16,
        _ => {
            log::error!("uniform kind {kind} not supported");
            return;
        }
    };
    // SAFETY: the caller's word.
    let bytes = unsafe { std::slice::from_raw_parts(value.cast::<u8>(), size) };
    set_uniform(shader.id, location, bytes);
}

/// Gives a shader a texture for the shapes drawn until its mode ends.
pub unsafe fn SetShaderValueTexture(shader: Shader, location: c_int, texture: Texture2D) {
    if let Some(Location::Sampler(slot)) = Location::from_number(location) {
        core::with(|core| core.give_texture(shader.id, slot, texture.id));
    }
}

pub unsafe fn DrawTexturePro(
    texture: Texture2D,
    source: Rectangle,
    dest: Rectangle,
    origin: Vector2,
    rotation: f32,
    tint: Color,
) {
    core::with(|core| shapes::texture(&mut core.rl, texture, source, dest, origin, rotation, tint));
}

/// A storage buffer; 0 if it cannot be made.
///
/// # Safety
/// `data` holds `size` bytes.
pub unsafe fn rlLoadShaderBuffer(size: u32, data: *const c_void, _usage: c_int) -> u32 {
    // SAFETY: the caller's word.
    let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), size as usize) };
    core::with(|core| core.gpu.load_buffer(bytes))
}

pub unsafe fn rlUnloadShaderBuffer(id: u32) {
    core::try_with(|core| core.gpu.unload_buffer(id));
}

pub unsafe fn rlBindShaderBuffer(id: u32, index: u32) {
    core::with(|core| {
        if let Some(slot) = core.rl.buffers.get_mut(index as usize) {
            *slot = id;
        }
    });
}

pub unsafe fn rlGetShaderIdDefault() -> u32 {
    core::with(|core| core.rl.default_program)
}

/// The clipboard's text, null if it holds none; good until the next call.
pub unsafe fn GetClipboardText() -> *const c_char {
    static TEXT: Mutex<Option<CString>> = Mutex::new(None);
    let text = (arboard::Clipboard::new())
        .and_then(|mut clipboard| clipboard.get_text())
        .ok()
        .and_then(|text| CString::new(text).ok());
    let mut kept = TEXT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *kept = text;
    (kept.as_ref()).map_or(std::ptr::null(), |text| text.as_ptr())
}

/// GLFW's own call, which the game makes past raylib: shows each frame for `interval`
/// refreshes, or as soon as it is drawn for 0.
#[unsafe(no_mangle)]
pub extern "C" fn glfwSwapInterval(interval: c_int) {
    core::try_with(|core| {
        if let Some(window) = &mut core.window {
            window.set_interval(interval.max(0) as u32);
        }
    });
}
