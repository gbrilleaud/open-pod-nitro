// SPDX-License-Identifier: GPL-3.0-or-later
//! PNG files to and from [`RgbaImage`]: texture packs' pictures, and the original pages exported
//! for the artists.

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};

use open_pod_mesh::RgbaImage;

/// Why a PNG could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum PngError {
    /// Opening or creating the file.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The failure.
        source: std::io::Error,
    },
    /// Decoding.
    #[error("{path}: {source}")]
    Decode {
        /// The file.
        path: PathBuf,
        /// The failure.
        source: png::DecodingError,
    },
    /// Encoding.
    #[error("{path}: {source}")]
    Encode {
        /// The file.
        path: PathBuf,
        /// The failure.
        source: png::EncodingError,
    },
    /// A colour type or bit depth packs do not take.
    #[error("{path}: {what} not supported; save as 8-bit RGB, RGBA, grey or grey with alpha")]
    Unsupported {
        /// The file.
        path: PathBuf,
        /// What it is.
        what: String,
    },
}

/// Reads an 8-bit PNG (RGB, RGBA, grey, grey + alpha, or palette, which is expanded) as RGBA.
pub fn read_png(path: &Path) -> Result<RgbaImage, PngError> {
    let file = File::open(path).map_err(|source| PngError::Io {
        path: path.to_owned(),
        source,
    })?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND);
    let decode = |source| PngError::Decode {
        path: path.to_owned(),
        source,
    };
    let mut reader = decoder.read_info().map_err(decode)?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| PngError::Unsupported {
            path: path.to_owned(),
            what: "a picture this large".to_owned(),
        })?;
    let mut buffer = vec![0; size];
    let info = reader.next_frame(&mut buffer).map_err(decode)?;
    if info.bit_depth != png::BitDepth::Eight {
        return Err(PngError::Unsupported {
            path: path.to_owned(),
            what: format!("bit depth {:?}", info.bit_depth),
        });
    }
    let (width, height) = (info.width as usize, info.height as usize);
    let bytes = &buffer[..info.buffer_size()];
    let channels = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        png::ColorType::Indexed => {
            return Err(PngError::Unsupported {
                path: path.to_owned(),
                what: "an unexpanded palette".to_owned(),
            });
        }
    };
    let mut image = RgbaImage::filled(width, height, [0, 0, 0, 255]);
    let stride = info.line_size;
    for y in 0..height {
        let line = &bytes[y * stride..y * stride + width * channels];
        for (pixel, texel) in image.row_mut(y).iter_mut().zip(line.chunks_exact(channels)) {
            *pixel = match *texel {
                [r, g, b, a] => [r, g, b, a],
                [r, g, b] => [r, g, b, 255],
                [v, a] => [v, v, v, a],
                [v] => [v, v, v, 255],
                _ => unreachable!("1 to 4 channels"),
            };
        }
    }
    Ok(image)
}

/// Writes an image as an 8-bit RGBA PNG, creating the folders on the way.
pub fn write_png(path: &Path, image: &RgbaImage) -> Result<(), PngError> {
    write(path, image, png::ColorType::Rgba, image.as_bytes())
}

/// Writes an image as an 8-bit RGB PNG, its alpha dropped: what an enlarger is given.
/// `realesrgan-ncnn-vulkan` enlarges an RGBA input's alpha apart and returns noise for many
/// small pictures (seen on the menus' buttons), even fully opaque ones.
pub fn write_png_rgb(path: &Path, image: &RgbaImage) -> Result<(), PngError> {
    let bytes: Vec<u8> = (image.as_bytes().as_chunks::<4>().0.iter())
        .flat_map(|pixel| pixel[..3].iter().copied())
        .collect();
    write(path, image, png::ColorType::Rgb, &bytes)
}

fn write(
    path: &Path,
    image: &RgbaImage,
    color: png::ColorType,
    bytes: &[u8],
) -> Result<(), PngError> {
    let io = |source| PngError::Io {
        path: path.to_owned(),
        source,
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    let file = File::create(path).map_err(io)?;
    let mut encoder = png::Encoder::new(
        BufWriter::new(file),
        image.width() as u32,
        image.height() as u32,
    );
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    let encode = |source| PngError::Encode {
        path: path.to_owned(),
        source,
    };
    let mut writer = encoder.write_header().map_err(encode)?;
    writer.write_image_data(bytes).map_err(encode)?;
    writer.finish().map_err(encode)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_rgb_picture_reads_back_opaque() {
        let mut image = RgbaImage::filled(2, 1, [10, 20, 30, 0]);
        image.row_mut(0)[1] = [200, 100, 50, 128];
        let path = std::env::temp_dir().join("open-pod-nitro-png-rgb.png");
        write_png_rgb(&path, &image).unwrap();
        let back = read_png(&path).unwrap();
        assert_eq!(back.get(0, 0), [10, 20, 30, 255]);
        assert_eq!(back.get(1, 0), [200, 100, 50, 255]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_picture_survives_a_round_trip() {
        let mut image = RgbaImage::filled(3, 2, [10, 20, 30, 255]);
        image.row_mut(1)[2] = [200, 100, 50, 128];
        let path = std::env::temp_dir().join("open-pod-nitro-png-round-trip.png");
        write_png(&path, &image).unwrap();
        let back = read_png(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back, image);
    }

    #[test]
    fn a_missing_file_says_which() {
        let path = Path::new("no/such/picture.png");
        let error = read_png(path).unwrap_err().to_string();
        assert!(error.contains("picture.png"), "{error}");
    }
}
