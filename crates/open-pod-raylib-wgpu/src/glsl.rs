// SPDX-License-Identifier: GPL-3.0-or-later
//! raylib's GLSL 3.30 shaders, as they stand in `open-pod-render`, for wgpu.
//!
//! OpenGL takes loose uniforms, samplers joined to their texture and varyings matched by name;
//! Vulkan's GLSL wants uniforms in blocks, textures apart from their samplers and numbered
//! places. [`translate`] rewrites the declarations, one a line as the shaders write them, and
//! naga compiles the result; the code of the functions is not touched:
//!
//! ```text
//! uniform mat4 mvp;             ─▶ set 0, binding 0: `Draw`, what every draw sets
//! uniform float fogStart;       ─▶ set 0, binding 1: `Material`, what the program sets
//! uniform sampler2D texture0;   ─▶ set 1: the texture and its sampler, two bindings a slot
//! layout(std430, binding = 0)   ─▶ set 2, the same binding
//! in vec2 fragTexCoord;         ─▶ layout(location = …), the same name the same place
//! ```

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use naga::{Expression, TypeInner};

/// raylib's vertex attributes, by their place in a vertex.
pub(crate) const ATTRIBUTES: [&str; 5] = [
    "vertexPosition",
    "vertexTexCoord",
    "vertexNormal",
    "vertexColor",
    "vertexTexCoord2",
];

/// The uniforms raylib sets at every draw, in the `Draw` block's order ([`DrawUniforms`]).
const DRAW_UNIFORMS: [(&str, &str); 5] = [
    ("mat4", "mvp"),
    ("mat4", "matProjection"),
    ("mat4", "matView"),
    ("mat4", "matModel"),
    ("vec4", "colDiffuse"),
];

/// The uniforms raylib would set at every draw that no shader of Open-Pod reads.
const UNSUPPORTED: [&str; 2] = ["matNormal", "viewPos"];

/// The `Draw` block.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct DrawUniforms {
    pub(crate) mvp: [[f32; 4]; 4],
    pub(crate) projection: [[f32; 4]; 4],
    pub(crate) view: [[f32; 4]; 4],
    pub(crate) model: [[f32; 4]; 4],
    pub(crate) diffuse: [f32; 4],
}

/// A uniform of the `Material` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Uniform {
    pub(crate) name: String,
    /// Bytes from the block's start.
    pub(crate) offset: usize,
    /// Bytes of one value (of one element of an array).
    pub(crate) size: usize,
    /// Elements, 1 if not an array, and the bytes from one to the next.
    pub(crate) count: usize,
    pub(crate) stride: usize,
}

/// A compiled shader pair.
#[derive(Clone, Debug)]
pub(crate) struct Program {
    pub(crate) vertex: naga::Module,
    pub(crate) fragment: naga::Module,
    pub(crate) uniforms: Vec<Uniform>,
    /// The `Material` block's size, a multiple of 16.
    pub(crate) uniform_size: usize,
    /// The samplers' names, by slot.
    pub(crate) samplers: Vec<String>,
    /// The storage buffers' bindings in set 2.
    pub(crate) buffers: Vec<u32>,
    /// The fragment shader asks the card for its shadows ([`crate::rays`]).
    pub(crate) hardware_rays: bool,
    /// The vertex attributes it reads, by [`ATTRIBUTES`]' index.
    pub(crate) attributes: Vec<usize>,
}

/// Compiles a vertex and a fragment shader; the error names the stage and the line of its
/// rewritten source. With `rays`, a fragment shader's `shadowRay` asks the card.
pub(crate) fn translate(vertex: &str, fragment: &str, rays: bool) -> Result<Program, String> {
    let stages = [Stage::read(vertex)?, Stage::read(fragment)?];

    // Uniforms and samplers are the program's: one of each name for both stages.
    let mut declared: Vec<Declared> = Vec::new();
    let mut samplers: Vec<String> = Vec::new();
    for stage in &stages {
        for uniform in &stage.uniforms {
            if !declared.iter().any(|known| known.name == uniform.name) {
                declared.push(uniform.clone());
            }
        }
        for sampler in &stage.samplers {
            if !samplers.contains(sampler) {
                samplers.push(sampler.clone());
            }
        }
    }
    let (uniforms, uniform_size) = lay_out(&declared)?;

    // A varying's place is its rank among the vertex shader's outputs.
    let varyings: HashMap<&str, usize> = (stages[0].outputs.iter().enumerate())
        .map(|(k, varying)| (varying.name.as_str(), k))
        .collect();
    let head = head(&declared, &samplers);
    let vertex = stages[0].source(&head, |varying, output| {
        if output {
            return varyings.get(varying).copied();
        }
        ATTRIBUTES.iter().position(|&name| name == varying)
    })?;
    let fragment = stages[1].source(&head, |varying, output| {
        if output {
            return Some(0);
        }
        varyings.get(varying).copied()
    })?;

    let attributes = (stages[0].inputs.iter())
        .filter_map(|input| ATTRIBUTES.iter().position(|&name| name == input.name))
        .collect();
    let mut buffers: Vec<u32> = (stages.iter().flat_map(|stage| &stage.buffers))
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    buffers.sort_unstable();
    let hardware_rays = rays && fragment.contains("float shadowRay(");
    let mut fragment = compile(&fragment, naga::ShaderStage::Fragment)?;
    if hardware_rays {
        trace_in_hardware(&mut fragment)?;
    }
    Ok(Program {
        vertex: compile(&vertex, naga::ShaderStage::Vertex)?,
        fragment,
        hardware_rays,
        uniforms,
        uniform_size,
        samplers,
        buffers,
        attributes,
    })
}

/// GLSL for Vulkan through naga: parsed, then validated.
fn compile(source: &str, stage: naga::ShaderStage) -> Result<naga::Module, String> {
    let mut frontend = naga::front::glsl::Frontend::default();
    let options = naga::front::glsl::Options::from(stage);
    let module = frontend
        .parse(&options, source)
        .map_err(|errors| format!("{stage:?} shader: {}", errors.emit_to_string(source)))?;
    validate(&module).map_err(|error| format!("{stage:?} shader: {error}"))?;
    Ok(module)
}

/// `shadowRay` (`open-pod-render`'s `placed_lamps_glsl`) by the card's ray tracing: the same
/// ray, from as far to as far, stopped by the same triangles from both their sides.
const SHADOW_RAY: &str = "enable wgpu_ray_query;
@group(2) @binding(2)
var rays_scene: acceleration_structure;
fn shadowRay(ray_from: vec3<f32>, ray_to: vec3<f32>) -> f32 {
    let way = ray_to - ray_from;
    let len = length(way);
    let far = len - 0.3;
    if far <= 1e-4 {
        return 1.0;
    }
    var query: ray_query;
    let flags = RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_TERMINATE_ON_FIRST_HIT;
    rayQueryInitialize(&query, rays_scene, RayDesc(flags, 0xFFu, 1e-4, far, ray_from, way / len));
    while rayQueryProceed(&query) {}
    let hit = rayQueryGetCommittedIntersection(&query);
    return select(0.0, 1.0, hit.kind == RAY_QUERY_INTERSECTION_NONE);
}
";

/// Puts [`SHADOW_RAY`] in the place of the fragment shader's own `shadowRay`. naga reads no ray
/// query in GLSL: the function comes from a WGSL module, with the types and the scene it needs.
fn trace_in_hardware(module: &mut naga::Module) -> Result<(), String> {
    let card = naga::front::wgsl::parse_str(SHADOW_RAY)
        .map_err(|error| error.emit_to_string(SHADOW_RAY))?;
    let span = naga::Span::default();

    let mut types = HashMap::new();
    for (known, ty) in card.types.iter() {
        let mut ty = ty.clone();
        match &mut ty.inner {
            TypeInner::Struct { members, .. } => {
                for member in members {
                    member.ty = types[&member.ty];
                }
            }
            TypeInner::Pointer { base, .. } | TypeInner::Array { base, .. } => {
                *base = types[&*base];
            }
            _ => {}
        }
        types.insert(known, module.types.insert(ty, span));
    }
    let special = |ty: Option<naga::Handle<naga::Type>>| ty.map(|ty| types[&ty]);
    module.special_types.ray_desc = special(card.special_types.ray_desc);
    module.special_types.ray_intersection = special(card.special_types.ray_intersection);
    let mut globals = HashMap::new();
    for (known, global) in card.global_variables.iter() {
        let mut global = global.clone();
        global.ty = types[&global.ty];
        globals.insert(known, module.global_variables.append(global, span));
    }

    let (_, function) = card.functions.iter().next().ok_or("no function")?;
    let mut function = function.clone();
    for argument in &mut function.arguments {
        argument.ty = types[&argument.ty];
    }
    if let Some(result) = &mut function.result {
        result.ty = types[&result.ty];
    }
    for (_, local) in function.local_variables.iter_mut() {
        local.ty = types[&local.ty];
    }
    for (_, expression) in function.expressions.iter_mut() {
        match expression {
            Expression::Compose { ty, .. } | Expression::ZeroValue(ty) => *ty = types[&*ty],
            Expression::GlobalVariable(global) => *global = globals[&*global],
            _ => {}
        }
    }
    let own = (module.functions.iter())
        .find(|(_, own)| own.name == function.name)
        .map(|(own, _)| own)
        .ok_or("no shadowRay in it")?;
    module.functions[own] = function;
    validate(module)
}

/// Whether wgpu will take the module, as far as naga can tell without a device.
pub(crate) fn validate(module: &naga::Module) -> Result<(), String> {
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(module)
    .map(|_| ())
    .map_err(|error| error.emit_to_string(""))
}

/// A loose uniform as declared.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Declared {
    kind: String,
    name: String,
    /// Elements of an array.
    array: Option<usize>,
}

/// An input or output of a stage: its declaration without `in` or `out`.
#[derive(Clone, Debug)]
struct Varying {
    /// `centroid`, `flat` or none.
    qualifier: String,
    kind: String,
    name: String,
}

/// A line of a stage's source.
#[derive(Clone, Debug)]
enum Line {
    Code(String),
    Input(usize),
    Output(usize),
}

/// A stage's source taken apart, its conditionals resolved.
#[derive(Debug, Default)]
struct Stage {
    lines: Vec<Line>,
    uniforms: Vec<Declared>,
    samplers: Vec<String>,
    inputs: Vec<Varying>,
    outputs: Vec<Varying>,
    buffers: Vec<u32>,
}

impl Stage {
    fn read(source: &str) -> Result<Self, String> {
        let mut stage = Self::default();
        let mut constants: HashMap<String, usize> = HashMap::new();
        let mut depth = 0_usize;
        for line in resolve_conditionals(source)? {
            let trimmed = line.trim();
            let words: Vec<&str> = trimmed.trim_end_matches(';').split_whitespace().collect();
            // Declarations stand outside the functions, one a line.
            let global = depth == 0 && trimmed.ends_with(';');
            depth += line.matches('{').count();
            depth = depth.saturating_sub(line.matches('}').count());
            match words[..] {
                [] => {}
                ["uniform", "sampler2D", name] if global => stage.samplers.push(name.to_owned()),
                ["uniform", kind, name] if global => {
                    if let Some(uniform) = declared(kind, name, &constants)? {
                        stage.uniforms.push(uniform);
                    }
                }
                ["uniform", ..] => return Err(format!("uniform not understood: {trimmed}")),
                [.., direction @ ("in" | "out"), kind, name] if global && words.len() <= 4 => {
                    let varying = Varying {
                        qualifier: words[..words.len() - 3].join(" "),
                        kind: kind.to_owned(),
                        name: name.to_owned(),
                    };
                    let (list, line): (_, fn(usize) -> Line) = if direction == "in" {
                        (&mut stage.inputs, Line::Input)
                    } else {
                        (&mut stage.outputs, Line::Output)
                    };
                    stage.lines.push(line(list.len()));
                    list.push(varying);
                }
                _ => {
                    if let ["const", "int", name, "=", value] = words[..]
                        && let Ok(value) = value.parse()
                    {
                        constants.insert(name.to_owned(), value);
                    }
                    let line = stage.buffer(&line)?;
                    stage.lines.push(Line::Code(line));
                }
            }
        }
        Ok(stage)
    }

    /// A storage buffer's line with its set; any other unchanged.
    fn buffer(&mut self, line: &str) -> Result<String, String> {
        const HEAD: &str = "layout(std430, binding = ";
        let Some(rest) = line.trim_start().strip_prefix(HEAD) else {
            return Ok(line.to_owned());
        };
        let (binding, rest) = rest
            .split_once(')')
            .ok_or_else(|| format!("buffer not understood: {line}"))?;
        let number =
            (binding.trim().parse()).map_err(|_| format!("buffer binding not a number: {line}"))?;
        self.buffers.push(number);
        Ok(format!("layout(std430, set = 2, binding = {number}){rest}"))
    }

    /// The stage's source for naga: the version, the program's `head`, the lines, the inputs
    /// and outputs where `place` puts them.
    fn source(
        &self,
        head: &str,
        place: impl Fn(&str, bool) -> Option<usize>,
    ) -> Result<String, String> {
        let mut source = format!("#version 450 core\n{head}");
        for line in &self.lines {
            let (varying, direction) = match line {
                Line::Code(code) => {
                    source.push_str(code);
                    source.push('\n');
                    continue;
                }
                Line::Input(k) => (&self.inputs[*k], "in"),
                Line::Output(k) => (&self.outputs[*k], "out"),
            };
            let Varying {
                qualifier,
                kind,
                name,
            } = varying;
            let location = place(name, direction == "out")
                .ok_or_else(|| format!("{direction} {name}: nothing gives or takes it"))?;
            let _ = writeln!(
                source,
                "layout(location = {location}) {qualifier} {direction} {kind} {name};"
            );
        }
        Ok(source)
    }
}

/// A uniform's declaration; none for those raylib sets, which the `Draw` block holds.
fn declared(
    kind: &str,
    name: &str,
    constants: &HashMap<String, usize>,
) -> Result<Option<Declared>, String> {
    if UNSUPPORTED.contains(&name) {
        return Err(format!("uniform {name} is not provided"));
    }
    if DRAW_UNIFORMS.iter().any(|&(_, known)| known == name) {
        return Ok(None);
    }
    let (name, array) = match name.split_once('[') {
        None => (name, None),
        Some((name, size)) => {
            let size = size.trim_end_matches(']');
            let size = (size.parse().ok())
                .or_else(|| constants.get(size).copied())
                .ok_or_else(|| format!("size of uniform {name} not a known constant"))?;
            (name, Some(size))
        }
    };
    Ok(Some(Declared {
        kind: kind.to_owned(),
        name: name.to_owned(),
        array,
    }))
}

/// Where each uniform lies in the `Material` block, by std140's rules, and the block's size.
fn lay_out(declared: &[Declared]) -> Result<(Vec<Uniform>, usize), String> {
    /// Arrays' elements and the block itself.
    const VEC4: usize = 16;
    let mut end = 0_usize;
    let mut uniforms = Vec::new();
    for Declared { kind, name, array } in declared {
        let (size, align) = match kind.as_str() {
            "float" | "int" => (4, 4),
            "vec2" | "ivec2" => (8, 8),
            "vec3" | "ivec3" => (12, VEC4),
            "vec4" => (VEC4, VEC4),
            "mat4" => (4 * VEC4, VEC4),
            _ => return Err(format!("uniform {name}: type {kind} not supported")),
        };
        let (align, stride) = match array {
            Some(_) => (VEC4, size.next_multiple_of(VEC4)),
            None => (align, size),
        };
        let offset = end.next_multiple_of(align);
        let count = array.unwrap_or(1);
        uniforms.push(Uniform {
            name: name.clone(),
            offset,
            size,
            count,
            stride,
        });
        end = offset + stride * count;
    }
    Ok((uniforms, end.next_multiple_of(VEC4)))
}

/// The declarations both stages start with: the uniform blocks, the textures.
fn head(uniforms: &[Declared], samplers: &[String]) -> String {
    let mut head = String::from("layout(std140, set = 0, binding = 0) uniform Draw {\n");
    for (kind, name) in DRAW_UNIFORMS {
        let _ = writeln!(head, "    {kind} {name};");
    }
    head.push_str("};\n");
    if !uniforms.is_empty() {
        head.push_str("layout(std140, set = 0, binding = 1) uniform Material {\n");
        for Declared { kind, name, array } in uniforms {
            let _ = match array {
                Some(count) => writeln!(head, "    {kind} {name}[{count}];"),
                None => writeln!(head, "    {kind} {name};"),
            };
        }
        head.push_str("};\n");
    }
    for (slot, name) in samplers.iter().enumerate() {
        let (texture, sampler) = (2 * slot, 2 * slot + 1);
        let _ = writeln!(
            head,
            "layout(set = 1, binding = {texture}) uniform texture2D {name}_image;\n\
             layout(set = 1, binding = {sampler}) uniform sampler {name}_sampling;\n\
             #define {name} sampler2D({name}_image, {name}_sampling)"
        );
    }
    head
}

/// The source's lines without its `#version`, its `#define`s of a bare name and what their
/// `#ifdef`s leave out.
fn resolve_conditionals(source: &str) -> Result<Vec<String>, String> {
    let mut defined: HashSet<&str> = HashSet::new();
    // Per open conditional, whether its lines count.
    let mut open: Vec<bool> = Vec::new();
    let mut lines = Vec::new();
    for line in source.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let counts = open.iter().all(|&on| on);
        match words[..] {
            ["#version", ..] => {}
            ["#define", name] => {
                if counts {
                    defined.insert(name);
                }
            }
            ["#ifdef", name] => open.push(defined.contains(name)),
            ["#ifndef", name] => open.push(!defined.contains(name)),
            ["#else"] => match open.last_mut() {
                Some(on) => *on = !*on,
                None => return Err("#else without #ifdef".to_owned()),
            },
            ["#endif"] => {
                open.pop().ok_or("#endif without #ifdef")?;
            }
            [word, ..] if word.starts_with('#') => {
                return Err(format!("not understood: {line}"));
            }
            _ if counts => lines.push(line.to_owned()),
            _ => {}
        }
    }
    if open.is_empty() {
        Ok(lines)
    } else {
        Err("#ifdef without #endif".to_owned())
    }
}
