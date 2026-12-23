// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: the part of raylib-rs's API that Open-Pod uses, on wgpu (Vulkan), winit and
//! cpal instead of raylib, OpenGL and GLFW.
//!
//! `open-pod-render` and the game compile a second time against it, the same sources, under the
//! name `raylib` (docs/nitro/vulkan.md): nothing of theirs is copied, and what upstream changes
//! there comes along. So every name, type and behaviour here is raylib-rs 6's, documented there;
//! the comments here say what differs or is less obvious.
//!
//! ```text
//! the game ─▶ RaylibHandle, RaylibDraw…, ffi::rl*
//!                 │
//!                 ├─ core      rlgl's state and batch, on the main thread
//!                 │    ├─ gpu       textures, meshes, programs, the frame's draws ─▶ Vulkan
//!                 │    │    └─ glsl      the shaders, raylib's GLSL as Vulkan wants it
//!                 │    └─ window    winit: the window, keys, mouse, the frames' pace
//!                 ├─ audio     raylib's stream of two blocks, on cpal
//!                 └─ shapes, font, image
//! ```
#![allow(
    missing_docs,
    non_camel_case_types,
    non_snake_case,
    reason = "raylib-rs's names, documented there"
)]

mod audio;
mod core_state;
mod draw;
mod error;
pub mod ffi;
mod font;
mod glsl;
mod gpu;
mod image;
mod keys;
pub mod rays;
mod resources;
mod shapes;
mod types;
mod window;
mod window_handle;

pub mod prelude;

pub use window_handle::{RaylibHandle, RaylibThread, init, init_checking, init_unseen, open_url};

/// raylib-rs's `core`: only the modules named by path.
pub mod core {
    pub(crate) use crate::core_state::*;

    pub mod error {
        pub use crate::error::*;
    }

    pub mod input {
        pub use crate::keys::key_from_i32;
    }
}
