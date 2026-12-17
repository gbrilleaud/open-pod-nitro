// SPDX-License-Identifier: GPL-3.0-or-later
//! What a race is played with, shared by the simulation, the controls and the front end: the
//! driver's controls and the race's options.
//!
//! ```text
//!   input ──┐
//!   menu  ──┼──► options ◄── physics (re-exports them)
//!   game  ──┘
//! ```

mod camera;
mod controls;
mod damage;
mod difficulty;
mod gearbox;
mod run;

pub use camera::{CameraMode, Views};
pub use controls::{AnalogControls, Axis, Input};
pub use damage::DamageMode;
pub use difficulty::Difficulty;
pub use gearbox::Gearbox;
pub use run::RunKind;
