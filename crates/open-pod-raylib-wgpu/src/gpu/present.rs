// SPDX-License-Identifier: GPL-3.0-or-later
//! The window's targets, and its picture onto the screen or read back.

use super::{COLOR, DEPTH, Gpu, draw_full_target, extent, full_target_pipeline};

/// What the window's frame is drawn into, of the window's size.
pub(crate) struct WindowTargets {
    /// Several samples a pixel, if any.
    pub(crate) multisampled: Option<wgpu::TextureView>,
    /// The picture, a sample a pixel, its lowest row first.
    pub(crate) resolved: wgpu::TextureView,
    pub(crate) depth: wgpu::TextureView,
}

impl WindowTargets {
    pub(crate) fn new(device: &wgpu::Device, samples: u32, (width, height): (u32, u32)) -> Self {
        let make = |label, sample_count, format, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: extent(width.max(1), height.max(1)),
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    texture_binding_view_dimension: None,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let none = wgpu::TextureUsages::empty();
        let read = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC;
        Self {
            multisampled: (samples > 1).then(|| make("window, samples", samples, COLOR, none)),
            resolved: make("window", 1, COLOR, read),
            depth: make("window, depth", samples, DEPTH, none),
        }
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        let texture = self.resolved.texture();
        (texture.width(), texture.height())
    }
}

/// The window's surface.
pub(crate) struct Screen {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    modes: Vec<wgpu::PresentMode>,
    /// The surface no longer fits the window.
    stale: bool,
    turning: wgpu::RenderPipeline,
}

impl Screen {
    pub(crate) fn new(
        gpu: &Gpu,
        adapter: &wgpu::Adapter,
        surface: wgpu::Surface<'static>,
        (width, height): (u32, u32),
    ) -> Option<Self> {
        let mut config = surface.get_default_config(adapter, width.max(1), height.max(1))?;
        let offered = surface.get_capabilities(adapter);
        // Not an sRGB format: the game's colours go out as they are, as through OpenGL.
        config.format = (offered.formats.iter().copied())
            .find(|format| {
                format.remove_srgb_suffix() == *format
                    && matches!(
                        format,
                        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
                    )
            })
            .unwrap_or(config.format);
        config.usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let module = gpu
            .device
            .create_shader_module(wgpu::include_wgsl!("turn.wgsl"));
        let turning = full_target_pipeline(&gpu.device, "to the screen", &module, config.format);
        let mut screen = Self {
            surface,
            config,
            modes: offered.present_modes,
            stale: true,
            turning,
        };
        screen.set_vsync(true);
        Some(screen)
    }

    /// Shows each frame at a refresh, or as soon as it is drawn.
    pub(crate) fn set_vsync(&mut self, on: bool) {
        use wgpu::PresentMode::{Fifo, Immediate, Mailbox};
        let mode = if on {
            Fifo
        } else {
            ([Immediate, Mailbox].into_iter())
                .find(|mode| self.modes.contains(mode))
                .unwrap_or(Fifo)
        };
        if self.config.present_mode != mode {
            log::debug!("presenting: {mode:?}");
            self.config.present_mode = mode;
            self.stale = true;
        }
    }

    pub(crate) fn resize(&mut self, (width, height): (u32, u32)) {
        self.config.width = width.max(1);
        self.config.height = height.max(1);
        self.stale = true;
    }

    /// Puts the window's picture on the screen, once.
    pub(crate) fn show(&mut self, gpu: &Gpu) {
        for _ in 0..2 {
            if self.stale {
                self.surface.configure(&gpu.device, &self.config);
                self.stale = false;
            }
            let frame = match self.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(frame) => frame,
                wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                    self.stale = true;
                    frame
                }
                // Behind another window or minimised: nothing to show.
                wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => {
                    return;
                }
                _ => {
                    self.stale = true;
                    continue;
                }
            };
            let view = (frame.texture).create_view(&wgpu::TextureViewDescriptor::default());
            let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.turning.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&gpu.window.resolved),
                }],
            });
            let mut encoder = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            draw_full_target(&mut encoder, &view, &self.turning, &group);
            gpu.queue.submit([encoder.finish()]);
            gpu.queue.present(frame);
            return;
        }
    }
}

impl Gpu {
    /// Fits the window's targets to its size; what was drawn is lost.
    pub(crate) fn resize_window(&mut self, size: (u32, u32)) {
        if self.window.size() != size {
            self.window = WindowTargets::new(&self.device, self.samples, size);
        }
    }

    /// The window's picture as drawn so far: RGBA rows from the top, opaque.
    pub(crate) fn read_window(&mut self) -> Vec<u8> {
        self.submit();
        let texture = self.window.resolved.texture();
        let (width, height) = (texture.width(), texture.height());
        let row = 4 * width as usize;
        let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("read back"),
            size: (padded * height as usize) as u64,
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
                    bytes_per_row: Some(padded as u32),
                    rows_per_image: None,
                },
            },
            extent(width, height),
        );
        self.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        let mut pixels = Vec::with_capacity(row * height as usize);
        let waited = self.device.poll(wgpu::PollType::wait_indefinitely());
        match (waited, buffer.slice(..).get_mapped_range()) {
            (Ok(_), Ok(rows)) => {
                for line in rows.chunks_exact(padded).rev() {
                    pixels.extend_from_slice(&line[..row]);
                }
            }
            _ => log::error!("the window's picture could not be read back"),
        }
        pixels.resize(row * height as usize, 0);
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        pixels
    }
}
