// SPDX-License-Identifier: GPL-3.0-or-later
//! Pictures in memory.

use crate::types::Color;

const TEXEL: usize = 4;

/// An RGBA picture, its rows from the top.
#[derive(Clone, Debug)]
pub struct Image {
    pub width: i32,
    pub height: i32,
    /// None: every byte 0.
    data: Option<Vec<u8>>,
}

impl Image {
    pub(crate) fn new(width: i32, height: i32, data: Vec<u8>) -> Self {
        Self {
            width,
            height,
            data: Some(data),
        }
    }

    /// The bytes; none if all are 0, which a new texture's are on its own.
    pub(crate) fn pixels(&self) -> Option<&[u8]> {
        self.data.as_deref()
    }

    fn texels(width: i32, height: i32) -> usize {
        width.max(0) as usize * height.max(0) as usize
    }

    pub fn gen_image_color(width: i32, height: i32, color: impl Into<Color>) -> Self {
        let color = color.into();
        // The usual one: made blank, its texels written after.
        let data =
            (color != Color::BLANK).then(|| color.bytes().repeat(Self::texels(width, height)));
        Self {
            width,
            height,
            data,
        }
    }

    /// `inner` up to `density` of the way from the middle to the nearest edge, then blending
    /// into `outer` at that edge.
    pub fn gen_image_gradient_radial(
        width: i32,
        height: i32,
        density: f32,
        inner: impl Into<Color>,
        outer: impl Into<Color>,
    ) -> Self {
        let (inner, outer) = (inner.into().bytes(), outer.into().bytes());
        let radius = width.min(height) as f32 / 2.0;
        let middle = (width as f32 / 2.0, height as f32 / 2.0);
        let mut data = Vec::with_capacity(Self::texels(width, height) * TEXEL);
        for y in 0..height {
            for x in 0..width {
                let away = (x as f32 - middle.0).hypot(y as f32 - middle.1);
                let blend = (away - radius * density) / (radius * (1.0 - density));
                let blend = blend.clamp(0.0, 1.0);
                for (inner, outer) in inner.iter().zip(outer) {
                    data.push((f32::from(outer) * blend + f32::from(*inner) * (1.0 - blend)) as u8);
                }
            }
        }
        Self::new(width, height, data)
    }

    /// Writes a PNG file, whatever the name's ending; a failure goes to the log.
    /// A texel's colour; blank outside.
    pub fn get_color(&self, x: i32, y: i32) -> Color {
        let inside = (0..self.width).contains(&x) && (0..self.height).contains(&y);
        let at = (y * self.width + x) as usize * TEXEL;
        match &self.data {
            Some(data) if inside => Color::new(data[at], data[at + 1], data[at + 2], data[at + 3]),
            _ => Color::BLANK,
        }
    }

    pub fn export_image(&self, path: &str) {
        if let Err(error) = self.write_png(path) {
            log::error!("{path} not written: {error}");
        }
    }

    fn write_png(&self, path: &str) -> Result<(), Box<dyn std::error::Error>> {
        let file = std::io::BufWriter::new(std::fs::File::create(path)?);
        let mut encoder = png::Encoder::new(file, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header()?;
        let blank;
        let data = if let Some(data) = &self.data {
            data
        } else {
            blank = vec![0; Self::texels(self.width, self.height) * TEXEL];
            &blank
        };
        writer.write_image_data(data)?;
        writer.finish()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The gradient is the inner colour in the middle, the outer one from the edge on.
    #[test]
    fn a_gradient_goes_out() {
        let image = Image::gen_image_gradient_radial(8, 8, 0.0, Color::WHITE, Color::BLANK);
        let at = |x: usize, y: usize| image.pixels().expect("pixels")[(y * 8 + x) * TEXEL];
        assert_eq!((at(4, 4), at(0, 0), at(0, 4)), (255, 0, 0));
        assert!(at(2, 4) > at(1, 4));
    }

    /// A blank picture holds no bytes; any other does.
    #[test]
    fn a_blank_picture_costs_nothing() {
        assert!(
            Image::gen_image_color(4, 4, Color::BLANK)
                .pixels()
                .is_none()
        );
        let red = Image::gen_image_color(2, 1, Color::new(255, 0, 0, 255));
        assert_eq!(red.pixels(), Some(&[255, 0, 0, 255, 255, 0, 0, 255][..]));
    }
}
