// SPDX-License-Identifier: GPL-3.0-or-later
//! raylib's shapes as the vertices its own functions put in the batch.

use glam::{Vec2, Vec3};

use crate::core::{DrawMode, Rl};
use crate::ffi::Texture2D;
use crate::font;
use crate::gpu::WHITE;
use crate::types::{Camera3D, Color, Rectangle, Vector2};

pub(crate) fn rectangle(rl: &mut Rl, area: Rectangle, color: Color) {
    let (left, right) = (area.x, area.x + area.width);
    let (top, bottom) = (area.y, area.y + area.height);
    rl.set_texture(WHITE);
    rl.begin(DrawMode::Quads);
    rl.color(color);
    for ((u, v), (x, y)) in [
        ((0.0, 0.0), (left, top)),
        ((0.0, 1.0), (left, bottom)),
        ((1.0, 1.0), (right, bottom)),
        ((1.0, 0.0), (right, top)),
    ] {
        rl.uv(u, v);
        rl.vertex2(x, y);
    }
    rl.end();
    rl.set_texture(0);
}

/// A line `thick` wide.
pub(crate) fn line(rl: &mut Rl, from: Vector2, to: Vector2, thick: f32, color: Color) {
    let (from, to) = (Vec2::from(from), Vec2::from(to));
    let along = to - from;
    let length = along.length();
    if length <= 0.0 || thick <= 0.0 {
        return;
    }
    let aside = Vec2::new(-along.y, along.x) * (thick / (2.0 * length));
    let strip = [from - aside, from + aside, to - aside, to + aside];
    rl.begin(DrawMode::Triangles);
    rl.color(color);
    for corner in [2, 0, 1, 3, 2, 1] {
        rl.vertex2(strip[corner].x, strip[corner].y);
    }
    rl.end();
}

/// Part of a texture onto a rectangle, turned by `rotation` degrees about `origin`; a negative
/// width or height of `source` flips it.
pub(crate) fn texture(
    rl: &mut Rl,
    texture: Texture2D,
    source: Rectangle,
    dest: Rectangle,
    origin: Vector2,
    rotation: f32,
    tint: Color,
) {
    if texture.id == 0 {
        return;
    }
    let size = (texture.width as f32, texture.height as f32);
    let (mut left, mut right) = (source.x, source.x + source.width.abs());
    if source.width < 0.0 {
        std::mem::swap(&mut left, &mut right);
    }
    let top = if source.height < 0.0 {
        source.y - source.height
    } else {
        source.y
    };
    let bottom = top + source.height;
    let (width, height) = (dest.width.abs(), dest.height.abs());

    let (sin, cos) = if rotation == 0.0 {
        (0.0, 1.0)
    } else {
        rotation.to_radians().sin_cos()
    };
    let corner = |x: f32, y: f32| {
        let (x, y) = (x - origin.x, y - origin.y);
        (dest.x + x * cos - y * sin, dest.y + x * sin + y * cos)
    };
    rl.set_texture(texture.id);
    rl.begin(DrawMode::Quads);
    rl.color(tint);
    for ((u, v), (x, y)) in [
        ((left, top), corner(0.0, 0.0)),
        ((left, bottom), corner(0.0, height)),
        ((right, bottom), corner(width, height)),
        ((right, top), corner(width, 0.0)),
    ] {
        rl.uv(u / size.0, v / size.1);
        rl.vertex2(x, y);
    }
    rl.end();
    rl.set_texture(0);
}

/// The size raylib writes its font in, and the gap between characters.
fn font_scale(size: i32) -> (f32, f32) {
    let size = size.max(font::HEIGHT);
    let gap = size / font::HEIGHT;
    (size as f32 / font::HEIGHT as f32, gap as f32)
}

/// A line of text in raylib's font.
pub(crate) fn text(
    rl: &mut Rl,
    (picture, places): (Texture2D, &[Rectangle]),
    text: &str,
    (x, y): (i32, i32),
    size: i32,
    color: Color,
) {
    let (scale, gap) = font_scale(size);
    let mut left = x as f32;
    for character in text.chars() {
        let place = font::place(places, character);
        if character != ' ' {
            let to = Rectangle::new(left, y as f32, place.width * scale, place.height * scale);
            texture(rl, picture, place, to, Vector2::zero(), 0.0, color);
        }
        left += place.width * scale + gap;
    }
}

/// How wide [`text`] writes a line.
pub(crate) fn text_width(text: &str, size: i32) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let (scale, gap) = font_scale(size);
    let texels: f32 = text.chars().map(font::width).sum();
    (texels * scale + (text.chars().count() - 1) as f32 * gap) as i32
}

/// A whole texture upright in the world, facing the camera about the vertical.
pub(crate) fn billboard(
    rl: &mut Rl,
    camera: &Camera3D,
    texture: Texture2D,
    centre: Vec3,
    height: f32,
    tint: Color,
) {
    let width = height * (texture.width as f32 / texture.height as f32).abs();
    let across = camera.view().row(0).truncate() * width;
    let up = Vec3::Y * height;
    let corner = centre - across / 2.0 - up / 2.0;
    rl.set_texture(texture.id);
    rl.begin(DrawMode::Quads);
    rl.color(tint);
    for ((u, v), at) in [
        ((0.0, 1.0), corner),
        ((1.0, 1.0), corner + across),
        ((1.0, 0.0), corner + across + up),
        ((0.0, 0.0), corner + up),
    ] {
        rl.uv(u, v);
        rl.vertex3(at.x, at.y, at.z);
    }
    rl.end();
    rl.set_texture(0);
}

/// A line in the world, a pixel wide.
pub(crate) fn line_3d(rl: &mut Rl, from: Vec3, to: Vec3, color: Color) {
    rl.begin(DrawMode::Lines);
    rl.color(color);
    rl.vertex3(from.x, from.y, from.z);
    rl.vertex3(to.x, to.y, to.z);
    rl.end();
}

/// A grid on the ground, `slices` squares of `spacing` a side.
pub(crate) fn grid(rl: &mut Rl, slices: i32, spacing: f32) {
    let half = slices / 2;
    let edge = half as f32 * spacing;
    for k in -half..=half {
        let at = k as f32 * spacing;
        let grey = if k == 0 { 127 } else { 191 };
        let color = Color::new(grey, grey, grey, 255);
        line_3d(
            rl,
            Vec3::new(at, 0.0, -edge),
            Vec3::new(at, 0.0, edge),
            color,
        );
        line_3d(
            rl,
            Vec3::new(-edge, 0.0, at),
            Vec3::new(edge, 0.0, at),
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Widths as raylib measures them: the characters', and a gap between two.
    #[test]
    fn a_text_is_as_wide_as_raylibs() {
        // "A" and "B" are 6 texels wide in the font.
        assert_eq!(text_width("AB", 10), 13);
        assert_eq!(text_width("AB", 20), 26);
        assert_eq!(text_width("", 20), 0);
    }
}
