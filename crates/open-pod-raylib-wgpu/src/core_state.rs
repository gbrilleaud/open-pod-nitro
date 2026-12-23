// SPDX-License-Identifier: GPL-3.0-or-later
//! What raylib keeps in its globals: rlgl's state and batch, the window, the clock.
//!
//! raylib-rs has functions without a handle (`get_current_monitor`, rlgl's), so the state is
//! the main thread's, as raylib's is.
//!
//! The batch follows raylib's order to the letter: shapes and billboards wait in it until a
//! state change that flushes it, while meshes are drawn at once.

use std::cell::RefCell;

use glam::{Mat4, Vec4};

use crate::ffi::Texture2D;
use crate::font;
use crate::glsl::DrawUniforms;
use crate::gpu::frame::{BatchVertex, Setup};
use crate::gpu::program::{Blend, Cull, Geometry, Primitive, State};
use crate::gpu::{Gpu, WHITE, WINDOW};
use crate::types::{Color, Rectangle, ortho};
use crate::window::Window;

const GL_ONE: i32 = 1;
const GL_SRC_ALPHA: i32 = 0x0302;
const GL_ONE_MINUS_SRC_ALPHA: i32 = 0x0303;
const GL_DST_COLOR: i32 = 0x0306;
const GL_FUNC_ADD: i32 = 0x8006;
const GL_FUNC_SUBTRACT: i32 = 0x800A;

pub(crate) const BLEND_ALPHA: i32 = 0;
const BLEND_CUSTOM: i32 = 6;

/// The depth raylib gives a batch's first shape, and what each next one adds.
const FIRST_DEPTH: f32 = -1.0;
const NEXT_DEPTH: f32 = 1.0 / 20_000.0;

/// OpenGL's clip space to wgpu's, upside down (the pictures' first row is their lowest): y
/// turned, depth from `-w..w` to `0..w`.
const CLIP: Mat4 = Mat4::from_cols(
    Vec4::new(1.0, 0.0, 0.0, 0.0),
    Vec4::new(0.0, -1.0, 0.0, 0.0),
    Vec4::new(0.0, 0.0, 0.5, 0.0),
    Vec4::new(0.0, 0.0, 0.5, 1.0),
);

pub(crate) const DEFAULT_VS: &str = "#version 330
in vec3 vertexPosition;
in vec2 vertexTexCoord;
in vec4 vertexColor;
out vec2 fragTexCoord;
out vec4 fragColor;
uniform mat4 mvp;
void main() {
    fragTexCoord = vertexTexCoord;
    fragColor = vertexColor;
    gl_Position = mvp * vec4(vertexPosition, 1.0);
}
";
pub(crate) const DEFAULT_FS: &str = "#version 330
in vec2 fragTexCoord;
in vec4 fragColor;
out vec4 finalColor;
uniform sampler2D texture0;
uniform vec4 colDiffuse;
void main() {
    vec4 texelColor = texture(texture0, fragTexCoord);
    finalColor = texelColor * colDiffuse * fragColor;
}
";

/// What a batch's vertices are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawMode {
    Lines,
    Triangles,
    Quads,
}

/// Vertices of the batch drawn together: the same texture, the same shape.
#[derive(Clone, Copy)]
struct Run {
    texture: u32,
    mode: DrawMode,
    start: usize,
}

const FIRST_RUN: Run = Run {
    texture: WHITE,
    mode: DrawMode::Quads,
    start: 0,
};

/// rlgl's matrices, one of which its calls edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edited {
    Modelview,
    Projection,
}

/// rlgl's state.
#[allow(clippy::struct_excessive_bools, reason = "OpenGL's switches")]
pub(crate) struct Rl {
    pub(crate) projection: Mat4,
    pub(crate) modelview: Mat4,
    pub(crate) edited: Edited,
    /// The projections the 3-D modes replaced.
    outer: Vec<Mat4>,
    pub(crate) default_program: u32,
    program: u32,
    blend_mode: i32,
    blend: Blend,
    custom: Blend,
    custom_changed: bool,
    pub(crate) cull: bool,
    /// The front faces are culled, not the back ones.
    pub(crate) cull_front: bool,
    /// The program `rlEnableShader` took, for the uniforms set past it.
    pub(crate) enabled: u32,
    pub(crate) depth_test: bool,
    pub(crate) depth_write: bool,
    pub(crate) wires: bool,
    target: u32,
    /// The target's size.
    size: (u32, u32),
    /// From the target's lower left corner.
    pub(crate) viewport: [i32; 4],
    scissor: Option<[u32; 4]>,
    /// The framebuffers a blit reads and writes.
    pub(crate) framebuffers: [u32; 2],
    /// The storage buffers and the ray scene bound, by binding.
    pub(crate) buffers: [u32; 3],
    batch: Vec<BatchVertex>,
    runs: Vec<Run>,
    texture: u32,
    depth: f32,
    /// The colour and texture coordinate of the next vertex.
    next: BatchVertex,
    /// The textures given to programs for the batch: program, slot.
    given: Vec<(u32, usize)>,
}

const ALPHA: Blend = Blend {
    source: GL_SRC_ALPHA,
    target: GL_ONE_MINUS_SRC_ALPHA,
    equation: GL_FUNC_ADD,
};

impl Rl {
    fn new(default_program: u32, size: (u32, u32)) -> Self {
        let mut rl = Self {
            projection: Mat4::IDENTITY,
            modelview: Mat4::IDENTITY,
            edited: Edited::Modelview,
            outer: Vec::new(),
            default_program,
            program: default_program,
            blend_mode: BLEND_ALPHA,
            blend: ALPHA,
            custom: ALPHA,
            custom_changed: false,
            cull: true,
            cull_front: false,
            enabled: 0,
            depth_test: false,
            depth_write: true,
            wires: false,
            target: WINDOW,
            size,
            viewport: [0; 4],
            scissor: None,
            framebuffers: [0; 2],
            buffers: [0; 3],
            batch: Vec::new(),
            runs: vec![FIRST_RUN],
            texture: WHITE,
            depth: FIRST_DEPTH,
            next: BatchVertex {
                color: [255; 4],
                ..BatchVertex::default()
            },
            given: Vec::new(),
        };
        rl.set_target(WINDOW, size);
        rl
    }

    /// Draws into `target` from now on, whole, in its pixels from the upper left corner.
    fn set_target(&mut self, target: u32, (width, height): (u32, u32)) {
        self.target = target;
        self.size = (width, height);
        self.viewport = [0, 0, width as i32, height as i32];
        let (w, h) = (f64::from(width), f64::from(height));
        self.projection = ortho(0.0, w, h, 0.0, 0.0, 1.0);
        self.modelview = Mat4::IDENTITY;
        self.edited = Edited::Modelview;
    }

    pub(crate) fn edited(&mut self) -> &mut Mat4 {
        match self.edited {
            Edited::Modelview => &mut self.modelview,
            Edited::Projection => &mut self.projection,
        }
    }

    /// The run the next vertices join, a new one if vertices already did.
    fn fresh_run(&mut self) -> &mut Run {
        let last = self.runs.last().unwrap_or(&FIRST_RUN);
        if last.start < self.batch.len() {
            let run = Run {
                start: self.batch.len(),
                ..*last
            };
            self.runs.push(run);
        }
        self.runs.last_mut().expect("the batch always has a run")
    }

    pub(crate) fn begin(&mut self, mode: DrawMode) {
        if self.runs.last().is_some_and(|run| run.mode != mode) {
            let texture = std::mem::replace(&mut self.texture, WHITE);
            let run = self.fresh_run();
            run.mode = mode;
            run.texture = texture;
        }
    }

    pub(crate) fn end(&mut self) {
        self.depth += NEXT_DEPTH;
    }

    /// The texture of the vertices to come. As in raylib, 0 only takes effect with the next
    /// change of shape: raylib's own shapes set the white texture.
    pub(crate) fn set_texture(&mut self, id: u32) {
        if id == 0 {
            self.texture = WHITE;
            return;
        }
        self.texture = id;
        if self.runs.last().is_some_and(|run| run.texture != id) {
            self.fresh_run().texture = id;
        }
    }

    pub(crate) fn color(&mut self, color: Color) {
        self.next.color = color.bytes();
    }

    pub(crate) fn uv(&mut self, x: f32, y: f32) {
        self.next.uv = [x, y];
    }

    pub(crate) fn vertex2(&mut self, x: f32, y: f32) {
        self.vertex3(x, y, self.depth);
    }

    pub(crate) fn vertex3(&mut self, x: f32, y: f32, z: f32) {
        self.batch.push(BatchVertex {
            position: [x, y, z],
            ..self.next
        });
    }
}

/// raylib's globals.
pub(crate) struct Core {
    pub(crate) gpu: Gpu,
    pub(crate) rl: Rl,
    /// None in tests.
    pub(crate) window: Option<Window>,
    /// raylib's font, uploaded at its first use, and its characters' places.
    font: Option<(Texture2D, Vec<Rectangle>)>,
}

thread_local! {
    static CORE: RefCell<Option<Core>> = const { RefCell::new(None) };
}

/// Runs `f` on the state; the window must be open, on this thread.
pub(crate) fn with<R>(f: impl FnOnce(&mut Core) -> R) -> R {
    try_with(f).expect("raylib's window is not open on this thread")
}

/// Runs `f` on the state, if the window is open: for drops.
pub(crate) fn try_with<R>(f: impl FnOnce(&mut Core) -> R) -> Option<R> {
    CORE.try_with(|core| core.borrow_mut().as_mut().map(f))
        .ok()
        .flatten()
}

/// Sets the state, or drops it.
pub(crate) fn replace(core: Option<Core>) {
    let old = CORE.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), core));
    drop(old);
}

impl Core {
    pub(crate) fn new(mut gpu: Gpu, window: Option<Window>) -> Self {
        let default_program = gpu
            .load_program(DEFAULT_VS, DEFAULT_FS)
            .expect("the default shader compiles");
        let size = gpu.window.size();
        Self {
            rl: Rl::new(default_program, size),
            gpu,
            window,
            font: None,
        }
    }

    pub(crate) fn window_size(&self) -> (u32, u32) {
        (self.window.as_ref()).map_or(self.gpu.window.size(), Window::size)
    }

    pub(crate) fn font(&mut self) -> (Texture2D, Vec<Rectangle>) {
        let gpu = &mut self.gpu;
        let font = self.font.get_or_insert_with(|| {
            let picture = font::picture();
            let size = (picture.width as u32, picture.height as u32);
            let id = gpu.load_texture(size, picture.pixels());
            let texture = Texture2D::new(id, picture.width, picture.height);
            (texture, font::places())
        });
        font.clone()
    }

    fn setup(
        &self,
        program: u32,
        maps: [u32; 3],
        uniforms: &DrawUniforms,
        primitive: Primitive,
    ) -> Setup {
        let rl = &self.rl;
        Setup {
            target: rl.target,
            program,
            maps,
            uniforms: *uniforms,
            state: State {
                blend: rl.blend,
                cull: match (rl.cull, rl.cull_front) {
                    (false, _) => Cull::None,
                    (true, false) => Cull::Back,
                    (true, true) => Cull::Front,
                },
                depth_test: rl.depth_test,
                depth_write: rl.depth_write,
                geometry: Geometry::Batch,
                primitive,
                samples: 1,
            },
            viewport: rl.viewport.map(|v| v as f32),
            scissor: rl.scissor,
            buffers: rl.buffers,
        }
    }

    /// rlgl's `rlDrawRenderBatchActive`: draws the batch with the state as it is now.
    pub(crate) fn flush(&mut self) {
        let batch = std::mem::take(&mut self.rl.batch);
        let runs = std::mem::take(&mut self.rl.runs);
        let uniforms = DrawUniforms {
            mvp: (CLIP * self.rl.projection * self.rl.modelview).to_cols_array_2d(),
            projection: (CLIP * self.rl.projection).to_cols_array_2d(),
            view: self.rl.modelview.to_cols_array_2d(),
            model: Mat4::IDENTITY.to_cols_array_2d(),
            diffuse: [1.0; 4],
        };
        for (k, run) in runs.iter().enumerate() {
            let end = runs.get(k + 1).map_or(batch.len(), |next| next.start);
            let primitive = match run.mode {
                DrawMode::Lines => Primitive::Lines,
                DrawMode::Triangles | DrawMode::Quads => Primitive::Triangles,
            };
            let maps = [run.texture, 0, 0];
            let setup = self.setup(self.rl.program, maps, &uniforms, primitive);
            let quads = run.mode == DrawMode::Quads;
            self.gpu.draw_batch(&setup, &batch[run.start..end], quads);
        }
        for (program, slot) in self.rl.given.drain(..) {
            if let Some(program) = self.gpu.programs[program as usize].as_mut() {
                program.textures[slot] = 0;
            }
        }
        self.rl.depth = FIRST_DEPTH;
        // Their memory for the next batch.
        self.rl.batch = batch;
        self.rl.batch.clear();
        self.rl.runs = runs;
        self.rl.runs.clear();
        self.rl.runs.push(FIRST_RUN);
    }

    /// raylib's `DrawMesh`.
    pub(crate) fn draw_mesh(
        &mut self,
        mesh: u32,
        program: u32,
        maps: [u32; 3],
        diffuse: Color,
        model: Mat4,
    ) {
        let rl = &self.rl;
        let uniforms = DrawUniforms {
            mvp: (CLIP * rl.projection * (rl.modelview * model)).to_cols_array_2d(),
            projection: (CLIP * rl.projection).to_cols_array_2d(),
            view: rl.modelview.to_cols_array_2d(),
            model: model.to_cols_array_2d(),
            diffuse: diffuse.bytes().map(|c| f32::from(c) / 255.0),
        };
        let primitive = if rl.wires && self.gpu.wireframe {
            Primitive::Wires
        } else {
            Primitive::Triangles
        };
        let setup = self.setup(program, maps, &uniforms, primitive);
        self.gpu.draw_mesh(&setup, mesh);
    }

    pub(crate) fn set_program(&mut self, program: u32) {
        if self.rl.program != program {
            self.flush();
            self.rl.program = program;
        }
    }

    /// Gives a program a texture for the batch.
    pub(crate) fn give_texture(&mut self, program: u32, slot: usize, texture: u32) {
        if let Some(known) = self.gpu.programs[program as usize].as_mut()
            && let Some(given) = known.textures.get_mut(slot)
        {
            *given = texture;
            self.rl.given.push((program, slot));
        }
    }

    pub(crate) fn set_blend_factors(&mut self, source: i32, target: i32, equation: i32) {
        let custom = Blend {
            source,
            target,
            equation,
        };
        if self.rl.custom != custom {
            self.rl.custom = custom;
            self.rl.custom_changed = true;
        }
    }

    pub(crate) fn set_blend_mode(&mut self, mode: i32) {
        let changed = mode == BLEND_CUSTOM && self.rl.custom_changed;
        if self.rl.blend_mode == mode && !changed {
            return;
        }
        self.flush();
        let blend = |source, target, equation| Blend {
            source,
            target,
            equation,
        };
        self.rl.blend_mode = mode;
        self.rl.blend = match mode {
            1 => blend(GL_SRC_ALPHA, GL_ONE, GL_FUNC_ADD),
            2 => blend(GL_DST_COLOR, GL_ONE_MINUS_SRC_ALPHA, GL_FUNC_ADD),
            3 => blend(GL_ONE, GL_ONE, GL_FUNC_ADD),
            4 => blend(GL_ONE, GL_ONE, GL_FUNC_SUBTRACT),
            5 => blend(GL_ONE, GL_ONE_MINUS_SRC_ALPHA, GL_FUNC_ADD),
            BLEND_CUSTOM => self.rl.custom,
            _ => ALPHA,
        };
        self.rl.custom_changed = false;
    }

    /// Restricts the draws to a rectangle, from the target's upper left corner.
    pub(crate) fn set_scissor(&mut self, area: Option<[i32; 4]>) {
        self.flush();
        let height = self.rl.size.1 as i32;
        self.rl.scissor = area.map(|[x, y, w, h]| {
            // Cut at the target's edges, its rows from the lowest.
            let (left, right) = (x.max(0), (x + w).max(0));
            let (below, above) = ((height - y - h).max(0), (height - y).max(0));
            [
                left as u32,
                below as u32,
                (right - left).max(0) as u32,
                (above - below).max(0) as u32,
            ]
        });
    }

    pub(crate) fn begin_3d(&mut self, view: Mat4, projection: impl FnOnce(f64) -> Mat4) {
        self.flush();
        let aspect = self.rl.size.0 as f32 / self.rl.size.1 as f32;
        self.rl.outer.push(self.rl.projection);
        self.rl.projection = projection(f64::from(aspect));
        self.rl.modelview = view;
        self.rl.edited = Edited::Modelview;
        self.rl.depth_test = true;
    }

    pub(crate) fn end_3d(&mut self) {
        self.flush();
        if let Some(outer) = self.rl.outer.pop() {
            self.rl.projection = outer;
        }
        self.rl.modelview = Mat4::IDENTITY;
        self.rl.edited = Edited::Modelview;
        self.rl.depth_test = false;
    }

    pub(crate) fn set_view_2d(&mut self, view: Mat4) {
        self.flush();
        self.rl.modelview = view;
    }

    /// Draws into a render texture until [`Self::end_texture`].
    pub(crate) fn begin_texture(&mut self, id: u32) {
        self.flush();
        if let Some(texture) = self.gpu.texture(id) {
            let size = (texture.width, texture.height);
            self.rl.set_target(id, size);
        }
    }

    pub(crate) fn end_texture(&mut self) {
        self.flush();
        self.rl.set_target(WINDOW, self.gpu.window.size());
    }

    pub(crate) fn clear(&mut self, color: Color) {
        self.gpu.clear(self.rl.target, color.bytes());
    }

    /// Fits the drawing to the window's size.
    pub(crate) fn fit_window(&mut self) {
        let Some(size) = self.window.as_ref().map(Window::size) else {
            return;
        };
        if self.gpu.window.size() != size {
            self.gpu.resize_window(size);
            self.rl.set_target(WINDOW, size);
        }
    }

    /// raylib's `EndDrawing`: the frame to the screen, the wait for the next one, its events.
    pub(crate) fn end_drawing(&mut self) {
        self.flush();
        self.gpu.submit();
        if let Some(window) = &mut self.window {
            window.show(&self.gpu);
            window.pace();
            window.poll();
        }
        self.fit_window();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(rl: &mut Rl) {
        rl.begin(DrawMode::Quads);
        for (x, y) in [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)] {
            rl.vertex2(x, y);
        }
        rl.end();
    }

    /// Shapes of one texture and kind go in one draw; another texture starts the next, as
    /// another kind does, untextured unless told.
    #[test]
    fn the_batch_joins_what_it_can() {
        let mut core = Core::new(Gpu::checking(), None);
        quad(&mut core.rl);
        quad(&mut core.rl);
        core.rl.set_texture(7);
        quad(&mut core.rl);
        core.rl.set_texture(0);
        core.rl.begin(DrawMode::Lines);
        core.rl.vertex2(0.0, 0.0);
        core.rl.vertex2(1.0, 1.0);
        core.rl.end();
        let runs: Vec<_> = (core.rl.runs.iter())
            .map(|r| (r.texture, r.start))
            .collect();
        assert_eq!(runs, [(WHITE, 0), (7, 8), (WHITE, 12)]);
        // The second shape is nearer than the first, as raylib has it.
        assert!(core.rl.batch[4].position[2] > core.rl.batch[0].position[2]);
        core.flush();
        assert!(core.rl.batch.is_empty() && core.rl.runs.len() == 1);
        core.gpu.submit();
    }

    /// A scissor counts its rows from the target's lowest, and stays inside.
    #[test]
    fn a_scissor_is_cut_to_the_target() {
        let mut core = Core::new(Gpu::checking(), None);
        core.set_scissor(Some([10, 8, 20, 30]));
        assert_eq!(core.rl.scissor, Some([10, 10, 20, 30]));
        core.set_scissor(Some([-5, 40, 20, 30]));
        assert_eq!(core.rl.scissor, Some([0, 0, 15, 8]));
        core.set_scissor(None);
        assert_eq!(core.rl.scissor, None);
    }

    /// The corners of OpenGL's clip space land where a picture upside down has them.
    #[test]
    fn clip_space_is_turned() {
        let near_low = CLIP * Vec4::new(-1.0, -1.0, -1.0, 1.0);
        assert_eq!(near_low, Vec4::new(-1.0, 1.0, 0.0, 1.0));
        let far_high = CLIP * Vec4::new(2.0, 2.0, 2.0, 2.0);
        assert_eq!(far_high, Vec4::new(2.0, -2.0, 2.0, 2.0));
    }
}
