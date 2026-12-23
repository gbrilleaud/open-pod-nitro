// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: the track's detail texture, a fine grain (asphalt, concrete) laid over the
//! HD textures close to the camera, where even the HD pages are magnified. Made here from noise,
//! so no picture is shipped: it tiles seamlessly, its mean is mid-grey (so it shifts no colour)
//! and its mipmaps fade to that mean, so the grain dies away with the distance by itself.

use open_pod_mesh::RgbaImage;

/// The picture's side, in texels.
pub(crate) const DETAIL_SIZE: usize = 512;

/// Octaves of the noise: lattice cells across the picture, and weight. Fine octaves weigh most:
/// the coarse look is the HD page's; the detail only adds what it lacks.
const OCTAVES: [(usize, f32); 5] = [(8, 0.35), (16, 0.55), (32, 0.8), (64, 1.0), (128, 0.9)];
/// Weight of the per-texel speckle, the finest grain (gravel in the asphalt).
const SPECKLE: f32 = 0.6;

/// A stable hash of a lattice point to 0..1.
fn hash(x: usize, y: usize, seed: u32) -> f32 {
    // Only the low bits matter: the picture is far smaller than 2³².
    let (x, y) = (x as u32, y as u32);
    let mut h =
        x.wrapping_mul(0x8DA6_B343) ^ y.wrapping_mul(0xD816_3841) ^ seed.wrapping_mul(0xCB1A_B31F);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5BD1_E995);
    h ^= h >> 15;
    f32::from(u16::try_from(h & 0xFFFF).unwrap_or(0)) / 65535.0
}

/// Value noise over `cells` lattice cells across `size` texels, wrapping at the picture's edge.
fn value_noise(x: usize, y: usize, size: usize, cells: usize, seed: u32) -> f32 {
    let per_cell = size / cells;
    let at = |t: usize| {
        let i = t / per_cell;
        let s = (t % per_cell) as f32 / per_cell as f32;
        // Smoothstep between lattice points.
        (i % cells, (i + 1) % cells, s * s * (3.0 - 2.0 * s))
    };
    let (x0, x1, sx) = at(x);
    let (y0, y1, sy) = at(y);
    let top = hash(x0, y0, seed) * (1.0 - sx) + hash(x1, y0, seed) * sx;
    let bottom = hash(x0, y1, seed) * (1.0 - sx) + hash(x1, y1, seed) * sx;
    top * (1.0 - sy) + bottom * sy
}

/// The detail picture, grey: mean 128, spread over most of 0..255, tiling seamlessly.
#[must_use]
pub(crate) fn detail_image() -> RgbaImage {
    let size = DETAIL_SIZE;
    let mut values = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            let mut v = 0.0;
            for (seed, &(cells, weight)) in (1u32..).zip(OCTAVES.iter()) {
                v += weight * (value_noise(x, y, size, cells, seed) - 0.5);
            }
            v += SPECKLE * (hash(x, y, 99) - 0.5);
            values.push(v);
        }
    }
    let count = values.len() as f32;
    let mean = values.iter().sum::<f32>() / count;
    let spread = (values.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / count).sqrt();
    // About ±2.5 standard deviations onto 0..255, mid-grey the mean.
    let scale = 0.2 / spread.max(1e-6);
    let mut image = RgbaImage::filled(size, size, [128, 128, 128, 255]);
    for (y, row) in values.chunks(size).enumerate() {
        for (texel, v) in image.row_mut(y).iter_mut().zip(row) {
            let grey = (0.5 + (v - mean) * scale).clamp(0.0, 1.0);
            let byte = u8::try_from((grey * 255.0).round() as i32).unwrap_or(128);
            *texel = [byte, byte, byte, 255];
        }
    }
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grey(image: &RgbaImage, x: usize, y: usize) -> f32 {
        f32::from(image.get(x, y)[0])
    }

    #[test]
    fn the_detail_is_mid_grey_on_average_and_the_same_each_time() {
        let image = detail_image();
        let mut sum = 0.0;
        for y in 0..DETAIL_SIZE {
            for x in 0..DETAIL_SIZE {
                sum += grey(&image, x, y);
            }
        }
        let mean = sum / (DETAIL_SIZE * DETAIL_SIZE) as f32;
        assert!((mean - 127.5).abs() < 3.0, "mean {mean}");
        assert_eq!(image, detail_image());
    }

    #[test]
    fn the_detail_tiles_without_a_seam() {
        let image = detail_image();
        let last = DETAIL_SIZE - 1;
        // Across the wrap, neighbours differ no more than neighbours inside do.
        let step = |a: f32, b: f32| (a - b).abs();
        let (mut inside, mut across) = (0.0, 0.0);
        for t in 0..DETAIL_SIZE {
            inside += step(grey(&image, 1, t), grey(&image, 2, t));
            across += step(grey(&image, last, t), grey(&image, 0, t));
            inside += step(grey(&image, t, 1), grey(&image, t, 2));
            across += step(grey(&image, t, last), grey(&image, t, 0));
        }
        assert!(across < inside * 1.25, "across {across}, inside {inside}");
    }
}
