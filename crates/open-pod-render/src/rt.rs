// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: the placed lights' ray-traced shadows (`docs/nitro/raytracing-study.md`,
//! phase 7, §5.2). With the cargo feature `nitro-gl43` raylib is built for OpenGL 4.3: the track
//! shaders are compiled as GLSL 4.30 with `NITRO_RT` defined (their `shadow_rays_glsl` block),
//! and [`TrackRt::enable`] uploads the track's [`Bvh`] into two shader storage buffers, which
//! each placed light's shadow ray walks. Without the feature (OpenGL 3.3, the default, and the
//! only choice on macOS) everything here does nothing and the shaders are those of phase 1.
//!
//! Kept apart so that `track.rs` only meets [`track_shader_sources`] and three calls.

use open_pod_mesh::TrackScene;
use raylib::prelude::*;

/// What `#define` marks the shaders that walk the BVH.
#[cfg(feature = "nitro-gl43")]
const RT_DEFINE: &str = "#version 430\n#define NITRO_RT";

/// Whether this build can trace the placed lights' shadows (feature `nitro-gl43`).
#[must_use]
pub const fn shadows_supported() -> bool {
    cfg!(feature = "nitro-gl43")
}

/// The track shader's sources to compile: as given in an OpenGL 3.3 build; in an OpenGL 4.3
/// build, as GLSL 4.30 with `NITRO_RT` defined, which [`load_track_program`] falls back from.
pub(crate) fn track_shader_sources(vs: &str, fs: &str) -> (String, String) {
    #[cfg(feature = "nitro-gl43")]
    {
        let rt = |source: &str| source.replacen("#version 330", RT_DEFINE, 1);
        (rt(vs), rt(fs))
    }
    #[cfg(not(feature = "nitro-gl43"))]
    {
        (vs.to_owned(), fs.to_owned())
    }
}

/// Compiles a track shader from its GLSL 3.30 sources: through [`track_shader_sources`], and if
/// the GLSL 4.30 variant does not build (raylib then hands back its default shader), the 3.30
/// one, without shadows.
pub(crate) fn load_track_program(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    vs: &str,
    fs: &str,
) -> Shader {
    let (vertex, fragment) = track_shader_sources(vs, fs);
    let shader = rl.load_shader_from_memory(thread, Some(&vertex), Some(&fragment));
    if cfg!(feature = "nitro-gl43") && is_default(&shader) {
        log::warn!("Nitro: the ray-traced track shader did not build: no placed light shadows");
        return rl.load_shader_from_memory(thread, Some(vs), Some(fs));
    }
    shader
}

/// Whether raylib gave back its default shader: what it does when a shader fails to build.
fn is_default(shader: &Shader) -> bool {
    // SAFETY: reads a GL name raylib keeps; the window exists while shaders load.
    #[allow(unsafe_code)]
    let default = unsafe { raylib::ffi::rlGetShaderIdDefault() };
    shader.id == default
}

/// A track's BVH on the GPU and whether the shadows are on.
#[derive(Default)]
pub(crate) struct TrackRt {
    #[cfg(feature = "nitro-gl43")]
    buffers: Option<gl43::Buffers>,
    /// The shaders were built with `NITRO_RT` (an OpenGL 4.3 build whose shaders compiled).
    traced: bool,
    on: bool,
}

impl TrackRt {
    /// For the track's shaders, plain and with relief: traced if they were all built from
    /// [`track_shader_sources`]' GLSL 4.30 (they have the switch).
    pub(crate) fn of(plain: &Shader, relief: Option<&Shader>) -> Self {
        let traced = |shader: &Shader| shader.get_shader_location("placedShadows") >= 0;
        Self {
            traced: shadows_supported() && traced(plain) && relief.is_none_or(traced),
            ..Self::default()
        }
    }

    /// Switches the shadows: the first time on, builds and uploads `scene`'s BVH. Gives whether
    /// they are on: never in an OpenGL 3.3 build or if the shaders lack them.
    pub(crate) fn enable(&mut self, scene: &TrackScene, on: bool) -> bool {
        self.on = on && self.prepare(scene);
        self.on
    }

    /// Builds and uploads `scene`'s BVH, once. Gives whether the shaders can trace through it.
    pub(crate) fn prepare(&mut self, scene: &TrackScene) -> bool {
        #[cfg(feature = "nitro-gl43")]
        if self.traced && self.buffers.is_none() {
            self.buffers = gl43::Buffers::upload(scene);
        }
        #[cfg(feature = "nitro-gl43")]
        let ready = self.buffers.is_some();
        #[cfg(not(feature = "nitro-gl43"))]
        let ready = {
            let _ = scene;
            false
        };
        self.traced && ready
    }

    /// Gives `shader` the switch and binds the buffers, if there are any (they are global GL state:
    /// bound again at each view, in case anything else bound others).
    pub(crate) fn set(&self, shader: &mut Shader) {
        if !self.traced {
            return;
        }
        let at = shader.get_shader_location("placedShadows");
        shader.set_shader_value(at, i32::from(self.on));
        #[cfg(feature = "nitro-gl43")]
        if let Some(buffers) = &self.buffers {
            buffers.bind();
        }
    }
}

#[cfg(feature = "nitro-gl43")]
mod gl43 {
    use std::time::Instant;

    use open_pod_mesh::TrackScene;

    use crate::bvh::{Bvh, track_triangles};

    /// The shader's bindings of the nodes and the triangles (`shadow_rays_glsl`).
    const NODES_BINDING: u32 = 0;
    const TRIANGLES_BINDING: u32 = 1;
    /// `GL_STATIC_DRAW`: written once, read by every draw.
    const STATIC_DRAW: i32 = 0x88E4;

    /// The two shader storage buffers of a BVH, freed with it.
    pub(super) struct Buffers {
        nodes: u32,
        triangles: u32,
        /// The same triangles for the card's own ray tracing (`[render] hardware_rays`).
        #[cfg(feature = "nitro-vulkan")]
        scene: Option<raylib::rays::Scene>,
    }

    impl Buffers {
        /// Builds `scene`'s BVH and uploads it; `None` without triangles or if the GL gave no
        /// buffer.
        pub(super) fn upload(scene: &TrackScene) -> Option<Self> {
            let start = Instant::now();
            let triangles = track_triangles(scene);
            let bvh = Bvh::build(&triangles);
            if bvh.is_empty() {
                return None;
            }
            let nodes = bvh.gpu_nodes();
            let tris = bvh.gpu_triangles();
            let (node_bytes, tri_bytes) =
                (size_of_val(nodes.as_slice()), size_of_val(tris.as_slice()));
            // SAFETY: the data outlives the calls, which copy it; the window exists while a
            // track is uploaded.
            #[allow(unsafe_code)]
            let (nodes_id, tris_id) = unsafe {
                (
                    raylib::ffi::rlLoadShaderBuffer(
                        u32::try_from(node_bytes).ok()?,
                        nodes.as_ptr().cast(),
                        STATIC_DRAW,
                    ),
                    raylib::ffi::rlLoadShaderBuffer(
                        u32::try_from(tri_bytes).ok()?,
                        tris.as_ptr().cast(),
                        STATIC_DRAW,
                    ),
                )
            };
            let buffers = Self {
                nodes: nodes_id,
                triangles: tris_id,
                #[cfg(feature = "nitro-vulkan")]
                scene: raylib::rays::Scene::new(&triangles),
            };
            if nodes_id == 0 || tris_id == 0 {
                log::warn!("Nitro: no shader storage buffer for the track's BVH: no shadows");
                return None;
            }
            log::info!(
                "Nitro: BVH of {} track triangles, {} nodes, depth {}, {:.1} MB, built in {} ms",
                triangles.len(),
                bvh.nodes().len(),
                bvh.depth(),
                (node_bytes + tri_bytes) as f64 / 1e6,
                start.elapsed().as_millis()
            );
            Some(buffers)
        }

        pub(super) fn bind(&self) {
            #[cfg(feature = "nitro-vulkan")]
            if let Some(scene) = &self.scene {
                scene.bind();
            }
            // SAFETY: binds buffers this owns; the window exists while a scene is drawn.
            #[allow(unsafe_code)]
            unsafe {
                raylib::ffi::rlBindShaderBuffer(self.nodes, NODES_BINDING);
                raylib::ffi::rlBindShaderBuffer(self.triangles, TRIANGLES_BINDING);
            }
        }
    }

    impl Drop for Buffers {
        fn drop(&mut self) {
            // SAFETY: frees buffers this owns (0 is ignored by the GL).
            #[allow(unsafe_code)]
            unsafe {
                raylib::ffi::rlUnloadShaderBuffer(self.nodes);
                raylib::ffi::rlUnloadShaderBuffer(self.triangles);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::{TRACK_FS, TRACK_VS, relief_shaders};

    #[test]
    fn the_track_shaders_trace_only_in_an_opengl_4_3_build() {
        let (vs, fs) = track_shader_sources(TRACK_VS, TRACK_FS);
        let relief = relief_shaders(TRACK_VS);
        let (relief_vertex, relief_fragment) = track_shader_sources(&relief.0, &relief.1);
        for source in [&vs, &fs, &relief_vertex, &relief_fragment] {
            if shadows_supported() {
                assert!(
                    source.starts_with("#version 430\n#define NITRO_RT\n"),
                    "{source:.60}"
                );
            } else {
                assert!(source.starts_with("#version 330\n"), "{source:.60}");
                assert!(!source.contains("#define NITRO_RT"));
            }
        }
        assert!(relief_fragment.contains("#define RELIEF"));
        if !shadows_supported() {
            assert_eq!((vs.as_str(), fs.as_str()), (TRACK_VS, TRACK_FS));
        }
    }

    #[test]
    fn the_shader_reads_the_bvh_as_the_cpu_lays_it_out() {
        // The stack and the layouts the GLSL assumes.
        assert!(TRACK_FS.contains(&format!("const int BVH_STACK = {};", crate::bvh::BVH_STACK)));
        assert_eq!(size_of::<[f32; 8]>(), 2 * 16, "a node is two vec4");
        assert_eq!(size_of::<[f32; 12]>(), 3 * 16, "a triangle is three vec4");
        assert!(TRACK_FS.contains("bvhNodes[2 * k]") && TRACK_FS.contains("bvhTriangles[3 * k]"));
    }
}
