// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: bloom, a glow around the bright lights of the picture (`[bloom]` in
//! `nitro.toml`, `docs/nitro/raytracing-study.md` phase 2). The views are drawn as before, onto
//! the window; then [`GpuBloom::draw`] copies the window's picture (resolving its MSAA), keeps
//! what is brighter than a threshold, blurs it over a chain of ever smaller pictures and adds
//! it back over each view, under the HUD. The game's drawing is not touched: without it, the
//! picture is the game's.
//!
//! The chain: level 0 is half the window's size, each next one half again ([`LEVELS`]); down
//! the chain each level averages the one above (dual filter), back up each adds its blur to
//! the one above. Level 0's alpha holds the picture's plain luminance and the downward passes
//! average it too, so the smallest level's alpha is a coarse map of the picture's brightness:
//! the glow of a view can depend on how dark it is.

use raylib::ffi;
use raylib::prelude::*;

use crate::{RenderError, Viewport};

/// Levels of the blur chain, from half the window's size: at 2560 × 1440 the smallest is 40 × 22.
const LEVELS: usize = 6;

/// How a view's glow is wanted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BloomLook {
    /// How strong, 0 to 4: 1 the intended look.
    pub intensity: f32,
    /// The brightness (brightest channel, 0 to 1) from which a pixel glows.
    pub threshold: f32,
    /// Whether it glows in every view; otherwise as [`GpuBloom::draw`]'s `tunnel` says, or
    /// where the view is very dark.
    pub everywhere: bool,
}

/// Header of the passes: raylib's default vertex shader feeds them; they place their samples
/// from the pixel's own place in the target, so the quad's texture coordinates are unused.
macro_rules! pass_head {
    () => {
        r"#version 330
in vec2 fragTexCoord;
in vec4 fragColor;
uniform sampler2D texture0;
// The target's size in pixels, the source's texel.
uniform vec2 targetSize;
uniform vec2 sourceTexel;
out vec4 finalColor;
"
    };
}

/// Window picture → level 0: the bright part (soft knee below `threshold`) in rgb, the plain
/// luminance in alpha; 4 bilinear samples, a 4 × 4 box.
pub(crate) const PREFILTER_FS: &str = concat!(
    pass_head!(),
    r"
uniform float threshold;
vec3 bright(vec3 c) {
    float b = max(c.r, max(c.g, c.b));
    float knee = 0.5 * threshold + 1e-4;
    float soft = clamp(b - threshold + knee, 0.0, 2.0 * knee);
    soft = soft * soft / (4.0 * knee);
    return c * (max(soft, b - threshold) / max(b, 1e-4));
}
void main() {
    vec2 uv = gl_FragCoord.xy / targetSize;
    vec2 o = sourceTexel;
    vec3 a = texture(texture0, uv + vec2(-o.x, -o.y)).rgb;
    vec3 b = texture(texture0, uv + vec2(o.x, -o.y)).rgb;
    vec3 c = texture(texture0, uv + vec2(-o.x, o.y)).rgb;
    vec3 d = texture(texture0, uv + vec2(o.x, o.y)).rgb;
    vec3 glow = 0.25 * (bright(a) + bright(b) + bright(c) + bright(d));
    float luma = dot(0.25 * (a + b + c + d), vec3(0.2126, 0.7152, 0.0722));
    finalColor = vec4(glow, luma);
}
"
);

/// Level k → level k + 1: the dual filter's downward kernel, alpha averaged as the colour.
pub(crate) const DOWN_FS: &str = concat!(
    pass_head!(),
    r"
void main() {
    vec2 uv = gl_FragCoord.xy / targetSize;
    vec2 o = sourceTexel;
    vec4 sum = 4.0 * texture(texture0, uv);
    sum += texture(texture0, uv + vec2(-o.x, -o.y));
    sum += texture(texture0, uv + vec2(o.x, -o.y));
    sum += texture(texture0, uv + vec2(-o.x, o.y));
    sum += texture(texture0, uv + vec2(o.x, o.y));
    finalColor = sum / 8.0;
}
"
);

/// Level k + 1 → added to level k: the dual filter's upward kernel; alpha 0 leaves level k's.
pub(crate) const UP_FS: &str = concat!(
    pass_head!(),
    r"
void main() {
    vec2 uv = gl_FragCoord.xy / targetSize;
    vec2 o = sourceTexel;
    vec3 sum = texture(texture0, uv + vec2(-2.0 * o.x, 0.0)).rgb;
    sum += 2.0 * texture(texture0, uv + vec2(-o.x, o.y)).rgb;
    sum += texture(texture0, uv + vec2(0.0, 2.0 * o.y)).rgb;
    sum += 2.0 * texture(texture0, uv + vec2(o.x, o.y)).rgb;
    sum += texture(texture0, uv + vec2(2.0 * o.x, 0.0)).rgb;
    sum += 2.0 * texture(texture0, uv + vec2(o.x, -o.y)).rgb;
    sum += texture(texture0, uv + vec2(0.0, -2.0 * o.y)).rgb;
    sum += 2.0 * texture(texture0, uv + vec2(-o.x, -o.y)).rgb;
    finalColor = vec4(sum / 12.0, 0.0);
}
"
);

/// Level 0 → added over a view: its glow times the intensity and the view's weight. Not
/// everywhere, the weight is the larger of `tunnel` and how dark the view is on average (the
/// smallest level's alpha, 16 samples over the view).
pub(crate) const COMPOSITE_FS: &str = concat!(
    pass_head!(),
    r"
uniform sampler2D brightness;
// The view in the window's pixels, from the bottom left: x, y, width, height.
uniform vec4 view;
uniform float intensity;
uniform float tunnel;
uniform int everywhere;
// Mean luminance from which a view is dark (full glow), and up to which some is left.
const float DARK = 0.07;
const float DIM = 0.13;
void main() {
    vec2 uv = gl_FragCoord.xy / targetSize;
    float weight = 1.0;
    if (everywhere == 0) {
        float mean = 0.0;
        for (int i = 0; i < 4; i++) {
            for (int j = 0; j < 4; j++) {
                vec2 at = view.xy + (vec2(i, j) + 0.5) * 0.25 * view.zw;
                mean += texture(brightness, at / targetSize).a;
            }
        }
        mean /= 16.0;
        weight = max(tunnel, 1.0 - smoothstep(DARK, DIM, mean));
    }
    // Six levels summed: the glow of a lone light comes back at about its own strength.
    vec3 glow = texture(texture0, uv).rgb * (intensity * weight / 3.0);
    finalColor = vec4(glow, 0.0);
}
"
);

/// GL blend factors and equation (`rlSetBlendFactors`).
const GL_ZERO: i32 = 0;
const GL_ONE: i32 = 1;
const GL_FUNC_ADD: i32 = 0x8006;
/// `glBlitFramebuffer`'s colour mask.
const GL_COLOR_BUFFER_BIT: i32 = 0x4000;

/// A pass's shader and where it takes its places.
struct Pass {
    shader: Shader,
    target_size: i32,
    source_texel: i32,
}

impl Pass {
    fn load(rl: &mut RaylibHandle, thread: &RaylibThread, fs: &str) -> Self {
        let shader = rl.load_shader_from_memory(thread, None, Some(fs));
        Self {
            target_size: shader.get_shader_location("targetSize"),
            source_texel: shader.get_shader_location("sourceTexel"),
            shader,
        }
    }
}

/// The window-sized copy and the blur chain.
struct Targets {
    size: (i32, i32),
    scene: RenderTexture2D,
    levels: Vec<RenderTexture2D>,
}

impl Targets {
    fn new(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        size: (i32, i32),
    ) -> Result<Self, RenderError> {
        let mut target = |w: i32, h: i32| -> Result<RenderTexture2D, RenderError> {
            let texture = rl.load_render_texture(thread, w.max(1) as u32, h.max(1) as u32)?;
            texture.set_texture_filter(thread, TextureFilter::TEXTURE_FILTER_BILINEAR);
            texture.set_texture_wrap(thread, TextureWrap::TEXTURE_WRAP_CLAMP);
            Ok(texture)
        };
        let scene = target(size.0, size.1)?;
        let levels = (1..=LEVELS)
            .map(|k| target(size.0 >> k, size.1 >> k))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            size,
            scene,
            levels,
        })
    }
}

/// The bloom's shaders and pictures, for a race.
pub struct GpuBloom {
    look: BloomLook,
    targets: Targets,
    prefilter: Pass,
    threshold: i32,
    down: Pass,
    up: Pass,
    composite: Pass,
    brightness: i32,
    view: i32,
    intensity: i32,
    tunnel: i32,
    everywhere: i32,
}

impl GpuBloom {
    /// The shaders, and pictures for the window's size now (remade if it changes).
    pub fn new(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        look: BloomLook,
    ) -> Result<Self, RenderError> {
        let size = (rl.get_render_width(), rl.get_render_height());
        let targets = Targets::new(rl, thread, size)?;
        let prefilter = Pass::load(rl, thread, PREFILTER_FS);
        let composite = Pass::load(rl, thread, COMPOSITE_FS);
        let location = |name| composite.shader.get_shader_location(name);
        Ok(Self {
            look,
            targets,
            threshold: prefilter.shader.get_shader_location("threshold"),
            brightness: location("brightness"),
            view: location("view"),
            intensity: location("intensity"),
            tunnel: location("tunnel"),
            everywhere: location("everywhere"),
            prefilter,
            down: Pass::load(rl, thread, DOWN_FS),
            up: Pass::load(rl, thread, UP_FS),
            composite,
        })
    }

    /// Adds the glow over the views drawn on the window: each with its place on the screen
    /// and how much it is in a tunnel (0 to 1, when the glow is not everywhere). Call after the
    /// views, before what must not glow (the HUD).
    pub fn draw(
        &mut self,
        d: &mut RaylibDrawHandle<'_>,
        thread: &RaylibThread,
        views: impl IntoIterator<Item = (Viewport, f32)>,
    ) {
        let size = (d.get_render_width(), d.get_render_height());
        if size != self.targets.size {
            match Targets::new(d, thread, size) {
                Ok(targets) => self.targets = targets,
                Err(error) => {
                    log::warn!("Nitro: bloom pictures for {size:?} not made: {error}");
                    return;
                }
            }
        }
        let screen = (d.get_screen_width(), d.get_screen_height());
        self.copy_window();
        self.blur();
        for (viewport, tunnel) in views {
            self.add_over(viewport, tunnel, screen);
        }
    }

    /// The window's picture into `scene`, MSAA resolved.
    #[allow(unsafe_code)]
    fn copy_window(&self) {
        let (w, h) = self.targets.size;
        // SAFETY: rlgl calls on the window's thread inside raylib's drawing; the batch is
        // drawn first so the copy holds every view, and the window's framebuffer is bound back.
        unsafe {
            ffi::rlDrawRenderBatchActive();
            ffi::rlBindFramebuffer(ffi::RL_READ_FRAMEBUFFER, 0);
            ffi::rlBindFramebuffer(ffi::RL_DRAW_FRAMEBUFFER, self.targets.scene.id());
            ffi::rlBlitFramebuffer(0, 0, w, h, 0, 0, w, h, GL_COLOR_BUFFER_BIT);
            ffi::rlBindFramebuffer(ffi::RL_READ_FRAMEBUFFER, 0);
            ffi::rlBindFramebuffer(ffi::RL_DRAW_FRAMEBUFFER, 0);
        }
    }

    /// Bright part down the chain, then each level's blur added to the one above.
    fn blur(&self) {
        let levels = &self.targets.levels;
        let threshold = self.look.threshold;
        let threshold_at = self.threshold;
        run_pass(
            &self.prefilter,
            levels[0].as_ref(),
            raw(&self.targets.scene).texture,
            Blend::Replace,
            |shader| set_f32(shader, threshold_at, threshold),
        );
        for k in 1..LEVELS {
            let source = raw(&levels[k - 1]).texture;
            run_pass(
                &self.down,
                levels[k].as_ref(),
                source,
                Blend::Replace,
                |_| {},
            );
        }
        for k in (0..LEVELS - 1).rev() {
            let source = raw(&levels[k + 1]).texture;
            run_pass(&self.up, levels[k].as_ref(), source, Blend::Add, |_| {});
        }
    }

    /// Level 0's glow added over one view.
    #[allow(unsafe_code)]
    fn add_over(&self, viewport: Viewport, tunnel: f32, screen: (i32, i32)) {
        let (w, h) = self.targets.size;
        let scale = (
            w as f32 / screen.0.max(1) as f32,
            h as f32 / screen.1.max(1) as f32,
        );
        let view = [
            viewport.x as f32 * scale.0,
            (screen.1 - viewport.y - viewport.height) as f32 * scale.1,
            viewport.width as f32 * scale.0,
            viewport.height as f32 * scale.1,
        ];
        let shader = *self.composite.shader.as_ref();
        let glow = raw(&self.targets.levels[0]).texture;
        let smallest = raw(&self.targets.levels[LEVELS - 1]).texture;
        // SAFETY: as in `copy_window`; the sampler is set inside the shader mode, before the
        // draw that uses it, which the end of the shader mode flushes.
        unsafe {
            ffi::rlSetBlendFactors(GL_ONE, GL_ONE, GL_FUNC_ADD);
            ffi::BeginBlendMode(ffi::BlendMode::BLEND_CUSTOM as i32);
            ffi::BeginShaderMode(shader);
            set_vec2(shader, self.composite.target_size, [w as f32, h as f32]);
            set_vec4(shader, self.view, view);
            set_f32(shader, self.intensity, self.look.intensity);
            set_f32(shader, self.tunnel, tunnel.clamp(0.0, 1.0));
            set_i32(shader, self.everywhere, i32::from(self.look.everywhere));
            ffi::SetShaderValueTexture(shader, self.brightness, smallest);
            draw_quad(
                glow,
                viewport.x as f32,
                viewport.y as f32,
                viewport.width as f32,
                viewport.height as f32,
            );
            ffi::EndShaderMode();
            ffi::EndBlendMode();
        }
    }
}

/// raylib's own struct of a render texture.
fn raw(texture: &RenderTexture2D) -> &ffi::RenderTexture2D {
    texture.as_ref()
}

/// How a pass writes into its target.
#[derive(Clone, Copy)]
enum Blend {
    /// Over what was there (every pixel is drawn).
    Replace,
    /// Added to it.
    Add,
}

/// Draws `source` over the whole of `target` through `pass`, with `set` putting its own
/// uniforms.
#[allow(unsafe_code)]
fn run_pass(
    pass: &Pass,
    target: &ffi::RenderTexture2D,
    source: ffi::Texture2D,
    blend: Blend,
    set: impl FnOnce(ffi::Shader),
) {
    let shader = *pass.shader.as_ref();
    let size = [target.texture.width as f32, target.texture.height as f32];
    let texel = [
        1.0 / source.width.max(1) as f32,
        1.0 / source.height.max(1) as f32,
    ];
    let dst = match blend {
        Blend::Replace => GL_ZERO,
        Blend::Add => GL_ONE,
    };
    // SAFETY: rlgl and raylib state calls on the window's thread inside raylib's drawing; each
    // mode begun is ended, the shader's end drawing the quad with the target still bound.
    unsafe {
        ffi::BeginTextureMode(*target);
        ffi::rlSetBlendFactors(GL_ONE, dst, GL_FUNC_ADD);
        ffi::BeginBlendMode(ffi::BlendMode::BLEND_CUSTOM as i32);
        ffi::BeginShaderMode(shader);
        set_vec2(shader, pass.target_size, size);
        set_vec2(shader, pass.source_texel, texel);
        set(shader);
        draw_quad(source, 0.0, 0.0, size[0], size[1]);
        ffi::EndShaderMode();
        ffi::EndBlendMode();
        ffi::EndTextureMode();
    }
}

/// A quad of `texture` over `x, y, width, height` of the current target (the passes ignore
/// its texture coordinates).
#[allow(unsafe_code)]
fn draw_quad(texture: ffi::Texture2D, x: f32, y: f32, width: f32, height: f32) {
    let source = ffi::Rectangle {
        x: 0.0,
        y: 0.0,
        width: texture.width as f32,
        height: texture.height as f32,
    };
    let dest = ffi::Rectangle {
        x,
        y,
        width,
        height,
    };
    let white = ffi::Color {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    // SAFETY: a raylib draw call on the window's thread inside its drawing.
    unsafe {
        ffi::DrawTexturePro(
            texture,
            source,
            dest,
            ffi::Vector2 { x: 0.0, y: 0.0 },
            0.0,
            white,
        );
    }
}

#[allow(unsafe_code)]
fn set_uniform<T>(shader: ffi::Shader, at: i32, value: &T, kind: ffi::ShaderUniformDataType) {
    if at < 0 {
        return;
    }
    // SAFETY: `value` is the uniform's type, as `kind` says, and outlives the call.
    unsafe {
        ffi::SetShaderValue(shader, at, std::ptr::from_ref(value).cast(), kind as i32);
    }
}

fn set_f32(shader: ffi::Shader, at: i32, value: f32) {
    set_uniform(
        shader,
        at,
        &value,
        ffi::ShaderUniformDataType::SHADER_UNIFORM_FLOAT,
    );
}

fn set_i32(shader: ffi::Shader, at: i32, value: i32) {
    set_uniform(
        shader,
        at,
        &value,
        ffi::ShaderUniformDataType::SHADER_UNIFORM_INT,
    );
}

fn set_vec2(shader: ffi::Shader, at: i32, value: [f32; 2]) {
    set_uniform(
        shader,
        at,
        &value,
        ffi::ShaderUniformDataType::SHADER_UNIFORM_VEC2,
    );
}

fn set_vec4(shader: ffi::Shader, at: i32, value: [f32; 4]) {
    set_uniform(
        shader,
        at,
        &value,
        ffi::ShaderUniformDataType::SHADER_UNIFORM_VEC4,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chain_ends_small_but_not_empty() {
        let (w, h) = (2560, 1440);
        assert_eq!((w >> LEVELS, h >> LEVELS), (40, 22));
        // A small window still has pictures of a pixel at least.
        assert_eq!(
            ((320_i32 >> LEVELS).max(1), (200_i32 >> LEVELS).max(1)),
            (5, 3)
        );
    }

    #[test]
    fn the_shaders_name_their_uniforms() {
        for fs in [PREFILTER_FS, DOWN_FS, UP_FS, COMPOSITE_FS] {
            assert!(fs.starts_with("#version 330"));
            assert!(fs.contains("uniform vec2 targetSize;"));
        }
        assert!(PREFILTER_FS.contains("uniform float threshold;"));
        for name in ["brightness", "view", "intensity", "tunnel", "everywhere"] {
            assert!(COMPOSITE_FS.contains(name), "{name}");
        }
    }
}
