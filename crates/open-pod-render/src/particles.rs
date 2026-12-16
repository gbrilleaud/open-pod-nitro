// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: particles drawn as soft round sprites facing the camera (the nitro's flame and
//! smoke). Not in the original; the game's own tyre smoke is [`crate::GpuSmoke`].

use glam::Vec3;
use raylib::prelude::*;

use crate::RenderError;
use crate::gpu::{Switch, set_depth_writes};

/// Side of the sprite's texture, texels.
const SPRITE_TEXELS: i32 = 64;

/// One sprite to draw, in renderer space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleSprite {
    /// Its centre.
    pub center: Vec3,
    /// Its width and height.
    pub size: f32,
    /// Colour and opacity.
    pub rgba: [u8; 4],
    /// Added to the screen as light, rather than laid over it.
    pub additive: bool,
}

/// The sprite all particles share: white, opaque at the centre, fading to nothing at the rim.
pub struct GpuParticles {
    texture: Texture2D,
}

impl GpuParticles {
    /// Makes the sprite's texture.
    pub fn upload(rl: &mut RaylibHandle, thread: &RaylibThread) -> Result<Self, RenderError> {
        let image = Image::gen_image_gradient_radial(
            SPRITE_TEXELS,
            SPRITE_TEXELS,
            0.0,
            Color::new(255, 255, 255, 255),
            Color::new(255, 255, 255, 0),
        );
        let texture = rl.load_texture_from_image(thread, &image)?;
        texture.set_texture_filter(thread, TextureFilter::TEXTURE_FILTER_BILINEAR);
        Ok(Self { texture })
    }

    /// Draws the sprites after the cars, depth-tested but writing no depth, so they hide behind
    /// walls without hiding each other. Give the laid-over ones first, then the additive ones.
    pub fn draw(
        &self,
        d: &mut impl RaylibDraw3D,
        camera: Camera3D,
        sprites: impl IntoIterator<Item = ParticleSprite>,
    ) {
        set_depth_writes(Switch::Off);
        let mut additive = false;
        for sprite in sprites {
            if sprite.additive != additive {
                additive = sprite.additive;
                set_blend(additive);
            }
            let [red, green, blue, alpha] = sprite.rgba;
            d.draw_billboard(
                camera,
                &self.texture,
                Vector3::new(sprite.center.x, sprite.center.y, sprite.center.z),
                sprite.size,
                Color::new(red, green, blue, alpha),
            );
        }
        if additive {
            set_blend(false);
        }
        set_depth_writes(Switch::On);
    }
}

/// Switches between additive and alpha blending, after drawing what is queued.
fn set_blend(additive: bool) {
    let mode = if additive {
        raylib::ffi::rlBlendMode::RL_BLEND_ADDITIVE
    } else {
        raylib::ffi::rlBlendMode::RL_BLEND_ALPHA
    };
    // SAFETY: these only change GL state; the window exists while a scene is being drawn.
    #[allow(unsafe_code)]
    unsafe {
        raylib::ffi::rlDrawRenderBatchActive();
        raylib::ffi::rlSetBlendMode(mode as i32);
    }
}
