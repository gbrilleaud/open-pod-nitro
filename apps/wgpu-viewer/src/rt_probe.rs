// SPDX-License-Identifier: GPL-3.0-or-later
//! `--rt-probe`: does the ray-traced shadow path of the GL 4.3 build (`shadowRay`, a BVH walked
//! in the fragment shader, docs/nitro/raytracing-study.md §5.2) carry over to wgpu? The same
//! BVH (`open_pod_mesh::bvh`) is walked by a WGSL compute shader for many random shadow rays;
//! the answers are compared with the CPU's walk and the time is measured.

use anyhow::{Context, Result, ensure};
use glam::Vec3;
use open_pod_mesh::TrackScene;
use open_pod_mesh::bvh::{Bvh, track_triangles};
use web_time::Instant;
use wgpu::util::DeviceExt;

/// Shadow rays shot at once.
const RAYS: usize = 1 << 20;
/// Of those, checked against the CPU's walk.
const CHECKED: usize = 20_000;
/// Left out at the lamp's end, as the shader.
const LAMP_CLEARANCE: f32 = 0.3;
/// Timed runs; the best is kept.
const RUNS: usize = 5;

/// A small deterministic generator.
struct Lcg(u64);

impl Lcg {
    fn unit(&mut self) -> f32 {
        self.0 = (self.0)
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 40) as f32) / ((1u64 << 24) as f32)
    }
}

/// Rays from just above the track's surface to a lamp-like point up to 40 units away.
fn rays(triangles: &[[Vec3; 3]]) -> Vec<(Vec3, Vec3)> {
    let mut random = Lcg(0x5eed);
    (0..RAYS)
        .map(|_| {
            let tri =
                &triangles[(random.unit() * triangles.len() as f32) as usize % triangles.len()];
            let (a, b) = (random.unit(), random.unit());
            let (a, b) = if a + b > 1.0 {
                (1.0 - a, 1.0 - b)
            } else {
                (a, b)
            };
            let on = tri[0] + (tri[1] - tri[0]) * a + (tri[2] - tri[0]) * b + Vec3::Y * 0.5;
            let lamp = on
                + Vec3::new(
                    (random.unit() - 0.5) * 60.0,
                    2.0 + random.unit() * 15.0,
                    (random.unit() - 0.5) * 60.0,
                );
            (on, lamp)
        })
        .collect()
}

// One straight run: build, upload, time, check.
#[allow(clippy::too_many_lines)]
pub(crate) async fn run(scene: &TrackScene) -> Result<()> {
    let triangles = track_triangles(scene);
    ensure!(!triangles.is_empty(), "the track has no still triangles");
    let started = Instant::now();
    let bvh = Bvh::build(&triangles);
    log::info!(
        "BVH: {} triangles, {} nodes, depth {}, built in {:.0} ms",
        bvh.triangles().len(),
        bvh.nodes().len(),
        bvh.depth(),
        started.elapsed().as_secs_f64() * 1000.0
    );
    let rays = rays(&triangles);

    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        })
        .await
        .context("no GPU adapter")?;
    let info = adapter.get_info();
    log::info!("GPU: {} ({:?})", info.name, info.backend);
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("rt probe"),
            required_limits: adapter.limits(),
            ..Default::default()
        })
        .await?;

    let storage = |label, contents: &[u8]| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents,
            usage: wgpu::BufferUsages::STORAGE,
        })
    };
    let nodes = storage("nodes", bytemuck::cast_slice(&bvh.gpu_nodes()));
    let tris = storage("triangles", bytemuck::cast_slice(&bvh.gpu_triangles()));
    let ray_data: Vec<[f32; 8]> = (rays.iter())
        .map(|(a, b)| [a.x, a.y, a.z, 0.0, b.x, b.y, b.z, 0.0])
        .collect();
    let ray_buffer = storage("rays", bytemuck::cast_slice(&ray_data));
    let size = (RAYS * 4) as u64;
    let lit = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("lit"),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("lit read-back"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let module = device.create_shader_module(wgpu::include_wgsl!("rt_probe.wgsl"));
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("shadow rays"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shadow rays"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: nodes.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: tris.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: ray_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: lit.as_entire_binding(),
            },
        ],
    });

    let mut best = f64::INFINITY;
    for run in 0..RUNS {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups((RAYS as u32).div_ceil(64), 1, 1);
        }
        if run + 1 == RUNS {
            encoder.copy_buffer_to_buffer(&lit, 0, &readback, 0, size);
        }
        let started = Instant::now();
        queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely())?;
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        log::info!("run {run}: {RAYS} rays in {ms:.2} ms");
        if run > 0 {
            best = best.min(ms);
        }
    }
    readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely())?;
    let gpu: Vec<u32> =
        bytemuck::cast_slice(&readback.slice(..).get_mapped_range().context("read-back")?).to_vec();

    let started = Instant::now();
    let step = RAYS / CHECKED;
    let mut differ = 0;
    let mut shadowed = 0;
    for k in (0..RAYS).step_by(step) {
        let (from, to) = rays[k];
        let cpu_lit = !bvh.occluded(from, to, LAMP_CLEARANCE);
        shadowed += usize::from(!cpu_lit);
        differ += usize::from(cpu_lit != (gpu[k] == 1));
    }
    let cpu_ms = started.elapsed().as_secs_f64() * 1000.0;
    let checked = RAYS.div_ceil(step);
    log::info!(
        "rt probe: GPU {:.1} Mrays/s (best {best:.2} ms for {RAYS}); CPU (one thread) {:.2} Mrays/s; \
         {checked} rays checked, {shadowed} in shadow, {differ} answers differ",
        RAYS as f64 / best / 1000.0,
        checked as f64 / cpu_ms / 1000.0,
    );
    ensure!(
        differ * 1000 <= checked,
        "the GPU and the CPU disagree on {differ} of {checked} rays"
    );
    Ok(())
}
