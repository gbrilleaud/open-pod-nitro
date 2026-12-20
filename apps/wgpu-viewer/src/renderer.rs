// SPDX-License-Identifier: GPL-3.0-or-later
//! The wgpu side: uploads a [`SceneData`] and draws it from a [`FlyCamera`].
//!
//! One vertex and one index buffer for the whole track (32-bit indices: no splitting into
//! 65 535-vertex pieces as raylib needs), one draw per atlas, the sky first on a full-screen
//! triangle. Depth is reversed (1 near, 0 at infinity) for precision over a whole track.

use std::sync::Arc;

use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
use glam::camera::rh::proj;
use glam::camera::rh::view::look_to_mat4;
use glam::{Vec3, Vec4};
use open_pod_mesh::{FlyCamera, RgbaImage};
use wgpu::util::DeviceExt;
use winit::window::Window;

use crate::scene::{AtlasData, Sampling, SceneData, SkyData};

/// Multisampling, as the raylib viewer (`msaa_4x`).
const SAMPLES: u32 = 4;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Nearest the camera draws.
const NEAR: f32 = 0.1;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    color: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    sky_inv: [[f32; 4]; 4],
    eye: [f32; 4],
    sun: [f32; 4],
    params: [f32; 4],
}

/// The draws of one atlas: a range of the index buffer.
struct Draw {
    atlas: usize,
    indices: std::ops::Range<u32>,
}

/// What changes the look, from the keyboard.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Look {
    /// Share of the shading by the normal, over the game's baked light (key L).
    pub(crate) shading: f32,
    pub(crate) sky: bool,
}

/// The window's GPU state and the uploaded scene.
pub(crate) struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    targets: Targets,
    track_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    globals_group: wgpu::BindGroup,
    atlas_groups: Vec<wgpu::BindGroup>,
    sky_group: Option<(wgpu::BindGroup, f32, f32)>,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    draws: Vec<Draw>,
    clear: wgpu::Color,
    glide: bool,
    /// The adapter's name and backend, for the log and the report.
    pub(crate) adapter: String,
    pub(crate) triangles: usize,
}

/// The multisampled colour and the depth target, sized to the window.
struct Targets {
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
}

impl Targets {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat, width: u32, height: u32) -> Self {
        let make = |format, label| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: width.max(1),
                        height: height.max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: SAMPLES,
                    dimension: wgpu::TextureDimension::D2,
                    texture_binding_view_dimension: None,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        Self {
            color: make(format, "msaa colour"),
            depth: make(DEPTH_FORMAT, "depth"),
        }
    }
}

impl Renderer {
    /// Opens the GPU for `window` and uploads `scene`. `vsync` off presents as fast as
    /// possible (for measuring).
    // The whole set-up in order (instance, device, surface, pipelines, uploads), read top down.
    #[allow(clippy::too_many_lines)]
    pub(crate) async fn new(window: Arc<Window>, scene: &SceneData, vsync: bool) -> Result<Self> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let size = window.inner_size();
        let surface = instance
            .create_surface(window)
            .context("no surface for the window")?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .context("no GPU adapter")?;
        let info = adapter.get_info();
        let adapter_name = format!("{} ({:?})", info.name, info.backend);
        log::info!("GPU: {adapter_name}");
        // The adapter's own limits: HD atlases want large textures and many layers. In the
        // browser, WebGPU's (or WebGL2's) defaults.
        let required_limits = if cfg!(target_arch = "wasm32") {
            wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())
        } else {
            adapter.limits()
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("open-pod-wgpu"),
                required_limits,
                ..Default::default()
            })
            .await
            .context("no GPU device")?;

        let caps = surface.get_capabilities(&adapter);
        // A plain (not sRGB) format: the game's colours are written as they are, as raylib does.
        let format = (caps.formats.iter().copied())
            .find(|f| f.remove_srgb_suffix() == *f)
            .unwrap_or(caps.formats[0]);
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .context("surface not supported by the adapter")?;
        config.format = format;
        config.present_mode = if vsync {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        surface.configure(&device, &config);

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let Layouts {
            globals: globals_layout,
            atlas: atlas_layout,
            sky: sky_layout,
        } = Layouts::new(&device);
        let globals_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });

        let track_pipeline = track_pipeline(
            &device,
            format,
            &[Some(&globals_layout), Some(&atlas_layout)],
        );
        let sky_pipeline =
            sky_pipeline(&device, format, &[Some(&globals_layout), Some(&sky_layout)]);

        let atlas_groups = (scene.atlases.iter())
            .map(|atlas| upload_atlas(&device, &queue, &atlas_layout, atlas))
            .collect::<Result<Vec<_>>>()?;
        let sky_group = (scene.sky.as_ref()).map(|sky| {
            (
                upload_sky(&device, &queue, &sky_layout, sky),
                sky.yaw,
                sky.brightness,
            )
        });

        let (vertices, indices, draws) = merge(scene);
        let triangles = indices.len() / 3;
        log::info!(
            "uploaded {} vertices, {triangles} triangles, {} atlases in {} draws",
            vertices.len(),
            atlas_groups.len(),
            draws.len()
        );
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let [r, g, b, _] = scene.clear.map(|c| f64::from(c) / 255.0);
        let targets = Targets::new(&device, format, config.width, config.height);
        Ok(Self {
            surface,
            device,
            queue,
            config,
            targets,
            track_pipeline,
            sky_pipeline,
            globals,
            globals_group,
            atlas_groups,
            sky_group,
            vertices,
            indices,
            draws,
            clear: wgpu::Color { r, g, b, a: 1.0 },
            glide: scene.glide,
            adapter: adapter_name,
            triangles,
        })
    }

    /// Follows the window's size.
    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.targets = Targets::new(&self.device, self.config.format, width, height);
    }

    fn write_globals(&self, camera: &FlyCamera, look: Look) {
        let aspect = self.config.width as f32 / self.config.height.max(1) as f32;
        let projection =
            proj::directx::perspective_infinite_reverse(camera.fovy.to_radians(), aspect, NEAR);
        let view = look_to_mat4(camera.position, camera.forward(), Vec3::Y);
        let rotation = look_to_mat4(Vec3::ZERO, camera.forward(), Vec3::Y);
        let (yaw, brightness) = self
            .sky_group
            .as_ref()
            .map_or((0.0, 1.0), |(_, y, b)| (*y, *b));
        let globals = Globals {
            view_proj: (projection * view).to_cols_array_2d(),
            sky_inv: (projection * rotation).inverse().to_cols_array_2d(),
            eye: camera.position.extend(1.0).to_array(),
            sun: Vec3::new(0.3, 0.8, 0.4).normalize().extend(0.0).to_array(),
            params: Vec4::new(
                if self.glide { 1.0 } else { 0.0 },
                look.shading,
                yaw,
                brightness,
            )
            .to_array(),
        };
        self.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
    }

    /// Records the scene into `target` (the surface or a screenshot's texture).
    fn encode(&self, target: &wgpu::TextureView, look: Look) -> wgpu::CommandBuffer {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.color,
                    depth_slice: None,
                    resolve_target: Some(target),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.clear),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.globals_group, &[]);
            if let (true, Some((group, _, _))) = (look.sky, &self.sky_group) {
                pass.set_pipeline(&self.sky_pipeline);
                pass.set_bind_group(1, group, &[]);
                pass.draw(0..3, 0..1);
            }
            pass.set_pipeline(&self.track_pipeline);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
            for draw in &self.draws {
                pass.set_bind_group(1, &self.atlas_groups[draw.atlas], &[]);
                pass.draw_indexed(draw.indices.clone(), 0, 0..1);
            }
        }
        encoder.finish()
    }

    /// Draws a frame to the window.
    pub(crate) fn render(&mut self, camera: &FlyCamera, look: Look) {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            other => {
                log::debug!("frame skipped: {other:?}");
                return;
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.write_globals(camera, look);
        let commands = self.encode(&view, look);
        self.queue.submit([commands]);
        self.queue.present(frame);
    }

    /// Draws a frame into a picture of the window's size (`--screenshot`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn capture(&self, camera: &FlyCamera, look: Look) -> Result<RgbaImage> {
        let (width, height) = (self.config.width, self.config.height);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("screenshot"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.write_globals(camera, look);
        let draw = self.encode(&view, look);
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("screenshot read-back"),
            size: u64::from(row * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        self.queue.submit([draw, encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .context("screenshot read-back")?;
        let bytes = (buffer.slice(..).get_mapped_range()).context("screenshot read-back")?;
        let bgra = matches!(
            self.config.format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        let mut image = RgbaImage::filled(width as usize, height as usize, [0, 0, 0, 255]);
        for y in 0..height as usize {
            let line = &bytes[y * row as usize..][..width as usize * 4];
            for (px, src) in image.row_mut(y).iter_mut().zip(line.as_chunks::<4>().0) {
                *px = if bgra {
                    [src[2], src[1], src[0], 255]
                } else {
                    [src[0], src[1], src[2], 255]
                };
            }
        }
        Ok(image)
    }
}

/// The bind group layouts: the globals, an atlas (pages, sampler, size), the sky's picture.
struct Layouts {
    globals: wgpu::BindGroupLayout,
    atlas: wgpu::BindGroupLayout,
    sky: wgpu::BindGroupLayout,
}

impl Layouts {
    fn new(device: &wgpu::Device) -> Self {
        let uniform = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let texture_entry = |binding, dimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: dimension,
                multisampled: false,
            },
            count: None,
        };
        let sampler_entry = wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        Self {
            globals: layout(
                "globals",
                &[uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT)],
            ),
            atlas: layout(
                "atlas",
                &[
                    texture_entry(0, wgpu::TextureViewDimension::D2Array),
                    sampler_entry,
                    uniform(2, wgpu::ShaderStages::FRAGMENT),
                ],
            ),
            sky: layout(
                "sky",
                &[
                    texture_entry(0, wgpu::TextureViewDimension::D2),
                    sampler_entry,
                ],
            ),
        }
    }
}

fn track_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    groups: &[Option<&wgpu::BindGroupLayout>],
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::include_wgsl!("track.wgsl"));
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("track"),
        bind_group_layouts: groups,
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("track"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Unorm8x4
                ],
            })],
        },
        // Counter-clockwise front faces, back faces culled: raylib's default.
        primitive: wgpu::PrimitiveState {
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: SAMPLES,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn sky_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    groups: &[Option<&wgpu::BindGroupLayout>],
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::include_wgsl!("sky.wgsl"));
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("sky"),
        bind_group_layouts: groups,
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sky"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: SAMPLES,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The layers of a stacked atlas: one per page (as tall as the atlas is wide), the last one
/// padded with white (the atlas's white strip ends it).
pub(crate) fn atlas_layers(image: &RgbaImage) -> Vec<RgbaImage> {
    let size = image.width();
    let count = image.height().div_ceil(size);
    (0..count)
        .map(|layer| {
            let mut page = RgbaImage::filled(size, size, [255, 255, 255, 255]);
            for y in 0..size {
                let from = layer * size + y;
                if from < image.height() {
                    for (x, px) in page.row_mut(y).iter_mut().enumerate() {
                        *px = image.get(x, from);
                    }
                }
            }
            page
        })
        .collect()
}

/// Halves a picture, each texel the mean of four (odd sizes keep their last row or column).
fn half(image: &RgbaImage) -> RgbaImage {
    let (w, h) = ((image.width() / 2).max(1), (image.height() / 2).max(1));
    let mut out = RgbaImage::filled(w, h, [0; 4]);
    for y in 0..h {
        for (x, px) in out.row_mut(y).iter_mut().enumerate() {
            let at = |dx: usize, dy: usize| {
                image.get(
                    (2 * x + dx).min(image.width() - 1),
                    (2 * y + dy).min(image.height() - 1),
                )
            };
            let four = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
            *px = std::array::from_fn(|c| {
                (four.iter().map(|t| u32::from(t[c])).sum::<u32>() / 4) as u8
            });
        }
    }
    out
}

/// A picture and its mipmaps, down to 1 × 1 (or the picture alone).
fn mip_chain(image: RgbaImage, mipmaps: bool) -> Vec<RgbaImage> {
    let mut chain = vec![image];
    if !mipmaps {
        return chain;
    }
    while let Some(last) = chain.last().filter(|l| l.width() > 1 || l.height() > 1) {
        let next = half(last);
        chain.push(next);
    }
    chain
}

fn sampler(device: &wgpu::Device, sampling: Sampling, wrap: wgpu::AddressMode) -> wgpu::Sampler {
    let (filter, mipmap, anisotropy) = match sampling {
        Sampling::Nearest => (
            wgpu::FilterMode::Nearest,
            wgpu::MipmapFilterMode::Nearest,
            1,
        ),
        Sampling::Bilinear => (wgpu::FilterMode::Linear, wgpu::MipmapFilterMode::Nearest, 1),
        Sampling::Anisotropic => (wgpu::FilterMode::Linear, wgpu::MipmapFilterMode::Linear, 8),
    };
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: None,
        address_mode_u: wrap,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: filter,
        min_filter: filter,
        mipmap_filter: mipmap,
        anisotropy_clamp: anisotropy,
        ..Default::default()
    })
}

/// Uploads layers (each with its mipmaps) as one texture.
fn upload_layers(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layers: &[Vec<RgbaImage>],
    label: &str,
) -> wgpu::Texture {
    let (width, height) = (layers[0][0].width() as u32, layers[0][0].height() as u32);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: layers.len() as u32,
        },
        mip_level_count: layers[0].len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        texture_binding_view_dimension: None,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer, chain) in layers.iter().enumerate() {
        for (level, image) in chain.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                image.as_bytes(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(image.width() as u32 * 4),
                    rows_per_image: Some(image.height() as u32),
                },
                wgpu::Extent3d {
                    width: image.width() as u32,
                    height: image.height() as u32,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
    texture
}

fn upload_atlas(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    atlas: &AtlasData,
) -> Result<wgpu::BindGroup> {
    let mipmaps = atlas.sampling == Sampling::Anisotropic;
    let layers: Vec<_> = (atlas_layers(&atlas.image).into_iter())
        .map(|page| mip_chain(page, mipmaps))
        .collect();
    let limits = device.limits();
    anyhow::ensure!(
        layers.len() as u32 <= limits.max_texture_array_layers
            && atlas.image.width() as u32 <= limits.max_texture_dimension_2d,
        "atlas of {} pages of {} texels: over the GPU's limits",
        layers.len(),
        atlas.image.width()
    );
    let texture = upload_layers(device, queue, &layers, "atlas");
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let size = [
        atlas.image.width() as f32,
        atlas.image.height() as f32,
        0.0,
        0.0,
    ];
    let info = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("atlas size"),
        contents: bytemuck::cast_slice(&size),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    Ok(device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("atlas"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler(
                    device,
                    atlas.sampling,
                    wgpu::AddressMode::ClampToEdge,
                )),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: info.as_entire_binding(),
            },
        ],
    }))
}

fn upload_sky(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sky: &SkyData,
) -> wgpu::BindGroup {
    let max = device.limits().max_texture_dimension_2d as usize;
    let mut image = sky.image.clone();
    while image.width() > max {
        image = half(&image);
    }
    let texture = upload_layers(device, queue, &[mip_chain(image, true)], "sky");
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sky"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler(
                    device,
                    Sampling::Anisotropic,
                    wgpu::AddressMode::Repeat,
                )),
            },
        ],
    })
}

/// All meshes in one vertex and one index buffer, grouped by atlas: a draw per atlas.
fn merge(scene: &SceneData) -> (Vec<Vertex>, Vec<u32>, Vec<Draw>) {
    let mut order: Vec<_> = (0..scene.meshes.len()).collect();
    order.sort_by_key(|&m| scene.meshes[m].atlas);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut draws: Vec<Draw> = Vec::new();
    for m in order {
        let data = &scene.meshes[m];
        let mesh = &data.mesh;
        let base = vertices.len() as u32;
        vertices.extend((0..mesh.vertex_count()).map(|v| Vertex {
            position: mesh.positions[v].to_array(),
            normal: mesh.normals.get(v).map_or([0.0, 1.0, 0.0], Vec3::to_array),
            uv: mesh.uvs[v].to_array(),
            color: mesh.colors[v],
        }));
        let start = indices.len() as u32;
        indices.extend(mesh.indices.iter().map(|&i| base + i));
        let end = indices.len() as u32;
        match draws.last_mut() {
            Some(last) if last.atlas == data.atlas => last.indices.end = end,
            _ => draws.push(Draw {
                atlas: data.atlas,
                indices: start..end,
            }),
        }
    }
    (vertices, indices, draws)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_layers_split_the_pages_and_pad_the_strip() {
        let mut atlas = RgbaImage::filled(4, 2 * 4 + 2, [255; 4]);
        for y in 0..4 {
            atlas.row_mut(y).fill([1, 2, 3, 255]);
        }
        let layers = atlas_layers(&atlas);
        assert_eq!(layers.len(), 3);
        assert_eq!(layers[0].get(3, 3), [1, 2, 3, 255]);
        assert_eq!(layers[1].get(0, 0), [255; 4]);
        assert_eq!(layers[2].get(0, 3), [255; 4]);
    }

    #[test]
    fn mip_chain_ends_at_one_texel_with_the_mean() {
        let mut image = RgbaImage::filled(4, 4, [0, 0, 0, 255]);
        image.row_mut(0).fill([200, 0, 0, 255]);
        let chain = mip_chain(image, true);
        assert_eq!(chain.len(), 3);
        assert_eq!(chain[2].get(0, 0), [50, 0, 0, 255]);
        assert_eq!(mip_chain(RgbaImage::filled(4, 4, [0; 4]), false).len(), 1);
    }
}
