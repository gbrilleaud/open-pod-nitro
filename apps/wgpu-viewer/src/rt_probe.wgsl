// SPDX-License-Identifier: GPL-3.0-or-later
// Open-Pod Nitro wgpu spike: the placed lights' shadow rays (`shadowRay` of TRACK_FS,
// open-pod-render/src/track.rs, GL 4.3) ported to WGSL, as a compute shader: one ray per
// invocation, through the same BVH (`open_pod_mesh::bvh`, `gpu_nodes` / `gpu_triangles`).

// Per node two vec4: the low corner and the first triangle or left child (bits), the high
// corner and the count (bits; 0: inner node). Per triangle a corner and its two edges.
@group(0) @binding(0) var<storage, read> nodes: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read> triangles: array<vec4<f32>>;
// Per ray: from (xyz), to (xyz), as two vec4.
@group(0) @binding(2) var<storage, read> rays: array<vec4<f32>>;
// 1: lit (nothing between), 0: in shadow.
@group(0) @binding(3) var<storage, read_write> lit: array<u32>;

const BVH_STACK: u32 = 48u;
const LAMP_CLEARANCE: f32 = 0.3;
const MISS: f32 = 1e30;

fn slab_t(o: vec3<f32>, inv: vec3<f32>, k: u32, t_max: f32) -> f32 {
    let t1 = (nodes[2u * k].xyz - o) * inv;
    let t2 = (nodes[2u * k + 1u].xyz - o) * inv;
    let lo = min(t1, t2);
    let hi = max(t1, t2);
    let near = max(max(max(lo.x, lo.y), lo.z), 0.0);
    let far = min(min(min(hi.x, hi.y), hi.z), t_max);
    return select(MISS, near, near <= far);
}

fn hit_triangle(o: vec3<f32>, d: vec3<f32>, k: u32, t_max: f32) -> bool {
    let a = triangles[3u * k].xyz;
    let e1 = triangles[3u * k + 1u].xyz;
    let e2 = triangles[3u * k + 2u].xyz;
    let across = cross(d, e2);
    let det = dot(e1, across);
    if abs(det) < 1e-9 {
        return false;
    }
    let inv = 1.0 / det;
    let start = o - a;
    let u = dot(start, across) * inv;
    if u < 0.0 || u > 1.0 {
        return false;
    }
    let up = cross(start, e1);
    let v = dot(d, up) * inv;
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let t = dot(e2, up) * inv;
    return t > 1e-4 && t < t_max;
}

fn shadow_ray(start: vec3<f32>, to: vec3<f32>) -> u32 {
    var d = to - start;
    let len = length(d);
    let t_max = len - LAMP_CLEARANCE;
    if t_max <= 0.0 {
        return 1u;
    }
    d = d / len;
    // No zero component: 0 times the infinite inverse would be NaN in the slabs.
    let tiny = vec3<f32>(1e-8);
    let safe = select(tiny, d, abs(d) > tiny);
    let inv = 1.0 / safe;
    if slab_t(start, inv, 0u, t_max) > 1e29 {
        return 1u;
    }
    var stack: array<u32, BVH_STACK>;
    var top = 1u;
    stack[0] = 0u;
    while top > 0u {
        top -= 1u;
        let node = stack[top];
        let first = bitcast<u32>(nodes[2u * node].w);
        let count = bitcast<u32>(nodes[2u * node + 1u].w);
        if count > 0u {
            for (var k = first; k < first + count; k++) {
                if hit_triangle(start, d, k, t_max) {
                    return 0u;
                }
            }
            continue;
        }
        let ta = slab_t(start, inv, first, t_max);
        let tb = slab_t(start, inv, first + 1u, t_max);
        let near = select(first + 1u, first, ta <= tb);
        let far = select(first, first + 1u, ta <= tb);
        if max(ta, tb) < 1e29 && top < BVH_STACK {
            stack[top] = far;
            top += 1u;
        }
        if min(ta, tb) < 1e29 && top < BVH_STACK {
            stack[top] = near;
            top += 1u;
        }
    }
    return 1u;
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let k = id.x;
    if k >= arrayLength(&lit) {
        return;
    }
    lit[k] = shadow_ray(rays[2u * k].xyz, rays[2u * k + 1u].xyz);
}
