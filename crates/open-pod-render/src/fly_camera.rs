// SPDX-License-Identifier: GPL-3.0-or-later
//! The free-flying camera: its math lives in `open-pod-mesh` (renderer-independent, shared with
//! the wgpu viewer); only the conversion to raylib's camera is here.

use glam::Vec3;
pub use open_pod_mesh::FlyCamera;
use raylib::prelude::Camera3D;

use crate::convert;

/// Turns a camera into raylib's for drawing.
pub trait ToCamera3D {
    /// raylib camera for drawing.
    fn to_camera3d(&self) -> Camera3D;
}

impl ToCamera3D for FlyCamera {
    fn to_camera3d(&self) -> Camera3D {
        Camera3D::perspective(
            convert::vec3(self.position),
            convert::vec3(self.position + self.forward()),
            convert::vec3(Vec3::Y),
            self.fovy,
        )
    }
}
