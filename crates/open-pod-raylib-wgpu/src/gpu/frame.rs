// SPDX-License-Identifier: GPL-3.0-or-later
//! A frame's draws, recorded then sent together.
//!
//! ```text
//! Step::Pass   a target, cleared or not, and its draws
//! Step::Copy   the window's picture into a texture (the bloom's)
//!      │ submit: the frame's vertices and uniforms in two writes, then the steps in order
//!      ▼
//! the queue
//! ```

use std::collections::HashMap;
use std::ops::Range;

use super::program::{Geometry, State};
use super::{DEFAULTS, DEPTH, Gpu, Mesh, Stream, UNBOUND, WINDOW, extent};
use crate::glsl::{ATTRIBUTES, DrawUniforms};
use crate::rays::SCENE_BINDING;

/// A vertex of raylib's immediate mode.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct BatchVertex {
    pub(crate) position: [f32; 3],
    pub(crate) uv: [f32; 2],
    pub(crate) color: [u8; 4],
}

impl BatchVertex {
    /// Where an attribute lies in it; none for those no batch shader
    /// reads.
    pub(crate) fn offset(attribute: usize) -> Option<u64> {
        [Some(0), Some(12), None, Some(20), None][attribute]
    }
}

/// What a draw takes its vertices from.
#[derive(Clone, Copy, Debug)]
enum Source {
    Mesh {
        id: u32,
        /// Per attribute, where a written one lies in the frame's vertices.
        written: [u32; ATTRIBUTES.len()],
        /// Its indices, how many and where written ones lie there.
        indices: Option<(u32, u32)>,
    },
    /// The frame's vertices: the first one's byte, how many, four a quad.
    Batch { at: u32, count: u32, quads: bool },
}

struct Draw {
    compiled: u32,
    state: State,
    textures: Option<u32>,
    buffers: Option<u32>,
    uniforms: [u32; 2],
    source: Source,
    viewport: [f32; 4],
    scissor: Option<[u32; 4]>,
}

struct Pass {
    target: u32,
    clear: Option<wgpu::Color>,
    draws: Range<usize>,
}

enum Step {
    Pass(Pass),
    Copy { to: u32 },
}

/// A draw's state besides its vertices.
pub(crate) struct Setup {
    pub(crate) target: u32,
    pub(crate) program: u32,
    /// The material's maps, or the batch's texture first ([`super::program::MAP_SAMPLERS`]).
    pub(crate) maps: [u32; 3],
    pub(crate) uniforms: DrawUniforms,
    pub(crate) state: State,
    /// From the target's lower left corner: x, y, width, height.
    pub(crate) viewport: [f32; 4],
    pub(crate) scissor: Option<[u32; 4]>,
    /// The storage buffers and the ray scene bound, by binding.
    pub(crate) buffers: [u32; 3],
}

/// A buffer rewritten for each submit, growing to the most a frame needed.
struct Arena {
    label: &'static str,
    usage: wgpu::BufferUsages,
    buffer: wgpu::Buffer,
}

impl Arena {
    fn new(device: &wgpu::Device, label: &'static str, usage: wgpu::BufferUsages) -> Self {
        let usage = usage | wgpu::BufferUsages::COPY_DST;
        Self {
            label,
            usage,
            buffer: Self::make(device, label, usage, 1 << 16),
        }
    }

    fn make(
        device: &wgpu::Device,
        label: &'static str,
        usage: wgpu::BufferUsages,
        size: u64,
    ) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage,
            mapped_at_creation: false,
        })
    }

    /// Holds `bytes`; whether the buffer is a new one.
    fn write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, bytes: &[u8]) -> bool {
        if bytes.is_empty() {
            return false;
        }
        let needed = bytes.len() as u64;
        let grows = needed > self.buffer.size();
        if grows {
            let size = needed.next_power_of_two();
            self.buffer = Self::make(device, self.label, self.usage, size);
        }
        queue.write_buffer(&self.buffer, 0, bytes);
        grows
    }
}

pub(crate) struct Frame {
    steps: Vec<Step>,
    draws: Vec<Draw>,
    vertices: Vec<u8>,
    uniforms: Vec<u8>,
    vertex_arena: Arena,
    uniform_arena: Arena,
    /// Quads as triangles, for the largest batch so far.
    quads: (wgpu::Buffer, u32),
    /// Uniform groups by compiled program, made anew when the arena is.
    uniform_groups: HashMap<u32, wgpu::BindGroup>,
    texture_groups: Groups<Vec<(u32, u32)>>,
    buffer_groups: Groups<[u32; 3]>,
    /// The distance between dynamic uniform offsets.
    align: usize,
}

/// Bind groups by what they bind, numbered; the numbers of dropped ones are used again.
struct Groups<K> {
    by_key: HashMap<(u32, K), u32>,
    list: Vec<Option<wgpu::BindGroup>>,
    free: Vec<u32>,
}

impl<K: std::hash::Hash + Eq> Groups<K> {
    fn new() -> Self {
        Self {
            by_key: HashMap::new(),
            list: Vec::new(),
            free: Vec::new(),
        }
    }

    fn insert(&mut self, key: (u32, K), group: wgpu::BindGroup) -> u32 {
        let number = self.free.pop().unwrap_or_else(|| {
            self.list.push(None);
            self.list.len() as u32 - 1
        });
        self.list[number as usize] = Some(group);
        self.by_key.insert(key, number);
        number
    }

    fn drop_where(&mut self, stale: impl Fn(&K) -> bool) {
        self.by_key.retain(|(_, key), number| {
            let drop = stale(key);
            if drop {
                self.list[*number as usize] = None;
                self.free.push(*number);
            }
            !drop
        });
    }
}

impl Frame {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let align = device.limits().min_uniform_buffer_offset_alignment as usize;
        Self {
            steps: Vec::new(),
            draws: Vec::new(),
            vertices: Vec::new(),
            uniforms: Vec::new(),
            vertex_arena: Arena::new(
                device,
                "frame vertices",
                wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::INDEX,
            ),
            uniform_arena: Arena::new(device, "frame uniforms", wgpu::BufferUsages::UNIFORM),
            quads: quad_indices(device, 1024),
            uniform_groups: HashMap::new(),
            texture_groups: Groups::new(),
            buffer_groups: Groups::new(),
            align,
        }
    }

    pub(crate) fn forget_texture(&mut self, id: u32) {
        (self.texture_groups).drop_where(|textures| textures.iter().any(|&(known, _)| known == id));
    }

    pub(crate) fn forget_buffer(&mut self, id: u32) {
        (self.buffer_groups).drop_where(|buffers| buffers.contains(&id));
    }

    /// Adds a uniform block; its offset.
    fn push_uniforms(&mut self, bytes: &[u8]) -> u32 {
        let at = self.uniforms.len().next_multiple_of(self.align);
        self.uniforms.resize(at, 0);
        self.uniforms.extend_from_slice(bytes);
        at as u32
    }

    /// Adds a draw to the pass into `target`, which starts with it unless it is open already.
    fn push_draw(&mut self, target: u32, draw: Draw) {
        self.pass(target).draws.end += 1;
        self.draws.push(draw);
    }

    /// The pass drawing into `target` now.
    fn pass(&mut self, target: u32) -> &mut Pass {
        let open = matches!(self.steps.last(), Some(Step::Pass(pass)) if pass.target == target);
        if !open {
            let at = self.draws.len();
            self.steps.push(Step::Pass(Pass {
                target,
                clear: None,
                draws: at..at,
            }));
        }
        match self.steps.last_mut() {
            Some(Step::Pass(pass)) => pass,
            _ => unreachable!("a pass was just made sure of"),
        }
    }
}

/// `quads` quads' corners 0 1 2 3 as triangles 0 1 2, 0 2 3.
fn quad_indices(device: &wgpu::Device, quads: u32) -> (wgpu::Buffer, u32) {
    use wgpu::util::DeviceExt as _;
    let indices: Vec<u32> = (0..quads)
        .flat_map(|quad| [0, 1, 2, 0, 2, 3].map(|corner| 4 * quad + corner))
        .collect();
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("quads"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    (buffer, quads)
}

impl Gpu {
    /// Fills a target with a colour, its depth with the farthest.
    pub(crate) fn clear(&mut self, target: u32, color: [u8; 4]) {
        let [r, g, b, a] = color.map(|c| f64::from(c) / 255.0);
        // What was drawn there before is hidden: a new pass, or the empty one's start.
        if matches!(self.frame.steps.last(), Some(Step::Pass(pass)) if !pass.draws.is_empty()) {
            let at = self.frame.draws.len();
            self.frame.steps.push(Step::Pass(Pass {
                target,
                clear: None,
                draws: at..at,
            }));
        }
        self.frame.pass(target).clear = Some(wgpu::Color { r, g, b, a });
    }

    /// Copies the window's picture, as drawn so far, into a render texture of its size.
    pub(crate) fn copy_window(&mut self, to: u32) {
        self.frame.steps.push(Step::Copy { to });
    }

    /// Records a mesh.
    pub(crate) fn draw_mesh(&mut self, setup: &Setup, id: u32) {
        let serial = self.serial;
        let Some(mesh) = self.meshes.get_mut(id as usize).and_then(Option::as_mut) else {
            return;
        };
        let mut written = [0; ATTRIBUTES.len()];
        let mut missing = 0;
        for (k, stream) in mesh.streams.iter_mut().enumerate() {
            if matches!(stream, Stream::Missing) {
                missing |= 1 << k;
            }
            written[k] = stream
                .place(serial, &mut self.frame.vertices)
                .unwrap_or_default();
        }
        let indices = mesh.indices.as_mut().map(|(stream, count)| {
            let at = stream.place(serial, &mut self.frame.vertices);
            (*count, at.unwrap_or_default())
        });
        let state = State {
            geometry: Geometry::Mesh { missing },
            ..setup.state
        };
        self.record(
            setup,
            state,
            Source::Mesh {
                id,
                written,
                indices,
            },
        );
    }

    /// Records vertices of the immediate mode: triangles, lines, or four a quad.
    pub(crate) fn draw_batch(&mut self, setup: &Setup, vertices: &[BatchVertex], quads: bool) {
        let count = vertices.len() as u32;
        if count == 0 {
            return;
        }
        let at = self.frame.vertices.len() as u32;
        (self.frame.vertices).extend_from_slice(bytemuck::cast_slice(vertices));
        if quads && count / 4 > self.frame.quads.1 {
            // A recorded draw goes with the larger one as well: both start the same.
            self.frame.quads = quad_indices(&self.device, (count / 4).next_power_of_two());
        }
        let state = State {
            geometry: Geometry::Batch,
            ..setup.state
        };
        self.record(setup, state, Source::Batch { at, count, quads });
    }

    fn record(&mut self, setup: &Setup, state: State, source: Source) {
        let Some(program) = self.program(setup.program) else {
            return;
        };
        let compiled = program.compiled;
        let samples = if setup.target == WINDOW {
            self.samples
        } else {
            1
        };
        let state = State { samples, ..state };
        self.pipeline(compiled, state);

        let uniforms = self
            .frame
            .push_uniforms(bytemuck::bytes_of(&setup.uniforms));
        let program = self.programs[setup.program as usize]
            .as_mut()
            .expect("found above");
        if program.sent.0 != self.serial && !program.values.is_empty() {
            program.sent = (self.serial, self.frame.push_uniforms(&program.values));
        }
        let uniforms = [uniforms, program.sent.1];
        let textures = self.texture_group(compiled, setup);
        let buffers = self.buffer_group(compiled, setup.buffers);

        self.frame.push_draw(
            setup.target,
            Draw {
                compiled: compiled as u32,
                state,
                textures,
                buffers,
                uniforms,
                source,
                viewport: setup.viewport,
                scissor: setup.scissor,
            },
        );
    }

    /// The bind group of a program's textures for a draw.
    fn texture_group(&mut self, compiled: usize, setup: &Setup) -> Option<u32> {
        let layout = self.compiled[compiled].textures.clone()?;
        let given = &self.program(setup.program)?.textures;
        let ids: Vec<u32> = (self.compiled[compiled].maps.iter().zip(given))
            .map(|(&map, &given)| {
                let id = match (map, given) {
                    (_, given) if given != 0 => given,
                    // OpenGL's samplers start at the first texture.
                    (map, _) => setup.maps[map.unwrap_or(0)],
                };
                if self.texture(id).is_some() {
                    id
                } else {
                    UNBOUND
                }
            })
            .collect();
        let serial = self.serial;
        let key: Vec<(u32, u32)> = (ids.iter())
            .map(|&id| {
                let texture = self.texture_mut(id).expect("checked above");
                texture.read_in = serial;
                (id, texture.revision)
            })
            .collect();
        let key = (compiled as u32, key);
        if let Some(&known) = self.frame.texture_groups.by_key.get(&key) {
            return Some(known);
        }
        let samplers: Vec<wgpu::Sampler> = (ids.iter())
            .map(|&id| self.texture(id).expect("checked above").sampling)
            .collect::<Vec<_>>()
            .into_iter()
            .map(|sampling| self.sampler(sampling))
            .collect();
        let entries: Vec<_> = (ids.iter().zip(&samplers).enumerate())
            .flat_map(|(slot, (&id, sampler))| {
                let view = &self.texture(id).expect("checked above").view;
                [
                    wgpu::BindGroupEntry {
                        binding: 2 * slot as u32,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2 * slot as u32 + 1,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                ]
            })
            .collect();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &entries,
        });
        Some(self.frame.texture_groups.insert(key, group))
    }

    /// The bind group of a program's storage buffers; the defaults' where none is bound, which
    /// a program must not read then.
    fn buffer_group(&mut self, compiled: usize, bound: [u32; 3]) -> Option<u32> {
        let layout = self.compiled[compiled].buffers.clone()?;
        let key = (compiled as u32, bound);
        if let Some(&known) = self.frame.buffer_groups.by_key.get(&key) {
            return Some(known);
        }
        let empty = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("no storage"),
            size: 256,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let scene = (self.compiled[compiled].source.hardware_rays)
            .then(|| self.scene_or_empty(bound[SCENE_BINDING as usize]));
        let mut entries: Vec<_> = (self.compiled[compiled].source.buffers.iter())
            .map(|&binding| {
                let buffer = (bound.get(binding as usize))
                    .and_then(|&id| self.buffers.get(id as usize)?.as_ref())
                    .unwrap_or(&empty);
                wgpu::BindGroupEntry {
                    binding,
                    resource: buffer.as_entire_binding(),
                }
            })
            .collect();
        if let Some(scene) = &scene {
            entries.push(wgpu::BindGroupEntry {
                binding: SCENE_BINDING,
                resource: scene.as_binding(),
            });
        }
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &entries,
        });
        Some(self.frame.buffer_groups.insert(key, group))
    }

    /// Sends what is recorded; the window's picture, single-sampled, is in
    /// [`super::present::WindowTargets::resolved`] afterwards.
    pub(crate) fn submit(&mut self) {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.encode(&mut encoder);
        self.queue.submit([encoder.finish()]);
        self.serial += 1;
        self.bury();
    }

    fn encode(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let steps = std::mem::take(&mut self.frame.steps);
        let draws = std::mem::take(&mut self.frame.draws);
        self.send_arenas(&draws);
        for step in &steps {
            if let Step::Pass(Pass { target, .. }) = step {
                self.ensure_depth(*target);
            }
        }
        for (k, step) in steps.iter().enumerate() {
            match step {
                Step::Copy { to } => {
                    let Some(to) = self.texture(*to) else {
                        continue;
                    };
                    let from = &self.window.resolved;
                    let size = extent(
                        to.width.min(from.texture().width()),
                        to.height.min(from.texture().height()),
                    );
                    encoder.copy_texture_to_texture(
                        from.texture().as_image_copy(),
                        to.view.texture().as_image_copy(),
                        size,
                    );
                }
                Step::Pass(pass) => {
                    // Resolved where it is read next: before a copy, or at the end.
                    let resolves = steps[k + 1..]
                        .iter()
                        .find(|step| !matches!(step, Step::Pass(p) if p.target != WINDOW))
                        .is_none_or(|step| matches!(step, Step::Copy { .. }));
                    self.encode_pass(encoder, pass, &draws, resolves);
                }
            }
        }
        // Their memory for the next frame.
        self.frame.steps = steps;
        self.frame.steps.clear();
        self.frame.draws = draws;
        self.frame.draws.clear();
    }

    /// Sends the frame's vertices and uniforms, and makes sure of the uniforms' bind groups.
    fn send_arenas(&mut self, draws: &[Draw]) {
        let frame = &mut self.frame;
        let (device, queue) = (&self.device, &self.queue);
        frame.vertex_arena.write(device, queue, &frame.vertices);
        if frame.uniform_arena.write(device, queue, &frame.uniforms) {
            frame.uniform_groups.clear();
        }
        frame.vertices.clear();
        frame.uniforms.clear();
        for draw in draws {
            if frame.uniform_groups.contains_key(&draw.compiled) {
                continue;
            }
            let compiled = &self.compiled[draw.compiled as usize];
            let block = |binding, size: usize| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &frame.uniform_arena.buffer,
                    offset: 0,
                    size: std::num::NonZeroU64::new(size as u64),
                }),
            };
            let mut entries = vec![block(0, size_of::<DrawUniforms>())];
            if compiled.source.uniform_size > 0 {
                entries.push(block(1, compiled.source.uniform_size));
            }
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("uniforms"),
                layout: &compiled.uniforms,
                entries: &entries,
            });
            frame.uniform_groups.insert(draw.compiled, group);
        }
    }

    /// A render texture's depth buffer.
    fn ensure_depth(&mut self, target: u32) {
        let device = self.device.clone();
        if let Some(texture) = self.texture_mut(target)
            && texture.depth.is_none()
        {
            let depth = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("depth"),
                size: extent(texture.width, texture.height),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format: DEPTH,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            texture.depth = Some(depth.create_view(&wgpu::TextureViewDescriptor::default()));
        }
    }

    fn encode_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pass: &Pass,
        draws: &[Draw],
        resolves: bool,
    ) {
        let window = &self.window;
        let (view, resolve, depth, size) = if pass.target == WINDOW {
            let whole = &window.resolved;
            match &window.multisampled {
                Some(view) => (
                    view,
                    resolves.then_some(whole),
                    &window.depth,
                    window.size(),
                ),
                None => (whole, None, &window.depth, window.size()),
            }
        } else {
            let Some(texture) = self.texture(pass.target) else {
                return;
            };
            let Some(depth) = &texture.depth else {
                return;
            };
            (&texture.view, None, depth, (texture.width, texture.height))
        };
        let mut render = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: resolve,
                ops: wgpu::Operations {
                    load: pass.clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: match pass.clear {
                        Some(_) => wgpu::LoadOp::Clear(1.0),
                        None => wgpu::LoadOp::Load,
                    },
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        let mut bound = Bound::default();
        for draw in &draws[pass.draws.clone()] {
            self.encode_draw(&mut render, &mut bound, draw, size);
        }
    }

    /// Draws a mesh whose vertices are bound; `indices`: how many of its indices, and where
    /// written ones lie in the frame's vertices.
    fn draw_whole(
        &self,
        render: &mut wgpu::RenderPass<'_>,
        bound: &mut Bound<'_>,
        mesh: &Mesh,
        indices: Option<(u32, u32)>,
    ) {
        match (&mesh.indices, indices) {
            (Some((stream, _)), Some((count, at))) => {
                let slice = match stream {
                    Stream::Static(buffer) => buffer.slice(..),
                    _ => self.frame.vertex_arena.buffer.slice(u64::from(at)..),
                };
                render.set_index_buffer(slice, wgpu::IndexFormat::Uint16);
                bound.quads = false;
                render.draw_indexed(0..count, 0, 0..1);
            }
            _ => render.draw(0..mesh.vertices, 0..1),
        }
    }

    fn encode_draw<'a>(
        &'a self,
        render: &mut wgpu::RenderPass<'_>,
        bound: &mut Bound<'a>,
        draw: &Draw,
        (width, height): (u32, u32),
    ) {
        let [x, y, w, h] = draw.viewport;
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let [left, below, across, up] = draw.scissor.unwrap_or([0, 0, width, height]);
        let (left, below) = (left.min(width), below.min(height));
        let scissor = [
            left,
            below,
            across.min(width - left),
            up.min(height - below),
        ];
        if scissor[2] == 0 || scissor[3] == 0 {
            return;
        }
        if bound.viewport != Some(draw.viewport) {
            bound.viewport = Some(draw.viewport);
            render.set_viewport(x, y, w, h, 0.0, 1.0);
        }
        if bound.scissor.unwrap_or([0, 0, width, height]) != scissor {
            render.set_scissor_rect(scissor[0], scissor[1], scissor[2], scissor[3]);
        }
        bound.scissor = Some(scissor);

        let program = (draw.compiled, draw.state);
        let compiled = &self.compiled[draw.compiled as usize];
        if bound.program != Some(program) {
            if bound
                .program
                .is_none_or(|(known, _)| known != draw.compiled)
            {
                // Another layout: bound again.
                bound.textures = None;
                bound.buffers = None;
            }
            bound.program = Some(program);
            render.set_pipeline(compiled.pipelines_at(draw.state));
        }
        let offsets = &draw.uniforms[..=usize::from(compiled.source.uniform_size > 0)];
        let uniforms = &self.frame.uniform_groups[&draw.compiled];
        render.set_bind_group(0, uniforms, offsets);
        if bound.textures != draw.textures
            && let Some(number) = draw.textures
        {
            let group = self.frame.texture_groups.list[number as usize].as_ref();
            render.set_bind_group(1, group, &[]);
            bound.textures = draw.textures;
        }
        if bound.buffers != draw.buffers
            && let Some(number) = draw.buffers
        {
            let group = self.frame.buffer_groups.list[number as usize].as_ref();
            render.set_bind_group(2, group, &[]);
            bound.buffers = draw.buffers;
        }

        match draw.source {
            Source::Mesh {
                id,
                written,
                indices,
            } => {
                let Some(mesh) = &self.meshes[id as usize] else {
                    return;
                };
                for &k in &compiled.source.attributes {
                    let (buffer, at) = match &mesh.streams[k] {
                        Stream::Missing => (&self.defaults, DEFAULTS[k].0),
                        Stream::Static(buffer) => (buffer, 0),
                        Stream::Written { .. } => {
                            (&self.frame.vertex_arena.buffer, u64::from(written[k]))
                        }
                    };
                    bound.vertices(render, k, buffer, at);
                }
                self.draw_whole(render, bound, mesh, indices);
            }
            Source::Batch { at, count, quads } => {
                let arena = &self.frame.vertex_arena.buffer;
                bound.vertices(render, 0, arena, u64::from(at));
                for &k in &compiled.source.attributes {
                    if BatchVertex::offset(k).is_none() {
                        bound.vertices(render, k, &self.defaults, DEFAULTS[k].0);
                    }
                }
                if quads {
                    if !bound.quads {
                        let quads = self.frame.quads.0.slice(..);
                        render.set_index_buffer(quads, wgpu::IndexFormat::Uint32);
                        bound.quads = true;
                    }
                    render.draw_indexed(0..count / 4 * 6, 0, 0..1);
                } else {
                    render.draw(0..count, 0..1);
                }
            }
        }
    }
}

/// What a pass has bound, to not bind it again.
#[derive(Default)]
struct Bound<'a> {
    program: Option<(u32, State)>,
    textures: Option<u32>,
    buffers: Option<u32>,
    viewport: Option<[f32; 4]>,
    scissor: Option<[u32; 4]>,
    vertices: [Option<(&'a wgpu::Buffer, u64)>; ATTRIBUTES.len()],
    quads: bool,
}

impl<'a> Bound<'a> {
    fn vertices(
        &mut self,
        render: &mut wgpu::RenderPass<'_>,
        slot: usize,
        buffer: &'a wgpu::Buffer,
        at: u64,
    ) {
        let same = |known: (&wgpu::Buffer, u64)| std::ptr::eq(known.0, buffer) && known.1 == at;
        if !self.vertices[slot].is_some_and(same) {
            self.vertices[slot] = Some((buffer, at));
            render.set_vertex_buffer(slot as u32, buffer.slice(at..));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core_state::{Core, DrawMode};

    fn quad(core: &mut Core) {
        core.rl.begin(DrawMode::Quads);
        for (x, y) in [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)] {
            core.rl.vertex2(x, y);
        }
        core.rl.end();
        core.flush();
    }

    /// Every draw is in a pass, the first one too of a pass that no clear opened.
    #[test]
    fn a_pass_holds_its_first_draw() {
        let mut core = Core::new(Gpu::checking(), None);
        let picture = core.gpu.load_render_texture((16, 16));
        core.gpu.clear(WINDOW, [0; 4]);
        quad(&mut core);
        core.begin_texture(picture);
        quad(&mut core);
        core.end_texture();
        quad(&mut core);
        quad(&mut core);
        let passes: Vec<_> = (core.gpu.frame.steps.iter())
            .map(|step| match step {
                Step::Pass(pass) => (pass.target, pass.draws.clone()),
                Step::Copy { .. } => unreachable!("nothing was copied"),
            })
            .collect();
        assert_eq!(passes, [(WINDOW, 0..1), (picture, 1..2), (WINDOW, 2..4)]);
        core.gpu.submit();
    }
}
