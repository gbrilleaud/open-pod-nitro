// SPDX-License-Identifier: GPL-3.0-or-later
//! The window and its events (winit): the free camera, the keys, the frame rate.

use std::collections::HashSet;
use std::sync::Arc;

use open_pod_mesh::FlyCamera;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::renderer::{Look, Renderer};
use crate::scene::SceneData;

/// Units per second, as the raylib viewer; Shift ×5, Alt ×0.2.
const MOVE_SPEED: f32 = 40.0;
const FAST: f32 = 5.0;
const SLOW: f32 = 0.2;
/// Radians per pixel of mouse movement.
const LOOK_SPEED: f32 = 0.004;
/// Units per wheel notch.
const WHEEL_STEP: f32 = 10.0;

/// Keys (physical positions, so ZQSD on AZERTY is WASD on QWERTY) and their movement.
const MOVE_KEYS: &[(KeyCode, [f32; 3])] = &[
    (KeyCode::KeyW, [1.0, 0.0, 0.0]),
    (KeyCode::ArrowUp, [1.0, 0.0, 0.0]),
    (KeyCode::KeyS, [-1.0, 0.0, 0.0]),
    (KeyCode::ArrowDown, [-1.0, 0.0, 0.0]),
    (KeyCode::KeyD, [0.0, 1.0, 0.0]),
    (KeyCode::ArrowRight, [0.0, 1.0, 0.0]),
    (KeyCode::KeyA, [0.0, -1.0, 0.0]),
    (KeyCode::ArrowLeft, [0.0, -1.0, 0.0]),
    (KeyCode::KeyE, [0.0, 0.0, 1.0]),
    (KeyCode::Space, [0.0, 0.0, 1.0]),
    (KeyCode::KeyQ, [0.0, 0.0, -1.0]),
    (KeyCode::KeyC, [0.0, 0.0, -1.0]),
];

/// What `main` asks of the run.
pub(crate) struct Options {
    pub(crate) vsync: bool,
    /// Render this many seconds, log the frame rate and quit.
    pub(crate) bench: Option<f32>,
    /// Save a frame here and quit.
    pub(crate) screenshot: Option<std::path::PathBuf>,
    pub(crate) overview: bool,
}

/// The renderer, once the window and the GPU are ready.
pub(crate) enum Gpu {
    /// Not yet asked for (before the window exists).
    None,
    /// Being made (in the browser, asynchronously).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Pending,
    Ready(Box<Renderer>),
}

pub(crate) struct App {
    pub(crate) scene: SceneData,
    pub(crate) options: Options,
    pub(crate) window: Option<Arc<Window>>,
    pub(crate) gpu: Gpu,
    camera: FlyCamera,
    look: Look,
    held: HashSet<KeyCode>,
    fast: bool,
    slow: bool,
    looking: bool,
    last: Instant,
    /// Frames and when the count started, for the title's frame rate.
    frames: (u32, Instant),
    /// The whole run's, for `--bench`.
    bench: (u32, Instant),
    shown: u32,
}

impl App {
    pub(crate) fn new(scene: SceneData, options: Options) -> Self {
        let camera = if options.overview {
            scene.overview
        } else {
            scene.start
        };
        let now = Instant::now();
        Self {
            scene,
            options,
            window: None,
            gpu: Gpu::None,
            camera,
            look: Look {
                shading: 0.0,
                sky: true,
            },
            held: HashSet::new(),
            fast: false,
            slow: false,
            looking: false,
            last: now,
            frames: (0, now),
            bench: (0, now),
            shown: 0,
        }
    }

    /// Takes the renderer made for the window.
    pub(crate) fn ready(&mut self, renderer: Renderer) {
        if let Some(window) = &self.window {
            let size = window.inner_size();
            let mut renderer = renderer;
            renderer.resize(size.width, size.height);
            self.gpu = Gpu::Ready(Box::new(renderer));
            window.request_redraw();
        }
        let now = Instant::now();
        self.last = now;
        self.frames = (0, now);
        self.bench = (0, now);
    }

    fn advance(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.1);
        self.last = now;
        let mut speed = MOVE_SPEED * dt;
        if self.fast {
            speed *= FAST;
        }
        if self.slow {
            speed *= SLOW;
        }
        let [mut f, mut r, mut u] = [0.0f32; 3];
        for (key, [df, dr, du]) in MOVE_KEYS {
            if self.held.contains(key) {
                f += df;
                r += dr;
                u += du;
            }
        }
        self.camera.travel(f * speed, r * speed, u * speed);
    }

    fn key(&mut self, event_loop: &ActiveEventLoop, code: KeyCode, pressed: bool) {
        match code {
            KeyCode::ShiftLeft | KeyCode::ShiftRight => self.fast = pressed,
            KeyCode::AltLeft | KeyCode::AltRight => self.slow = pressed,
            _ if !pressed => {
                self.held.remove(&code);
            }
            KeyCode::Escape => event_loop.exit(),
            KeyCode::KeyL => self.look.shading = if self.look.shading > 0.0 { 0.0 } else { 1.0 },
            KeyCode::KeyK => self.look.sky = !self.look.sky,
            KeyCode::KeyT => self.camera = self.scene.overview,
            KeyCode::KeyR => self.camera = self.scene.start,
            KeyCode::KeyP => log::info!(
                "camera at {:?}, yaw {:.3}, pitch {:.3}",
                self.camera.position,
                self.camera.yaw,
                self.camera.pitch
            ),
            _ => {
                self.held.insert(code);
            }
        }
    }

    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        self.advance();
        let Gpu::Ready(renderer) = &mut self.gpu else {
            return;
        };
        if let Some(path) = &self.options.screenshot {
            // A few frames first, as the raylib viewer, so that everything is settled.
            self.shown += 1;
            if self.shown >= 3 {
                save(renderer, &self.camera, self.look, path);
                event_loop.exit();
                return;
            }
        }
        renderer.render(&self.camera, self.look);
        let now = Instant::now();
        self.frames.0 += 1;
        self.bench.0 += 1;
        let elapsed = (now - self.frames.1).as_secs_f32();
        if elapsed >= 1.0 {
            let fps = self.frames.0 as f32 / elapsed;
            if let Some(window) = &self.window {
                window.set_title(&format!(
                    "open-pod wgpu — {fps:.0} fps, {:.2} ms — {} — {} triangles",
                    1000.0 / fps,
                    renderer.adapter,
                    renderer.triangles
                ));
            }
            self.frames = (0, now);
        }
        if let Some(seconds) = self.options.bench {
            let total = (now - self.bench.1).as_secs_f32();
            if total >= seconds {
                let fps = self.bench.0 as f32 / total;
                log::info!(
                    "bench: {} frames in {total:.1} s = {fps:.0} fps ({:.2} ms), {}",
                    self.bench.0,
                    1000.0 / fps,
                    renderer.adapter
                );
                event_loop.exit();
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn save(renderer: &Renderer, camera: &FlyCamera, look: Look, path: &std::path::Path) {
    let saved = renderer
        .capture(camera, look)
        .and_then(|image| Ok(open_pod_nitro::png_io::write_png(path, &image)?));
    match saved {
        Ok(()) => log::info!("saved {}", path.display()),
        Err(e) => log::error!("screenshot {}: {e:#}", path.display()),
    }
}

#[cfg(target_arch = "wasm32")]
fn save(_: &Renderer, _: &FlyCamera, _: Look, _: &std::path::Path) {
    log::warn!("no screenshots in the browser");
}

impl ApplicationHandler<Renderer> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title("open-pod wgpu")
            .with_inner_size(winit::dpi::PhysicalSize::new(1280, 800));
        #[cfg(target_arch = "wasm32")]
        let attributes = {
            use winit::platform::web::WindowAttributesExtWebSys;
            attributes.with_append(true)
        };
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(e) => {
                log::error!("no window: {e}");
                event_loop.exit();
                return;
            }
        };
        self.window = Some(window.clone());
        crate::make_renderer(self, window);
    }

    fn user_event(&mut self, _: &ActiveEventLoop, renderer: Renderer) {
        self.ready(renderer);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Gpu::Ready(renderer) = &mut self.gpu {
                    renderer.resize(size.width, size.height);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.key(event_loop, code, event.state == ElementState::Pressed);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if matches!(button, MouseButton::Right | MouseButton::Left) {
                    self.looking = state == ElementState::Pressed;
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                self.camera.travel(notches * WHEEL_STEP, 0.0, 0.0);
            }
            WindowEvent::RedrawRequested => {
                self.frame(event_loop);
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (true, DeviceEvent::MouseMotion { delta: (dx, dy) }) = (self.looking, event) {
            self.camera
                .look(-dx as f32 * LOOK_SPEED, -dy as f32 * LOOK_SPEED);
        }
    }
}
