// SPDX-License-Identifier: GPL-3.0-or-later
//! raylib adapter for the POD tools.
//!
//! This is the only library crate that knows about raylib. It uploads the renderer-agnostic
//! output of [`open_pod_mesh`] to the GPU ([`GpuScene`], [`GpuTrack`], [`GpuModel`],
//! [`GpuTexture`]) and provides an [`OrbitCamera`], a [`FlyCamera`] and a few debug-drawing
//! helpers. Applications combine these with their
//! own window loop; nothing here owns the window.

mod audio;
mod bloom;
pub use open_pod_mesh::bvh;
mod camera;
pub mod convert;
mod detail;
pub mod draw;
mod dynamic_sky;
mod error;
mod flare;
mod fly_camera;
mod gpu;
mod hud;
mod menu;
mod pack_sky;
mod particles;
mod placed;
mod projection;
mod rt;
mod sky;
mod sprite;
mod track;
mod viewport;

pub use audio::AudioOutput;
pub use bloom::{BloomLook, GpuBloom};
pub use camera::OrbitCamera;
pub use dynamic_sky::{CloudLook, DynamicLook, MomentAt, SkyMoment};
pub use error::RenderError;
pub use flare::{FlareView, LensFlare, Occluders};
pub use fly_camera::{FlyCamera, ToCamera3D};
pub use gpu::{
    CarLook, CrossFadePass, Fill, Filtering, GpuModel, GpuScene, GpuSkidMarks, GpuSmoke, GpuTexture,
};
pub use hud::{GlyphPages, GpuHud, layout_placement, layout_scale};
pub use menu::{GpuMenu, HdPictures, menu_viewport};
pub use particles::{GpuParticles, ParticleSprite};
pub use placed::{MAX_PLACED_LAMPS, PlacedLamp, nearest_placed_lamps};
pub use projection::game_fov_degrees;
pub use rt::shadows_supported;
pub use sky::{GpuSky, draw_flare, sun_on_screen};
pub use sprite::SpriteShader;
pub use track::{GpuTrack, HdTextures, HdTrack, ReliefLook, TrackView};
pub use viewport::{Viewport, views};

#[cfg(test)]
mod tests {
    use crate::{gpu, sky, sprite, track};

    /// The shaders that pass texture coordinates from vertex to fragment.
    const TEXTURED: [(&str, &str); 9] = [
        ("TRACK_VS", track::TRACK_VS),
        ("TRACK_FS", track::TRACK_FS),
        ("MIRROR_VS", track::MIRROR_VS),
        ("MIRROR_FS", track::MIRROR_FS),
        ("SIGN_FS", track::SIGN_FS),
        ("GHOST_FS", gpu::GHOST_FS),
        ("GLIDE_FLARE_FS", sky::GLIDE_FLARE_FS),
        ("SPRITE_VS", sprite::SPRITE_VS),
        ("SPRITE_FS", sprite::SPRITE_FS),
    ];

    /// Under MSAA a pixel the face only partly covers is shaded at its centre, which may lie
    /// outside: its texture coordinate then reaches the neighbouring texels (a glyph's
    /// neighbour, the flare page's next quarter). `centroid` samples inside the face.
    #[test]
    fn texture_coordinates_are_sampled_inside_the_face() {
        for (name, source) in TEXTURED {
            let declarations: Vec<&str> = source
                .lines()
                .filter(|line| line.trim_end().ends_with("vec2 fragTexCoord;"))
                .collect();
            assert!(
                !declarations.is_empty(),
                "{name} passes no texture coordinate"
            );
            for line in declarations {
                assert!(line.starts_with("centroid "), "{name}: {line}");
            }
        }
    }
}
