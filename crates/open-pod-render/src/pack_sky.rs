// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: a texture pack's sky, an equirectangular picture all around the eye in place
//! of the track's sky plane (`open_pod_nitro::sky_pack`). [`GpuSky::use_picture`] is the hook;
//! the rest of the sky (panorama, sun, flare) is drawn as before.

use glam::{Mat4, Vec3};
use open_pod_mesh::{RgbaImage, TriMesh};
use raylib::prelude::*;

use crate::sky::{Pass, SKY_VS, flat_mesh};
use crate::{Filtering, GpuModel, GpuSky, GpuTexture, RenderError};

/// The picture, sampled per pixel from the view direction: `open_pod_nitro::sky_pack::equirect_uv`.
/// The mip level comes from the continuous longitude, so the seam where `u` wraps has none of
/// the coarse level a plain `texture()` would take there.
pub(crate) const PACK_SKY_FS: &str = r"#version 330
in vec3 worldPos;
uniform sampler2D texture0;
uniform vec3 eye;
uniform float yaw;
uniform float brightness;
out vec4 finalColor;
const float PI = 3.14159265;
const float TAU = 6.2831853;
void main() {
    vec3 d = normalize(worldPos - eye);
    float heading = atan(-d.z, d.x);
    float u = fract(0.5 - (heading - yaw) / TAU);
    float v = 0.5 - asin(clamp(d.y, -1.0, 1.0)) / PI;
    // The same longitude without the wrap at u = 0 (it wraps at 0.5 instead): of the two, the
    // smaller derivative is the true one.
    float shifted = fract(u + 0.5) - 0.5;
    float dx = abs(dFdx(u)) < abs(dFdx(shifted)) ? dFdx(u) : dFdx(shifted);
    float dy = abs(dFdy(u)) < abs(dFdy(shifted)) ? dFdy(u) : dFdy(shifted);
    vec4 c = textureGrad(texture0, vec2(u, v), vec2(dx, dFdx(v)), vec2(dy, dFdy(v)));
    finalColor = vec4(c.rgb * brightness, 1.0);
}
";

/// Half size of the box around the eye that carries the picture's pixels.
const BOX_HALF_SIZE: f32 = 10.0;

/// Uploads the picture with its shader, on a box around the eye.
pub(crate) fn upload_picture(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    image: &RgbaImage,
    yaw: f32,
    brightness: f32,
) -> Result<Pass, RenderError> {
    let texture = GpuTexture::upload(rl, thread, image, Filtering::Trilinear)?;
    let mut shader = rl.load_shader_from_memory(thread, Some(SKY_VS), Some(PACK_SKY_FS));
    for (name, value) in [("yaw", yaw), ("brightness", brightness)] {
        let loc = shader.get_shader_location(name);
        shader.set_shader_value(loc, value);
    }
    let b = BOX_HALF_SIZE;
    let corner = |x: f32, y: f32, z: f32| Vec3::new(x * b, y * b, z * b);
    // The six faces; the shader takes everything from the position, so winding does not matter
    // (culling is off while the sky draws).
    let faces = [
        [
            corner(-1., -1., -1.),
            corner(1., -1., -1.),
            corner(1., 1., -1.),
            corner(-1., 1., -1.),
        ],
        [
            corner(-1., -1., 1.),
            corner(1., -1., 1.),
            corner(1., 1., 1.),
            corner(-1., 1., 1.),
        ],
        [
            corner(-1., -1., -1.),
            corner(-1., -1., 1.),
            corner(-1., 1., 1.),
            corner(-1., 1., -1.),
        ],
        [
            corner(1., -1., -1.),
            corner(1., -1., 1.),
            corner(1., 1., 1.),
            corner(1., 1., -1.),
        ],
        [
            corner(-1., 1., -1.),
            corner(1., 1., -1.),
            corner(1., 1., 1.),
            corner(-1., 1., 1.),
        ],
        [
            corner(-1., -1., -1.),
            corner(1., -1., -1.),
            corner(1., -1., 1.),
            corner(-1., -1., 1.),
        ],
    ];
    let mut mesh = TriMesh::default();
    for face in &faces {
        mesh.append(&flat_mesh(face), Mat4::IDENTITY);
    }
    let mut model = GpuModel::upload(rl, thread, &mesh, Mat4::IDENTITY)?;
    model.set_material(&texture, &shader);
    Ok(Pass {
        model,
        eye: shader.get_shader_location("eye"),
        shader,
        _texture: texture,
    })
}

impl GpuSky {
    /// Open-Pod Nitro: draws the equirectangular `image` (width = 2 × height, the horizon
    /// halfway) all around the eye in place of the sky plane, turned by `yaw` radians clockwise
    /// seen from above, its colours times `brightness`; the game's panorama stays in front if
    /// `keep_panorama`. Sun and flare are unchanged.
    pub fn use_picture(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        image: &RgbaImage,
        yaw: f32,
        brightness: f32,
        keep_panorama: bool,
    ) -> Result<(), RenderError> {
        self.picture = Some(upload_picture(rl, thread, image, yaw, brightness)?);
        self.plane = None;
        if !keep_panorama {
            self.panorama = None;
        }
        Ok(())
    }
}
