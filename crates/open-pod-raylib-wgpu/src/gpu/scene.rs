// SPDX-License-Identifier: GPL-3.0-or-later
//! What [`crate::rays`] traces: a list of triangles in a wgpu acceleration structure.

use glam::Vec3;
use wgpu::util::DeviceExt as _;

use super::{Dead, Gpu};

/// A structure of triangles, built once, in one that holds it where it stands.
fn build(device: &wgpu::Device, queue: &wgpu::Queue, triangles: &[[Vec3; 3]]) -> wgpu::Tlas {
    let mut scene = device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("rays"),
        max_instances: 1,
        flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    if triangles.is_empty() {
        encoder.build_acceleration_structures([], [&scene]);
        queue.submit([encoder.finish()]);
        return scene;
    }

    let points: Vec<[f32; 3]> = (triangles.as_flattened().iter())
        .map(Vec3::to_array)
        .collect();
    let corners = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("rays: corners"),
        contents: bytemuck::cast_slice(&points),
        usage: wgpu::BufferUsages::BLAS_INPUT,
    });
    let size = wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3,
        vertex_count: 3 * triangles.len() as u32,
        index_format: None,
        index_count: None,
        flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
    };
    let still = device.create_blas(
        &wgpu::CreateBlasDescriptor {
            label: Some("rays: triangles"),
            flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: wgpu::AccelerationStructureUpdateMode::Build,
        },
        wgpu::BlasGeometrySizeDescriptors::Triangles {
            descriptors: vec![size.clone()],
        },
    );
    scene[0] = Some(wgpu::TlasInstance::from_blas_untransformed(&still));
    encoder.build_acceleration_structures(
        [&wgpu::BlasBuildEntry {
            blas: &still,
            geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                size: &size,
                vertex_buffer: &corners,
                first_vertex: 0,
                vertex_stride: size_of::<[f32; 3]>() as u64,
                index_buffer: None,
                first_index: None,
                transform_buffer: None,
                transform_buffer_offset: None,
            }]),
        }],
        [&scene],
    );
    queue.submit([encoder.finish()]);
    scene
}

impl Gpu {
    /// None without triangles, with more than the card takes, or when it does not trace.
    pub(crate) fn load_scene(&mut self, triangles: &[[Vec3; 3]]) -> Option<u32> {
        if !self.hardware_rays || triangles.is_empty() {
            return None;
        }
        if triangles.len() as u64 > u64::from(self.device.limits().max_blas_primitive_count) {
            log::warn!("{} triangles are too many to trace", triangles.len());
            return None;
        }
        let scene = build(&self.device, &self.queue, triangles);
        self.scenes.push(Some(scene));
        Some(self.scenes.len() as u32 - 1)
    }

    pub(crate) fn unload_scene(&mut self, id: u32) {
        self.dead.push(Dead::Scene(id));
    }

    /// The scene `id`, an empty one if there is none.
    pub(super) fn scene_or_empty(&mut self, id: u32) -> wgpu::Tlas {
        let known = self.scenes.get(id as usize).and_then(Option::as_ref);
        known
            .or(self.scenes[0].as_ref())
            .cloned()
            .unwrap_or_else(|| {
                let empty = build(&self.device, &self.queue, &[]);
                self.scenes[0] = Some(empty.clone());
                empty
            })
    }
}
