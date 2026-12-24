// SPDX-License-Identifier: GPL-3.0-or-later
use glam::{Mat4, Vec3};
use open_pod_formats::track::AnimationFrame;
use open_pod_mesh::light::RenderProfile;
use open_pod_mesh::{
    DynamicLighting, Headlight, LayerKind, LitVertex, RgbaImage, SignPlace, TrackScene, TriMesh,
    light,
};
use raylib::prelude::*;

use crate::convert::vec3;
use crate::frustum::{BoundingSphere, Culling};
use crate::gpu::{Switch, set_depth_writes};
use crate::lit::{LitLocations, SpecularView};
use crate::placed::{PlacedLamp, PlacedLocations};
use crate::rt::TrackRt;
use crate::{FillMode, Filtering, GpuModel, GpuTexture, RenderError};

/// Headlights at once: every racer's.
const MAX_HEADLIGHTS: usize = 8;

/// GLSL of the headlights' light index at a world point, summed (`open_pod_mesh::Headlight::index_at`).
macro_rules! headlights_glsl {
    () => {
        r"#version 330
const int MAX_LAMPS = 8;
uniform int lampCount;
uniform vec3 lampPosition[MAX_LAMPS];
uniform vec3 lampAxis[MAX_LAMPS];
// Length, squared tangent of the half angle, intensity.
uniform vec3 lampShape[MAX_LAMPS];
float headlights(vec3 at) {
    float sum = 0.0;
    for (int i = 0; i < lampCount; i++) {
        vec3 d = at - lampPosition[i];
        float a = dot(d, lampAxis[i]);
        vec3 shape = lampShape[i];
        if (a > 0.0 && a < shape.x) {
            float across = (dot(d, d) - a * a) / (a * a * shape.y);
            float along = 1.0 - a / shape.x;
            sum += shape.z * max(1.0 - across, 0.0) * along * along;
        }
    }
    return sum;
}
"
    };
}

/// GLSL of Open-Pod Nitro's placed lights (`lights.toml`, ray-tracing study): what they add to
/// the light `s` at a world point, per pixel, lit by the facing of its normal. Without shadows (an
/// OpenGL 3.3 build, `[lighting] shadows` off) a light behind a wall lights it from inside as
/// well; with `NITRO_RT` (`rt.rs`, OpenGL 4.3) each lamp that reaches the pixel casts one ray to
/// it through the track's BVH (`bvh.rs`): hard shadows, no noise, so nothing to denoise.
macro_rules! placed_lamps_glsl {
    () => {
        r"
#ifdef NITRO_RT
// The BVH (bvh.rs, Bvh::gpu_nodes and gpu_triangles): per node its low corner and first
// triangle or left child (bits), its high corner and triangle count (bits; 0: inner node, its
// children side by side); per triangle a corner and its two edges.
layout(std430, binding = 0) readonly buffer BvhNodes { vec4 bvhNodes[]; };
layout(std430, binding = 1) readonly buffer BvhTriangles { vec4 bvhTriangles[]; };
uniform int placedShadows;
const int BVH_STACK = 48;
// Left out at the lamp's end of the ray: a lamp set into its ceiling must not hide behind it.
const float LAMP_CLEARANCE = 0.3;
// How far off its face a ray starts, in units: past the depth's rounding on a track some
// thousands of units wide.
const float SHADOW_BIAS = 0.04;
// Where the ray from o (inverse direction inv) enters node k's box before tMax; 1e30: missed.
float slabT(vec3 o, vec3 inv, int k, float tMax) {
    vec3 t1 = (bvhNodes[2 * k].xyz - o) * inv;
    vec3 t2 = (bvhNodes[2 * k + 1].xyz - o) * inv;
    vec3 lo = min(t1, t2);
    vec3 hi = max(t1, t2);
    float near = max(max(max(lo.x, lo.y), lo.z), 0.0);
    float far = min(min(min(hi.x, hi.y), hi.z), tMax);
    return near <= far ? near : 1e30;
}
// Whether the ray meets triangle k between its start and tMax (Moller-Trumbore, both faces).
bool hitTriangle(vec3 o, vec3 d, int k, float tMax) {
    vec3 a = bvhTriangles[3 * k].xyz;
    vec3 e1 = bvhTriangles[3 * k + 1].xyz;
    vec3 e2 = bvhTriangles[3 * k + 2].xyz;
    vec3 across = cross(d, e2);
    float det = dot(e1, across);
    if (abs(det) < 1e-9) {
        return false;
    }
    float inv = 1.0 / det;
    vec3 from = o - a;
    float u = dot(from, across) * inv;
    if (u < 0.0 || u > 1.0) {
        return false;
    }
    vec3 up = cross(from, e1);
    float v = dot(d, up) * inv;
    if (v < 0.0 || u + v > 1.0) {
        return false;
    }
    float t = dot(e2, up) * inv;
    return t > 1e-4 && t < tMax;
}
// 1 if nothing lies between `from` and `to` (less LAMP_CLEARANCE), else 0: Bvh::occluded.
float shadowRay(vec3 from, vec3 to) {
    vec3 d = to - from;
    float len = length(d);
    float tMax = len - LAMP_CLEARANCE;
    if (tMax <= 0.0) {
        return 1.0;
    }
    d /= len;
    // No zero component: 0 times the infinite inverse would be NaN in the slabs.
    vec3 safe = vec3(abs(d.x) > 1e-8 ? d.x : 1e-8, abs(d.y) > 1e-8 ? d.y : 1e-8,
        abs(d.z) > 1e-8 ? d.z : 1e-8);
    vec3 inv = 1.0 / safe;
    if (slabT(from, inv, 0, tMax) > 1e29) {
        return 1.0;
    }
    int stack[BVH_STACK];
    int top = 0;
    stack[top++] = 0;
    while (top > 0) {
        int node = stack[--top];
        vec4 low = bvhNodes[2 * node];
        vec4 high = bvhNodes[2 * node + 1];
        int first = floatBitsToInt(low.w);
        int count = floatBitsToInt(high.w);
        if (count > 0) {
            for (int k = first; k < first + count; k++) {
                if (hitTriangle(from, d, k, tMax)) {
                    return 0.0;
                }
            }
            continue;
        }
        float ta = slabT(from, inv, first, tMax);
        float tb = slabT(from, inv, first + 1, tMax);
        int near = ta <= tb ? first : first + 1;
        int far = ta <= tb ? first + 1 : first;
        if (max(ta, tb) < 1e29 && top < BVH_STACK) {
            stack[top++] = far;
        }
        if (min(ta, tb) < 1e29 && top < BVH_STACK) {
            stack[top++] = near;
        }
    }
    return 1.0;
}
#endif
const int MAX_PLACED = 16;
uniform int placedCount;
uniform vec3 placedPosition[MAX_PLACED];
// Colour times intensity.
uniform vec3 placedColor[MAX_PLACED];
// A spot's axis and the cosine of its half angle; w below -1.5: a point light.
uniform vec4 placedAxis[MAX_PLACED];
uniform float placedRadius[MAX_PLACED];
uniform mat4 matView;
// `n` the unit normal, `face` the face's own (the shadow rays start off it), `eye` the unit way to
// the eye; `gloss` (0 to 1) times `shine` the highlight's strength.
vec3 placedLamps(vec3 at, vec3 n, vec3 face, vec3 eye, float gloss, float shine) {
    vec3 sum = vec3(0.0);
    for (int i = 0; i < placedCount; i++) {
        vec3 d = placedPosition[i] - at;
        float r2 = placedRadius[i] * placedRadius[i];
        float dist2 = dot(d, d);
        if (dist2 >= r2) {
            continue;
        }
        vec3 l = d * inversesqrt(max(dist2, 1e-8));
        float q = 1.0 - dist2 / r2;
        float cone = 1.0;
        vec4 axis = placedAxis[i];
        if (axis.w > -1.5) {
            cone = smoothstep(axis.w, mix(axis.w, 1.0, 0.3), dot(-l, axis.xyz));
        }
        vec3 h = normalize(l + eye);
        float spec = shine * gloss * pow(max(dot(n, h), 0.0), mix(12.0, 80.0, gloss));
        float lit = (q * q * cone) * (max(dot(n, l), 0.0) + spec);
#ifdef NITRO_RT
        if (placedShadows != 0 && lit > 0.0) {
            vec3 off = dot(face, l) < 0.0 ? -face : face;
            lit *= shadowRay(at + off * SHADOW_BIAS, placedPosition[i]);
        }
#endif
        sum += placedColor[i] * lit;
    }
    return sum;
}
"
    };
}

/// GLSL of Open-Pod Nitro's shapes view ([`GpuTrack::set_shapes`], `docs/nitro/raytracing-study.md` §5.6):
/// everything in one white, lit by an even white sky and the lamps. How much of the sky a point
/// sees comes from rays through the track's BVH where the build traces, which gives the soft
/// shadows of corners and tunnels; elsewhere from the way its face looks and the game's light.
macro_rules! shapes_glsl {
    () => {
        r"
// 0: off, 1: without rays, 2: with rays (NITRO_RT).
uniform int shapes;
const vec3 SHAPES_WHITE = vec3(0.92);
#ifdef NITRO_RT
const int SKY_RAYS = 12;
// The longest ray, in units: what lies further hides no sky.
const float SKY_REACH = 45.0;
// The share of the sky seen from `at` on a face of normal `n`, 0 to 1: rays spread over the
// half sphere by the cosine, turned from pixel to pixel. Their lengths differ, short ones more
// often, so that what is near darkens more than what is far.
float skySeen(vec3 at, vec3 n) {
    vec3 side = normalize(abs(n.y) < 0.9 ? cross(n, vec3(0.0, 1.0, 0.0)) : cross(n, vec3(1.0, 0.0, 0.0)));
    vec3 along = cross(n, side);
    float noise = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
    vec3 from = at + n * SHADOW_BIAS;
    float seen = 0.0;
    for (int i = 0; i < SKY_RAYS; i++) {
        float u = (float(i) + noise) / float(SKY_RAYS);
        float turn = 2.39996323 * float(i) + 6.2831853 * noise;
        float r = sqrt(u);
        vec3 way = side * (r * cos(turn)) + along * (r * sin(turn)) + n * sqrt(1.0 - u);
        float far = fract(float(i) * 0.61803399 + noise);
        seen += shadowRay(from, from + way * (LAMP_CLEARANCE + 0.2 + SKY_REACH * far * far));
    }
    return seen / float(SKY_RAYS);
}
#endif
// The white under `light`, bright lamps held short of a flat white.
vec3 shapesTone(vec3 light) {
    return SHAPES_WHITE * (1.0 - exp(-1.5 * light));
}
// The colour of a point in the shapes view: `n` its face's normal, `baked` the game's light there
// (1: plain), `lamps` what the lamps add.
vec3 shapesColor(vec3 at, vec3 n, float baked, vec3 lamps) {
    // The sky is brighter above than at the horizon; the ground sends some back.
    float sky = 0.55 + 0.15 * n.y;
#ifdef NITRO_RT
    if (shapes == 2) {
        sky *= 0.06 + 0.94 * skySeen(at, n);
        return shapesTone(sky + lamps);
    }
#endif
    sky *= clamp(0.25 + 0.75 * baked, 0.0, 1.0);
    return shapesTone(sky + lamps);
}
"
    };
}

/// Vertex shader of track geometry: raylib's inputs plus the view depth for the game view
/// and the place in the world for the headlights. For Glide it splits the vertex's light `s`
/// (the doubled colour) into the α and the grey PODX3DFX gives a vertex, which Glide then
/// interpolates each on its own: across a face whose vertices lie on both sides of the plain
/// light, `texel·α + grey` is not the split of the interpolated `s`.
///
/// View and projection apply one after the other, here and in the other 3-D shaders: far from the
/// origin, one combined matrix rounds depth and `w` apart, and the road swallowed the car's shadow.
pub(crate) const TRACK_VS: &str = r"#version 330
in vec3 vertexPosition;
in vec2 vertexTexCoord;
in vec4 vertexColor;
uniform mat4 matProjection;
uniform mat4 matView;
uniform mat4 matModel;
centroid out vec2 fragTexCoord;
out vec4 fragColor;
out vec3 fragAlpha;
out vec3 fragGrey;
out float fragDepth;
out vec3 fragWorld;
#ifdef RELIEF
out vec3 fragView;
#endif
void main() {
    vec4 world = matModel * vec4(vertexPosition, 1.0);
#ifdef RELIEF
    fragView = (matView * world).xyz;
#endif
    fragTexCoord = vertexTexCoord;
    fragColor = vertexColor;
    fragAlpha = min(2.0 * vertexColor.rgb, 1.0);
    fragGrey = max(2.0 * vertexColor.rgb - 1.0, 0.0);
    fragWorld = world.xyz;
    fragDepth = -(matView * world).z;
    gl_Position = matProjection * (matView * world);
}
";

/// Vertex shader of what the game lights at every draw: game objects (decorations, animated
/// objects) and cars (`open_pod_mesh::LitVertex`). Its outputs are those of [`TRACK_VS`].
///
/// The light index of a vertex (`open_pod_mesh::CarLighting::index`):
/// * in the open, the ambient plus the highlight of the light direction (with `viewLit`, the
///   view reflected about the normal: `ObjectLight::highlight`; without, the normal:
///   `ObjectLight::index`), plus the local light sources;
/// * in a tunnel (`lightMode` 1), the local light sources, or the tunnel level without any;
///
/// plus the vertex's fixed light (`vertexTexCoord2.x`: an object's light sources) and the other
/// cars' headlights. Its table row (`light::table_row`), or a repair tint's factors, gives the
/// colour as `VertexMaterial::color` does, by how the vertex takes the light (`vertexTexCoord2.y`:
/// `open_pod_mesh::VertexLighting`).
///
/// A car's wheels turn within its mesh: `vertexTexCoord2.y` also names a vertex's wheel, whose
/// matrix comes before the body's.
pub(crate) const LIT_VS: &str = r"#version 330
in vec3 vertexPosition;
in vec2 vertexTexCoord;
in vec4 vertexColor;
in vec3 vertexNormal;
in vec2 vertexTexCoord2;
uniform mat4 matProjection;
uniform mat4 matView;
uniform mat4 matModel;
uniform int glide;
uniform int ambient;
// The direction the light travels and the camera's, unit length; with viewLit 0 no view.
uniform vec3 lightDirection;
uniform vec3 viewForward;
uniform int viewLit;
uniform int lightMode;
uniform int tunnelLevel;
// open_pod_mesh::light_source::LightSource: kind and diffusion; radius, intensity, tan²θ.
const int MAX_SOURCES = 16;
uniform int sourceCount;
uniform ivec2 sourceKind[MAX_SOURCES];
uniform vec3 sourcePosition[MAX_SOURCES];
uniform vec3 sourceAxisX[MAX_SOURCES];
uniform vec3 sourceAxisY[MAX_SOURCES];
uniform vec3 sourceAxisZ[MAX_SOURCES];
uniform vec3 sourceSize[MAX_SOURCES];
// open_pod_mesh::Headlight, per vertex: position, axis; radius, tan²θ, intensity.
const int MAX_LAMPS = 8;
uniform int vertexLampCount;
uniform vec3 vertexLampPosition[MAX_LAMPS];
uniform vec3 vertexLampAxis[MAX_LAMPS];
uniform vec3 vertexLampShape[MAX_LAMPS];
// A car in a repair zone: every vertex on these factors instead of its light.
uniform int tinted;
uniform ivec3 tintFactors;
// A car's wheels within its body, in the order of CarPart::WHEELS.
const int WHEELS = 4;
uniform mat4 wheelMatrices[WHEELS];
centroid out vec2 fragTexCoord;
out vec4 fragColor;
out vec3 fragAlpha;
out vec3 fragGrey;
out float fragDepth;
out vec3 fragWorld;
#ifdef RELIEF
out vec3 fragView;
#endif
// Open-Pod Nitro: the placed lights that shine on a car (placed.rs, placed_lamps_glsl).
const int MAX_PLACED = 16;
uniform int vertexPlacedCount;
uniform vec3 vertexPlacedPosition[MAX_PLACED];
uniform vec3 vertexPlacedColor[MAX_PLACED];
uniform vec4 vertexPlacedAxis[MAX_PLACED];
uniform float vertexPlacedRadius[MAX_PLACED];
// The light index of the plain colour.
const float PLAIN_LIGHT = 8192.0;
// vertexTexCoord2.y (gpu::vertex_code): the lighting in the low bits, above them the wheel,
// 1 up; 0 is the body.
const int LIGHTING_BITS = 2;
const int LIGHTING_MASK = 3;
// open_pod_mesh::VertexLighting.
const int LIGHT_TEXTURE = 1;
const int LIGHT_COLOR = 2;
const int TUNNEL = 1;
const int SPHERE = 0;
const int CYLINDER = 1;
const int CONE = 2;
const int LINEAR = 1;
const int SQUARE = 2;
const float DIRECTIONAL_WEIGHT = 5000.0;
const int MAX_LIGHT = 16382;
const int ROW_SHIFT = 8;
const int PLAIN_ROW = 32;
const int FACTOR_PER_ROW = 4;
const int PLAIN_FACTOR = 128;
// light::shade_glide: 8/255 per row below the plain row, 4 grey per row above.
const int ROW_STEP = 8;
const int GLIDE_GREY_STEP = 4;

// Rounded half away from zero, as Rust's f32::round.
int rounded(float v) {
    return int(sign(v) * floor(abs(v) + 0.5));
}

// The sphere's and the cylinder's fall-off at q = distance² / radius², inside.
float falloff(float q, int diffusion) {
    if (diffusion == LINEAR) {
        return 1.0 - (1.5 - 0.5 * q) * q;
    }
    return diffusion == SQUARE ? 1.0 - q : 1.0;
}

// LightSource::index_at.
int sourceAt(int i, vec3 p) {
    vec3 d = p - sourcePosition[i];
    float radius = sourceSize[i].x;
    float r2 = radius * radius;
    if (r2 <= 0.0) {
        return 0;
    }
    float x = dot(sourceAxisX[i], d);
    float y = dot(sourceAxisY[i], d);
    float a = dot(sourceAxisZ[i], d);
    int kind = sourceKind[i].x;
    int diffusion = sourceKind[i].y;
    float f;
    if (kind == SPHERE || kind == CYLINDER) {
        float q = (kind == SPHERE ? dot(d, d) : x * x + y * y) / r2;
        if (q >= 1.0) {
            return 0;
        }
        f = falloff(q, diffusion);
    } else if (kind == CONE) {
        float tan2 = sourceSize[i].z;
        if (a <= 0.0 || a >= radius || tan2 <= 0.0) {
            return 0;
        }
        float w = a * a * tan2 - x * x - y * y;
        if (w <= 0.0) {
            return 0;
        }
        f = w / (r2 * tan2);
        if (diffusion == LINEAR) {
            f *= 1.0 - a / radius;
        } else if (diffusion == SQUARE) {
            f *= 1.0 - a * a / r2;
        }
    } else {
        return 0;
    }
    return rounded(sourceSize[i].y * f);
}

// Headlight::index_at, summed.
int lampsAt(vec3 p) {
    int sum = 0;
    for (int i = 0; i < vertexLampCount; i++) {
        vec3 d = p - vertexLampPosition[i];
        float a = dot(vertexLampAxis[i], d);
        vec3 shape = vertexLampShape[i];
        if (a > 0.0 && a < shape.x) {
            float across = (dot(d, d) - a * a) / (a * a * shape.y);
            float along = 1.0 - a / shape.x;
            sum += int(shape.z * max(1.0 - across, 0.0) * along * along);
        }
    }
    return sum;
}

// Open-Pod Nitro: PlacedLamp::light_at, summed, as grey.
int placedAt(vec3 p, vec3 normal) {
    float sum = 0.0;
    for (int i = 0; i < vertexPlacedCount; i++) {
        vec3 d = vertexPlacedPosition[i] - p;
        float dist2 = dot(d, d);
        float r2 = vertexPlacedRadius[i] * vertexPlacedRadius[i];
        if (dist2 < r2) {
            vec3 l = d * inversesqrt(max(dist2, 1e-8));
            float q = 1.0 - dist2 / r2;
            vec4 axis = vertexPlacedAxis[i];
            float cone = 1.0;
            if (axis.w > -1.5) {
                cone = smoothstep(axis.w, mix(axis.w, 1.0, 0.3), dot(-l, axis.xyz));
            }
            float grey = dot(vertexPlacedColor[i], vec3(1.0)) / 3.0;
            sum += grey * q * q * cone * max(dot(normal, l), 0.0);
        }
    }
    return int(sum * PLAIN_LIGHT);
}

int lightIndex(vec3 p, vec3 normal) {
    int local = 0;
    for (int i = 0; i < sourceCount; i++) {
        local += sourceAt(i, p);
    }
    if (lightMode == TUNNEL) {
        return local == 0 ? tunnelLevel : local;
    }
    vec3 towards = viewLit != 0 ? viewForward - 2.0 * dot(normal, viewForward) * normal : normal;
    float facing = max(-dot(towards, lightDirection), 0.0);
    return ambient + int(facing * DIRECTIONAL_WEIGHT) + local;
}

// A channel on a shading factor, halved and rounded up: the fragment shader doubles it.
int shaded(int c, int factor) {
    int s;
    if (glide != 0) {
        int row = factor / FACTOR_PER_ROW;
        s = row < PLAIN_ROW ? c * ROW_STEP * row / 255 : c + GLIDE_GREY_STEP * (row - PLAIN_ROW);
    } else {
        s = factor < PLAIN_FACTOR ? (c * factor) >> 7
                                  : c + (((255 - c) * (factor - PLAIN_FACTOR)) >> 7);
    }
    return (min(s, 255) + 1) / 2;
}

vec4 lit(vec4 color, vec3 p, vec3 normal, int light) {
    if (light != LIGHT_TEXTURE && light != LIGHT_COLOR) {
        return color;
    }
    ivec3 factors = tintFactors;
    if (tinted == 0) {
        int index = lightIndex(p, normal) + int(round(vertexTexCoord2.x)) + lampsAt(p)
            + placedAt(p, normal);
        factors = ivec3(FACTOR_PER_ROW * (clamp(index, 0, MAX_LIGHT) >> ROW_SHIFT));
    }
    if (light == LIGHT_TEXTURE) {
        return vec4(vec3((255 * factors + PLAIN_FACTOR) / 256) / 255.0, color.a);
    }
    ivec3 c = ivec3(round(color.rgb * 255.0));
    ivec3 s = ivec3(shaded(c.r, factors.r), shaded(c.g, factors.g), shaded(c.b, factors.b));
    return vec4(vec3(s) / 255.0, color.a);
}

void main() {
    int code = int(vertexTexCoord2.y + 0.5);
    int wheel = code >> LIGHTING_BITS;
    vec4 position = vec4(vertexPosition, 1.0);
    vec3 normal = vertexNormal;
    if (wheel > 0) {
        position = wheelMatrices[wheel - 1] * position;
        normal = mat3(wheelMatrices[wheel - 1]) * normal;
    }
    vec4 world = matModel * position;
    normal = mat3(matModel) * normal;
    normal = dot(normal, normal) > 0.0 ? normalize(normal) : vec3(0.0);
    vec4 color = lit(vertexColor, world.xyz, normal, code & LIGHTING_MASK);
    fragTexCoord = vertexTexCoord;
    fragColor = color;
    fragAlpha = min(2.0 * color.rgb, 1.0);
    fragGrey = max(2.0 * color.rgb - 1.0, 0.0);
#ifdef RELIEF
    fragView = (matView * world).xyz;
#endif
    fragWorld = world.xyz;
    fragDepth = -(matView * world).z;
    gl_Position = matProjection * (matView * world);
}
";

/// Fragment shader of track geometry: the 16-bit shading tables (`open_pod_mesh::build_lit_mesh`).
/// The doubled vertex colour `s` scales the texel up to 1 and whitens it above. Colour-keyed
/// faces drop their black texels; vertex alpha is that flag, so the output is opaque.
/// Other alpha values mark unlit faces (`open_pod_mesh::UNLIT_ALPHA`), which the fog skips, and
/// stippled ones (`open_pod_mesh::STIPPLE_ALPHA`).
///
/// In the game view the race fog darkens towards black from 10 units before the race
/// set-up's far plane, and the track's far plane clips (`open_pod_mesh::light`). The fog term is added to `s` *(exact for textured
/// faces, whose vertex colour is a grey light value)*.
///
/// The headlights add to `s` likewise, per pixel *(port: the game lights the vertices, which is
/// coarse on the road's large faces)*; in Glide to the α up to 1, the rest to the grey.
pub(crate) const TRACK_FS: &str = concat!(
    headlights_glsl!(),
    placed_lamps_glsl!(),
    shapes_glsl!(),
    r"
centroid in vec2 fragTexCoord;
in vec4 fragColor;
in vec3 fragAlpha;
in vec3 fragGrey;
in float fragDepth;
in vec3 fragWorld;
uniform sampler2D texture0;
uniform vec4 colDiffuse;
uniform int gameView;
uniform float fogStart;
uniform float fogRate;
uniform float drawDistance;
uniform int glide;
// Added in Glide: a car's repair flash (open_pod_mesh::light::repair_emissive).
uniform vec3 emissive;
out vec4 finalColor;
#ifdef RELIEF
// Open-Pod Nitro: an HD pack's relief map (relief_shaders, HdTextures::relief): the
// normal's x and y, the height (1 the top) and the gloss.
in vec3 fragView;
uniform sampler2D texture2;
// How strongly the normals shade, the hollows' depth in units, how much they darken, how bright
// the reflections.
uniform float relief;
uniform float parallaxDepth;
uniform float cavity;
uniform float shine;
struct Relief {
    // Where to read the pictures: shifted by the parallax.
    vec2 uv;
    // What the light is multiplied by: 1 on a flat, full-height texel.
    float shade;
    // The reflection added.
    float spec;
    // Open-Pod Nitro: the bumped normal (view space) and the gloss, for the placed lights.
    vec3 normal;
    float gloss;
};
// The tangent frame comes from the screen derivatives of the place and the UVs (cotangent
// frame), so the meshes need no tangents; the face's own normal from those of the place. The
// light comes from above the eye (the view's up), as from a tunnel's ceiling lamps, so that a
// crack or a joint has a lit and a shaded side whichever way it runs.
Relief reliefAt() {
    vec3 dpx = dFdx(fragView);
    vec3 dpy = dFdy(fragView);
    vec3 eye = normalize(-fragView);
    vec3 n = normalize(cross(dpx, dpy));
    if (dot(n, eye) < 0.0) {
        n = -n;
    }
    vec2 duvx = dFdx(fragTexCoord);
    vec2 duvy = dFdy(fragTexCoord);
    vec3 py = cross(dpy, n);
    vec3 px = cross(n, dpx);
    vec3 t = py * duvx.x + px * duvy.x;
    vec3 b = py * duvx.y + px * duvy.y;
    // t and b are the gradients of u and v times this.
    float area = dot(n, cross(dpx, dpy));
    // Parallax occlusion: down the view ray to where it meets the height. A point `h` units
    // deep lies `h / (eye · n)` along the ray, which moves the UVs by its dot with the gradients.
    float facing = max(dot(eye, n), 0.2);
    vec2 reach = abs(area) > 1e-12
        ? -parallaxDepth / facing * vec2(dot(t, eye), dot(b, eye)) / area
        : vec2(0.0);
    float layers = mix(32.0, 8.0, facing);
    float step = 1.0 / layers;
    vec2 uv = fragTexCoord;
    float layer = 0.0;
    float depth = 1.0 - textureGrad(texture2, uv, duvx, duvy).b;
    vec2 lastUv = uv;
    float lastLayer = 0.0;
    float lastDepth = depth;
    for (int i = 0; i < 32; i++) {
        if (layer >= depth) {
            break;
        }
        lastUv = uv;
        lastLayer = layer;
        lastDepth = depth;
        layer += step;
        uv = fragTexCoord + reach * layer;
        depth = 1.0 - textureGrad(texture2, uv, duvx, duvy).b;
    }
    // Between the last two steps, where the ray crossed the height.
    float after = depth - layer;
    float before = lastDepth - lastLayer;
    float weight = abs(after - before) > 1e-6 ? after / (after - before) : 0.0;
    uv = mix(uv, lastUv, clamp(weight, 0.0, 1.0));

    vec4 m = textureGrad(texture2, uv, duvx, duvy);
    vec2 xy = m.xy * 2.0 - 1.0;
    float scale = inversesqrt(max(max(dot(t, t), dot(b, b)), 1e-20));
    // Pictures are stored top row first: their green points up, against growing V.
    vec3 tangent = vec3(xy.x, -xy.y, sqrt(max(1.0 - dot(xy, xy), 0.0)));
    vec3 bumped = normalize(mat3(t * scale, b * scale, n) * tangent);
    vec3 light = normalize(eye + vec3(0.0, 1.5, 0.0));
    float shade = clamp(1.0 + relief * (dot(bumped, light) - dot(n, light)), 0.3, 1.7);
    shade *= 1.0 - cavity * (1.0 - m.b);
    vec3 halfway = normalize(light + eye);
    float spec = shine * m.a * pow(max(dot(bumped, halfway), 0.0), mix(12.0, 80.0, m.a));
    return Relief(uv, shade, spec, bumped, m.a);
}
// Open-Pod Nitro: the detail texture (detail.rs), a fine grain mapped by the place in the world
// (so it repeats over the whole track whatever the atlas), what the light is multiplied by. It
// is strongest close up, where the HD pages are magnified, and gone from DETAIL_FAR; the
// picture's mipmaps fade to its mean on their own as well. Computed everywhere: the samples
// need the screen derivatives, which a branch on the depth would leave undefined.
uniform sampler2D texture1;
uniform float detail;
const float DETAIL_NEAR = 3.0;
const float DETAIL_FAR = 25.0;
// Units per repeat of the coarse and the fine layer; a ratio far from a whole number keeps
// their repeats from lining up.
const float DETAIL_COARSE = 2.3;
const float DETAIL_FINE = 0.61;
float detailGrain(vec3 at, vec3 w) {
    return w.x * texture(texture1, at.zy).r + w.y * texture(texture1, at.xz).r
        + w.z * texture(texture1, at.xy).r - 0.5;
}
float detailShade() {
    // Triplanar: the face's normal in the world weighs the three planar projections.
    vec3 wn = abs(normalize(cross(dFdx(fragWorld), dFdy(fragWorld))));
    vec3 w = wn * wn * wn * wn;
    w /= max(w.x + w.y + w.z, 1e-6);
    float grain = 0.45 * detailGrain(fragWorld / DETAIL_COARSE, w)
        + 0.55 * detailGrain(fragWorld / DETAIL_FINE, w);
    float near = detail * (1.0 - smoothstep(DETAIL_NEAR, DETAIL_FAR, fragDepth));
    return max(1.0 + 2.0 * near * grain, 0.0);
}
#endif
// Glide (PODX3DFX): above the plain colour the light adds grey, 4 per row of 1/32.
const float GLIDE_GREY = 128.0 / 255.0;
const vec2 STIPPLE_BAND = vec2(0.1, 0.25);
// The light index of the plain colour, `s` = 1, and the brightest `s`.
const float PLAIN_LIGHT = 8192.0;
const float FULL_LIGHT = 2.0;
void main() {
#ifdef RELIEF
    Relief surface = reliefAt();
    vec4 texel = textureGrad(texture0, surface.uv, dFdx(fragTexCoord), dFdy(fragTexCoord));
#else
    vec4 texel = texture(texture0, fragTexCoord);
#endif
    if (fragColor.a < 0.5 && max(texel.r, max(texel.g, texel.b)) < 0.5 / 255.0) {
        discard;
    }
    // open_pod_mesh::STIPPLE_ALPHA: PODMMX's checkerboard filler writes every other pixel.
    bool stippled = fragColor.a > STIPPLE_BAND.x && fragColor.a < STIPPLE_BAND.y;
    if (stippled && ((int(gl_FragCoord.x) ^ int(gl_FragCoord.y)) & 1) == 0) {
        discard;
    }
    bool unlit = fragColor.a > 0.25 && fragColor.a < 0.75;
    if (gameView != 0 && fragDepth > drawDistance) {
        discard;
    }
    float lamps = lampCount > 0 && !unlit ? headlights(fragWorld) / PLAIN_LIGHT : 0.0;
    // Open-Pod Nitro: the placed lights, by the bumped normal where there is relief, else by the
    // face's (computed outside any branch: it needs the screen derivatives).
    mat3 toWorld = transpose(mat3(matView));
    vec3 eyeWay = normalize(-(toWorld * matView[3].xyz) - fragWorld);
    vec3 faceNormal = normalize(cross(dFdx(fragWorld), dFdy(fragWorld)));
    faceNormal = dot(faceNormal, eyeWay) < 0.0 ? -faceNormal : faceNormal;
#ifdef RELIEF
    vec3 placedNormal = normalize(toWorld * surface.normal);
    float placedGloss = surface.gloss;
    float placedShine = shine;
#else
    vec3 placedNormal = faceNormal;
    float placedGloss = 0.0;
    float placedShine = 0.0;
#endif
    vec3 extra = vec3(lamps);
    if (placedCount > 0 && !unlit) {
        extra += placedLamps(fragWorld, placedNormal, faceNormal, eyeWay, placedGloss, placedShine);
    }
    if (shapes != 0) {
        float baked = glide != 0 ? fragAlpha.g : 2.0 * fragColor.g;
        vec3 white = unlit ? vec3(1.0) : shapesColor(fragWorld, faceNormal, baked, extra);
        finalColor = vec4(white, 1.0);
        return;
    }
    vec3 lit;
    if (glide != 0) {
        vec3 alpha = min(fragAlpha + extra, 1.0);
        vec3 grey = min(fragGrey + (fragAlpha + extra - alpha), FULL_LIGHT - 1.0);
        lit = min(texel.rgb * alpha + GLIDE_GREY * grey + emissive, 1.0);
    } else {
        vec3 s = min(2.0 * fragColor.rgb + extra, FULL_LIGHT);
        if (gameView != 0 && !unlit) {
            s = max(s + max(fragDepth - fogStart, 0.0) * fogRate, 0.0);
        }
        vec3 above = max(s - 1.0, 0.0);
        lit = texel.rgb * min(s, 1.0) + (1.0 - texel.rgb) * above;
    }
#ifdef RELIEF
    // The reflection follows the light the texel gets (lamps, fog), as its colour does.
    float level = dot(lit, vec3(1.0)) / max(dot(texel.rgb, vec3(1.0)), 0.15);
    lit = min(lit * surface.shade * detailShade() + surface.spec * clamp(level, 0.0, 1.0), 1.0);
#endif
    finalColor = vec4(lit * colDiffuse.rgb, colDiffuse.a);
}
"
);

/// Vertex shader of the 3dfx mirror faces: the vertex light (`light::mirror_light`), in the game
/// view fogged by its depth, gives the grey (`light::mirror_grey`), interpolated as Glide does. The
/// fog only takes the grey: the texel stays.
pub(crate) const MIRROR_VS: &str = concat!(
    headlights_glsl!(),
    r"
in vec3 vertexPosition;
in vec2 vertexTexCoord;
in vec4 vertexColor;
uniform mat4 matProjection;
uniform mat4 matView;
uniform mat4 matModel;
uniform int gameView;
uniform float fogStart;
uniform float fogRate;
uniform float lightStep;
centroid out vec2 fragTexCoord;
out vec4 fragColor;
out float fragDepth;
const float MAX_LIGHT = 16382.0;
void main() {
    fragTexCoord = vertexTexCoord;
    vec4 world = matModel * vec4(vertexPosition, 1.0);
    fragDepth = -(matView * world).z;
    float light = vertexColor.g * 255.0 * lightStep + headlights(world.xyz);
    if (gameView != 0) {
        light += max(fragDepth - fogStart, 0.0) * fogRate;
    }
    int vertex = min(int(clamp(light, 0.0, MAX_LIGHT)) >> 1, 8191) & 32640;
    int grey = vertex < 4096 ? vertex >> 6 : ((vertex >> 6) & 63) + 32;
    fragColor = vec4(vec3(float(grey) / 255.0), vertexColor.a);
    gl_Position = matProjection * (matView * world);
}
"
);

/// Fragment shader of the 3dfx mirror faces: `texel·α + grey`, blended with α over the reflected
/// cars ([`GpuTrack::draw_mirrors`]).
pub(crate) const MIRROR_FS: &str = r"#version 330
centroid in vec2 fragTexCoord;
in vec4 fragColor;
in float fragDepth;
uniform sampler2D texture0;
uniform int gameView;
uniform float drawDistance;
uniform float alpha;
// Open-Pod Nitro: the shapes view, a plain face.
uniform int shapes;
out vec4 finalColor;
void main() {
    if (gameView != 0 && fragDepth > drawDistance) {
        discard;
    }
    vec3 texel = shapes != 0 ? vec3(0.8) : texture(texture0, fragTexCoord).rgb;
    vec3 lit = min(texel * alpha + fragColor.rgb, 1.0);
    finalColor = vec4(lit, alpha);
}
";

/// Fragment shader of the wrong-way sign, PODX3DFX's pass 11 (`open_pod_mesh::light::sign_color`):
/// `texel·α + rgb`, blended over the view by α.
pub(crate) const SIGN_FS: &str = r"#version 330
centroid in vec2 fragTexCoord;
in vec4 fragColor;
uniform sampler2D texture0;
out vec4 finalColor;
void main() {
    vec3 texel = texture(texture0, fragTexCoord).rgb;
    finalColor = vec4(min(texel * fragColor.a + fragColor.rgb, 1.0), fragColor.a);
}
";

/// raylib meshes index vertices with `u16`.
const MAX_VERTICES: usize = u16::MAX as usize;

/// Open-Pod Nitro: an HD texture pack's pictures for one of a scene's atlases, laid out as the
/// atlas (same pages, each `scale` times larger), so every UV stays valid.
#[derive(Clone, Debug)]
pub struct HdTextures {
    /// Colour.
    pub color: RgbaImage,
    /// The relief map: the tangent-space normal's x and y (OpenGL convention, green up) in red
    /// and green, the height in blue (255 the top), the gloss in alpha; `None`: flat, no relief
    /// shader.
    pub relief: Option<RgbaImage>,
}

/// Open-Pod Nitro: how the relief maps show, each 0 (off) to 4, 1 as tuned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReliefLook {
    /// How strongly the normals shade the light.
    pub relief: f32,
    /// How deep the heights look as the view moves.
    pub parallax: f32,
    /// How much the hollows darken.
    pub cavity: f32,
    /// How bright the reflections on glossy texels.
    pub shine: f32,
    /// How strongly the detail texture's grain shows close up (`detail`); the track's only.
    pub detail: f32,
}

impl Default for ReliefLook {
    fn default() -> Self {
        Self {
            relief: 1.0,
            parallax: 1.0,
            cavity: 1.0,
            shine: 1.0,
            detail: 1.0,
        }
    }
}

/// The deepest hollow at `parallax` 1, in units (about metres): a deep crack or panel joint.
const PARALLAX_DEPTH: f32 = 0.02;
/// How much the deepest hollow darkens at `cavity` 1.
const CAVITY: f32 = 0.45;
/// The brightest reflection at `shine` 1.
const SHINE: f32 = 0.6;
/// The grain's strength at `detail` 1: at one standard deviation of the grain, about ±12 % of
/// the light, close up.
const DETAIL: f32 = 0.3;

/// Sets a track shader's shapes view (`shapes_glsl`): 0 off, 1 without rays, 2 with.
pub(crate) fn set_shapes(shader: &mut Shader, shapes: i32) {
    let at = shader.get_shader_location("shapes");
    shader.set_shader_value(at, shapes);
}

/// Sets a relief shader's uniforms (`relief_shaders`) for `look`.
pub(crate) fn set_relief_look(shader: &mut Shader, look: ReliefLook) {
    for (name, value) in [
        ("relief", look.relief),
        ("parallaxDepth", PARALLAX_DEPTH * look.parallax),
        ("cavity", CAVITY * look.cavity),
        ("shine", SHINE * look.shine),
        ("detail", DETAIL * look.detail),
    ] {
        let at = shader.get_shader_location(name);
        shader.set_shader_value(at, value);
    }
}

/// Open-Pod Nitro: HD textures for a track, by index into `TrackScene::atlases`.
#[derive(Clone, Debug, Default)]
pub struct HdTrack {
    /// Per atlas, its HD pictures; missing or `None`: the game's.
    pub atlases: Vec<Option<HdTextures>>,
    /// How the relief maps show.
    pub relief: ReliefLook,
}

/// `vertex_shader` ([`TRACK_VS`] or [`LIT_VS`]) and [`TRACK_FS`] with `RELIEF` defined.
pub(crate) fn relief_shaders(vertex_shader: &str) -> (String, String) {
    let define = |source: &str| source.replacen("#version 330", "#version 330\n#define RELIEF", 1);
    (define(vertex_shader), define(TRACK_FS))
}

/// A track layer on the GPU, or a piece of it.
struct TrackLayer {
    kind: LayerKind,
    sector: usize,
    /// Around the whole layer, in world space: layers do not move.
    bounds: BoundingSphere,
    model: GpuModel,
}

/// A [`TrackScene`] uploaded to the GPU: one texture per atlas, each layer split into models
/// small enough for 16-bit indices, the animated objects and every variant of the animated
/// faces.
pub struct GpuTrack {
    layers: Vec<TrackLayer>,
    /// Per animated object, its pieces, whether it is drawn (a single play can end) and the
    /// sector it is drawn with (`None`: any).
    objects: Vec<(Vec<GpuModel>, bool, Option<usize>)>,
    /// Per decoration that moves, its pieces, whether it is still on the track, and the sector
    /// it is drawn with (`None`: any).
    movable: Vec<(Vec<GpuModel>, bool, Option<usize>)>,
    /// Per animated face group, its sector and per variant its pieces.
    faces: Vec<(usize, Vec<Vec<GpuModel>>)>,
    /// Variant currently shown per face group.
    face_variant: Vec<usize>,
    /// The wrong-way sign's parts, a model each.
    sign: Vec<GpuModel>,
    locations: Locations,
    /// The objects' shader ([`LIT_VS`]): decorations, animated objects and decorations that
    /// move, lit at every draw.
    objects_lit: ObjectShader,
    /// Open-Pod Nitro: the same with relief, for atlases with normal maps.
    objects_relief: Option<ObjectShader>,
    // Materials only borrow these; declared last so they are dropped last.
    _textures: Vec<GpuTexture>,
    /// Open-Pod Nitro: the HD packs' normal maps, then the detail texture.
    _normals: Vec<GpuTexture>,
    /// Open-Pod Nitro: the track shader with relief, for atlases with normal maps.
    relief: Option<(Shader, Locations, LampLocations)>,
    shader: Shader,
    _sign_shader: Shader,
    mirror_shader: Shader,
    mirror_game_view: i32,
    lamps: LampLocations,
    mirror_lamps: LampLocations,
    /// Open-Pod Nitro: the placed lights' ray-traced shadows (`rt.rs`).
    rt: TrackRt,
}

/// The objects' shader and where it takes what the track's shader does not.
struct ObjectShader {
    shader: Shader,
    locations: Locations,
    lamps: LampLocations,
    lit: LitLocations,
}

impl ObjectShader {
    fn load(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        scene: &TrackScene,
        profile: RenderProfile,
        relief: Option<ReliefLook>,
    ) -> Self {
        let (mut shader, locations) =
            load_track_shader(rl, thread, LIT_VS, scene.draw_distance, profile, relief);
        let lit = LitLocations::of(&shader);
        let light = scene.object_light;
        lit.set_light(&mut shader, light.ambient(), light.direction());
        lit.set_view(&mut shader, SpecularView::Off);
        Self {
            lamps: LampLocations::of(&shader),
            lit,
            shader,
            locations,
        }
    }
}

/// Open-Pod Nitro: the objects' shaders, plain and with relief.
fn object_shaders<'s>(
    plain: &'s mut ObjectShader,
    relief: &'s mut Option<ObjectShader>,
) -> impl Iterator<Item = &'s mut ObjectShader> {
    std::iter::once(plain).chain(relief)
}

struct Locations {
    game_view: i32,
    fog_start: i32,
    fog_rate: i32,
    draw_distance: i32,
}

/// Where a shader takes the headlights (`headlights_glsl`).
struct LampLocations {
    count: i32,
    position: i32,
    axis: i32,
    shape: i32,
}

impl LampLocations {
    fn of(shader: &Shader) -> Self {
        Self {
            count: shader.get_shader_location("lampCount"),
            position: shader.get_shader_location("lampPosition"),
            axis: shader.get_shader_location("lampAxis"),
            shape: shader.get_shader_location("lampShape"),
        }
    }

    fn set(&self, shader: &mut Shader, lamps: &[Headlight]) {
        let lamps = &lamps[..lamps.len().min(MAX_HEADLIGHTS)];
        shader.set_shader_value(self.count, lamps.len() as i32);
        if lamps.is_empty() {
            return;
        }
        let all = |of: fn(&Headlight) -> Vec3| -> Vec<Vector3> {
            lamps.iter().map(|lamp| vec3(of(lamp))).collect()
        };
        shader.set_shader_value_v(self.position, &all(|lamp| lamp.position));
        shader.set_shader_value_v(self.axis, &all(|lamp| lamp.axis));
        let shapes = all(|lamp| Vec3::new(lamp.radius, lamp.tan2, lamp.intensity));
        shader.set_shader_value_v(self.shape, &shapes);
    }
}

/// What a model is drawn with; Open-Pod Nitro: with relief, its maps.
#[derive(Clone, Copy)]
struct Look<'s> {
    texture: &'s GpuTexture,
    shader: &'s Shader,
    maps: Option<Maps<'s>>,
}

impl Look<'_> {
    fn dress(&self, model: &mut GpuModel) {
        model.set_material(self.texture, self.shader);
        if let Some((normal, detail)) = self.maps {
            model.set_relief_maps(normal, detail);
        }
    }
}

/// A mesh uploaded in pieces the GPU takes.
fn upload_pieces(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    mesh: &TriMesh,
    look: Look<'_>,
) -> Result<Vec<GpuModel>, RenderError> {
    mesh.split(MAX_VERTICES)
        .iter()
        .map(|piece| {
            let mut model = GpuModel::upload(rl, thread, piece, Mat4::IDENTITY)?;
            look.dress(&mut model);
            Ok(model)
        })
        .collect()
}

/// A game object's mesh uploaded in pieces for the objects' shader, each vertex with its
/// vertex of `lit`.
fn upload_lit_pieces(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    (mesh, lit): (&TriMesh, &DynamicLighting),
    look: Look<'_>,
) -> Result<Vec<GpuModel>, RenderError> {
    let vertices = lit.lit_vertices();
    mesh.split_with_sources(MAX_VERTICES)
        .iter()
        .map(|(piece, from)| {
            let piece_vertices: Vec<LitVertex> = from.iter().map(|&i| vertices[i]).collect();
            let mut model =
                GpuModel::upload_lit(rl, thread, piece, &piece_vertices, Mat4::IDENTITY)?;
            look.dress(&mut model);
            Ok(model)
        })
        .collect()
}

/// The wrong-way sign, uploaded whole so that its colours follow the part's vertices.
fn upload_sign(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    scene: &TrackScene,
    textures: &[GpuTexture],
) -> Result<(Shader, Vec<GpuModel>), RenderError> {
    let shader = rl.load_shader_from_memory(thread, Some(TRACK_VS), Some(SIGN_FS));
    let sign = scene
        .wrong_way
        .iter()
        .flat_map(|sign| &sign.parts)
        .map(|part| {
            let mut model = GpuModel::upload(rl, thread, &part.mesh, Mat4::IDENTITY)?;
            model.set_material(&textures[part.atlas], &shader);
            Ok(model)
        })
        .collect::<Result<Vec<_>, RenderError>>()?;
    Ok((shader, sign))
}

/// What a track is drawn for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackView {
    /// The race's look: its fog and far plane.
    Game,
    /// The whole track, unfogged, as the viewer shows it.
    Viewer,
}

impl GpuTrack {
    /// Uploads every layer of `scene`.
    pub fn upload(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        scene: &TrackScene,
        profile: RenderProfile,
    ) -> Result<Self, RenderError> {
        Self::upload_hd(rl, thread, scene, profile, &HdTrack::default())
    }

    /// Open-Pod Nitro: uploads every layer of `scene`, with `hd`'s pictures in place of the
    /// atlases it gives (mipmapped against shimmering, unless the profile samples the nearest
    /// texel) and, for those with normal maps, the relief shader.
    // Open-Pod Nitro: one line over the limit for the shadows' state (`rt.rs`).
    #[allow(clippy::too_many_lines)]
    pub fn upload_hd(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        scene: &TrackScene,
        profile: RenderProfile,
        hd: &HdTrack,
    ) -> Result<Self, RenderError> {
        let looks = Looks::upload(rl, thread, scene, profile, hd)?;
        let distance = scene.draw_distance;
        let (shader, locations) = load_track_shader(rl, thread, TRACK_VS, distance, profile, None);
        let objects_lit = ObjectShader::load(rl, thread, scene, profile, None);
        let objects_relief = (looks.relief.is_some())
            .then(|| ObjectShader::load(rl, thread, scene, profile, Some(hd.relief)));
        let look = |a: usize| looks.of(a, &shader, looks.relief.as_ref().map(|(s, _, _)| s));
        let object_look = |a: usize| {
            let relief = objects_relief.as_ref().map(|objects| &objects.shader);
            looks.of(a, &objects_lit.shader, relief)
        };

        let (mirror_shader, mirror_game_view) = load_mirror_shader(rl, thread, scene.draw_distance);

        let mut layers = Vec::new();
        for layer in &scene.layers {
            let models = match (&layer.lit, layer.kind) {
                (Some(lit), _) => {
                    upload_lit_pieces(rl, thread, (&layer.mesh, lit), object_look(layer.atlas))?
                }
                (None, LayerKind::Mirror) => {
                    let mirror = Look {
                        shader: &mirror_shader,
                        maps: None,
                        ..look(layer.atlas)
                    };
                    upload_pieces(rl, thread, &layer.mesh, mirror)?
                }
                (None, LayerKind::Road | LayerKind::Decoration) => {
                    upload_pieces(rl, thread, &layer.mesh, look(layer.atlas))?
                }
            };
            let bounds = BoundingSphere::around(&layer.mesh.positions);
            layers.extend(models.into_iter().map(|model| TrackLayer {
                kind: layer.kind,
                sector: layer.sector,
                bounds,
                model,
            }));
        }
        let mut upload_lit = |mesh: &TriMesh, lit: &DynamicLighting, atlas: usize| {
            upload_lit_pieces(rl, thread, (mesh, lit), object_look(atlas))
        };
        let mut objects = Vec::new();
        for object in &scene.animated_objects {
            let models = upload_lit(&object.mesh, &object.lit, object.atlas)?;
            objects.push((models, true, object.sector));
        }
        let mut movable = Vec::new();
        for object in &scene.movable_objects {
            let mut models = upload_lit(&object.mesh, &object.lit, object.atlas)?;
            for model in &mut models {
                model.set_transform(object.placed);
            }
            movable.push((models, true, None));
        }
        let faces = scene
            .animated_faces
            .iter()
            .map(|f| {
                let variants = f
                    .variants
                    .iter()
                    .map(|v| upload_pieces(rl, thread, v, look(f.atlas)));
                Ok((f.sector, variants.collect::<Result<Vec<_>, _>>()?))
            })
            .collect::<Result<Vec<_>, RenderError>>()?;
        let (sign_shader, sign) = upload_sign(rl, thread, scene, &looks.textures)?;
        let lamps = LampLocations::of(&shader);
        let mirror_lamps = LampLocations::of(&mirror_shader);
        log::debug!(
            "uploaded {} track models, {} animated objects",
            layers.len(),
            objects.len()
        );
        Ok(Self {
            rt: TrackRt::of(&shader, looks.relief.as_ref().map(|(relief, _, _)| relief)),
            face_variant: vec![0; faces.len()],
            layers,
            objects,
            movable,
            faces,
            sign,
            locations,
            _textures: looks.textures,
            _normals: looks.normals,
            relief: looks.relief,
            objects_lit,
            objects_relief,
            shader,
            _sign_shader: sign_shader,
            mirror_shader,
            mirror_game_view,
            lamps,
            mirror_lamps,
        })
    }

    /// Moves the animated objects to where `shown` puts their placement (by its number; `None`
    /// hides it) and the animated faces to `seconds` after the start (see
    /// `open_pod_mesh::animation`).
    pub fn animate(
        &mut self,
        scene: &TrackScene,
        shown: impl Fn(usize) -> Option<AnimationFrame>,
        seconds: f32,
    ) {
        for ((models, drawn, _), object) in self.objects.iter_mut().zip(&scene.animated_objects) {
            let pose = shown(object.placement).map(|at| object.pose(at));
            *drawn = pose.is_some();
            for model in models.iter_mut() {
                model.set_transform(pose.unwrap_or(Mat4::IDENTITY));
            }
        }
        for (variant, faces) in self.face_variant.iter_mut().zip(&scene.animated_faces) {
            *variant = faces.variant_at(seconds);
        }
    }

    /// Puts decoration `k` of [`TrackScene::movable_objects`] where it is now, in `sector`;
    /// `None` takes it off the track.
    pub fn place_object(&mut self, k: usize, at: Option<Mat4>, sector: Option<usize>) {
        if let Some((models, shown, drawn_with)) = self.movable.get_mut(k) {
            *shown = at.is_some();
            *drawn_with = sector;
            if let Some(transform) = at {
                for model in models {
                    model.set_transform(transform);
                }
            }
        }
    }

    /// How the objects take the view, for the next draws: the game relights them at every
    /// draw for the camera's direction.
    pub fn set_object_view(&mut self, view: SpecularView) {
        for objects in object_shaders(&mut self.objects_lit, &mut self.objects_relief) {
            objects.lit.set_view(&mut objects.shader, view);
        }
    }

    /// Switches the game's view: race fog and the far plane.
    pub fn set_view(&mut self, view: TrackView) {
        let game = i32::from(view == TrackView::Game);
        self.shader.set_shader_value(self.locations.game_view, game);
        if let Some((shader, locations, _)) = &mut self.relief {
            shader.set_shader_value(locations.game_view, game);
        }
        for objects in object_shaders(&mut self.objects_lit, &mut self.objects_relief) {
            let game_view = objects.locations.game_view;
            objects.shader.set_shader_value(game_view, game);
        }
        self.mirror_shader
            .set_shader_value(self.mirror_game_view, game);
    }

    /// The headlights burning now, in the world.
    pub fn set_headlights(&mut self, lamps: &[Headlight]) {
        self.lamps.set(&mut self.shader, lamps);
        if let Some((shader, _, locations)) = &mut self.relief {
            locations.set(shader, lamps);
        }
        for objects in object_shaders(&mut self.objects_lit, &mut self.objects_relief) {
            objects.lamps.set(&mut objects.shader, lamps);
        }
        self.mirror_lamps.set(&mut self.mirror_shader, lamps);
    }

    /// Open-Pod Nitro: the placed lights to draw with, at most `MAX_PLACED_LAMPS` (the rest are
    /// left out): [`nearest_placed_lamps`] picks them. The mirror faces take none.
    ///
    /// The uniforms' places are looked up at each call (a few lookups a view, only with placed
    /// lights): the prototype keeps `upload_hd` untouched.
    pub fn set_placed_lamps(&mut self, lamps: &[PlacedLamp]) {
        PlacedLocations::of(&self.shader).set(&mut self.shader, lamps);
        self.rt.set(&mut self.shader);
        if let Some((shader, _, _)) = &mut self.relief {
            PlacedLocations::of(shader).set(shader, lamps);
            self.rt.set(shader);
        }
        for objects in object_shaders(&mut self.objects_lit, &mut self.objects_relief) {
            PlacedLocations::of(&objects.shader).set(&mut objects.shader, lamps);
            self.rt.set(&mut objects.shader);
        }
    }

    /// Open-Pod Nitro: switches the placed lights' ray-traced shadows (`[lighting] shadows`);
    /// the first time on, builds `scene`'s BVH (`bvh.rs`) and uploads it. Gives whether they are
    /// on: never in an OpenGL 3.3 build ([`crate::shadows_supported`]), where the lamps light as
    /// before.
    pub fn set_placed_shadows(&mut self, scene: &TrackScene, on: bool) -> bool {
        let on = self.rt.enable(scene, on);
        self.rt.set(&mut self.shader);
        if let Some((shader, _, _)) = &mut self.relief {
            self.rt.set(shader);
        }
        for objects in object_shaders(&mut self.objects_lit, &mut self.objects_relief) {
            self.rt.set(&mut objects.shader);
        }
        on
    }

    /// Open-Pod Nitro: switches the shapes view: the track in one white, without its pictures.
    /// The first time on, a build that traces builds `scene`'s BVH for the light of the sky.
    pub fn set_shapes(&mut self, scene: &TrackScene, on: bool) {
        let traced = on && self.rt.prepare(scene);
        let shapes = if traced { 2 } else { i32::from(on) };
        set_shapes(&mut self.shader, shapes);
        set_shapes(&mut self.mirror_shader, shapes);
        self.rt.set(&mut self.shader);
        if let Some((shader, _, _)) = &mut self.relief {
            set_shapes(shader, shapes);
            self.rt.set(shader);
        }
        for objects in object_shaders(&mut self.objects_lit, &mut self.objects_relief) {
            set_shapes(&mut objects.shader, shapes);
            self.rt.set(&mut objects.shader);
        }
    }

    /// Draws the layers of the kinds `shows` and the route sectors `sectors` accepts. Animated
    /// faces belong to the road toggle, animated objects and moving decorations to the
    /// decoration toggle; each is drawn with its sector. `culling` leaves out layers only: the
    /// rest are few.
    pub fn draw(
        &self,
        d: &mut impl RaylibDraw3D,
        shows: impl Fn(LayerKind) -> bool,
        sectors: impl Fn(usize) -> bool,
        fill: FillMode,
        culling: Culling<'_>,
    ) {
        let drawn = (self.layers.iter())
            .filter(|layer| layer.kind != LayerKind::Mirror)
            .filter(|layer| shows(layer.kind) && sectors(layer.sector))
            .filter(|layer| culling.keeps(layer.bounds));
        for layer in drawn {
            layer.model.draw(d, fill);
        }
        if shows(LayerKind::Road) {
            let faces = self.faces.iter().zip(&self.face_variant);
            for ((_, variants), &v) in faces.filter(|((sector, _), _)| sectors(*sector)) {
                for model in &variants[v] {
                    model.draw(d, fill);
                }
            }
        }
        if shows(LayerKind::Decoration) {
            // Each with its sector, as `drawSector` does (§8.2).
            let drawn = |&&(_, shown, sector): &&(Vec<GpuModel>, bool, Option<usize>)| {
                shown && sector.is_none_or(&sectors)
            };
            for (models, _, _) in self.objects.iter().chain(&self.movable).filter(drawn) {
                for model in models {
                    model.draw(d, fill);
                }
            }
        }
        if shows(LayerKind::Mirror) {
            self.draw_mirrors(d, sectors, fill, culling, |_| {});
        }
    }

    /// Draws the mirror faces of the route sectors `sectors` accepts, over what `reflected`
    /// draws; after the rest of the track, whose depth hides both. Nothing without such a face.
    ///
    /// ```text
    /// 1. the faces in black, no depth   nothing else may show through, such as the sky
    /// 2. the reflected cars             behind the faces, so the faces' depth would hide them
    /// 3. the faces, blended by α
    /// ```
    pub fn draw_mirrors<D: RaylibDraw3D>(
        &self,
        d: &mut D,
        sectors: impl Fn(usize) -> bool,
        fill: FillMode,
        culling: Culling<'_>,
        reflected: impl FnOnce(&mut D),
    ) {
        let faces: Vec<&GpuModel> = (self.layers.iter())
            .filter(|layer| layer.kind == LayerKind::Mirror && sectors(layer.sector))
            .filter(|layer| culling.keeps(layer.bounds))
            .map(|layer| &layer.model)
            .collect();
        if faces.is_empty() {
            return;
        }

        set_depth_writes(Switch::Off);
        set_black_out(Switch::On);
        for model in &faces {
            model.draw(d, fill);
        }
        set_black_out(Switch::Off);
        set_depth_writes(Switch::On);

        reflected(d);

        for model in &faces {
            model.draw(d, fill);
        }
    }
}

impl GpuTrack {
    /// Draws frame `frame` of the wrong-way sign through `to_world` (`open_pod_mesh::sign_frame`) over
    /// everything drawn before, as PODX3DFX's pass 11: no depth test, the parts and their faces in
    /// the file's order, back faces culled, each blended by its α and relit in its pose
    /// (`open_pod_mesh::WrongWaySign::colors`).
    pub fn draw_wrong_way(
        &mut self,
        d: &mut impl RaylibDraw3D,
        scene: &TrackScene,
        place: SignPlace,
        (to_world, frame): (Mat4, usize),
    ) {
        let Some(sign) = &scene.wrong_way else {
            return;
        };
        set_depth_test(Switch::Off);
        for (k, (model, part)) in self.sign.iter_mut().zip(&sign.parts).enumerate() {
            let Some(&pose) = part.poses.get(frame) else {
                continue;
            };
            model.set_transform(to_world * pose);
            model.set_colors(&sign.colors(k, frame, place));
            model.draw(d, FillMode::Solid);
        }
        set_depth_test(Switch::On);
    }
}

/// Open-Pod Nitro: a relief model's normal map and detail texture.
type Maps<'s> = (&'s GpuTexture, &'s GpuTexture);

/// Open-Pod Nitro: the atlases' textures, `hd`'s in place of the game's where it gives some,
/// the normal maps and the relief shader that reads them.
struct Looks {
    textures: Vec<GpuTexture>,
    normals: Vec<GpuTexture>,
    /// Per atlas, its normal map's index in `normals`.
    normal_of: Vec<Option<usize>>,
    /// The detail texture's index in `normals`, after the normal maps; the relief shader reads
    /// it with them.
    detail: Option<usize>,
    relief: Option<(Shader, Locations, LampLocations)>,
}

impl Looks {
    fn upload(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        scene: &TrackScene,
        profile: RenderProfile,
        hd: &HdTrack,
    ) -> Result<Self, RenderError> {
        let filtering = filtering(profile);
        let hd_filtering = hd_filtering(profile);
        let hd_of = |a: usize| hd.atlases.get(a).and_then(Option::as_ref);
        let textures = (scene.atlases.iter().enumerate())
            .map(|(a, atlas)| match hd_of(a) {
                Some(pictures) => GpuTexture::upload(rl, thread, &pictures.color, hd_filtering),
                None => GpuTexture::upload(rl, thread, atlas.image(), filtering),
            })
            .collect::<Result<Vec<_>, _>>()?;
        // Per atlas, its normal map's index in `normals`.
        let mut normals = Vec::new();
        let mut normal_of = Vec::new();
        for a in 0..scene.atlases.len() {
            normal_of.push(
                match hd_of(a).and_then(|pictures| pictures.relief.as_ref()) {
                    Some(normal) => {
                        normals.push(GpuTexture::upload(rl, thread, normal, hd_filtering)?);
                        Some(normals.len() - 1)
                    }
                    None => None,
                },
            );
        }
        let relief_maps = normals.len();
        let detail = if relief_maps == 0 {
            None
        } else {
            let image = crate::detail::detail_image();
            normals.push(GpuTexture::upload(rl, thread, &image, hd_filtering)?);
            Some(relief_maps)
        };
        let relief = (!normals.is_empty()).then(|| {
            let (shader, locations) = load_track_shader(
                rl,
                thread,
                TRACK_VS,
                scene.draw_distance,
                profile,
                Some(hd.relief),
            );
            let lamps = LampLocations::of(&shader);
            (shader, locations, lamps)
        });
        Ok(Self {
            textures,
            normals,
            normal_of,
            detail,
            relief,
        })
    }

    /// How atlas `a`'s models are drawn: by `plain` without a normal map, else by `relief`.
    fn of<'s>(&'s self, a: usize, plain: &'s Shader, relief: Option<&'s Shader>) -> Look<'s> {
        let texture = &self.textures[a];
        match (self.normal_of[a], relief, self.detail) {
            (Some(n), Some(shader), Some(d)) => Look {
                texture,
                shader,
                maps: Some((&self.normals[n], &self.normals[d])),
            },
            _ => Look {
                texture,
                shader: plain,
                maps: None,
            },
        }
    }
}

/// Switches between drawing everything black, by the blend factors (`ZERO, ZERO`), and the usual
/// alpha blending.
fn set_black_out(switch: Switch) {
    use raylib::ffi::rlBlendMode::{RL_BLEND_ALPHA, RL_BLEND_CUSTOM};
    use raylib::ffi::{RL_FUNC_ADD, RL_ZERO};
    let mode = match switch {
        Switch::On => RL_BLEND_CUSTOM,
        Switch::Off => RL_BLEND_ALPHA,
    };
    // SAFETY: these only change GL state; the window exists while a scene is being drawn.
    #[allow(unsafe_code)]
    unsafe {
        raylib::ffi::rlDrawRenderBatchActive();
        raylib::ffi::rlSetBlendFactors(RL_ZERO as i32, RL_ZERO as i32, RL_FUNC_ADD as i32);
        raylib::ffi::rlSetBlendMode(mode as i32);
    }
}

/// Switches the depth test after drawing what is queued.
fn set_depth_test(switch: Switch) {
    // SAFETY: these only change GL state; the window exists while a scene is being drawn.
    #[allow(unsafe_code)]
    unsafe {
        raylib::ffi::rlDrawRenderBatchActive();
        if switch == Switch::On {
            raylib::ffi::rlEnableDepthTest();
        } else {
            raylib::ffi::rlDisableDepthTest();
        }
    }
}

/// The shader of the track's road (`vertex_shader` [`TRACK_VS`]) or objects ([`LIT_VS`]), set
/// for `profile`, outside the game view.; with
/// `relief`, Open-Pod Nitro's variant that shades by a relief map so.
fn load_track_shader(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    vertex_shader: &str,
    draw_distance: f32,
    profile: RenderProfile,
    relief: Option<ReliefLook>,
) -> (Shader, Locations) {
    // Open-Pod Nitro: through `rt.rs`, as GLSL 4.30 with the shadow rays in an OpenGL 4.3 build.
    let mut shader = match relief {
        None => crate::rt::load_track_program(rl, thread, vertex_shader, TRACK_FS),
        Some(look) => {
            let (vs, fs) = relief_shaders(vertex_shader);
            let mut shader = crate::rt::load_track_program(rl, thread, &vs, &fs);
            set_relief_look(&mut shader, look);
            shader
        }
    };
    let locations = Locations {
        game_view: shader.get_shader_location("gameView"),
        fog_start: shader.get_shader_location("fogStart"),
        fog_rate: shader.get_shader_location("fogRate"),
        draw_distance: shader.get_shader_location("drawDistance"),
    };
    shader.set_shader_value(locations.fog_start, light::FOG_START);
    // Light index per unit → `s` per unit (`s` = 1 at the plain colour, index 8192).
    let fog_rate = light::fog_rate(profile) / light::PLAIN_LIGHT;
    shader.set_shader_value(locations.fog_rate, fog_rate);
    shader.set_shader_value(locations.draw_distance, draw_distance);
    shader.set_shader_value(locations.game_view, 0i32);
    let glide = shader.get_shader_location("glide");
    shader.set_shader_value(glide, i32::from(profile == RenderProfile::Glide));
    (shader, locations)
}
/// The shader of the mirror faces, and the location of its game view switch.
fn load_mirror_shader(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    draw_distance: f32,
) -> (Shader, i32) {
    let mut shader = rl.load_shader_from_memory(thread, Some(MIRROR_VS), Some(MIRROR_FS));
    let game_view = shader.get_shader_location("gameView");
    let distance = shader.get_shader_location("drawDistance");
    let alpha = shader.get_shader_location("alpha");
    shader.set_shader_value(game_view, 0i32);
    // The fog in light index units: none, as the 3dfx build has none.
    let fog_start = shader.get_shader_location("fogStart");
    let fog_rate = shader.get_shader_location("fogRate");
    let light_step = shader.get_shader_location("lightStep");
    shader.set_shader_value(fog_start, light::FOG_START);
    shader.set_shader_value(fog_rate, light::fog_rate(RenderProfile::Glide));
    shader.set_shader_value(light_step, light::MIRROR_LIGHT_STEP as f32);
    shader.set_shader_value(distance, draw_distance);
    shader.set_shader_value(alpha, light::MIRROR_ALPHA);
    (shader, game_view)
}

/// Texture sampling of a render profile.
/// Open-Pod Nitro: the filtering of HD pictures, mipmapped and anisotropic but where the profile
/// samples the nearest texel.
pub(crate) fn hd_filtering(profile: RenderProfile) -> Filtering {
    match filtering(profile) {
        Filtering::Nearest => Filtering::Nearest,
        Filtering::Bilinear | Filtering::Trilinear | Filtering::Anisotropic => {
            Filtering::Anisotropic
        }
    }
}

pub(crate) fn filtering(profile: RenderProfile) -> Filtering {
    match profile {
        RenderProfile::Software => Filtering::Nearest,
        RenderProfile::Glide => Filtering::Bilinear,
    }
}
