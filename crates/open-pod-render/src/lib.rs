// SPDX-License-Identifier: GPL-3.0-or-later
//! raylib adapter for the POD tools.
//!
//! With `open-pod-device`, the only library crates that know about raylib. It uploads the renderer-agnostic
//! output of [`open_pod_mesh`] to the GPU ([`GpuScene`], [`GpuTrack`], [`GpuModel`],
//! [`GpuTexture`]) and provides an [`OrbitCamera`], a [`FlyCamera`] and a few debug-drawing
//! helpers. Applications combine these with their
//! own window loop; nothing here owns the window.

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
mod frustum;
mod gpu;
mod hud;
mod lit;
mod menu;
mod pack_sky;
mod particles;
mod placed;
mod projection;
mod rt;
mod sky;
mod sprite;
mod submesh;
mod track;
mod viewport;

pub use bloom::{BloomLook, GpuBloom};
pub use camera::OrbitCamera;
pub use dynamic_sky::{CloudLook, DynamicLook, MomentAt, SkyMoment};
pub use error::RenderError;
pub use flare::{FlareView, LensFlare, Occluders};
pub use fly_camera::{FlyCamera, ToCamera3D};
pub use frustum::{Culling, Frustum};
pub use gpu::{
    CarLook, CrossFadePass, FillMode, Filtering, GpuModel, GpuScene, GpuSkidMarks, GpuSmoke,
    GpuTexture, HdModel, PartLight,
};
pub use hud::{GlyphPages, GpuHud, layout_placement, layout_scale};
pub use lit::{CarLight, SpecularView};
pub use menu::{GpuMenu, HdPictures, menu_viewport};
pub use particles::{GpuParticles, ParticleSprite};
pub use placed::{MAX_PLACED_LAMPS, PlacedLamp, nearest_placed_lamps};
pub use projection::game_fov_degrees;
pub use rt::shadows_supported;
pub use sky::{GpuSky, draw_flare, sun_on_screen};
pub use sprite::SpriteShader;
pub use track::{GpuTrack, HdTextures, HdTrack, ReliefLook, TrackView};
pub use viewport::{ClipPlanes, Viewport, views};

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

/// Open-Pod Nitro: the build on wgpu.
#[cfg(all(test, feature = "nitro-vulkan"))]
mod vulkan_tests {
    use raylib::prelude::*;

    use crate::{bloom, dynamic_sky, gpu, pack_sky, rt, sky, sprite, track};

    /// What `raylib::rays::want` says holds for the whole program: one test at a time.
    static WANTED: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Every shader pair of the crate translates, passes naga's validation, and makes a
    /// pipeline wgpu accepts, vertices and bindings included; the traced ones with the card's
    /// ray tracing too.
    #[test]
    fn the_shaders_make_pipelines() {
        draw_with_every_shader(raylib::init_checking, false, true);
        // wgpu builds no scene on its checking adapter: these draws are not sent.
        draw_with_every_shader(raylib::init_checking, true, false);
    }

    /// The same on the graphics card, the draws sent, with and without a scene of rays:
    /// `cargo test -p open-pod-render-wgpu -- --ignored`.
    #[test]
    #[ignore = "needs a graphics card with ray tracing"]
    fn the_card_draws_with_every_shader() {
        let unseen = || raylib::init_unseen(64, 48);
        draw_with_every_shader(unseen, false, true);
        draw_with_every_shader(unseen, true, true);
    }

    /// What the card's `shadowRay` (`open-pod-raylib-wgpu`'s `glsl.rs`) takes for granted.
    #[test]
    fn the_shadow_rays_are_those_of_the_card() {
        let (_, traced) = rt::track_shader_sources(track::TRACK_VS, track::TRACK_FS);
        assert!(traced.contains("float shadowRay(vec3 from, vec3 to) {"));
        assert!(traced.contains("const float LAMP_CLEARANCE = 0.3;"));
        assert!(traced.contains("return t > 1e-4 && t < tMax;"));
    }

    /// A wgpu error fails the test, in the builds with debug assertions.
    fn draw_with_every_shader(
        open: impl FnOnce() -> (RaylibHandle, RaylibThread),
        hardware_rays: bool,
        send: bool,
    ) {
        let plain = track::TRACK_VS;
        let relief = track::relief_shaders(track::TRACK_VS);
        let traced = rt::track_shader_sources(plain, track::TRACK_FS);
        let traced_relief = rt::track_shader_sources(&relief.0, &relief.1);
        let pairs = [
            (Some(plain), track::TRACK_FS),
            (Some(&relief.0), &relief.1),
            (Some(&traced.0), &traced.1),
            (Some(&traced_relief.0), &traced_relief.1),
            (Some(plain), track::SIGN_FS),
            (Some(plain), gpu::SHADOW_FS),
            (Some(plain), gpu::SMOKE_FS),
            (Some(plain), gpu::GHOST_FS),
            (Some(track::MIRROR_VS), track::MIRROR_FS),
            (Some(sky::SKY_VS), sky::PLANE_FS),
            (Some(sky::SKY_VS), sky::PANORAMA_FS),
            (Some(sky::SKY_VS), sky::PANORAMA_HD_FS),
            (Some(sky::SKY_VS), pack_sky::PACK_SKY_FS),
            (Some(sky::SKY_VS), dynamic_sky::DYNAMIC_SKY_FS),
            (Some(sprite::SPRITE_VS), sprite::SPRITE_FS),
            (Some(sprite::SPRITE_VS), sky::GLIDE_FLARE_FS),
            (None, bloom::PREFILTER_FS),
            (None, bloom::DOWN_FS),
            (None, bloom::UP_FS),
            (None, bloom::COMPOSITE_FS),
        ];
        let _alone = WANTED.lock();
        raylib::rays::want(hardware_rays);
        let (mut rl, thread) = open();
        let corners = [glam::Vec3::ZERO, glam::Vec3::X, glam::Vec3::Y];
        let scene = raylib::rays::Scene::new(&[corners]);
        assert_eq!(scene.is_some(), hardware_rays);
        for (vertex, fragment) in pairs {
            let mut shader = rl.load_shader_from_memory(&thread, vertex, Some(fragment));
            let mut d = rl.begin_drawing(&thread);
            let quad = |d: &mut RaylibDrawHandle<'_>, shader: &mut Shader| {
                (d.begin_shader_mode(shader)).draw_rectangle(0, 0, 8, 8, Color::WHITE);
            };
            quad(&mut d, &mut shader);
            // The first shader's first draw finds no scene bound, the others this one.
            if let Some(scene) = &scene {
                scene.bind();
                quad(&mut d, &mut shader);
            }
            if !send {
                std::mem::forget(d);
            }
        }
    }
}
