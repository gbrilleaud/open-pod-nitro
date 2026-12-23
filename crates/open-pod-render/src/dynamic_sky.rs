// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: the dynamic sky, procedural and animated, in place of the track's sky plane
//! (`open_pod_nitro::dynamic_sky`). One shader on the box around the eye, no texture: gradient,
//! sun, two layers of drifting clouds, haze, stars, and the events (storms, emissions,
//! lightning) the game passes each frame as a [`SkyMoment`]. [`GpuSky::use_dynamic`] is the hook,
//! beside [`GpuSky::use_picture`]; the panorama, sun flare and the rest are drawn as before.

use glam::{Mat4, Vec2, Vec3};
use open_pod_mesh::TriMesh;
use raylib::prelude::*;

use crate::sky::{SKY_VS, flat_mesh};
use crate::{FillMode, GpuModel, GpuSky, RenderError, convert};

/// The sky's colours from 0 to 1 and its shapes, set once.
#[derive(Clone, Debug, PartialEq)]
pub struct DynamicLook {
    /// Straight up, around 30°, just above the horizon, below it.
    pub zenith: Vec3,
    /// Around 30° elevation.
    pub middle: Vec3,
    /// Just above the horizon.
    pub horizon: Vec3,
    /// Below the horizon.
    pub ground: Vec3,
    /// Towards the sun, renderer axes, unit.
    pub sun: Vec3,
    /// The sun's colour.
    pub sun_color: Vec3,
    /// The disc's radius, radians; 0 hides it.
    pub sun_radius: f32,
    /// The halo's strength.
    pub sun_glow: f32,
    /// Up to two cloud layers, the higher first.
    pub clouds: Vec<CloudLook>,
    /// The haze along the horizon and how much of it.
    pub haze: Vec3,
    /// How much haze, 0 to 1.
    pub haze_amount: f32,
    /// How many stars, 0 to 1, and how bright.
    pub stars: f32,
    /// The stars' brightness.
    pub star_brightness: f32,
    /// The sky's colour at an event's height.
    pub event_color: Vec3,
    /// The clouds' glow in an emission, the flashes' colour in a storm.
    pub event_glow: Vec3,
    /// Whether the events are storms (else emissions): the flashes' colour.
    pub storm_flashes: bool,
    /// The clouds' pace.
    pub animation_speed: f32,
    /// How many far creatures fly (at most 8), their colour, wingspan (radians) and pace.
    pub creatures: u32,
    /// The creatures' colour.
    pub creature_color: Vec3,
    /// Half the creatures' wingspan, radians.
    pub creature_size: f32,
    /// The creatures' pace.
    pub creature_speed: f32,
}

/// One cloud layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CloudLook {
    /// Share of the sky covered, 0 to 1.
    pub coverage: f32,
    /// Opacity of the thickest parts, 0 to 1.
    pub density: f32,
    /// Features per plane height.
    pub scale: f32,
    /// Drift in plane heights per second, renderer `(x, z)`.
    pub velocity: Vec2,
    /// Lit and thick colours.
    pub color: Vec3,
    /// The thick parts' colour.
    pub shade: Vec3,
}

/// The events at one moment (`open_pod_nitro::dynamic_sky::moment`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkyMoment {
    /// How far a storm has closed in, 0 to 1.
    pub storm: f32,
    /// How far an emission has gone, 0 to 1.
    pub emission: f32,
    /// The emission's glow pulse, 0 to 1.
    pub pulse: f32,
    /// A lightning flash, 0 to 1.
    pub flash: f32,
    /// Towards the bolt, renderer axes.
    pub bolt: Vec3,
    /// A number from 0 to 1 that shapes the bolt.
    pub bolt_shape: f32,
}

/// What the game gives for the events, from the race's render clock in seconds.
pub type MomentAt = Box<dyn FnMut(f32) -> SkyMoment>;

pub(crate) const DYNAMIC_SKY_FS: &str = r"#version 330
in vec3 worldPos;
uniform vec3 eye;
uniform float cloudTime;
uniform float seconds;
uniform vec3 zenith;
uniform vec3 middle;
uniform vec3 horizon;
uniform vec3 ground;
uniform vec3 sunDir;
uniform vec3 sunColor;
uniform float sunCos;
uniform float sunGlow;
uniform int layers;
uniform vec4 shape0;
uniform vec2 velocity0;
uniform vec3 color0;
uniform vec3 shade0;
uniform vec4 shape1;
uniform vec2 velocity1;
uniform vec3 color1;
uniform vec3 shade1;
uniform vec3 hazeColor;
uniform float hazeAmount;
uniform float starDensity;
uniform float starBrightness;
uniform vec3 eventColor;
uniform vec3 eventGlow;
uniform vec3 flashColor;
uniform float storm;
uniform float emission;
uniform float pulse;
uniform float flash;
uniform vec3 boltDir;
uniform float boltShape;
uniform int creatures;
uniform vec3 creatureColor;
uniform float creatureSize;
uniform float creatureSpeed;
out vec4 finalColor;
const float PI = 3.14159265;
const float TAU = 6.2831853;

float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}
float hash13(vec3 p3) {
    p3 = fract(p3 * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return fract((p3.x + p3.y) * p3.z);
}
float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash12(i), hash12(i + vec2(1.0, 0.0)), u.x),
               mix(hash12(i + vec2(0.0, 1.0)), hash12(i + vec2(1.0, 1.0)), u.x), u.y);
}
// Sum of octaves, about 0.5 on average; each octave turned so the grid does not show.
float fbm(vec2 p, int octaves) {
    float v = 0.0;
    float a = 0.5;
    mat2 turn = mat2(1.6, 1.2, -1.2, 1.6);
    for (int k = 0; k < 5; k++) {
        if (k >= octaves) {
            break;
        }
        v += a * noise(p);
        p = turn * p + vec2(17.0, 9.0);
        a *= 0.5;
    }
    return v;
}

// One cloud layer over `sky`, seen along `d` (elevation `el` > 0).
vec3 layer(vec3 sky, vec3 d, float el, vec2 plane, vec4 shape, vec2 velocity, vec3 color,
           vec3 shade, float lit, float seed) {
    vec2 p = (plane + velocity * cloudTime) * shape.z + vec2(seed);
    if (emission > 0.0) {
        // The emission churns the clouds: a warp that moves quickly, its strength the emission's.
        vec2 q = p * 0.7;
        p += emission * 0.8 * (vec2(fbm(q + seconds * 0.35, 3), fbm(q - seconds * 0.35 + 5.2, 3)) - 0.5);
    }
    float n = fbm(p, 5);
    float coverage = clamp(shape.x + storm * 0.5 + emission * 0.4, 0.0, 1.0);
    float edge = mix(0.74, 0.26, coverage);
    float alpha = smoothstep(edge - 0.1, edge + 0.14, n) * clamp(shape.y + storm * 0.3 + emission * 0.3, 0.0, 1.0);
    float thick = smoothstep(edge, edge + 0.3, n);
    vec3 c = mix(color, shade, thick * 0.45);
    // Lit edges towards the sun.
    c += sunColor * lit * (1.0 - thick) * 0.35;
    c = mix(c, shade * 0.4, storm * 0.8);
    if (emission > 0.0) {
        // Dark, churning clouds, lit from below where they are thin: the glow shows their shape.
        c = mix(c, eventColor * 0.25, emission * 0.85);
        float under = (1.0 - 0.6 * el) * (1.0 - 0.8 * thick);
        float flicker = 0.5 + 0.5 * noise(p * 2.0 + seconds * 0.8);
        c += eventGlow * emission * (0.3 + 0.9 * pulse) * under * flicker;
    }
    if (flash > 0.0) {
        float towards = pow(max(dot(normalize(d.xz + 1e-5), normalize(boltDir.xz + 1e-5)), 0.0), 3.0);
        c += flashColor * flash * (0.25 + 1.2 * towards) * (0.4 + 0.6 * thick);
    }
    // Thinner towards the horizon, where the plane lies far off.
    return mix(sky, c, alpha * smoothstep(0.0, 0.1, el));
}

void main() {
    vec3 d = normalize(worldPos - eye);
    float el = d.y;
    float up = max(el, 0.0);
    vec3 sky = el >= 0.0
        ? (up < 0.5 ? mix(horizon, middle, smoothstep(0.0, 0.5, up))
                    : mix(middle, zenith, smoothstep(0.5, 1.0, up)))
        : mix(horizon, ground, smoothstep(0.0, 0.2, -el));
    float gloom = max(storm, emission);
    sky = mix(sky, eventColor, storm * 0.8);
    // The emission: the sky turns its colour, darker overhead; a hot band along the horizon.
    sky = mix(sky, eventColor * (1.2 - 0.7 * up), emission * 0.9);
    sky += eventGlow * emission * (0.25 + 0.6 * pulse) * exp(-abs(el) * 6.0);
    // Stars, on a dark sky only.
    if (starDensity > 0.0 && el > 0.0) {
        vec3 cell = d * 300.0;
        vec3 id = floor(cell);
        float h = hash13(id);
        if (h > 1.0 - starDensity * 0.012) {
            vec3 at = id + 0.5 + 0.3 * (vec3(hash13(id + 1.7), hash13(id + 3.1), hash13(id + 5.3)) - 0.5);
            float r = length(cell - at);
            float twinkle = 0.7 + 0.3 * sin(seconds * (2.0 + 3.0 * h) + h * 60.0);
            float dark = 1.0 - smoothstep(0.08, 0.3, dot(sky, vec3(0.2126, 0.7152, 0.0722)));
            sky += vec3(starBrightness * twinkle * dark * smoothstep(0.35, 0.05, r) * smoothstep(0.0, 0.1, el));
        }
    }
    // The sun's halo behind the clouds, its disc too.
    float towardsSun = max(dot(d, sunDir), 0.0);
    float sunLight = 1.0 - 0.85 * gloom;
    sky += sunColor * sunGlow * (0.5 * pow(towardsSun, 64.0) + 0.12 * pow(towardsSun, 6.0)) * sunLight;
    if (sunCos < 1.0) {
        float disc = smoothstep(sunCos - 2e-4, sunCos + 2e-4, dot(d, sunDir));
        sky = mix(sky, sunColor, disc * sunLight);
    }
    if (el > 0.0) {
        // The clouds on a plane above the eye, flattened towards the horizon.
        vec2 plane = d.xz / (el + 0.05);
        float lit = pow(towardsSun, 6.0) * sunLight;
        if (layers > 0) {
            sky = layer(sky, d, el, plane, shape0, velocity0, color0, shade0, lit, 0.0);
        }
        if (layers > 1) {
            sky = layer(sky, d, el, plane, shape1, velocity1, color1, shade1, lit, 41.0);
        }
    }
    // Lightning: a jagged bolt below the clouds at its azimuth, and the whole sky lit a little.
    if (flash > 0.0) {
        sky += flashColor * flash * 0.12;
        float top = 0.2 + 0.2 * boltShape;
        if (el > -0.02 && el < top) {
            float diff = mod(atan(d.z, d.x) - atan(boltDir.z, boltDir.x) + PI, TAU) - PI;
            float wiggle = (fbm(vec2(el * 14.0, boltShape * 50.0), 4) - 0.5) * 0.14
                + (noise(vec2(el * 120.0, boltShape * 17.0)) - 0.5) * 0.012;
            float w = abs(diff - wiggle) * cos(el);
            float core = exp(-w / 0.0012) + 0.25 * exp(-w / 0.01);
            sky += flashColor * core * flash * 1.6 * smoothstep(top, top - 0.04, el);
        }
    }
    // Far creatures, gliding low over the horizon and beating their wings now and then: a
    // V-shaped silhouette each, its path a function of time only.
    for (int i = 0; i < 8; i++) {
        if (i >= creatures || el < 0.0) {
            break;
        }
        float fi = float(i);
        vec4 h = vec4(hash12(vec2(fi, 1.3)), hash12(vec2(fi, 7.1)), hash12(vec2(fi, 3.7)), hash12(vec2(fi, 9.2)));
        float t = seconds * creatureSpeed;
        float az = h.x * TAU + t * 0.03 * (h.y - 0.5) + 0.25 * sin(t * 0.07 + h.z * TAU);
        float e = 0.08 + 0.16 * h.w + 0.03 * sin(t * 0.13 + h.x * 9.0);
        float x = (mod(atan(d.z, d.x) - az + PI, TAU) - PI) * cos(el) / creatureSize;
        float y = (el - e) / creatureSize;
        if (abs(x) < 1.2 && abs(y) < 1.0) {
            // Bursts of beats between glides.
            float beating = smoothstep(0.3, 0.6, sin(t * 0.4 + h.z * 20.0));
            float flap = mix(0.25, sin(seconds * (7.0 + 4.0 * h.y) + h.x * 30.0), beating);
            float ax = abs(x);
            float wing = flap * 0.45 * ax - 0.1 * ax * ax;
            float thick = 0.16 * (1.0 - ax) + 0.04;
            float body = smoothstep(thick, thick * 0.4, abs(y - wing)) * step(ax, 1.0);
            sky = mix(sky, creatureColor, body * smoothstep(0.0, 0.05, el));
        }
    }
    // Haze along the horizon, tinted by the events.
    vec3 haze = mix(hazeColor, eventColor * 1.2, gloom * 0.7) + eventGlow * emission * 0.25 * pulse;
    sky = mix(sky, haze, hazeAmount * (1.0 - smoothstep(0.0, 0.22, abs(el))));
    finalColor = vec4(clamp(sky, 0.0, 1.0), 1.0);
}
";

/// Half size of the box around the eye that carries the sky's pixels.
const BOX_HALF_SIZE: f32 = 10.0;

/// The uniforms set each frame.
struct FrameUniforms {
    eye: i32,
    cloud_time: i32,
    seconds: i32,
    storm: i32,
    emission: i32,
    pulse: i32,
    flash: i32,
    bolt: i32,
    bolt_shape: i32,
}

/// The dynamic sky on the GPU: its box and shader, and where the events come from.
pub(crate) struct DynamicPass {
    model: GpuModel,
    shader: Shader,
    frame: FrameUniforms,
    animation_speed: f32,
    moment_at: MomentAt,
}

impl DynamicPass {
    fn upload(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        look: &DynamicLook,
        moment_at: MomentAt,
    ) -> Result<Self, RenderError> {
        let mut shader = rl.load_shader_from_memory(thread, Some(SKY_VS), Some(DYNAMIC_SKY_FS));
        let set3 = |shader: &mut Shader, name: &str, v: Vec3| {
            let loc = shader.get_shader_location(name);
            shader.set_shader_value(loc, convert::vec3(v));
        };
        set3(&mut shader, "zenith", look.zenith);
        set3(&mut shader, "middle", look.middle);
        set3(&mut shader, "horizon", look.horizon);
        set3(&mut shader, "ground", look.ground);
        set3(&mut shader, "sunDir", look.sun.normalize_or(Vec3::Y));
        set3(&mut shader, "sunColor", look.sun_color);
        set3(&mut shader, "hazeColor", look.haze);
        set3(&mut shader, "eventColor", look.event_color);
        set3(&mut shader, "eventGlow", look.event_glow);
        let flash = if look.storm_flashes {
            look.event_glow
        } else {
            Vec3::ONE.lerp(look.event_glow, 0.4)
        };
        set3(&mut shader, "flashColor", flash);
        set3(&mut shader, "creatureColor", look.creature_color);
        let loc = shader.get_shader_location("creatures");
        shader.set_shader_value(loc, look.creatures.min(8) as i32);
        let set1 = |shader: &mut Shader, name: &str, v: f32| {
            let loc = shader.get_shader_location(name);
            shader.set_shader_value(loc, v);
        };
        let sun_cos = if look.sun_radius > 0.0 {
            look.sun_radius.cos()
        } else {
            // Hidden: past any dot product.
            2.0
        };
        set1(&mut shader, "sunCos", sun_cos);
        set1(&mut shader, "sunGlow", look.sun_glow);
        set1(&mut shader, "hazeAmount", look.haze_amount);
        set1(&mut shader, "starDensity", look.stars);
        set1(&mut shader, "starBrightness", look.star_brightness);
        set1(&mut shader, "creatureSize", look.creature_size);
        set1(&mut shader, "creatureSpeed", look.creature_speed);
        let layers = look.clouds.len().min(2);
        let loc = shader.get_shader_location("layers");
        shader.set_shader_value(loc, layers as i32);
        for (k, cloud) in look.clouds.iter().take(2).enumerate() {
            let loc = shader.get_shader_location(&format!("shape{k}"));
            shader.set_shader_value(
                loc,
                Vector4::new(cloud.coverage, cloud.density, cloud.scale, 0.0),
            );
            let loc = shader.get_shader_location(&format!("velocity{k}"));
            shader.set_shader_value(loc, Vector2::new(cloud.velocity.x, cloud.velocity.y));
            set3(&mut shader, &format!("color{k}"), cloud.color);
            set3(&mut shader, &format!("shade{k}"), cloud.shade);
        }
        let frame = FrameUniforms {
            eye: shader.get_shader_location("eye"),
            cloud_time: shader.get_shader_location("cloudTime"),
            seconds: shader.get_shader_location("seconds"),
            storm: shader.get_shader_location("storm"),
            emission: shader.get_shader_location("emission"),
            pulse: shader.get_shader_location("pulse"),
            flash: shader.get_shader_location("flash"),
            bolt: shader.get_shader_location("boltDir"),
            bolt_shape: shader.get_shader_location("boltShape"),
        };
        let mesh = box_mesh();
        let mut model = GpuModel::upload(rl, thread, &mesh, Mat4::IDENTITY)?;
        model.set_shader(&shader);
        Ok(Self {
            model,
            shader,
            frame,
            animation_speed: look.animation_speed,
            moment_at,
        })
    }

    pub(crate) fn draw<D: RaylibDraw3D + RaylibDraw>(
        &mut self,
        d: &mut D,
        eye: Vec3,
        seconds: f32,
    ) {
        let m = (self.moment_at)(seconds);
        let f = &self.frame;
        let shader = &mut self.shader;
        shader.set_shader_value(f.eye, convert::vec3(eye));
        shader.set_shader_value(f.cloud_time, seconds * self.animation_speed);
        shader.set_shader_value(f.seconds, seconds);
        shader.set_shader_value(f.storm, m.storm);
        shader.set_shader_value(f.emission, m.emission);
        shader.set_shader_value(f.pulse, m.pulse);
        shader.set_shader_value(f.flash, m.flash);
        shader.set_shader_value(f.bolt, convert::vec3(m.bolt));
        shader.set_shader_value(f.bolt_shape, m.bolt_shape);
        self.model.set_transform(Mat4::from_translation(eye));
        self.model.draw(d, FillMode::Solid);
    }
}

/// The box around the eye whose pixels carry the sky.
fn box_mesh() -> TriMesh {
    let b = BOX_HALF_SIZE;
    let corner = |x: f32, y: f32, z: f32| Vec3::new(x * b, y * b, z * b);
    let mut mesh = TriMesh::default();
    // The six faces: the shader takes everything from the position (culling is off).
    for face in [
        [
            (-1., -1., -1.),
            (1., -1., -1.),
            (1., 1., -1.),
            (-1., 1., -1.),
        ],
        [(-1., -1., 1.), (1., -1., 1.), (1., 1., 1.), (-1., 1., 1.)],
        [
            (-1., -1., -1.),
            (-1., -1., 1.),
            (-1., 1., 1.),
            (-1., 1., -1.),
        ],
        [(1., -1., -1.), (1., -1., 1.), (1., 1., 1.), (1., 1., -1.)],
        [(-1., 1., -1.), (1., 1., -1.), (1., 1., 1.), (-1., 1., 1.)],
        [
            (-1., -1., -1.),
            (1., -1., -1.),
            (1., -1., 1.),
            (-1., -1., 1.),
        ],
    ] {
        let quad = face.map(|(x, y, z)| corner(x, y, z));
        mesh.append(&flat_mesh(&quad), Mat4::IDENTITY);
    }
    mesh
}

impl GpuSky {
    /// Open-Pod Nitro: draws the dynamic sky `look` all around the eye in place of the sky plane
    /// (and of a pack's picture), its events from `moment_at`, called each frame with the
    /// race's render clock; the game's panorama stays in front if `keep_panorama`. Sun flare
    /// unchanged.
    pub fn use_dynamic(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        look: &DynamicLook,
        moment_at: MomentAt,
        keep_panorama: bool,
    ) -> Result<(), RenderError> {
        self.dynamic = Some(DynamicPass::upload(rl, thread, look, moment_at)?);
        self.picture = None;
        self.plane = None;
        if !keep_panorama {
            self.panorama = None;
        }
        Ok(())
    }
}
