// SPDX-License-Identifier: GPL-3.0-or-later
//! Not raylib's: the graphics card's own ray tracing (Vulkan's ray queries, through wgpu's, which
//! it calls experimental), for the shadows the track shader's `shadowRay` traces otherwise by
//! walking a BVH in two storage buffers.
//!
//! [`want`] asks for it before the window opens. Where the card has it, every shader with a
//! `shadowRay` is compiled with one that asks the card (`glsl::trace_in_hardware`), and reads the
//! [`Scene`] bound last, an empty one without any: nothing casts a shadow then.

use std::sync::atomic::{AtomicBool, Ordering};

use glam::Vec3;

use crate::core_state as core;

static WANTED: AtomicBool = AtomicBool::new(false);

/// Asks for the card's ray tracing, or not (the default); read as the window opens.
pub fn want(on: bool) {
    WANTED.store(on, Ordering::Relaxed);
}

pub(crate) fn wanted() -> bool {
    WANTED.load(Ordering::Relaxed)
}

/// Still triangles to trace rays through, on the graphics card.
#[derive(Debug)]
pub struct Scene {
    id: u32,
}

impl Scene {
    /// Uploads `triangles`; none without any, or when the card does not trace.
    #[must_use]
    pub fn new(triangles: &[[Vec3; 3]]) -> Option<Self> {
        let id = core::with(|core| core.gpu.load_scene(triangles))?;
        Some(Self { id })
    }

    /// What the next draws' rays go through.
    pub fn bind(&self) {
        core::with(|core| core.rl.buffers[SCENE_BINDING as usize] = self.id);
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        core::try_with(|core| core.gpu.unload_scene(self.id));
    }
}

/// The scene's binding, after the two storage buffers'.
pub(crate) const SCENE_BINDING: u32 = 2;
