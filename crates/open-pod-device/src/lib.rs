// SPDX-License-Identifier: GPL-3.0-or-later
//! raylib's devices beside the GPU: the audio output.
//!
//! With `open-pod-render`, the only library crates that know about raylib.

mod audio;

pub use audio::AudioOutput;
