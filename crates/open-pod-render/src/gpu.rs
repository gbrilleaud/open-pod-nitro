// SPDX-License-Identifier: GPL-3.0-or-later
use glam::{Mat4, Vec2, Vec3};
use open_pod_mesh::light::RenderProfile;
use open_pod_mesh::{
    LitVertex, PartKind, Rgba, RgbaImage, SceneOptions, TriMesh, VehicleScene, VertexLighting,
};
use raylib::prelude::*;

use crate::frustum::{BoundingSphere, Culling};
use crate::lit::{CarLight, LitLocations, SpecularView};
use crate::track::{LIT_VS, TRACK_FS, TRACK_VS, filtering};
use crate::{RenderError, convert};

/// How a model is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillMode {
    /// Its faces.
    Solid,
    /// Only its edges.
    Wireframe,
}

/// A GL state switched on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Switch {
    On,
    Off,
}

/// Texture sampling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filtering {
    /// Nearest texel, as the software renderer draws.
    Nearest,
    /// Bilinear, as the 3dfx build sets it (`grTexFilterMode(…, 1, 1)`). Atlas pages are
    /// packed without gutters, so texels at a page edge blend with the next page.
    Bilinear,
    /// Trilinear with generated mipmaps, for a sky plane seen down to the horizon.
    Trilinear,
}

/// Texture in GPU memory, freed on drop.
pub struct GpuTexture(Texture2D);

impl GpuTexture {
    /// Uploads an RGBA image with the given sampling.
    pub fn upload(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        image: &RgbaImage,
        filtering: Filtering,
    ) -> Result<Self, RenderError> {
        let blank =
            Image::gen_image_color(image.width() as i32, image.height() as i32, Color::BLANK);
        let mut texture = rl.load_texture_from_image(thread, &blank)?;
        texture.update_texture(image.as_bytes())?;
        let filter = match filtering {
            Filtering::Nearest => TextureFilter::TEXTURE_FILTER_POINT,
            Filtering::Bilinear => TextureFilter::TEXTURE_FILTER_BILINEAR,
            Filtering::Trilinear => {
                texture.gen_texture_mipmaps();
                TextureFilter::TEXTURE_FILTER_TRILINEAR
            }
        };
        texture.set_texture_filter(thread, filter);
        Ok(Self(texture))
    }

    /// The raylib texture.
    pub fn raw(&self) -> &Texture2D {
        &self.0
    }
}

/// `LIT_VS`'s code of how a vertex takes the light.
fn vertex_lighting_code(light: VertexLighting) -> f32 {
    match light {
        VertexLighting::Fixed => 0.0,
        VertexLighting::Texture => 1.0,
        VertexLighting::Color => 2.0,
    }
}

/// Single-material model in GPU memory, freed on drop.
pub struct GpuModel(Model);

impl GpuModel {
    /// Uploads a triangle mesh with a fixed transform.
    ///
    /// raylib's mesh type uses 16-bit indices; larger meshes are rejected (no POD car mesh
    /// comes close).
    pub fn upload(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        mesh: &TriMesh,
        transform: Mat4,
    ) -> Result<Self, RenderError> {
        let colors: Vec<_> = mesh.colors.iter().copied().map(convert::color).collect();
        Self::upload_with(rl, thread, mesh, &colors, None, transform)
    }

    /// Uploads a game object's mesh for the object shader, which lights it: `vertices` hold
    /// each vertex's colour, fixed light and how it takes the light (`LIT_VS`).
    pub fn upload_lit(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        mesh: &TriMesh,
        vertices: &[LitVertex],
        transform: Mat4,
    ) -> Result<Self, RenderError> {
        let colors: Vec<_> = vertices.iter().map(|c| convert::color(c.color)).collect();
        let lights: Vec<_> = vertices
            .iter()
            .map(|c| Vector2::new(c.fixed as f32, vertex_lighting_code(c.light)))
            .collect();
        Self::upload_with(rl, thread, mesh, &colors, Some(&lights), transform)
    }

    fn upload_with(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        mesh: &TriMesh,
        colors: &[Color],
        texcoords2: Option<&[Vector2]>,
        transform: Mat4,
    ) -> Result<Self, RenderError> {
        let too_many = || RenderError::TooManyVertices(mesh.vertex_count());
        u16::try_from(mesh.vertex_count()).map_err(|_| too_many())?;
        let indices = mesh
            .indices
            .iter()
            .map(|&i| u16::try_from(i).map_err(|_| too_many()))
            .collect::<Result<Vec<_>, _>>()?;
        let positions: Vec<_> = mesh.positions.iter().copied().map(convert::vec3).collect();
        let normals: Vec<_> = mesh.normals.iter().copied().map(convert::vec3).collect();
        let uvs: Vec<_> = mesh.uvs.iter().copied().map(convert::vec2).collect();

        let mut builder = Mesh::gen_mesh(&positions, &uvs);
        builder.normals(&normals).colors(colors).indices(&indices);
        if let Some(texcoords2) = texcoords2 {
            builder.texcoords2(texcoords2);
        }
        let gpu_mesh = builder.build(thread)?;
        // SAFETY: `LoadModelFromMesh` takes ownership of the mesh: the returned `Model`
        // unloads it in its own `Drop`. Making the mesh weak prevents a second unload, and the
        // weak handle is not used afterwards.
        #[allow(unsafe_code)]
        let weak = unsafe { gpu_mesh.make_weak() };
        let mut model = rl.load_model_from_mesh(thread, weak)?;
        model.set_transform(&convert::matrix(transform));
        Ok(Self(model))
    }

    /// Replaces the model's transform (for animated objects).
    pub fn set_transform(&mut self, transform: Mat4) {
        self.0.set_transform(&convert::matrix(transform));
    }

    /// Replaces the vertex colours; `colors` holds one entry per vertex of the first mesh.
    pub fn set_colors(&mut self, colors: &[Rgba]) {
        /// raylib's vertex buffer of mesh colours.
        const COLOR_BUFFER: i32 = 3;

        let bytes: Vec<u8> = colors.iter().flatten().copied().collect();
        // SAFETY: the model owns its uploaded meshes for its whole life, and the buffer sizes
        // match: the vertex count comes from the same `TriMesh` build as the upload.
        #[allow(unsafe_code)]
        unsafe {
            raylib::ffi::UpdateMeshBuffer(
                *self.0.meshes,
                COLOR_BUFFER,
                bytes.as_ptr().cast(),
                bytes.len() as i32,
                0,
            );
        }
    }

    /// Replaces the texture coordinates; `uvs` holds one entry per vertex of the first mesh.
    pub fn set_uvs(&mut self, uvs: &[Vec2]) {
        /// raylib's vertex buffer of texture coordinates.
        const TEXCOORD_BUFFER: i32 = 1;

        // SAFETY: as in `set_colors`. `Vec2` is two packed floats, as the buffer holds them.
        #[allow(unsafe_code)]
        unsafe {
            raylib::ffi::UpdateMeshBuffer(
                *self.0.meshes,
                TEXCOORD_BUFFER,
                uvs.as_ptr().cast(),
                std::mem::size_of_val(uvs) as i32,
                0,
            );
        }
    }

    /// Replaces the vertex positions; `positions` holds one entry per vertex of the first mesh.
    pub fn set_positions(&mut self, positions: &[Vec3]) {
        /// raylib's vertex buffer of mesh positions.
        const POSITION_BUFFER: i32 = 0;

        // SAFETY: as in `set_colors`. `Vec3` is three packed floats, as the buffer holds them.
        #[allow(unsafe_code)]
        unsafe {
            raylib::ffi::UpdateMeshBuffer(
                *self.0.meshes,
                POSITION_BUFFER,
                positions.as_ptr().cast(),
                std::mem::size_of_val(positions) as i32,
                0,
            );
        }
    }

    /// Binds `texture` as the albedo map and `shader` as the material shader. raylib frees
    /// neither together with the model; both must only outlive the draw calls.
    pub fn set_material(&mut self, texture: &GpuTexture, shader: &Shader) {
        if let Some(material) = self.0.materials_mut().first_mut() {
            material.set_material_texture(MaterialMapIndex::MATERIAL_MAP_ALBEDO, texture.raw());
            material.set_shader(shader);
        }
    }

    /// Draws the model, filled, alpha-blended by `opacity` (255: opaque).
    pub fn draw_blended(&self, d: &mut impl RaylibDraw3D, opacity: u8) {
        d.draw_model(
            &self.0,
            Vector3::zero(),
            1.0,
            Color::new(255, 255, 255, opacity),
        );
    }

    /// Draws the model, filled or as wireframe.
    pub fn draw(&self, d: &mut impl RaylibDraw3D, fill: FillMode) {
        match fill {
            FillMode::Wireframe => d.draw_model_wires(&self.0, Vector3::zero(), 1.0, Color::WHITE),
            FillMode::Solid => d.draw_model(&self.0, Vector3::zero(), 1.0, Color::WHITE),
        }
    }
}

/// Fragment shader of car shadows. PODX3DFX darkens every face by `screen · 127/255`. PODMMX
/// stipples the marked faces in a checkerboard, and draws the rest solid in their doubled vertex
/// colour.
const SHADOW_FS: &str = r"#version 330
in vec4 fragColor;
uniform int glide;
out vec4 finalColor;
const float GLIDE_DARKEN = 128.0 / 255.0;
// open_pod_mesh::STIPPLE_ALPHA is below this, the solid faces' alpha above.
const float STIPPLE_LIMIT = 0.25;
void main() {
    if (glide != 0) {
        finalColor = vec4(0.0, 0.0, 0.0, GLIDE_DARKEN);
    } else if (fragColor.a < STIPPLE_LIMIT) {
        ivec2 pixel = ivec2(gl_FragCoord.xy);
        if (((pixel.x ^ pixel.y) & 1) == 0) {
            discard;
        }
        finalColor = vec4(0.0, 0.0, 0.0, 1.0);
    } else {
        finalColor = vec4(2.0 * fragColor.rgb, 1.0);
    }
}
";

/// The skid marks on the GPU, darkened into the road like the shadows: PODX3DFX draws them in the
/// same pass.
pub struct GpuSkidMarks {
    model: GpuModel,
    /// Only kept alive for the material.
    _shader: Shader,
}

impl GpuSkidMarks {
    /// Uploads the mesh; [`Self::set_positions`] then moves its vertices.
    pub fn upload(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        mesh: &TriMesh,
    ) -> Result<Self, RenderError> {
        let mut shader = rl.load_shader_from_memory(thread, Some(TRACK_VS), Some(SHADOW_FS));
        let loc = shader.get_shader_location("glide");
        shader.set_shader_value(loc, 1i32);

        let mut model = GpuModel::upload(rl, thread, mesh, Mat4::IDENTITY)?;
        if let Some(material) = model.0.materials_mut().first_mut() {
            material.set_shader(&shader);
        }
        Ok(Self {
            model,
            _shader: shader,
        })
    }

    /// Replaces the vertices.
    pub fn set_positions(&mut self, positions: &[Vec3]) {
        self.model.set_positions(positions);
    }

    /// Draws them without depth writes, over the track and under the cars.
    pub fn draw(&self, d: &mut impl RaylibDraw3D) {
        set_depth_writes(Switch::Off);
        self.model.draw(d, FillMode::Solid);
        set_depth_writes(Switch::On);
    }
}

/// Fragment shader of tyre smoke: white, what the vertex alpha lets through.
const SMOKE_FS: &str = r"#version 330
in vec4 fragColor;
out vec4 finalColor;
void main() {
    finalColor = vec4(1.0, 1.0, 1.0, fragColor.a);
}
";

/// The tyre smoke on the GPU, added to the screen as PODX3DFX does after the cars
/// (`SRC_ALPHA, ONE`). Its quads show from both sides and write depth.
pub struct GpuSmoke {
    model: GpuModel,
    /// Only kept alive for the material.
    _shader: Shader,
}

impl GpuSmoke {
    /// Uploads the mesh; [`Self::update`] then moves its vertices and sets their alpha.
    pub fn upload(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        mesh: &TriMesh,
    ) -> Result<Self, RenderError> {
        let shader = rl.load_shader_from_memory(thread, Some(TRACK_VS), Some(SMOKE_FS));
        let mut model = GpuModel::upload(rl, thread, mesh, Mat4::IDENTITY)?;
        if let Some(material) = model.0.materials_mut().first_mut() {
            material.set_shader(&shader);
        }
        Ok(Self {
            model,
            _shader: shader,
        })
    }

    /// Replaces the vertices.
    pub fn update(&mut self, positions: &[Vec3], colors: &[Rgba]) {
        self.model.set_positions(positions);
        self.model.set_colors(colors);
    }

    /// Draws the smoke.
    pub fn draw(&self, d: &mut impl RaylibDraw3D) {
        // SAFETY: these only change GL state; the window exists while a scene is being drawn.
        #[allow(unsafe_code)]
        unsafe {
            raylib::ffi::rlDrawRenderBatchActive();
            raylib::ffi::rlSetBlendMode(raylib::ffi::rlBlendMode::RL_BLEND_ADDITIVE as i32);
            raylib::ffi::rlDisableBackfaceCulling();
        }
        self.model.draw(d, FillMode::Solid);
        // SAFETY: as above.
        #[allow(unsafe_code)]
        unsafe {
            raylib::ffi::rlDrawRenderBatchActive();
            raylib::ffi::rlEnableBackfaceCulling();
            raylib::ffi::rlSetBlendMode(raylib::ffi::rlBlendMode::RL_BLEND_ALPHA as i32);
        }
    }
}

/// How a car's faces are lit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarLook {
    /// As every car.
    Solid,
    /// As a ghost: [`GHOST_FS`].
    Ghost,
}

/// The two cars of the car menu's cross-fade, as PODX3DFX blends them with Glide, at the incoming
/// car's α:
///
/// ```text
/// Outgoing  ONE_MINUS_SRC_ALPHA, ZERO   (1 − α)·old         darkens to black
/// Incoming  SRC_ALPHA, SRC_ALPHA        α·(new + screen)    black at first, half blended halfway
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrossFadePass {
    /// The car shown, drawn first.
    Outgoing,
    /// The car chosen, over it.
    Incoming,
}

/// Fragment shader of ghosts: mode 6 combines `texel·α + grey` with the ghost's α, then blends with
/// it. Car vertices carry `+8192` (16-bit light, object type 2), which the face routine's
/// repeating bands ignore but mode 6 does not: dark light adds a flat 64 instead of darkening,
/// bright light 64 + 8 per row of 1/32. So a ghost is pale.
pub(crate) const GHOST_FS: &str = r"#version 330
centroid in vec2 fragTexCoord;
in vec4 fragColor;
// The grey per vertex, interpolated as Glide does (crate::track::TRACK_VS).
in vec3 fragGrey;
uniform sampler2D texture0;
uniform vec4 colDiffuse;
out vec4 finalColor;
const float GHOST_BASE = 64.0 / 255.0;
const float GHOST_GREY = 256.0 / 255.0;
void main() {
    vec4 texel = texture(texture0, fragTexCoord);
    if (fragColor.a < 0.5 && max(texel.r, max(texel.g, texel.b)) < 0.5 / 255.0) {
        discard;
    }
    float alpha = colDiffuse.a;
    vec3 grey = min(GHOST_BASE + GHOST_GREY * fragGrey, 1.0);
    finalColor = vec4(min(texel.rgb * alpha + grey, 1.0), alpha);
}
";

/// How a car's parts are lit.
#[derive(Clone, Copy, Debug)]
pub enum PartLight<'c> {
    /// By their vertex colours, as built: the viewers and the menus.
    Baked,
    /// By the light shader at every draw ([`GpuScene::set_light`]): these parts' vertices, in
    /// their meshes' vertex order (`open_pod_mesh::build_lit_vertices`). The race.
    Shader(&'c [(PartKind, Vec<LitVertex>)]),
}

/// A part on the GPU, with its bounding sphere in model and in world space.
struct ModelPart {
    kind: PartKind,
    model: GpuModel,
    bounds: BoundingSphere,
    world_bounds: BoundingSphere,
}

/// A [`VehicleScene`] uploaded to the GPU: one model per non-empty part, all sharing the
/// atlas texture and shader.
pub struct GpuScene {
    parts: Vec<ModelPart>,
    /// With [`PartLight::Shader`], where its faces' shader takes the light.
    lit: Option<LitLocations>,
    // raylib does not free material textures or shaders together with a model, so these
    // only have to outlive the draw calls; declaring them last drops them last anyway.
    atlas: GpuTexture,
    /// The faces' and the shadows'; the faces' takes the emissive colour.
    shaders: [Shader; 2],
}

impl GpuScene {
    /// Uploads every part of `scene`, which was built for `profile`, lit as `look` and `light`.
    pub fn upload(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        scene: &VehicleScene,
        (profile, look): (RenderProfile, CarLook),
        light: PartLight<'_>,
    ) -> Result<Self, RenderError> {
        let atlas = GpuTexture::upload(rl, thread, scene.atlas.image(), filtering(profile))?;
        let glide = i32::from(profile == RenderProfile::Glide);

        let faces_fs = match look {
            CarLook::Solid => TRACK_FS,
            CarLook::Ghost => GHOST_FS,
        };
        let vertex_shader = match light {
            PartLight::Baked => TRACK_VS,
            PartLight::Shader(_) => LIT_VS,
        };
        let mut faces = rl.load_shader_from_memory(thread, Some(vertex_shader), Some(faces_fs));
        let lit = matches!(light, PartLight::Shader(_)).then(|| LitLocations::of(&faces));
        let loc = faces.get_shader_location("glide");
        faces.set_shader_value(loc, glide);
        let loc = faces.get_shader_location("gameView");
        faces.set_shader_value(loc, 0i32);

        let mut shadows = rl.load_shader_from_memory(thread, Some(TRACK_VS), Some(SHADOW_FS));
        let loc = shadows.get_shader_location("glide");
        shadows.set_shader_value(loc, glide);

        let mut parts = Vec::with_capacity(scene.parts.len());
        let vertices_of = |kind: PartKind| match light {
            PartLight::Baked => None,
            PartLight::Shader(parts) => parts.iter().find(|(k, _)| *k == kind).map(|(_, c)| c),
        };
        for part in scene.parts.iter().filter(|p| !p.mesh.is_empty()) {
            // A part without lit vertices keeps its vertex colours: the shader passes them on.
            let mut model = match vertices_of(part.kind) {
                Some(vertices) if vertices.len() == part.mesh.vertex_count() => {
                    GpuModel::upload_lit(rl, thread, &part.mesh, vertices, part.transform)?
                }
                Some(_) => {
                    log::warn!("{:?}: its vertices do not match its mesh: baked", part.kind);
                    GpuModel::upload(rl, thread, &part.mesh, part.transform)?
                }
                None => GpuModel::upload(rl, thread, &part.mesh, part.transform)?,
            };
            let shader = match part.kind {
                PartKind::Shadow { .. } => &shadows,
                _ => &faces,
            };
            model.set_material(&atlas, shader);
            let bounds = BoundingSphere::around(&part.mesh.positions);
            parts.push(ModelPart {
                kind: part.kind,
                model,
                bounds,
                world_bounds: bounds.moved(part.transform),
            });
        }
        log::debug!("uploaded {} parts", parts.len());
        Ok(Self {
            parts,
            lit,
            atlas,
            shaders: [faces, shadows],
        })
    }

    /// Draws the parts selected by `options` that `culling` keeps: the shadows first and without depth
    /// writes, as PODX3DFX does, so what they overlap blends and the car covers them.
    pub fn draw(
        &self,
        d: &mut impl RaylibDraw3D,
        options: &SceneOptions,
        fill: FillMode,
        culling: Culling<'_>,
    ) {
        let is_shadow = |kind: PartKind| matches!(kind, PartKind::Shadow { .. });
        let shown = |shadow: bool| {
            self.parts
                .iter()
                .filter(move |part| is_shadow(part.kind) == shadow)
                .filter(|part| options.shows(part.kind) && culling.keeps(part.world_bounds))
                .map(|part| &part.model)
        };

        set_depth_writes(Switch::Off);
        for model in shown(true) {
            model.draw(d, fill);
        }
        set_depth_writes(Switch::On);

        for model in shown(false) {
            model.draw(d, fill);
        }
    }

    /// Draws a ghost: its faces blended by `opacity` (`SRC_ALPHA, ONE_MINUS_SRC_ALPHA`), no shadow.
    /// Only the parts `culling` keeps.
    pub fn draw_ghost(
        &self,
        d: &mut impl RaylibDraw3D,
        options: &SceneOptions,
        opacity: u8,
        culling: Culling<'_>,
    ) {
        for part in &self.parts {
            let solid = !matches!(part.kind, PartKind::Shadow { .. });
            if solid && options.shows(part.kind) && culling.keeps(part.world_bounds) {
                part.model.draw_blended(d, opacity);
            }
        }
    }

    /// Draws one side of the car menu's cross-fade: its faces, without a depth test, blended by
    /// `alpha` as `pass` says. No shadow.
    pub fn draw_cross_fade(
        &self,
        d: &mut impl RaylibDraw3D,
        options: &SceneOptions,
        pass: CrossFadePass,
        alpha: u8,
    ) {
        use raylib::ffi::{RL_FUNC_ADD, RL_ONE_MINUS_SRC_ALPHA, RL_SRC_ALPHA, RL_ZERO};
        let (source, destination) = match pass {
            CrossFadePass::Outgoing => (RL_ONE_MINUS_SRC_ALPHA, RL_ZERO),
            CrossFadePass::Incoming => (RL_SRC_ALPHA, RL_SRC_ALPHA),
        };

        // SAFETY: these only change GL state; the window exists while a scene is being drawn.
        #[allow(unsafe_code)]
        unsafe {
            raylib::ffi::rlDrawRenderBatchActive();
            raylib::ffi::rlDisableDepthTest();
            raylib::ffi::rlSetBlendFactors(source as i32, destination as i32, RL_FUNC_ADD as i32);
            raylib::ffi::rlSetBlendMode(raylib::ffi::rlBlendMode::RL_BLEND_CUSTOM as i32);
        }
        for part in &self.parts {
            if !matches!(part.kind, PartKind::Shadow { .. }) && options.shows(part.kind) {
                part.model.draw_blended(d, alpha);
            }
        }
        // SAFETY: as above.
        #[allow(unsafe_code)]
        unsafe {
            raylib::ffi::rlDrawRenderBatchActive();
            raylib::ffi::rlSetBlendMode(raylib::ffi::rlBlendMode::RL_BLEND_ALPHA as i32);
            raylib::ffi::rlEnableDepthTest();
        }
    }

    /// Moves the parts: `place` gives each one's transform.
    pub fn place(&mut self, place: impl Fn(PartKind) -> Mat4) {
        for part in &mut self.parts {
            let transform = place(part.kind);
            part.model.set_transform(transform);
            part.world_bounds = part.bounds.moved(transform);
        }
    }

    /// The colour the faces add, 0 to 1 per channel: a 3dfx car flashing in a repair zone
    /// (`open_pod_mesh::light::repair_emissive`).
    pub fn set_emissive(&mut self, emissive: [f32; 3]) {
        let [faces, _] = &mut self.shaders;
        let loc = faces.get_shader_location("emissive");
        faces.set_shader_value(loc, Vector3::new(emissive[0], emissive[1], emissive[2]));
    }

    /// The car's light for its next draws; only with [`PartLight::Shader`].
    pub fn set_light(&mut self, light: &CarLight<'_>) {
        let [faces, _] = &mut self.shaders;
        if let Some(lit) = &self.lit {
            lit.set_car(faces, light);
        }
    }

    /// How the car takes the view for its next draws; only with [`PartLight::Shader`].
    pub fn set_view(&mut self, view: SpecularView) {
        let [faces, _] = &mut self.shaders;
        if let Some(lit) = &self.lit {
            lit.set_view(faces, view);
        }
    }

    /// Replaces the texture coordinates of a part: `DURAL`'s chrome.
    pub fn set_uvs(&mut self, kind: PartKind, uvs: &[Vec2]) {
        if let Some(part) = self.parts.iter_mut().find(|part| part.kind == kind) {
            part.model.set_uvs(uvs);
        }
    }

    /// The shared atlas texture.
    pub fn atlas(&self) -> &GpuTexture {
        &self.atlas
    }
}

/// Switches depth writes after drawing what is queued, so it keeps the old state.
pub(crate) fn set_depth_writes(switch: Switch) {
    // SAFETY: these only change GL state; the window exists while a scene is being drawn.
    #[allow(unsafe_code)]
    unsafe {
        raylib::ffi::rlDrawRenderBatchActive();
        if switch == Switch::On {
            raylib::ffi::rlEnableDepthMask();
        } else {
            raylib::ffi::rlDisableDepthMask();
        }
    }
}
