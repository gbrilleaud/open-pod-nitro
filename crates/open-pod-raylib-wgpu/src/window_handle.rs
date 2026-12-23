// SPDX-License-Identifier: GPL-3.0-or-later
//! raylib-rs's handle on the window: opening it, its state, keys and mouse, loading into it.

use std::ffi::NulError;
use std::marker::PhantomData;

use glam::{Mat4, Vec4};

use crate::core::{self, Core};
use crate::draw::RaylibDrawHandle;
use crate::error::{LoadModelError, LoadTextureError};
use crate::ffi;
use crate::image::Image;
use crate::keys::{KeyboardKey, MouseButton, key_from_i32};
use crate::resources::{Model, RenderTexture2D, Shader, Texture2D, WeakMesh};
use crate::shapes;
use crate::types::{Ray, TraceLogLevel, Vector2, Vector3};
use crate::window::{Wanted, Window};

/// Marks raylib's thread, the main one.
#[derive(Clone, Debug)]
pub struct RaylibThread(PhantomData<*const ()>);

/// The open window; closed on drop.
#[derive(Debug)]
pub struct RaylibHandle(PhantomData<*const ()>);

impl Drop for RaylibHandle {
    fn drop(&mut self) {
        core::replace(None);
    }
}

/// The window to open.
#[derive(Clone, Debug)]
pub struct RaylibBuilder<'a> {
    title: &'a str,
    width: i32,
    height: i32,
    resizable: bool,
    samples: u32,
}

/// A window to open, of raylib's default size.
pub fn init<'a>() -> RaylibBuilder<'a> {
    RaylibBuilder {
        title: "raylib-rs",
        width: 640,
        height: 480,
        resizable: false,
        samples: 1,
    }
}

impl<'a> RaylibBuilder<'a> {
    pub const fn size(&mut self, width: i32, height: i32) -> &mut Self {
        self.width = width;
        self.height = height;
        self
    }

    pub const fn title(&mut self, title: &'a str) -> &mut Self {
        self.title = title;
        self
    }

    pub const fn resizable(&mut self) -> &mut Self {
        self.resizable = true;
        self
    }

    pub const fn msaa_4x(&mut self) -> &mut Self {
        self.samples = 4;
        self
    }

    /// No effect: the shim logs through `log`.
    pub const fn log_level(&mut self, _: TraceLogLevel) -> &mut Self {
        self
    }

    /// Opens the window.
    ///
    /// # Panics
    /// Without a window or a graphics card: [`Self::try_build`] says why instead.
    pub fn build(&self) -> (RaylibHandle, RaylibThread) {
        match self.try_build() {
            Ok(opened) => opened,
            Err(error) => panic!("no window: {error}"),
        }
    }

    /// As [`Self::build`], or why there is no window. Not raylib-rs's.
    pub fn try_build(&self) -> Result<(RaylibHandle, RaylibThread), String> {
        let (window, gpu) = Window::open(&Wanted {
            title: self.title.to_owned(),
            size: (self.width.max(1) as u32, self.height.max(1) as u32),
            resizable: self.resizable,
            samples: self.samples,
        })?;
        core::replace(Some(Core::new(gpu, Some(window))));
        Ok((RaylibHandle(PhantomData), RaylibThread(PhantomData)))
    }
}

/// A window that is not there, on wgpu's checking adapter: draws are validated, not drawn. For
/// tests of what is built on this crate.
#[doc(hidden)]
pub fn init_checking() -> (RaylibHandle, RaylibThread) {
    core::replace(Some(Core::new(crate::gpu::Gpu::checking(), None)));
    (RaylibHandle(PhantomData), RaylibThread(PhantomData))
}

/// A picture of `width` by `height` that no window shows, drawn by the graphics card, with 4
/// samples a pixel. For tests of what is drawn: winit opens windows on the main thread only.
///
/// # Panics
/// Without a graphics card.
#[doc(hidden)]
pub fn init_unseen(width: i32, height: i32) -> (RaylibHandle, RaylibThread) {
    let gpu = crate::window::unseen_gpu((width as u32, height as u32), 4).unwrap();
    core::replace(Some(Core::new(gpu, None)));
    (RaylibHandle(PhantomData), RaylibThread(PhantomData))
}

/// The state of a window's flags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowState {
    vsync: bool,
    undecorated: bool,
}

impl WindowState {
    #[must_use]
    pub const fn set_vsync_hint(mut self, on: bool) -> Self {
        self.vsync = on;
        self
    }

    #[must_use]
    pub const fn set_window_undecorated(mut self, on: bool) -> Self {
        self.undecorated = on;
        self
    }
}

/// Runs `f` on the window; the default without one (tests).
fn window<R: Default>(f: impl FnOnce(&mut Window) -> R) -> R {
    core::with(|core| core.window.as_mut().map(f).unwrap_or_default())
}

pub fn get_monitor_count() -> i32 {
    window(|window| window.monitors().len() as i32)
}

pub fn get_current_monitor() -> i32 {
    window(|window| window.monitor())
}

fn monitor(number: i32) -> Option<winit::monitor::MonitorHandle> {
    window(|window| window.monitors().into_iter().nth(number.max(0) as usize))
}

pub fn get_monitor_position(number: i32) -> Vector2 {
    let at = monitor(number).map(|monitor| monitor.position());
    at.map_or(Vector2::zero(), |at| Vector2::new(at.x as f32, at.y as f32))
}

pub fn get_monitor_width(number: i32) -> i32 {
    monitor(number).map_or(0, |monitor| monitor.size().width as i32)
}

pub fn get_monitor_height(number: i32) -> i32 {
    monitor(number).map_or(0, |monitor| monitor.size().height as i32)
}

/// In Hz, 0 if unknown.
pub fn get_monitor_refresh_rate(number: i32) -> i32 {
    let rate = monitor(number).and_then(|monitor| monitor.refresh_rate_millihertz());
    rate.map_or(0, |rate| (rate / 1000) as i32)
}

/// Opens an address in the user's browser.
pub fn open_url(url: &str) {
    // As raylib: an address, not more of a command line.
    if url.contains(['\'', '"']) {
        log::warn!("not opened, not an address: {url}");
        return;
    }
    let command = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    if let Err(error) = std::process::Command::new(command).arg(url).spawn() {
        log::warn!("{command} {url}: {error}");
    }
}

impl RaylibHandle {
    pub fn load_shader_from_memory(
        &mut self,
        _: &RaylibThread,
        vertex: Option<&str>,
        fragment: Option<&str>,
    ) -> Shader {
        let vertex = vertex.unwrap_or(core::DEFAULT_VS);
        let fragment = fragment.unwrap_or(core::DEFAULT_FS);
        Shader::compile(vertex, fragment)
    }

    pub fn load_texture_from_image(
        &mut self,
        _: &RaylibThread,
        image: &Image,
    ) -> Result<Texture2D, LoadTextureError> {
        Texture2D::upload(image).ok_or(LoadTextureError::TextureFromImageFailed)
    }

    pub fn load_render_texture(
        &mut self,
        _: &RaylibThread,
        width: u32,
        height: u32,
    ) -> Result<RenderTexture2D, LoadTextureError> {
        RenderTexture2D::make(width, height).ok_or(LoadTextureError::CreateRenderTextureFailed)
    }

    pub fn load_model_from_mesh(
        &mut self,
        _: &RaylibThread,
        mesh: WeakMesh,
    ) -> Result<Model, LoadModelError> {
        if mesh.vertexCount == 0 {
            return Err(LoadModelError::LoadFromMeshFailed);
        }
        Ok(Model::of_mesh(mesh))
    }

    /// The window's picture as drawn so far.
    pub fn load_image_from_screen(&self, _: &RaylibThread) -> Image {
        core::with(|core| {
            core.flush();
            let (width, height) = core.gpu.window.size();
            Image::new(width as i32, height as i32, core.gpu.read_window())
        })
    }

    pub fn begin_drawing(&mut self, _: &RaylibThread) -> RaylibDrawHandle<'_> {
        core::with(Core::fit_window);
        RaylibDrawHandle::new(self)
    }

    pub fn get_screen_width(&self) -> i32 {
        core::with(|core| core.window_size().0 as i32)
    }

    pub fn get_screen_height(&self) -> i32 {
        core::with(|core| core.window_size().1 as i32)
    }

    pub fn get_render_width(&self) -> i32 {
        self.get_screen_width()
    }

    pub fn get_render_height(&self) -> i32 {
        self.get_screen_height()
    }

    /// Where a point of the world is on a picture of `width × height` pixels.
    pub fn get_world_to_screen_ex(
        &self,
        position: impl Into<Vector3>,
        camera: impl Into<ffi::Camera>,
        width: i32,
        height: i32,
    ) -> Vector2 {
        let camera = camera.into();
        let projection = projection(&camera, width, height);
        let at = projection * camera.view() * glam::Vec3::from(position.into()).extend(1.0);
        Vector2::new(
            f32::midpoint(at.x / at.w, 1.0) * width as f32,
            f32::midpoint(-at.y / at.w, 1.0) * height as f32,
        )
    }

    /// The line of sight through a pixel of a picture of `width × height`.
    pub fn get_screen_to_world_ray_ex(
        &self,
        pixel: impl Into<Vector2>,
        camera: impl Into<ffi::Camera>,
        width: i32,
        height: i32,
    ) -> Ray {
        let (pixel, camera) = (pixel.into(), camera.into());
        let back = (projection(&camera, width, height) * camera.view()).inverse();
        let x = 2.0 * pixel.x / width as f32 - 1.0;
        let y = 1.0 - 2.0 * pixel.y / height as f32;
        let at = |z| {
            let point = back * Vec4::new(x, y, z, 1.0);
            point.truncate() / point.w
        };
        let direction = (at(1.0) - at(0.0)).normalize_or_zero();
        let position = match camera.projection {
            crate::types::CameraProjection::CAMERA_PERSPECTIVE => camera.position,
            crate::types::CameraProjection::CAMERA_ORTHOGRAPHIC => at(-1.0).into(),
        };
        Ray {
            position,
            direction: direction.into(),
        }
    }

    pub fn window_should_close(&self) -> bool {
        window(|window| window.should_close())
    }

    pub fn is_window_focused(&self) -> bool {
        window(|window| window.input.focused)
    }

    /// Caps the frames a second; 0: no cap.
    pub fn set_target_fps(&mut self, fps: u32) {
        window(|window| window.set_target_fps(fps));
    }

    pub fn set_window_state(&mut self, state: WindowState) {
        window(|window| {
            if state.vsync {
                window.set_vsync(true);
            }
            if state.undecorated {
                window.set_decorated(false);
            }
        });
    }

    pub fn clear_window_state(&mut self, state: WindowState) {
        window(|window| {
            if state.vsync {
                window.set_vsync(false);
            }
            if state.undecorated {
                window.set_decorated(true);
            }
        });
    }

    pub fn set_window_size(&mut self, width: i32, height: i32) {
        window(|window| window.set_size(width, height));
    }

    pub fn set_window_position(&mut self, x: i32, y: i32) {
        window(|window| window.set_position(x, y));
    }

    pub fn get_window_position(&self) -> Vector2 {
        let (x, y) = window(|window| window.position());
        Vector2::new(x as f32, y as f32)
    }

    pub fn toggle_fullscreen(&mut self) {
        window(Window::toggle_fullscreen);
    }

    pub fn toggle_borderless_windowed(&self) {
        window(Window::toggle_fullscreen);
    }

    /// Puts a text in the clipboard; a failure goes to the log, as raylib's.
    pub fn set_clipboard_text(&mut self, text: &str) -> Result<(), NulError> {
        std::ffi::CString::new(text)?;
        let set = arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(text));
        if let Err(error) = set {
            log::warn!("clipboard: {error}");
        }
        Ok(())
    }

    pub fn hide_cursor(&mut self) {
        window(Window::hide_cursor);
    }

    /// The key that asks to close the window: Escape until told.
    pub fn set_exit_key(&mut self, key: Option<KeyboardKey>) {
        window(|window| window.input.set_exit_key(key));
    }

    pub fn is_key_down(&self, key: KeyboardKey) -> bool {
        window(|window| window.input.is_down(key))
    }

    pub fn is_key_pressed(&self, key: KeyboardKey) -> bool {
        window(|window| window.input.is_pressed(key))
    }

    pub fn is_key_released(&self, key: KeyboardKey) -> bool {
        window(|window| window.input.is_released(key))
    }

    pub fn is_key_pressed_repeat(&self, key: KeyboardKey) -> bool {
        window(|window| window.input.is_repeated(key))
    }

    /// The next key pressed this frame, in order.
    pub fn get_key_pressed(&mut self) -> Option<KeyboardKey> {
        window(|window| window.input.next_pressed()).and_then(key_from_i32)
    }

    /// The next character typed this frame, in order.
    pub fn get_char_pressed(&mut self) -> Option<char> {
        window(|window| window.input.next_typed())
    }

    pub fn is_mouse_button_down(&self, button: MouseButton) -> bool {
        window(|window| window.input.is_button_down(button as usize))
    }

    pub fn is_mouse_button_pressed(&self, button: MouseButton) -> bool {
        window(|window| window.input.is_button_pressed(button as usize))
    }

    pub fn get_mouse_position(&self) -> Vector2 {
        let (x, y) = window(|window| window.input.mouse);
        Vector2::new(x, y)
    }

    pub fn get_mouse_delta(&self) -> Vector2 {
        let (now, before) = window(|window| (window.input.mouse, window.input.mouse_before));
        Vector2::new(now.0 - before.0, now.1 - before.1)
    }

    pub fn get_mouse_wheel_move(&self) -> f32 {
        window(|window| window.input.wheel)
    }

    /// How wide `draw_text` writes a line.
    pub fn measure_text(&self, text: &str, size: i32) -> i32 {
        shapes::text_width(text, size)
    }
}

/// A camera's projection on a picture; raylib's, whatever its own aspect.
fn projection(camera: &ffi::Camera, width: i32, height: i32) -> Mat4 {
    camera.projection(f64::from(width) / f64::from(height))
}
