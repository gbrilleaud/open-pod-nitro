// SPDX-License-Identifier: GPL-3.0-or-later
//! raylib's plain values: vectors, matrices, colours, cameras, and its numbered choices.

use glam::{Mat4, Vec3, Vec4};

macro_rules! vector {
    ($name:ident, $glam:ty, $($field:ident)+) => {
        #[repr(C)]
        #[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
        pub struct $name { $(pub $field: f32,)+ }

        impl $name {
            pub const fn new($($field: f32),+) -> Self {
                Self { $($field),+ }
            }
            pub const fn zero() -> Self {
                Self { $($field: 0.0),+ }
            }
            pub const fn one() -> Self {
                Self { $($field: 1.0),+ }
            }
        }

        impl From<$glam> for $name {
            fn from(v: $glam) -> Self {
                Self { $($field: v.$field),+ }
            }
        }

        impl From<$name> for $glam {
            fn from(v: $name) -> Self {
                Self::new($(v.$field),+)
            }
        }

        impl std::ops::Add for $name {
            type Output = Self;
            fn add(self, other: Self) -> Self {
                Self { $($field: self.$field + other.$field),+ }
            }
        }

        impl std::ops::Sub for $name {
            type Output = Self;
            fn sub(self, other: Self) -> Self {
                Self { $($field: self.$field - other.$field),+ }
            }
        }

        impl std::ops::Mul<f32> for $name {
            type Output = Self;
            fn mul(self, by: f32) -> Self {
                Self { $($field: self.$field * by),+ }
            }
        }
    };
}

vector!(Vector2, glam::Vec2, x y);
vector!(Vector3, glam::Vec3, x y z);
vector!(Vector4, glam::Vec4, x y z w);

/// A rectangle: its upper left corner and its size.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rectangle {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rectangle {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// A column-major matrix, `m0` to `m3` its first column.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Matrix {
    pub m0: f32,
    pub m1: f32,
    pub m2: f32,
    pub m3: f32,
    pub m4: f32,
    pub m5: f32,
    pub m6: f32,
    pub m7: f32,
    pub m8: f32,
    pub m9: f32,
    pub m10: f32,
    pub m11: f32,
    pub m12: f32,
    pub m13: f32,
    pub m14: f32,
    pub m15: f32,
}

impl Matrix {
    pub fn identity() -> Self {
        Mat4::IDENTITY.into()
    }
}

impl From<Mat4> for Matrix {
    fn from(matrix: Mat4) -> Self {
        bytemuck::cast(matrix.to_cols_array())
    }
}

impl From<Matrix> for Mat4 {
    fn from(matrix: Matrix) -> Self {
        Self::from_cols_array(&bytemuck::cast(matrix))
    }
}

/// An RGBA colour, 8 bits a channel.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const BLANK: Self = Self::new(0, 0, 0, 0);
    pub const BLACK: Self = Self::new(0, 0, 0, 255);
    pub const WHITE: Self = Self::new(255, 255, 255, 255);
    pub const RAYWHITE: Self = Self::new(245, 245, 245, 255);
    pub const LIGHTGRAY: Self = Self::new(200, 200, 200, 255);
    pub const GRAY: Self = Self::new(130, 130, 130, 255);
    pub const DARKGRAY: Self = Self::new(80, 80, 80, 255);
    pub const YELLOW: Self = Self::new(253, 249, 0, 255);
    pub const ORANGE: Self = Self::new(255, 161, 0, 255);
    pub const RED: Self = Self::new(230, 41, 55, 255);
    pub const GREEN: Self = Self::new(0, 228, 48, 255);
    pub const LIME: Self = Self::new(0, 158, 47, 255);
    pub const SKYBLUE: Self = Self::new(102, 191, 255, 255);
    pub const BLUE: Self = Self::new(0, 121, 241, 255);
    pub const MAGENTA: Self = Self::new(255, 0, 255, 255);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub(crate) fn bytes(self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a]
    }

    /// The channels multiplied, as raylib tints a material.
    pub(crate) fn times(self, tint: Self) -> Self {
        let channel = |a: u8, b: u8| (u16::from(a) * u16::from(b) / 255) as u8;
        Self::new(
            channel(self.r, tint.r),
            channel(self.g, tint.g),
            channel(self.b, tint.b),
            channel(self.a, tint.a),
        )
    }
}

impl From<(u8, u8, u8, u8)> for Color {
    fn from((r, g, b, a): (u8, u8, u8, u8)) -> Self {
        Self::new(r, g, b, a)
    }
}

/// How a camera projects.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraProjection {
    CAMERA_PERSPECTIVE = 0,
    CAMERA_ORTHOGRAPHIC = 1,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera3D {
    pub position: Vector3,
    pub target: Vector3,
    pub up: Vector3,
    /// Degrees up and down, or the height an orthographic camera shows.
    pub fovy: f32,
    pub projection: CameraProjection,
}

impl Camera3D {
    pub const fn perspective(position: Vector3, target: Vector3, up: Vector3, fovy: f32) -> Self {
        Self {
            position,
            target,
            up,
            fovy,
            projection: CameraProjection::CAMERA_PERSPECTIVE,
        }
    }

    pub(crate) fn view(&self) -> Mat4 {
        look_at(self.position.into(), self.target.into(), self.up.into())
    }

    /// The projection on a picture `aspect` times as wide as high.
    pub(crate) fn projection(&self, aspect: f64) -> Mat4 {
        match self.projection {
            CameraProjection::CAMERA_PERSPECTIVE => {
                let top = NEAR * (f64::from(self.fovy) * 0.5 * DEGREE).tan();
                let right = top * aspect;
                frustum(-right, right, -top, top, NEAR, FAR)
            }
            CameraProjection::CAMERA_ORTHOGRAPHIC => {
                let top = f64::from(self.fovy) / 2.0;
                let right = top * aspect;
                ortho(-right, right, -top, top, NEAR, FAR)
            }
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Camera2D {
    pub offset: Vector2,
    pub target: Vector2,
    /// Degrees.
    pub rotation: f32,
    pub zoom: f32,
}

impl Camera2D {
    pub(crate) fn view(&self) -> Mat4 {
        Mat4::from_translation(Vec3::new(self.offset.x, self.offset.y, 0.0))
            * Mat4::from_rotation_z(self.rotation * DEGREE as f32)
            * Mat4::from_scale(Vec3::new(self.zoom, self.zoom, 1.0))
            * Mat4::from_translation(Vec3::new(-self.target.x, -self.target.y, 0.0))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ray {
    pub position: Vector3,
    pub direction: Vector3,
}

/// raylib's cull distances.
pub(crate) const NEAR: f64 = 0.05;
pub(crate) const FAR: f64 = 4000.0;
const DEGREE: f64 = std::f64::consts::PI / 180.0;

/// raymath's `MatrixLookAt`.
pub(crate) fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Mat4 {
    let z = (eye - target).normalize_or_zero();
    let x = up.cross(z).normalize_or_zero();
    let y = z.cross(x);
    Mat4::from_cols(
        Vec4::new(x.x, y.x, z.x, 0.0),
        Vec4::new(x.y, y.y, z.y, 0.0),
        Vec4::new(x.z, y.z, z.z, 0.0),
        Vec4::new(-x.dot(eye), -y.dot(eye), -z.dot(eye), 1.0),
    )
}

/// raymath's `MatrixFrustum`: OpenGL's, depth from -1 to 1.
pub(crate) fn frustum(left: f64, right: f64, bottom: f64, top: f64, near: f64, far: f64) -> Mat4 {
    let (across, up, deep) = (
        (right - left) as f32,
        (top - bottom) as f32,
        (far - near) as f32,
    );
    let (near, far) = (near as f32, far as f32);
    Mat4::from_cols(
        Vec4::new(near * 2.0 / across, 0.0, 0.0, 0.0),
        Vec4::new(0.0, near * 2.0 / up, 0.0, 0.0),
        Vec4::new(
            (right as f32 + left as f32) / across,
            (top as f32 + bottom as f32) / up,
            -(far + near) / deep,
            -1.0,
        ),
        Vec4::new(0.0, 0.0, -(far * near * 2.0) / deep, 0.0),
    )
}

/// raymath's `MatrixOrtho`.
pub(crate) fn ortho(left: f64, right: f64, bottom: f64, top: f64, near: f64, far: f64) -> Mat4 {
    let (across, up, deep) = (
        (right - left) as f32,
        (top - bottom) as f32,
        (far - near) as f32,
    );
    Mat4::from_cols(
        Vec4::new(2.0 / across, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 2.0 / up, 0.0, 0.0),
        Vec4::new(0.0, 0.0, -2.0 / deep, 0.0),
        Vec4::new(
            -(left as f32 + right as f32) / across,
            -(top as f32 + bottom as f32) / up,
            -(far as f32 + near as f32) / deep,
            1.0,
        ),
    )
}

/// How much of raylib's own log to print; the shim logs through `log`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceLogLevel {
    LOG_ALL,
    LOG_TRACE,
    LOG_DEBUG,
    LOG_INFO,
    LOG_WARNING,
    LOG_ERROR,
    LOG_FATAL,
    LOG_NONE,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureFilter {
    TEXTURE_FILTER_POINT,
    TEXTURE_FILTER_BILINEAR,
    TEXTURE_FILTER_TRILINEAR,
    TEXTURE_FILTER_ANISOTROPIC_4X,
    TEXTURE_FILTER_ANISOTROPIC_8X,
    TEXTURE_FILTER_ANISOTROPIC_16X,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureWrap {
    TEXTURE_WRAP_REPEAT,
    TEXTURE_WRAP_CLAMP,
    TEXTURE_WRAP_MIRROR_REPEAT,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendMode {
    BLEND_ALPHA = 0,
    BLEND_ADDITIVE = 1,
    BLEND_MULTIPLIED = 2,
    BLEND_ADD_COLORS = 3,
    BLEND_SUBTRACT_COLORS = 4,
    BLEND_ALPHA_PREMULTIPLY = 5,
    BLEND_CUSTOM = 6,
}

/// A material's texture slots: only those Open-Pod binds.
#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialMapIndex {
    MATERIAL_MAP_ALBEDO = 0,
    MATERIAL_MAP_METALNESS = 1,
    MATERIAL_MAP_NORMAL = 2,
}
