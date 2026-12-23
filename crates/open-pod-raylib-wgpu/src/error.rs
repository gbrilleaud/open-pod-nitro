// SPDX-License-Identifier: GPL-3.0-or-later
//! What may fail, as raylib-rs names it.

use thiserror::Error;

/// Why a mesh was not made.
#[derive(Debug, Error)]
pub enum GenMeshError {
    #[error("provided mesh data does not correspond to a valid mesh")]
    InvalidMesh,
}

#[derive(Debug, Error)]
pub enum LoadModelError {
    #[error("could not load model from mesh")]
    LoadFromMeshFailed,
}

#[derive(Debug, Error)]
pub enum LoadTextureError {
    #[error("failed to load image as a texture")]
    TextureFromImageFailed,
    #[error("failed to create render texture")]
    CreateRenderTextureFailed,
}

#[derive(Debug, Error)]
pub enum UpdateTextureError {
    #[error("data is wrong size (expected {expect} bytes, got {actual})")]
    WrongDataSize { expect: usize, actual: usize },
}
