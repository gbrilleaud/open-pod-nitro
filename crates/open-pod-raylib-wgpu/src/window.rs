// SPDX-License-Identifier: GPL-3.0-or-later
//! The window, its keys and mouse, and the frames' pace, on winit.
//!
//! raylib's loop is the game's own (`while !window_should_close()`), so the events are pumped at
//! the end of each frame, as raylib polls GLFW's: what is pressed holds for one frame.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::monitor::MonitorHandle;
use winit::platform::pump_events::EventLoopExtPumpEvents as _;
use winit::window::{Fullscreen, WindowAttributes, WindowId};

use crate::gpu::Gpu;
use crate::gpu::present::Screen;
use crate::keys::{self, KeyboardKey};

/// Mouse buttons raylib knows.
const BUTTONS: usize = 7;
/// How long a frame's wait is left to spinning: a sleep may end that much late.
const SPIN: Duration = Duration::from_millis(1);
/// How often a minimised window looks for events.
const MINIMISED_POLL: Duration = Duration::from_millis(100);

/// The window to open.
#[derive(Clone, Debug)]
pub(crate) struct Wanted {
    pub(crate) title: String,
    pub(crate) size: (u32, u32),
    pub(crate) resizable: bool,
    pub(crate) samples: u32,
}

/// The keys and the mouse, this frame's and the last's.
pub(crate) struct Input {
    keys: [bool; keys::LAST + 1],
    keys_before: [bool; keys::LAST + 1],
    repeated: [bool; keys::LAST + 1],
    pressed: VecDeque<i32>,
    typed: VecDeque<char>,
    buttons: [bool; BUTTONS],
    buttons_before: [bool; BUTTONS],
    pub(crate) mouse: (f32, f32),
    pub(crate) mouse_before: (f32, f32),
    pub(crate) wheel: f32,
    exit_key: Option<i32>,
    close: bool,
    pub(crate) focused: bool,
}

impl Input {
    fn new() -> Self {
        Self {
            keys: [false; keys::LAST + 1],
            keys_before: [false; keys::LAST + 1],
            repeated: [false; keys::LAST + 1],
            pressed: VecDeque::new(),
            typed: VecDeque::new(),
            buttons: [false; BUTTONS],
            buttons_before: [false; BUTTONS],
            mouse: (0.0, 0.0),
            mouse_before: (0.0, 0.0),
            wheel: 0.0,
            exit_key: Some(KeyboardKey::KEY_ESCAPE as i32),
            close: false,
            focused: true,
        }
    }

    /// The last frame's state becomes the one before.
    fn next_frame(&mut self) {
        self.keys_before = self.keys;
        self.repeated = [false; keys::LAST + 1];
        self.pressed.clear();
        self.typed.clear();
        self.buttons_before = self.buttons;
        self.mouse_before = self.mouse;
        self.wheel = 0.0;
        self.close = false;
    }

    fn key(&mut self, key: i32, state: ElementState, repeat: bool) {
        let at = key as usize;
        match state {
            ElementState::Released => self.keys[at] = false,
            ElementState::Pressed if repeat => self.repeated[at] = true,
            ElementState::Pressed => {
                self.keys[at] = true;
                self.pressed.push_back(key);
                if self.exit_key == Some(key) {
                    self.close = true;
                }
            }
        }
    }

    fn text(&mut self, text: &str) {
        self.typed
            .extend(text.chars().filter(|character| !character.is_control()));
    }

    /// Nothing is held in a window without the focus: its releases go elsewhere.
    fn release_all(&mut self) {
        self.keys = [false; keys::LAST + 1];
        self.buttons = [false; BUTTONS];
    }

    pub(crate) fn is_down(&self, key: KeyboardKey) -> bool {
        self.keys[key as usize]
    }

    pub(crate) fn is_pressed(&self, key: KeyboardKey) -> bool {
        self.keys[key as usize] && !self.keys_before[key as usize]
    }

    pub(crate) fn is_repeated(&self, key: KeyboardKey) -> bool {
        self.repeated[key as usize]
    }

    pub(crate) fn is_released(&self, key: KeyboardKey) -> bool {
        !self.keys[key as usize] && self.keys_before[key as usize]
    }

    pub(crate) fn next_pressed(&mut self) -> Option<i32> {
        self.pressed.pop_front()
    }

    pub(crate) fn next_typed(&mut self) -> Option<char> {
        self.typed.pop_front()
    }

    pub(crate) fn is_button_down(&self, button: usize) -> bool {
        self.buttons[button]
    }

    pub(crate) fn is_button_pressed(&self, button: usize) -> bool {
        self.buttons[button] && !self.buttons_before[button]
    }

    pub(crate) fn set_exit_key(&mut self, key: Option<KeyboardKey>) {
        self.exit_key = key.map(|key| key as i32);
    }
}

/// Receives winit's events; opens the window at the first ones.
struct Handler<'a> {
    wanted: Option<WindowAttributes>,
    opened: Option<Result<winit::window::Window, winit::error::OsError>>,
    input: &'a mut Input,
}

impl ApplicationHandler for Handler<'_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(wanted) = self.wanted.take() {
            self.opened = Some(event_loop.create_window(wanted));
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        event_loop.set_control_flow(ControlFlow::Poll);
        let input = &mut *self.input;
        match event {
            WindowEvent::CloseRequested => input.close = true,
            WindowEvent::Focused(focused) => {
                input.focused = focused;
                if !focused {
                    input.release_all();
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                // Keys already held as the focus comes are not presses.
                if is_synthetic && event.state == ElementState::Pressed {
                    return;
                }
                if let PhysicalKey::Code(code) = event.physical_key
                    && let Some(key) = keys::number(code)
                {
                    input.key(key, event.state, event.repeat);
                }
                if event.state == ElementState::Pressed
                    && let Some(text) = &event.text
                {
                    input.text(text);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                input.mouse = (position.x as f32, position.y as f32);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                use winit::event::MouseButton::{Back, Forward, Left, Middle, Other, Right};
                let at = match button {
                    Left => 0,
                    Right => 1,
                    Middle => 2,
                    // GLFW's 4th and 5th.
                    Back => 3,
                    Forward => 4,
                    Other(_) => return,
                };
                input.buttons[at] = state == ElementState::Pressed;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                input.wheel += match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(by) => by.y as f32 / 120.0,
                };
            }
            _ => {}
        }
    }
}

pub(crate) struct Window {
    event_loop: EventLoop<()>,
    handle: Arc<winit::window::Window>,
    screen: Screen,
    pub(crate) input: Input,
    size: (u32, u32),
    vsync: bool,
    /// The refreshes each frame is shown for; 0: as soon as it is drawn.
    interval: u32,
    /// The least time between frames.
    frame_time: Duration,
    last_frame: Instant,
}

impl Window {
    /// Opens the window and the GPU behind it; or says why there is none.
    pub(crate) fn open(wanted: &Wanted) -> Result<(Self, Gpu), String> {
        let mut event_loop =
            EventLoop::new().map_err(|error| format!("no window system: {error}"))?;
        event_loop.set_control_flow(ControlFlow::Poll);
        let mut input = Input::new();
        let mut handler = Handler {
            wanted: Some(
                WindowAttributes::default()
                    .with_title(&wanted.title)
                    .with_inner_size(PhysicalSize::new(wanted.size.0, wanted.size.1))
                    .with_resizable(wanted.resizable)
                    // Shown once it has its place and a picture.
                    .with_visible(false),
            ),
            opened: None,
            input: &mut input,
        };
        for _ in 0..100 {
            event_loop.pump_app_events(Some(Duration::ZERO), &mut handler);
            if handler.opened.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let window = match handler.opened {
            Some(Ok(window)) => Arc::new(window),
            Some(Err(error)) => return Err(format!("no window: {error}")),
            None => return Err("no window: the window system never answered".to_owned()),
        };
        centre(&window);

        let (gpu, screen) = open_gpu(&window, wanted.samples)?;
        window.set_visible(true);
        window.focus_window();
        let size = window.inner_size();
        let window = Self {
            event_loop,
            handle: window,
            screen,
            input,
            size: (size.width.max(1), size.height.max(1)),
            vsync: false,
            interval: 0,
            frame_time: Duration::ZERO,
            last_frame: Instant::now(),
        };
        Ok((window, gpu))
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        self.size
    }

    pub(crate) fn should_close(&self) -> bool {
        self.input.close
    }

    /// Takes the window's size as it is now; a minimised one keeps its last.
    fn refresh_size(&mut self) {
        let PhysicalSize { width, height } = self.handle.inner_size();
        if width > 0 && height > 0 && self.size != (width, height) {
            self.size = (width, height);
            self.screen.resize(self.size);
        }
    }

    /// Shows the frame, for as many refreshes as [`Self::set_interval`] says: each present waits
    /// for the last to be up, so the frames keep in step with the refresh.
    pub(crate) fn show(&mut self, gpu: &Gpu) {
        for _ in 0..self.interval.max(1) {
            self.screen.show(gpu);
        }
    }

    /// Waits for the frame's time to be up.
    pub(crate) fn pace(&mut self) {
        let due = self.last_frame + self.frame_time;
        let left = due.saturating_duration_since(Instant::now());
        if let Some(asleep) = left.checked_sub(SPIN) {
            std::thread::sleep(asleep);
        }
        while Instant::now() < due {
            std::hint::spin_loop();
        }
        self.last_frame = Instant::now();
    }

    /// Takes the events since the last frame. A minimised window waits here, as raylib's.
    pub(crate) fn poll(&mut self) {
        self.input.next_frame();
        self.pump(Duration::ZERO);
        while self.handle.is_minimized() == Some(true) && !self.input.close {
            self.pump(MINIMISED_POLL);
            self.last_frame = Instant::now();
        }
        self.refresh_size();
    }

    fn pump(&mut self, timeout: Duration) {
        let mut handler = Handler {
            wanted: None,
            opened: None,
            input: &mut self.input,
        };
        (self.event_loop).pump_app_events(Some(timeout), &mut handler);
    }

    pub(crate) fn set_target_fps(&mut self, fps: u32) {
        self.frame_time = match fps {
            0 => Duration::ZERO,
            fps => Duration::from_secs_f64(1.0 / f64::from(fps)),
        };
    }

    pub(crate) fn set_vsync(&mut self, on: bool) {
        self.vsync = on;
        self.set_interval(u32::from(on));
    }

    pub(crate) fn set_interval(&mut self, refreshes: u32) {
        self.interval = refreshes;
        self.screen.set_vsync(refreshes > 0);
    }

    pub(crate) fn set_size(&mut self, width: i32, height: i32) {
        let size = PhysicalSize::new(width.max(1) as u32, height.max(1) as u32);
        let _ = self.handle.request_inner_size(size);
        self.refresh_size();
    }

    /// The upper left corner of what the window shows.
    pub(crate) fn position(&self) -> (i32, i32) {
        let at = (self.handle.inner_position())
            .or_else(|_| self.handle.outer_position())
            .unwrap_or_default();
        (at.x, at.y)
    }

    pub(crate) fn set_position(&mut self, x: i32, y: i32) {
        // winit places the frame, raylib what is inside.
        let frame = (self.handle.outer_position()).unwrap_or_default();
        let inside = self.position();
        self.handle.set_outer_position(PhysicalPosition::new(
            x - (inside.0 - frame.x),
            y - (inside.1 - frame.y),
        ));
    }

    pub(crate) fn set_decorated(&mut self, on: bool) {
        self.handle.set_decorations(on);
        self.refresh_size();
    }

    /// Takes the whole monitor, or gives it back.
    pub(crate) fn toggle_fullscreen(&mut self) {
        let next = match self.handle.fullscreen() {
            Some(_) => None,
            None => Some(Fullscreen::Borderless(self.handle.current_monitor())),
        };
        keep_screen_on(next.is_some());
        self.handle.set_fullscreen(next);
        self.pump(Duration::ZERO);
        self.refresh_size();
    }

    pub(crate) fn hide_cursor(&mut self) {
        self.handle.set_cursor_visible(false);
    }

    /// The monitors, the main one first, as GLFW lists them.
    pub(crate) fn monitors(&self) -> Vec<MonitorHandle> {
        let main = self.handle.primary_monitor();
        let mut monitors: Vec<_> = self.handle.available_monitors().collect();
        monitors.sort_by_key(|monitor| Some(monitor) != main.as_ref());
        monitors
    }

    /// The number of the monitor the window is on.
    pub(crate) fn monitor(&self) -> i32 {
        let current = self.handle.current_monitor();
        let monitors = self.monitors();
        let at = monitors.iter().position(|m| Some(m) == current.as_ref());
        at.unwrap_or(0) as i32
    }
}

/// Puts the window in the middle of its monitor.
fn centre(window: &winit::window::Window) {
    let Some(monitor) = window
        .primary_monitor()
        .or_else(|| window.current_monitor())
    else {
        return;
    };
    let (at, all) = (monitor.position(), monitor.size());
    let own = window.outer_size();
    let left = |all: u32, own: u32| (all as i32 - own as i32).max(0) / 2;
    window.set_outer_position(PhysicalPosition::new(
        at.x + left(all.width, own.width),
        at.y + left(all.height, own.height),
    ));
}

/// The backends tried: Vulkan, or Metal where there is none. `WGPU_BACKEND` chooses others, for
/// trials.
pub(crate) fn backends() -> wgpu::Backends {
    wgpu::Backends::from_env().unwrap_or(if cfg!(target_vendor = "apple") {
        wgpu::Backends::METAL
    } else {
        wgpu::Backends::VULKAN
    })
}

/// An instance of those backends.
pub(crate) fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: backends(),
        ..wgpu::InstanceDescriptor::new_without_display_handle_from_env()
    })
}

/// Keeps the screen from going dark in full screen, as GLFW does: a race driven with a pad
/// touches neither keyboard nor mouse. Windows only (GLFW: X11 and macOS too).
fn keep_screen_on(on: bool) {
    #[cfg(windows)]
    {
        const ES_CONTINUOUS: u32 = 0x8000_0000;
        const ES_DISPLAY_REQUIRED: u32 = 2;
        #[allow(unsafe_code)]
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetThreadExecutionState(flags: u32) -> u32;
        }
        let flags = if on {
            ES_CONTINUOUS | ES_DISPLAY_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        // SAFETY: takes flags alone; it lasts as long as this thread, the window's.
        #[allow(unsafe_code)]
        unsafe {
            SetThreadExecutionState(flags);
        }
    }
    #[cfg(not(windows))]
    let _ = on;
}

fn open_gpu(window: &Arc<winit::window::Window>, samples: u32) -> Result<(Gpu, Screen), String> {
    let instance = instance();
    let surface = (instance.create_surface(window.clone()))
        .map_err(|error| format!("no {:?} surface: {error}", backends()))?;
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: Some(&surface),
        ..Default::default()
    }))
    .map_err(|error| format!("no {:?} graphics card: {error}", backends()))?;
    let size = window.inner_size();
    let size = (size.width.max(1), size.height.max(1));
    let gpu = Gpu::new(&adapter, samples, size)
        .map_err(|error| format!("{}: {error}", adapter.get_info().name))?;
    let screen = Screen::new(&gpu, &adapter, surface, size)
        .ok_or_else(|| format!("{} cannot show the window", gpu.adapter.name))?;
    log::info!(
        "{:?}: {} ({} {})",
        gpu.adapter.backend,
        gpu.adapter.name,
        gpu.adapter.driver,
        gpu.adapter.driver_info
    );
    Ok((gpu, screen))
}

/// The graphics card with no window: for tests of what it draws.
pub(crate) fn unseen_gpu(size: (u32, u32), samples: u32) -> Result<Gpu, String> {
    let wanted = wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    };
    let adapter = pollster::block_on(instance().request_adapter(&wanted))
        .map_err(|error| format!("no {:?} graphics card: {error}", backends()))?;
    Gpu::new(&adapter, samples, size).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A press shows for a frame, a hold as long as it lasts; losing the focus lets go.
    #[test]
    fn a_press_lasts_a_frame() {
        let key = KeyboardKey::KEY_A;
        let mut input = Input::new();
        input.key(key as i32, ElementState::Pressed, false);
        assert!(input.is_pressed(key) && input.is_down(key));
        assert_eq!(input.next_pressed(), Some(65));
        input.next_frame();
        input.key(key as i32, ElementState::Pressed, true);
        assert!(!input.is_pressed(key) && input.is_down(key) && input.is_repeated(key));
        assert_eq!(input.next_pressed(), None);
        input.release_all();
        assert!(!input.is_down(key) && input.is_released(key));
    }

    /// The exit key asks to close for a frame; without one, nothing does.
    #[test]
    fn the_exit_key_closes() {
        let mut input = Input::new();
        input.key(256, ElementState::Pressed, false);
        assert!(input.close);
        input.next_frame();
        assert!(!input.close);
        input.set_exit_key(None);
        input.key(256, ElementState::Pressed, false);
        assert!(!input.close);
    }

    /// Typed text goes without the control characters Enter or Backspace carry.
    #[test]
    fn control_characters_are_not_typed() {
        let mut input = Input::new();
        input.text("é\r\u{8}!");
        assert_eq!(input.next_typed(), Some('é'));
        assert_eq!(input.next_typed(), Some('!'));
        assert_eq!(input.next_typed(), None);
    }
}
