// SPDX-License-Identifier: GPL-3.0-or-later
// Open-Pod Nitro wgpu spike: track geometry. A port of the essentials of `TRACK_FS`
// (open-pod-render/src/track.rs): the colour key, the stipple, the 16-bit shading tables of the
// software renderer and Glide's split of the light into alpha and grey. No fog, headlights,
// placed lamps or relief maps (see docs/nitro/wgpu-essai.md).

struct Globals {
    view_proj: mat4x4<f32>,
    // The sky's: view rotation and projection, inverted.
    sky_inv: mat4x4<f32>,
    eye: vec4<f32>,
    // Towards the light, for the optional shading (`params.y`).
    sun: vec4<f32>,
    // x: Glide (1) or software (0); y: share of the extra shading by the normal; z: the sky's
    // yaw; w: its brightness.
    params: vec4<f32>,
};

// An atlas as a texture array: one layer per page (`atlas_layers`, main code).
struct Atlas {
    // x: page height in texels; y: the whole atlas's height, as the UVs address it.
    size: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var pages: texture_2d_array<f32>;
@group(1) @binding(1) var pages_sampler: sampler;
@group(1) @binding(2) var<uniform> atlas: Atlas;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    // Glide interpolates the alpha and the grey of a corner each on its own.
    @location(2) glide_alpha: vec3<f32>,
    @location(3) glide_grey: vec3<f32>,
    @location(4) normal: vec3<f32>,
};

@vertex
fn vs_main(v: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip = globals.view_proj * vec4<f32>(v.position, 1.0);
    out.uv = v.uv;
    out.color = v.color;
    out.glide_alpha = min(2.0 * v.color.rgb, vec3<f32>(1.0));
    out.glide_grey = max(2.0 * v.color.rgb - 1.0, vec3<f32>(0.0));
    out.normal = v.normal;
    return out;
}

const GLIDE_GREY: f32 = 128.0 / 255.0;
const FULL_LIGHT: f32 = 2.0;

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // Page and place in it; the gradients from the unwrapped coordinates, so that they are
    // continuous (and computed in uniform control flow, before any discard).
    let rows = in.uv.y * atlas.size.y / atlas.size.x;
    let page = floor(rows);
    let along = vec2<f32>(in.uv.x, rows);
    let ddx = dpdx(along);
    let ddy = dpdy(along);
    let texel = textureSampleGrad(pages, pages_sampler, vec2<f32>(in.uv.x, rows - page), i32(page), ddx, ddy);

    // Colour-keyed faces (alpha below 0.5) drop their black texels.
    if in.color.a < 0.5 && max(texel.r, max(texel.g, texel.b)) < 0.5 / 255.0 {
        discard;
    }
    // open_pod_mesh::STIPPLE_ALPHA: every other pixel.
    let stippled = in.color.a > 0.1 && in.color.a < 0.25;
    let pixel = vec2<i32>(in.clip.xy);
    if stippled && ((pixel.x ^ pixel.y) & 1) == 0 {
        discard;
    }

    var lit: vec3<f32>;
    if globals.params.x > 0.5 {
        lit = min(texel.rgb * in.glide_alpha + GLIDE_GREY * in.glide_grey, vec3<f32>(1.0));
    } else {
        let s = min(2.0 * in.color.rgb, vec3<f32>(FULL_LIGHT));
        let above = max(s - 1.0, vec3<f32>(0.0));
        lit = texel.rgb * min(s, vec3<f32>(1.0)) + (1.0 - texel.rgb) * above;
    }
    // Optional shading by the normal (key L), on top of the game's baked light.
    let n = normalize(in.normal);
    let lambert = 0.55 + 0.45 * max(dot(n, globals.sun.xyz), 0.0);
    lit = lit * mix(1.0, lambert, globals.params.y);
    return vec4<f32>(lit, 1.0);
}
