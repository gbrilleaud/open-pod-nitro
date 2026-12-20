// SPDX-License-Identifier: GPL-3.0-or-later
// Open-Pod Nitro wgpu spike: an equirectangular sky behind everything, as `PACK_SKY_FS`
// (open-pod-render/src/pack_sky.rs), on one full-screen triangle instead of a box.

struct Globals {
    view_proj: mat4x4<f32>,
    sky_inv: mat4x4<f32>,
    eye: vec4<f32>,
    sun: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VertexOut {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    var out: VertexOut;
    // On the far plane of the reversed depth (0), behind everything.
    out.clip = vec4<f32>(xy, 0.0, 1.0);
    out.ndc = xy;
    return out;
}

const PI: f32 = 3.14159265;
const TAU: f32 = 6.2831853;

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let far = globals.sky_inv * vec4<f32>(in.ndc, 0.5, 1.0);
    let d = normalize(far.xyz / far.w);
    let heading = atan2(-d.z, d.x);
    let u = fract(0.5 - (heading - globals.params.z) / TAU);
    let v = 0.5 - asin(clamp(d.y, -1.0, 1.0)) / PI;
    // The same longitude wrapped at 0.5 instead of 0: of the two, the smaller derivative is
    // the true one (no seam of the lowest mipmap down the picture's edge).
    let shifted = fract(u + 0.5) - 0.5;
    let dx = select(dpdx(shifted), dpdx(u), abs(dpdx(u)) < abs(dpdx(shifted)));
    let dy = select(dpdy(shifted), dpdy(u), abs(dpdy(u)) < abs(dpdy(shifted)));
    let c = textureSampleGrad(picture, picture_sampler, vec2<f32>(u, v), vec2<f32>(dx, dpdx(v)), vec2<f32>(dy, dpdy(v)));
    return vec4<f32>(c.rgb * globals.params.w, 1.0);
}
