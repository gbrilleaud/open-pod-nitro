// SPDX-License-Identifier: GPL-3.0-or-later
//! Shader programs: raylib's GLSL pairs compiled once, their pipelines per GL state.
//!
//! ```text
//! Program   what `LoadShaderFromMemory` gives: its uniforms' values, its extra textures
//!    └▶ Compiled   the modules and layouts, shared by programs of the same sources and kept
//!          └▶ pipeline per [`State`]   made at its first draw, kept
//! ```

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use super::frame::BatchVertex;
use super::{COLOR, DEPTH, Gpu};
use crate::glsl::{self, ATTRIBUTES};
use crate::rays::SCENE_BINDING;

/// The textures raylib binds from a material's maps, or a batch's texture for the first, by
/// map (albedo, metalness, normal).
pub(crate) const MAP_SAMPLERS: [&str; 3] = ["texture0", "texture1", "texture2"];

/// Blend factors and equation, as OpenGL numbers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Blend {
    pub(crate) source: i32,
    pub(crate) target: i32,
    pub(crate) equation: i32,
}

/// The vertices a pipeline reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Geometry {
    /// A buffer per attribute; which are missing, a bit each.
    Mesh { missing: u8 },
    /// [`BatchVertex`]es.
    Batch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Primitive {
    Triangles,
    Lines,
    /// Triangles, only their edges drawn.
    Wires,
}

/// The faces left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Cull {
    None,
    Back,
    Front,
}

/// The GL state a pipeline is made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct State {
    pub(crate) blend: Blend,
    pub(crate) cull: Cull,
    /// Nothing is written without the test either, as in OpenGL.
    pub(crate) depth_test: bool,
    pub(crate) depth_write: bool,
    pub(crate) geometry: Geometry,
    pub(crate) primitive: Primitive,
    /// Samples a pixel of the target.
    pub(crate) samples: u32,
}

pub(crate) struct Compiled {
    hash: u64,
    pub(crate) source: glsl::Program,
    vertex: wgpu::ShaderModule,
    fragment: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    pub(crate) uniforms: wgpu::BindGroupLayout,
    pub(crate) textures: Option<wgpu::BindGroupLayout>,
    pub(crate) buffers: Option<wgpu::BindGroupLayout>,
    /// By slot, the material map its sampler reads ([`MAP_SAMPLERS`]).
    pub(crate) maps: Vec<Option<usize>>,
    pipelines: HashMap<State, wgpu::RenderPipeline>,
}

pub(crate) struct Program {
    pub(crate) compiled: usize,
    /// The `Material` block.
    pub(crate) values: Vec<u8>,
    /// The frame whose uniforms hold `values`, and where; frame 0: none.
    pub(crate) sent: (u64, u32),
    /// By slot, the texture `SetShaderValueTexture` gave; 0: none.
    pub(crate) textures: Vec<u32>,
}

/// Where `get_shader_location` finds a name: `GL_*` uniform locations are the shim's to choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Location {
    /// Of the `Material` block, by index.
    Uniform(usize),
    /// A texture's slot.
    Sampler(usize),
}

impl Location {
    const SAMPLERS: i32 = 1 << 16;

    pub(crate) fn number(self) -> i32 {
        match self {
            Self::Uniform(k) => k as i32,
            Self::Sampler(k) => Self::SAMPLERS + k as i32,
        }
    }

    pub(crate) fn from_number(number: i32) -> Option<Self> {
        let number = usize::try_from(number).ok()?;
        Some(match number.checked_sub(Self::SAMPLERS as usize) {
            Some(slot) => Self::Sampler(slot),
            None => Self::Uniform(number),
        })
    }
}

impl Gpu {
    /// Compiles a shader pair; the same sources share their pipelines.
    pub(crate) fn load_program(&mut self, vertex: &str, fragment: &str) -> Result<u32, String> {
        let mut hasher = DefaultHasher::new();
        (vertex, fragment).hash(&mut hasher);
        let hash = hasher.finish();
        let known = self.compiled.iter().position(|c| c.hash == hash);
        let compiled = if let Some(known) = known {
            known
        } else {
            let source = match glsl::translate(vertex, fragment, self.hardware_rays) {
                Err(error) if self.hardware_rays => {
                    log::warn!("a shader without the card's ray tracing: {error}");
                    debug_assert!(false, "{error}");
                    glsl::translate(vertex, fragment, false)?
                }
                read => read?,
            };
            let compiled = Compiled::new(&self.device, hash, source);
            self.compiled.push(compiled);
            self.compiled.len() - 1
        };
        let source = &self.compiled[compiled].source;
        self.programs.push(Some(Program {
            compiled,
            values: vec![0; source.uniform_size],
            sent: (0, 0),
            textures: vec![0; source.samplers.len()],
        }));
        Ok(self.programs.len() as u32 - 1)
    }

    pub(crate) fn program(&self, id: u32) -> Option<&Program> {
        self.programs.get(id as usize)?.as_ref()
    }

    pub(crate) fn location(&self, id: u32, name: &str) -> Option<Location> {
        let source = &self.compiled[self.program(id)?.compiled].source;
        // An array goes by its first element too, as in OpenGL.
        let name = name.strip_suffix("[0]").unwrap_or(name);
        let uniform = source.uniforms.iter().position(|u| u.name == name);
        let sampler = || source.samplers.iter().position(|s| s == name);
        uniform
            .map(Location::Uniform)
            .or_else(|| sampler().map(Location::Sampler))
    }

    /// Writes elements of a uniform, `bytes` packed one after the other.
    pub(crate) fn set_uniform(&mut self, id: u32, location: usize, bytes: &[u8]) {
        let Some(program) = self.programs.get_mut(id as usize).and_then(Option::as_mut) else {
            return;
        };
        let source = &self.compiled[program.compiled].source;
        let Some(uniform) = source.uniforms.get(location) else {
            return;
        };
        for (k, element) in (bytes.chunks_exact(uniform.size))
            .take(uniform.count)
            .enumerate()
        {
            let at = uniform.offset + k * uniform.stride;
            let slot = &mut program.values[at..at + uniform.size];
            if slot != element {
                slot.copy_from_slice(element);
                program.sent = (0, 0);
            }
        }
    }

    /// The pipeline of a compiled program for `state`, made at its first use.
    pub(crate) fn pipeline(&mut self, compiled: usize, state: State) -> &wgpu::RenderPipeline {
        let compiled = &mut self.compiled[compiled];
        if !compiled.pipelines.contains_key(&state) {
            let pipeline = compiled.make_pipeline(&self.device, state);
            compiled.pipelines.insert(state, pipeline);
        }
        &compiled.pipelines[&state]
    }
}

impl Compiled {
    fn new(device: &wgpu::Device, hash: u64, source: glsl::Program) -> Self {
        let module = |module: &naga::Module| {
            // SAFETY: the shaders are the game's own, not a user's: they read their arrays and
            // buffers within bounds and their loops end, as on OpenGL, which checks neither.
            #[allow(unsafe_code)]
            unsafe {
                device.create_shader_module_trusted(
                    wgpu::ShaderModuleDescriptor {
                        label: None,
                        source: wgpu::ShaderSource::Naga(std::borrow::Cow::Owned(module.clone())),
                    },
                    wgpu::ShaderRuntimeChecks::unchecked(),
                )
            }
        };
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let group = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };

        let uniform = |binding, size: usize| {
            let ty = wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: std::num::NonZeroU64::new(size as u64),
            };
            entry(binding, both, ty)
        };
        let mut blocks = vec![uniform(0, size_of::<glsl::DrawUniforms>())];
        if source.uniform_size > 0 {
            blocks.push(uniform(1, source.uniform_size));
        }
        let uniforms = group("uniforms", &blocks);

        let pictures: Vec<_> = (0..source.samplers.len() as u32)
            .flat_map(|slot| {
                let texture = wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                };
                let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
                [
                    entry(2 * slot, both, texture),
                    entry(2 * slot + 1, both, sampler),
                ]
            })
            .collect();
        let textures = (!pictures.is_empty()).then(|| group("textures", &pictures));

        let mut storage: Vec<_> = (source.buffers.iter())
            .map(|&binding| {
                let ty = wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                };
                entry(binding, wgpu::ShaderStages::FRAGMENT, ty)
            })
            .collect();
        if source.hardware_rays {
            let ty = wgpu::BindingType::AccelerationStructure {
                vertex_return: false,
            };
            storage.push(entry(SCENE_BINDING, wgpu::ShaderStages::FRAGMENT, ty));
        }
        let buffers = (!storage.is_empty()).then(|| group("buffers", &storage));

        let mut groups = vec![Some(&uniforms), textures.as_ref(), buffers.as_ref()];
        while groups.last().is_some_and(Option::is_none) {
            groups.pop();
        }
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &groups,
            immediate_size: 0,
        });
        let maps = (source.samplers.iter())
            .map(|name| MAP_SAMPLERS.iter().position(|map| map == name))
            .collect();
        Self {
            hash,
            vertex: module(&source.vertex),
            fragment: module(&source.fragment),
            layout,
            uniforms,
            textures,
            buffers,
            maps,
            source,
            pipelines: HashMap::new(),
        }
    }

    /// The pipeline [`Gpu::pipeline`] made for `state`.
    pub(crate) fn pipelines_at(&self, state: State) -> &wgpu::RenderPipeline {
        &self.pipelines[&state]
    }

    fn make_pipeline(&self, device: &wgpu::Device, state: State) -> wgpu::RenderPipeline {
        use wgpu::VertexFormat::{Float32x2, Float32x3, Unorm8x4};
        const FORMATS: [wgpu::VertexFormat; ATTRIBUTES.len()] =
            [Float32x3, Float32x2, Float32x3, Unorm8x4, Float32x2];

        let attribute = |location: usize, offset| {
            [wgpu::VertexAttribute {
                format: FORMATS[location],
                offset,
                shader_location: location as u32,
            }]
        };
        // Alone in its buffer, as a mesh's, or among a batch vertex's.
        let own: [_; ATTRIBUTES.len()] = std::array::from_fn(|k| attribute(k, 0));
        let batch: Vec<_> = (self.source.attributes.iter())
            .filter_map(|&k| BatchVertex::offset(k).map(|offset| attribute(k, offset)[0]))
            .collect();
        let buffer = |array_stride, attributes| wgpu::VertexBufferLayout {
            array_stride,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes,
        };
        let buffers: Vec<_> = (0..ATTRIBUTES.len())
            .map(|k| {
                let read = self.source.attributes.contains(&k);
                match state.geometry {
                    Geometry::Mesh { missing } if read => {
                        let given = missing & (1 << k) == 0;
                        let stride = if given { FORMATS[k].size() } else { 0 };
                        Some(buffer(stride, &own[k][..]))
                    }
                    Geometry::Batch if k == 0 => {
                        Some(buffer(size_of::<BatchVertex>() as u64, &batch[..]))
                    }
                    Geometry::Batch if read && BatchVertex::offset(k).is_none() => {
                        Some(buffer(0, &own[k][..]))
                    }
                    _ => None,
                }
            })
            .collect();

        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &self.vertex,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &buffers,
            },
            primitive: wgpu::PrimitiveState {
                topology: match state.primitive {
                    Primitive::Lines => wgpu::PrimitiveTopology::LineList,
                    Primitive::Triangles | Primitive::Wires => {
                        wgpu::PrimitiveTopology::TriangleList
                    }
                },
                // Counter-clockwise in OpenGL's picture, which is upside down here.
                front_face: wgpu::FrontFace::Cw,
                cull_mode: match state.cull {
                    _ if state.primitive == Primitive::Lines => None,
                    Cull::None => None,
                    Cull::Back => Some(wgpu::Face::Back),
                    Cull::Front => Some(wgpu::Face::Front),
                },
                polygon_mode: match state.primitive {
                    Primitive::Wires => wgpu::PolygonMode::Line,
                    _ => wgpu::PolygonMode::Fill,
                },
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(state.depth_test && state.depth_write),
                depth_compare: Some(if state.depth_test {
                    wgpu::CompareFunction::LessEqual
                } else {
                    wgpu::CompareFunction::Always
                }),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: state.samples,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.fragment,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR,
                    blend: Some(state.blend.state()),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

impl Blend {
    fn state(self) -> wgpu::BlendState {
        let factor = |number| match number {
            0x0000 => wgpu::BlendFactor::Zero,
            0x0300 => wgpu::BlendFactor::Src,
            0x0301 => wgpu::BlendFactor::OneMinusSrc,
            0x0302 => wgpu::BlendFactor::SrcAlpha,
            0x0303 => wgpu::BlendFactor::OneMinusSrcAlpha,
            0x0304 => wgpu::BlendFactor::DstAlpha,
            0x0305 => wgpu::BlendFactor::OneMinusDstAlpha,
            0x0306 => wgpu::BlendFactor::Dst,
            0x0307 => wgpu::BlendFactor::OneMinusDst,
            _ => wgpu::BlendFactor::One,
        };
        let component = wgpu::BlendComponent {
            src_factor: factor(self.source),
            dst_factor: factor(self.target),
            operation: match self.equation {
                0x800A => wgpu::BlendOperation::Subtract,
                0x800B => wgpu::BlendOperation::ReverseSubtract,
                _ => wgpu::BlendOperation::Add,
            },
        };
        wgpu::BlendState {
            color: component,
            alpha: component,
        }
    }
}
