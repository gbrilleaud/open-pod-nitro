// The window's picture, its lowest row first as OpenGL keeps it, onto the screen's.
@group(0) @binding(0) var picture: texture_2d<f32>;

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
}

@fragment
fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(picture));
    let at = vec2<i32>(position.xy);
    return vec4(textureLoad(picture, vec2(at.x, size.y - 1 - at.y), 0).rgb, 1.0);
}
