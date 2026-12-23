// SPDX-License-Identifier: GPL-3.0-or-later
//! raylib-rs's drawing: a handle per mode begun, ended as it drops, and the traits that draw.

use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};

use glam::{Mat4, Vec3};

use crate::core::{self, BLEND_ALPHA, Core, DrawMode, Rl};
use crate::ffi;
use crate::resources::{Shader, Texture2D};
use crate::shapes;
use crate::types::{BlendMode, Color, Rectangle, Vector2, Vector3};
use crate::window_handle::RaylibHandle;

/// Draws the frame; shown as it drops.
#[derive(Debug)]
pub struct RaylibDrawHandle<'a>(&'a mut RaylibHandle);

impl<'a> RaylibDrawHandle<'a> {
    pub(crate) fn new(handle: &'a mut RaylibHandle) -> Self {
        Self(handle)
    }
}

impl Deref for RaylibDrawHandle<'_> {
    type Target = RaylibHandle;
    fn deref(&self) -> &RaylibHandle {
        self.0
    }
}

impl DerefMut for RaylibDrawHandle<'_> {
    fn deref_mut(&mut self) -> &mut RaylibHandle {
        self.0
    }
}

impl Drop for RaylibDrawHandle<'_> {
    fn drop(&mut self) {
        core::with(Core::end_drawing);
    }
}

impl RaylibDraw for RaylibDrawHandle<'_> {}

/// A mode begun on `T`, ended by `$end` as it drops.
macro_rules! mode {
    ($(#[$doc:meta])* $name:ident, $end:expr) => {
        $(#[$doc])*
        #[derive(Debug)]
        pub struct $name<'a, T>(&'a mut T);
        mode!(@common [$name<'a, T>] $end);
    };
    (@common [$($mode:tt)+] $end:expr) => {
        impl<'a, T: 'a> Drop for $($mode)+ {
            fn drop(&mut self) {
                core::with($end);
            }
        }

        impl<'a, T: 'a> Deref for $($mode)+ {
            type Target = T;
            fn deref(&self) -> &T {
                self.0
            }
        }

        impl<'a, T: 'a> DerefMut for $($mode)+ {
            fn deref_mut(&mut self) -> &mut T {
                self.0
            }
        }

        impl<'a, T: 'a> RaylibDraw for $($mode)+ {}
    };
}

mode!(
    /// Shapes seen by a 2-D camera.
    RaylibMode2D,
    |core: &mut Core| core.set_view_2d(Mat4::IDENTITY)
);
mode!(
    /// The world seen by a camera.
    RaylibMode3D,
    Core::end_3d
);
mode!(
    /// Another blending.
    RaylibBlendMode,
    |core: &mut Core| core.set_blend_mode(BLEND_ALPHA)
);
mode!(
    /// Only inside a rectangle.
    RaylibScissorMode,
    |core: &mut Core| core.set_scissor(None)
);

/// Shapes drawn with a shader.
#[derive(Debug)]
pub struct RaylibShaderMode<'a, 'b, T>(&'a mut T, PhantomData<&'b mut Shader>);
mode!(@common [RaylibShaderMode<'a, '_, T>] |core: &mut Core| {
    core.set_program(core.rl.default_program);
});

impl<'a, T: 'a> RaylibDraw3D for RaylibMode3D<'a, T> {}
impl<'a, T: 'a> RaylibDraw3D for RaylibBlendMode<'a, T> {}
impl<'a, T: 'a> RaylibDraw3D for RaylibShaderMode<'a, '_, T> {}
impl<'a, T: 'a + RaylibDraw3D> RaylibDraw3D for RaylibScissorMode<'a, T> {}

pub trait RaylibMode2DExt: Sized {
    #[allow(non_snake_case)]
    fn begin_mode2D(&mut self, camera: impl Into<ffi::Camera2D>) -> RaylibMode2D<'_, Self> {
        core::with(|core| core.set_view_2d(camera.into().view()));
        RaylibMode2D(self)
    }
}
impl<D: RaylibDraw> RaylibMode2DExt for D {}

pub trait RaylibMode3DExt: Sized {
    #[allow(non_snake_case)]
    fn begin_mode3D(&mut self, camera: impl Into<ffi::Camera3D>) -> RaylibMode3D<'_, Self> {
        let camera = camera.into();
        core::with(|core| core.begin_3d(camera.view(), |aspect| camera.projection(aspect)));
        RaylibMode3D(self)
    }
}
impl<D: RaylibDraw> RaylibMode3DExt for D {}

pub trait RaylibShaderModeExt: Sized {
    fn begin_shader_mode<'a, 'b>(
        &'a mut self,
        shader: &'b mut Shader,
    ) -> RaylibShaderMode<'a, 'b, Self> {
        core::with(|core| core.set_program(shader.id));
        RaylibShaderMode(self, PhantomData)
    }
}
impl<D: RaylibDraw> RaylibShaderModeExt for D {}

pub trait RaylibBlendModeExt: Sized {
    fn begin_blend_mode(&mut self, mode: BlendMode) -> RaylibBlendMode<'_, Self> {
        core::with(|core| core.set_blend_mode(mode as i32));
        RaylibBlendMode(self)
    }
}
impl<D: RaylibDraw> RaylibBlendModeExt for D {}

pub trait RaylibScissorModeExt: Sized {
    fn begin_scissor_mode(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> RaylibScissorMode<'_, Self> {
        core::with(|core| core.set_scissor(Some([x, y, width, height])));
        RaylibScissorMode(self)
    }
}
impl<D: RaylibDraw> RaylibScissorModeExt for D {}

fn rl(f: impl FnOnce(&mut Rl)) {
    core::with(|core| f(&mut core.rl));
}

/// Draws on the screen's plane, in pixels from its upper left corner.
pub trait RaylibDraw {
    fn clear_background(&mut self, color: impl Into<Color>) {
        core::with(|core| core.clear(color.into()));
    }

    fn draw_rectangle(&mut self, x: i32, y: i32, width: i32, height: i32, color: impl Into<Color>) {
        let area = Rectangle::new(x as f32, y as f32, width as f32, height as f32);
        self.draw_rectangle_rec(area, color);
    }

    fn draw_rectangle_rec(&mut self, area: impl Into<Rectangle>, color: impl Into<Color>) {
        rl(|rl| shapes::rectangle(rl, area.into(), color.into()));
    }

    fn draw_line_ex(
        &mut self,
        from: impl Into<Vector2>,
        to: impl Into<Vector2>,
        thick: f32,
        color: impl Into<Color>,
    ) {
        rl(|rl| shapes::line(rl, from.into(), to.into(), thick, color.into()));
    }

    fn draw_texture_pro(
        &mut self,
        texture: impl AsRef<ffi::Texture2D>,
        source: impl Into<Rectangle>,
        dest: impl Into<Rectangle>,
        origin: impl Into<Vector2>,
        rotation: f32,
        tint: impl Into<Color>,
    ) {
        let texture = *texture.as_ref();
        rl(|rl| {
            shapes::texture(
                rl,
                texture,
                source.into(),
                dest.into(),
                origin.into(),
                rotation,
                tint.into(),
            );
        });
    }

    fn draw_text(&mut self, text: &str, x: i32, y: i32, size: i32, color: impl Into<Color>) {
        core::with(|core| {
            let (picture, places) = core.font();
            shapes::text(
                &mut core.rl,
                (picture, &places),
                text,
                (x, y),
                size,
                color.into(),
            );
        });
    }
}

/// Draws in the world.
pub trait RaylibDraw3D {
    fn draw_model(
        &mut self,
        model: impl AsRef<ffi::Model>,
        position: impl Into<Vector3>,
        scale: f32,
        tint: impl Into<Color>,
    ) {
        let place =
            Mat4::from_translation(position.into().into()) * Mat4::from_scale(Vec3::splat(scale));
        draw_model(model.as_ref(), place, tint.into());
    }

    /// Only the triangles' edges, where the graphics card can.
    fn draw_model_wires(
        &mut self,
        model: impl AsRef<ffi::Model>,
        position: impl Into<Vector3>,
        scale: f32,
        tint: impl Into<Color>,
    ) {
        rl(|rl| rl.wires = true);
        self.draw_model(model, position, scale, tint);
        rl(|rl| rl.wires = false);
    }

    fn draw_billboard(
        &mut self,
        camera: impl Into<ffi::Camera3D>,
        texture: &Texture2D,
        centre: impl Into<Vector3>,
        size: f32,
        tint: impl Into<Color>,
    ) {
        let camera = camera.into();
        let centre = centre.into().into();
        rl(|rl| shapes::billboard(rl, &camera, texture.0, centre, size, tint.into()));
    }

    #[allow(non_snake_case)]
    fn draw_line3D(
        &mut self,
        from: impl Into<Vector3>,
        to: impl Into<Vector3>,
        color: impl Into<Color>,
    ) {
        rl(|rl| shapes::line_3d(rl, from.into().into(), to.into().into(), color.into()));
    }

    fn draw_grid(&mut self, slices: i32, spacing: f32) {
        rl(|rl| shapes::grid(rl, slices, spacing));
    }
}

#[allow(unsafe_code)]
fn draw_model(model: &ffi::Model, place: Mat4, tint: Color) {
    // SAFETY: a model's pointers are its boxes, which live as long as it, borrowed here.
    let (mesh, material) = unsafe { (*model.meshes, *model.materials) };
    let transform = place * Mat4::from(model.transform);
    let maps = material.maps.map(|map| map.texture.id);
    let color = material.maps[0].color.times(tint);
    core::with(|core| {
        core.draw_mesh(mesh.vaoId, material.shader.id, maps, color, transform);
    });
}

/// rlgl's own calls.
pub trait RaylibRlgl: RaylibDraw + Sized {
    /// Draws vertices one by one.
    fn rl_draw(&mut self, mode: DrawMode, body: impl FnOnce(&mut RlImmediate<'_, Self>)) {
        rl(|rl| rl.begin(mode));
        body(&mut RlImmediate(self));
        rl(Rl::end);
    }

    /// The texture of the vertices to come.
    fn rl_set_texture(&mut self, texture: &Texture2D) {
        rl(|rl| rl.set_texture(texture.id));
    }

    /// Unbinds a texture in OpenGL; the batch keeps its own, so this does nothing, as raylib's.
    fn rl_disable_texture(&mut self) {}

    fn rl_enable_depth_test(&mut self) {
        rl(|rl| rl.depth_test = true);
    }

    fn rl_disable_depth_test(&mut self) {
        rl(|rl| rl.depth_test = false);
    }

    fn rl_enable_backface_culling(&mut self) {
        rl(|rl| rl.cull = true);
    }

    fn rl_disable_backface_culling(&mut self) {
        rl(|rl| rl.cull = false);
    }
}
impl<D: RaylibDraw> RaylibRlgl for D {}

/// Takes vertices: each with the colour and texture coordinates last given.
#[derive(Debug)]
pub struct RlImmediate<'a, T: RaylibDraw>(#[allow(dead_code)] &'a mut T);

impl<T: RaylibDraw> RlImmediate<'_, T> {
    pub fn vertex2f(&mut self, x: f32, y: f32) {
        rl(|rl| rl.vertex2(x, y));
    }

    pub fn vertex3f(&mut self, x: f32, y: f32, z: f32) {
        rl(|rl| rl.vertex3(x, y, z));
    }

    pub fn texcoord2f(&mut self, x: f32, y: f32) {
        rl(|rl| rl.uv(x, y));
    }

    pub fn color4ub(&mut self, color: impl Into<Color>) {
        rl(|rl| rl.color(color.into()));
    }
}
