// SPDX-License-Identifier: GPL-3.0-or-later
//! The browser build (`wasm32-unknown-unknown`): the same renderer on a canvas, WebGPU where the
//! browser has it, else WebGL2. Without the game's files it shows the test scene; loading a
//! track would need its files fetched (or picked by the player) rather than read from disk.

use std::cell::RefCell;
use std::sync::Arc;

use winit::event_loop::{EventLoop, EventLoopProxy};
use winit::platform::web::EventLoopExtWebSys;
use winit::window::Window;

use crate::app::{App, Gpu, Options};
use crate::renderer::Renderer;
use crate::scene::test_scene;

thread_local! {
    /// Where the asynchronously made renderer is sent.
    static PROXY: RefCell<Option<EventLoopProxy<Renderer>>> = const { RefCell::new(None) };
}

pub(crate) fn main() {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Info);
    let event_loop = match EventLoop::with_user_event().build() {
        Ok(event_loop) => event_loop,
        Err(e) => {
            log::error!("no event loop: {e}");
            return;
        }
    };
    PROXY.with(|p| *p.borrow_mut() = Some(event_loop.create_proxy()));
    let options = Options {
        vsync: true,
        bench: None,
        screenshot: None,
        overview: false,
    };
    event_loop.spawn_app(App::new(test_scene(), options));
}

/// Makes the window's renderer: in the browser the GPU answers asynchronously, so the renderer
/// arrives later as a user event.
pub(crate) fn make_renderer(app: &mut App, window: Arc<Window>) {
    app.gpu = Gpu::Pending;
    let scene = test_scene();
    let vsync = app.options.vsync;
    wasm_bindgen_futures::spawn_local(async move {
        match Renderer::new(window, &scene, vsync).await {
            Ok(renderer) => PROXY.with(|p| {
                if let Some(proxy) = p.borrow().as_ref() {
                    let _ = proxy.send_event(renderer);
                }
            }),
            Err(e) => log::error!("{e:#}"),
        }
    });
}
