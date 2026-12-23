// SPDX-License-Identifier: GPL-3.0-or-later
//! The GPU side: textures, meshes, programs and the frame's recorded draws, on wgpu.
//!
//! Everything raylib keeps in OpenGL's hands has a number here, never given twice; 0 is none.
//! Draws are recorded and sent together ([`frame`]), so a resource a recorded draw uses must
//! live, unchanged, until then:
//!
//! ```text
//! unloaded texture, mesh…  ─▶ dropped after the frame is sent
//! a texture written to     ─▶ the frame is sent first, if one of its draws reads it
//! a mesh written to        ─▶ its new vertices go into the frame's own buffer
//! ```
//!
//! Pictures keep OpenGL's way up in memory: a target's first row is its lowest. So
//! `gl_FragCoord`, `dFdy`, viewports and texture coordinates mean what the shaders expect; only
//! [`present`] turns the finished picture.

pub(crate) mod frame;
pub(crate) mod present;
pub(crate) mod program;
mod scene;

use std::collections::HashMap;

use wgpu::util::DeviceExt as _;

use crate::glsl::ATTRIBUTES;
use frame::Frame;
use program::{Compiled, Program};

/// The colours of every target: 8 bits a channel, as they are, like OpenGL's default window.
pub(crate) const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub(crate) const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// The window, as a target.
pub(crate) const WINDOW: u32 = 0;
/// raylib's default texture, a white texel, drawn where a shape has no texture.
pub(crate) const WHITE: u32 = 1;
/// What OpenGL reads where no texture is bound.
pub(crate) const UNBOUND: u32 = 2;
/// Bytes a texel.
const TEXEL: u32 = 4;
/// Texture bytes waiting to be sent before they are sent on their own: loading an HD pack would
/// else hold it whole in staging memory.
const UPLOAD_LIMIT: usize = 64 << 20;

/// How a texture is read (raylib's defaults: repeated, nearest).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Sampling {
    pub(crate) mag_linear: bool,
    pub(crate) min_linear: bool,
    /// Between mipmaps: none read, the nearest one, or two blended.
    pub(crate) mipmaps: Mipmaps,
    pub(crate) anisotropy: u16,
    pub(crate) wrap: [wgpu::AddressMode; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Mipmaps {
    Unread,
    Nearest,
    Linear,
}

impl Default for Sampling {
    fn default() -> Self {
        Self {
            mag_linear: false,
            min_linear: false,
            mipmaps: Mipmaps::Unread,
            anisotropy: 1,
            wrap: [wgpu::AddressMode::Repeat; 2],
        }
    }
}

pub(crate) struct Texture {
    texels: wgpu::Texture,
    pub(crate) view: wgpu::TextureView,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) sampling: Sampling,
    /// A render texture's depth, made at its first use.
    pub(crate) depth: Option<wgpu::TextureView>,
    /// Counts what makes its bind groups stale.
    pub(crate) revision: u32,
    /// The last frame a draw read it in.
    pub(crate) read_in: u64,
}

/// One vertex attribute of a mesh.
#[derive(Debug)]
pub(crate) enum Stream {
    /// The mesh has none: every vertex takes OpenGL's default.
    Missing,
    Static(wgpu::Buffer),
    /// Written since the upload: kept here, and copied into each frame it is drawn in.
    Written {
        data: Vec<u8>,
        frame: u64,
        offset: u32,
    },
}

impl Stream {
    /// Replaces it whole.
    fn write(&mut self, bytes: &[u8]) {
        match self {
            Self::Written { data, frame, .. } if data.len() == bytes.len() => {
                data.copy_from_slice(bytes);
                *frame = 0;
            }
            _ => {
                *self = Self::Written {
                    data: bytes.to_vec(),
                    frame: 0,
                    offset: 0,
                };
            }
        }
    }

    /// Where it lies in the frame's vertices if it was written, copied there at its first use
    /// in frame `serial`.
    pub(crate) fn place(&mut self, serial: u64, vertices: &mut Vec<u8>) -> Option<u32> {
        let Self::Written {
            data,
            frame,
            offset,
        } = self
        else {
            return None;
        };
        if *frame != serial {
            *frame = serial;
            *offset = vertices.len() as u32;
            vertices.extend_from_slice(data);
        }
        Some(*offset)
    }
}

/// The texture coordinates' index in [`ATTRIBUTES`].
pub(crate) const UVS: usize = 1;

pub(crate) struct Mesh {
    pub(crate) streams: [Stream; ATTRIBUTES.len()],
    /// 16-bit indices, and how many; none: the vertices in order.
    pub(crate) indices: Option<(Stream, u32)>,
    /// The texture coordinates as uploaded, for writes to a part of them.
    uvs: Vec<u8>,
    pub(crate) vertices: u32,
}

/// The vertices of a mesh to upload: one slice per attribute, empty if it has none.
pub(crate) struct MeshData<'a> {
    pub(crate) streams: [&'a [u8]; ATTRIBUTES.len()],
    pub(crate) indices: &'a [u16],
    pub(crate) vertices: u32,
}

/// Unloaded while a recorded draw may still use it.
enum Dead {
    Texture(u32),
    Mesh(u32),
    Program(u32),
    Buffer(u32),
    Scene(u32),
}

pub(crate) struct Gpu {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) adapter: wgpu::AdapterInfo,
    /// The window's samples a pixel.
    pub(crate) samples: u32,
    pub(crate) textures: Vec<Option<Texture>>,
    pub(crate) meshes: Vec<Option<Mesh>>,
    pub(crate) programs: Vec<Option<Program>>,
    pub(crate) compiled: Vec<Compiled>,
    pub(crate) buffers: Vec<Option<wgpu::Buffer>>,
    /// What rays are traced through; the first, made when needed, is empty.
    scenes: Vec<Option<wgpu::Tlas>>,
    samplers: HashMap<Sampling, wgpu::Sampler>,
    halving: Option<Halving>,
    pub(crate) window: present::WindowTargets,
    pub(crate) frame: Frame,
    /// Counts the submits, from 1.
    pub(crate) serial: u64,
    dead: Vec<Dead>,
    waiting_bytes: usize,
    /// What a missing attribute reads, by attribute ([`DEFAULTS`]).
    pub(crate) defaults: wgpu::Buffer,
    /// Features the adapter may lack.
    pub(crate) wireframe: bool,
    /// The card traces the rays ([`crate::rays`]).
    pub(crate) hardware_rays: bool,
}

/// The default of each attribute: texture coordinate (0, 0), normal (0, 0, 1), colour white;
/// `(bytes into the buffer, bytes)`.
pub(crate) const DEFAULTS: [(u64, u64); ATTRIBUTES.len()] =
    [(0, 12), (0, 8), (12, 12), (24, 4), (0, 8)];

impl Gpu {
    /// Opens `adapter`; `samples` a pixel of the window, `size` its pixels.
    pub(crate) fn new(
        adapter: &wgpu::Adapter,
        samples: u32,
        size: (u32, u32),
    ) -> Result<Self, wgpu::RequestDeviceError> {
        let mut wanted = wgpu::Features::POLYGON_MODE_LINE;
        if crate::rays::wanted() {
            wanted |= wgpu::Features::EXPERIMENTAL_RAY_QUERY;
        }
        let features = adapter.features() & wanted;
        let hardware_rays = features.contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY);
        if crate::rays::wanted() {
            let has = if hardware_rays {
                "on"
            } else {
                "not on this card"
            };
            log::info!("hardware ray tracing: {has}");
        }
        let experimental_features = if hardware_rays {
            // SAFETY: the player asked for it knowing wgpu calls it experimental
            // (`[render] hardware_rays`); the shaders ask one kind of query, of scenes built
            // before.
            #[allow(unsafe_code)]
            unsafe {
                wgpu::ExperimentalFeatures::enabled()
            }
        } else {
            wgpu::ExperimentalFeatures::disabled()
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("open-pod"),
                required_features: features,
                // The adapter's own: HD atlases and the track's BVH are large.
                required_limits: adapter.limits(),
                experimental_features,
                ..Default::default()
            }))?;
        // A mistake of ours in one draw is a missing draw and a line in the log, not a crash.
        device.on_uncaptured_error(std::sync::Arc::new(|error| {
            log::error!("wgpu: {error}");
            debug_assert!(false, "wgpu: {error}");
        }));
        let mut defaults = Vec::new();
        defaults.extend_from_slice(bytemuck::cast_slice(&[0.0_f32; 3]));
        defaults.extend_from_slice(bytemuck::cast_slice(&[0.0_f32, 0.0, 1.0]));
        defaults.extend_from_slice(&[255; 4]);
        let defaults = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("default attributes"),
            contents: &defaults,
            usage: wgpu::BufferUsages::VERTEX,
        });
        let window = present::WindowTargets::new(&device, samples, size);
        let frame = Frame::new(&device);
        let mut gpu = Self {
            adapter: adapter.get_info(),
            samples,
            textures: vec![None],
            meshes: vec![None],
            programs: vec![None],
            compiled: Vec::new(),
            buffers: vec![None],
            scenes: vec![None],
            samplers: HashMap::new(),
            halving: None,
            window,
            frame,
            serial: 1,
            dead: Vec::new(),
            waiting_bytes: 0,
            defaults,
            wireframe: features.contains(wgpu::Features::POLYGON_MODE_LINE),
            hardware_rays,
            device,
            queue,
        };
        let white = gpu.load_texture((1, 1), Some(&[255; 4]));
        let unbound = gpu.load_texture((1, 1), Some(&[0, 0, 0, 255]));
        debug_assert_eq!((white, unbound), (WHITE, UNBOUND));
        Ok(gpu)
    }

    /// The adapter of wgpu that draws nothing but checks every call: for tests.
    pub(crate) fn checking() -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::NOOP,
            backend_options: wgpu::BackendOptions {
                noop: wgpu::NoopBackendOptions {
                    enable: true,
                    ..Default::default()
                },
                ..Default::default()
            },
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .expect("the noop adapter");
        Self::new(&adapter, 4, (64, 48)).expect("the noop device")
    }

    /// A texture of `width × height` texels, RGBA, from its first row; without `pixels`, all 0.
    pub(crate) fn load_texture(&mut self, size: (u32, u32), pixels: Option<&[u8]>) -> u32 {
        let texture = self.make_texture(
            size,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
        );
        self.textures.push(Some(texture));
        let id = self.textures.len() as u32 - 1;
        if let Some(pixels) = pixels {
            self.write_texture(id, pixels);
        }
        id
    }

    /// A texture to draw into.
    pub(crate) fn load_render_texture(&mut self, size: (u32, u32)) -> u32 {
        let texture = self.make_texture(
            size,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        self.textures.push(Some(texture));
        self.textures.len() as u32 - 1
    }

    /// The largest side of a texture.
    pub(crate) fn largest_texture(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    fn make_texture(
        &self,
        (width, height): (u32, u32),
        levels: u32,
        usage: wgpu::TextureUsages,
    ) -> Texture {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent(width, height),
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format: COLOR,
            usage,
            view_formats: &[],
        });
        Texture {
            view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            texels: texture,
            width,
            height,
            sampling: Sampling::default(),
            depth: None,
            revision: 0,
            read_in: 0,
        }
    }

    pub(crate) fn texture(&self, id: u32) -> Option<&Texture> {
        self.textures.get(id as usize)?.as_ref()
    }

    pub(crate) fn texture_mut(&mut self, id: u32) -> Option<&mut Texture> {
        self.textures.get_mut(id as usize)?.as_mut()
    }

    /// Replaces the texels of the largest level; `pixels` holds them all.
    pub(crate) fn write_texture(&mut self, id: u32, pixels: &[u8]) {
        let serial = self.serial;
        if self.texture(id).is_some_and(|t| t.read_in == serial) {
            self.submit();
        }
        let Some(texture) = self.texture(id) else {
            return;
        };
        self.queue.write_texture(
            texture.texels.as_image_copy(),
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(TEXEL * texture.width),
                rows_per_image: None,
            },
            extent(texture.width, texture.height),
        );
        self.waiting_bytes += pixels.len();
        if self.waiting_bytes > UPLOAD_LIMIT {
            self.queue.submit([]);
            let _ = self.device.poll(wgpu::PollType::Poll);
            self.waiting_bytes = 0;
        }
    }

    pub(crate) fn set_sampling(&mut self, id: u32, set: impl FnOnce(&mut Sampling)) {
        if let Some(texture) = self.texture_mut(id) {
            let before = texture.sampling;
            set(&mut texture.sampling);
            texture.revision += u32::from(texture.sampling != before);
        }
    }

    /// Fills the smaller levels from the largest, each texel the mean of the four above it, as
    /// `glGenerateMipmap`; returns how many levels there are.
    pub(crate) fn generate_mipmaps(&mut self, id: u32) -> u32 {
        let Some(old) = self.texture(id) else {
            return 1;
        };
        let (width, height) = (old.width, old.height);
        let levels = width.max(height).max(1).ilog2() + 1;
        if levels == 1 {
            return 1;
        }
        let full = self.make_texture(
            (width, height),
            levels,
            wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let halving = (self.halving).get_or_insert_with(|| Halving::new(&self.device));
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let old = self.textures[id as usize].as_mut().expect("read above");
        encoder.copy_texture_to_texture(
            old.texels.as_image_copy(),
            full.texels.as_image_copy(),
            extent(width, height),
        );
        halving.run(&self.device, &mut encoder, &full.texels, levels);
        self.queue.submit([encoder.finish()]);
        self.waiting_bytes = 0;
        // What a recorded draw reads is the old texture, which its bind group keeps.
        *old = Texture {
            sampling: old.sampling,
            revision: old.revision + 1,
            read_in: old.read_in,
            ..full
        };
        levels
    }

    /// The sampler for a texture read as `sampling`.
    pub(crate) fn sampler(&mut self, sampling: Sampling) -> wgpu::Sampler {
        let make = || {
            let filter = |linear| {
                if linear {
                    wgpu::FilterMode::Linear
                } else {
                    wgpu::FilterMode::Nearest
                }
            };
            let smooth =
                sampling.mag_linear && sampling.min_linear && sampling.mipmaps == Mipmaps::Linear;
            self.device.create_sampler(&wgpu::SamplerDescriptor {
                label: None,
                address_mode_u: sampling.wrap[0],
                address_mode_v: sampling.wrap[1],
                mag_filter: filter(sampling.mag_linear),
                min_filter: filter(sampling.min_linear),
                mipmap_filter: match sampling.mipmaps {
                    Mipmaps::Linear => wgpu::MipmapFilterMode::Linear,
                    Mipmaps::Unread | Mipmaps::Nearest => wgpu::MipmapFilterMode::Nearest,
                },
                // Vulkan's own advice for OpenGL's filters that read no mipmap: still telling
                // magnified from reduced.
                lod_max_clamp: if sampling.mipmaps == Mipmaps::Unread {
                    0.25
                } else {
                    32.0
                },
                // Only over filters all linear, as WebGPU has it.
                anisotropy_clamp: if smooth { sampling.anisotropy } else { 1 },
                ..Default::default()
            })
        };
        self.samplers.entry(sampling).or_insert_with(make).clone()
    }

    pub(crate) fn load_mesh(&mut self, data: &MeshData<'_>) -> u32 {
        let device = &self.device;
        let buffer = |contents: &[u8], usage| {
            // Written whole: its size a multiple of 4, as copies want.
            let mut padded = contents.to_vec();
            padded.resize(contents.len().next_multiple_of(4), 0);
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: &padded,
                usage,
            })
        };
        let streams = data.streams.map(|bytes| {
            if bytes.is_empty() {
                Stream::Missing
            } else {
                Stream::Static(buffer(bytes, wgpu::BufferUsages::VERTEX))
            }
        });
        let indices = (!data.indices.is_empty()).then(|| {
            let bytes = bytemuck::cast_slice(data.indices);
            (
                Stream::Static(buffer(bytes, wgpu::BufferUsages::INDEX)),
                data.indices.len() as u32,
            )
        });
        self.meshes.push(Some(Mesh {
            streams,
            indices,
            vertices: data.vertices,
            uvs: data.streams[UVS].to_vec(),
        }));
        self.meshes.len() as u32 - 1
    }

    /// Replaces an attribute of a mesh: whole, or the texture coordinates from byte `from` on.
    pub(crate) fn write_mesh(&mut self, id: u32, attribute: usize, bytes: &[u8], from: usize) {
        let Some(mesh) = self.meshes.get_mut(id as usize).and_then(Option::as_mut) else {
            return;
        };
        if attribute == UVS {
            if let Some(part) = mesh.uvs.get_mut(from..from + bytes.len()) {
                part.copy_from_slice(bytes);
                mesh.streams[UVS].write(&mesh.uvs);
            }
        } else {
            mesh.streams[attribute].write(bytes);
        }
    }

    /// Replaces the indices of a mesh, by as many or fewer.
    pub(crate) fn write_indices(&mut self, id: u32, bytes: &[u8]) {
        let mesh = self.meshes.get_mut(id as usize).and_then(Option::as_mut);
        if let Some((stream, count)) = mesh.and_then(|mesh| mesh.indices.as_mut()) {
            *count = (bytes.len() / size_of::<u16>()) as u32;
            let mut padded = bytes.to_vec();
            padded.resize(bytes.len().next_multiple_of(4), 0);
            stream.write(&padded);
        }
    }

    /// A storage buffer holding `bytes`, for shaders to read.
    pub(crate) fn load_buffer(&mut self, bytes: &[u8]) -> u32 {
        let limits = self.device.limits();
        if bytes.len() as u64
            > limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size)
        {
            log::warn!("a storage buffer of {} bytes is too large", bytes.len());
            return 0;
        }
        let buffer = (self.device).create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("storage"),
            contents: bytes,
            usage: wgpu::BufferUsages::STORAGE,
        });
        self.buffers.push(Some(buffer));
        self.buffers.len() as u32 - 1
    }

    pub(crate) fn unload_buffer(&mut self, id: u32) {
        if id != 0 {
            self.dead.push(Dead::Buffer(id));
        }
    }

    pub(crate) fn unload_texture(&mut self, id: u32) {
        if id > UNBOUND {
            self.dead.push(Dead::Texture(id));
        }
    }

    pub(crate) fn unload_mesh(&mut self, id: u32) {
        self.dead.push(Dead::Mesh(id));
    }

    pub(crate) fn unload_program(&mut self, id: u32) {
        self.dead.push(Dead::Program(id));
    }

    /// Drops what was unloaded: the draws recorded with it are on their way.
    pub(crate) fn bury(&mut self) {
        for dead in self.dead.drain(..) {
            match dead {
                Dead::Texture(id) => {
                    self.textures[id as usize] = None;
                    self.frame.forget_texture(id);
                }
                Dead::Mesh(id) => self.meshes[id as usize] = None,
                Dead::Program(id) => self.programs[id as usize] = None,
                Dead::Buffer(id) => {
                    self.buffers[id as usize] = None;
                    self.frame.forget_buffer(id);
                }
                Dead::Scene(id) => {
                    self.scenes[id as usize] = None;
                    self.frame.forget_buffer(id);
                }
            }
        }
        self.waiting_bytes = 0;
    }
}

pub(crate) fn extent(width: u32, height: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

/// Draws a texture level into the next, half its size.
struct Halving {
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
}

impl Halving {
    fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::include_wgsl!("halve.wgsl"));
        let pipeline = full_target_pipeline(device, "mipmaps", &module, COLOR);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self { pipeline, sampler }
    }

    fn run(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
        levels: u32,
    ) {
        let view = |level| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        for level in 1..levels {
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view(level - 1)),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            draw_full_target(encoder, &view(level), &self.pipeline, &group);
        }
    }
}

/// A pipeline of one triangle over a whole target of `format`, without depth.
pub(crate) fn full_target_pipeline(
    device: &wgpu::Device,
    label: &str,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: None,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Covers `target` with `pipeline`'s triangle.
pub(crate) fn draw_full_target(
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    group: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..1);
}
