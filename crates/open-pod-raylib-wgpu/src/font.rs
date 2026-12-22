// SPDX-License-Identifier: GPL-3.0-or-later AND Zlib
//! raylib's default font: 224 characters from the space on (Latin-1), 10 texels high, a bit a
//! texel, on a picture 128 texels wide.
//!
//! The picture and the widths are raylib's own (`LoadFontDefault`, rtext.c), copyright (c)
//! 2013-2026 Ramon Santamaria (@raysan5), under the zlib licence, copied as they are.

use crate::image::Image;
use crate::types::Rectangle;

/// The first character.
const FIRST: u32 = 32;
/// A character's height, and the gap around each.
pub(crate) const HEIGHT: i32 = 10;
const GAP: i32 = 1;
/// The picture's side.
const SIDE: i32 = 128;

/// The picture's bits, 32 texels a word from its lowest bit; the rest is empty.
#[rustfmt::skip]
const BITS: [u32; 438] = [
    0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0020_0020, 0x0001_b000, 0x0000_0000,
    0x0000_0000, 0x8ef9_2520, 0x0002_0a00, 0x7dbe_8000, 0x1f7d_f45f, 0x4a2b_f2a0, 0x0852_091e,
    0x4122_4000, 0x1004_1450, 0x2e29_2020, 0x0822_0812, 0x4122_2000, 0x1004_1450, 0x10f9_2020,
    0x3efa_084c, 0x7d22_103c, 0x107d_f7de, 0xe8a1_2020, 0x0822_0832, 0x0522_0800, 0x1045_0410,
    0xa4a3_f000, 0x0852_0832, 0x0522_0400, 0x1045_0410, 0xe2f9_2020, 0x0002_085e, 0x7d3e_0281,
    0x107d_f41f, 0x0020_0000, 0x8001_b000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000,
    0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000,
    0x0000_0000, 0x0000_0000, 0x0000_0000, 0xc000_0fbe, 0xfbf7_e00f, 0x5fbf_7e7d, 0x0050_bee8,
    0x4408_08a2, 0x0a14_2fe8, 0x5081_0285, 0x0050_a048, 0x49e4_28a2, 0x0a14_2828, 0x4081_0284,
    0x0048_a048, 0x1002_0fbe, 0x09f7_ebaf, 0xd89f_3e84, 0x0047_a04f, 0x09e4_8822, 0x0a14_2aa1,
    0x5081_0284, 0x0048_a048, 0x0408_2822, 0x0a14_2fa0, 0x5081_0285, 0x0050_a248, 0x0000_8fbe,
    0xfbf4_2021, 0x5f81_7e7d, 0x07d0_9ce8, 0x0000_8000, 0x0000_0fe0, 0x0000_0000, 0x0000_0000,
    0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000,
    0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x000c_0180, 0xdfbf_4282, 0x0bfb_f7ef,
    0x4285_0505, 0x0048_04bf, 0x50a1_42c6, 0x0840_1428, 0x4285_2505, 0x00a8_08a0, 0x50a1_46aa,
    0x0840_1428, 0x4285_2505, 0x0008_1090, 0x5fa1_4a92, 0x0843_f7e8, 0x7e79_2505, 0x0008_2088,
    0x40a1_5282, 0x0842_0128, 0x4085_2489, 0x0008_4084, 0x40a1_6282, 0x0842_022a, 0x4085_2451,
    0x0008_8082, 0xc0bf_4282, 0xf843_f42f, 0x7e85_fc21, 0x3e09_00bf, 0x0000_0000, 0x0000_0004,
    0x0000_0000, 0x000c_0180, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000,
    0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000,
    0x0400_0402, 0x4148_2000, 0x0000_0000, 0x0000_0800, 0x0400_0404, 0x4100_203c, 0x0000_0000,
    0x0000_0800, 0xf7df_7df0, 0x514b_ef85, 0xbefb_efbe, 0x0451_3bef, 0x1441_4500, 0x494a_2885,
    0xa28a_28aa, 0x0451_0820, 0xf441_45f0, 0x474a_289d, 0xa28a_28aa, 0x0451_0be0, 0x1441_4510,
    0x494a_2884, 0xa28a_28aa, 0x0291_0a00, 0xf7df_7df0, 0xd14a_2f85, 0xbefb_e8aa, 0x011f_7be0,
    0x0000_0000, 0x0040_0804, 0x2008_0000, 0x0000_0000, 0x0000_0000, 0x0060_0f84, 0x2008_0000,
    0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0xac00_0000, 0x0000_0f01,
    0x0000_0000, 0x0000_0000, 0x2400_0000, 0x0000_0f01, 0x0000_0000, 0x0600_0000, 0x2400_0000,
    0x0000_0f01, 0x0000_0000, 0x0910_8000, 0x24fa_28a2, 0x0000_0f01, 0x0000_0000, 0x013e_0000,
    0x2242_252a, 0x0000_0f52, 0x0000_0000, 0x038a_8000, 0x2422_222a, 0x0000_0f29, 0x0000_0000,
    0x010a_8000, 0x2412_252a, 0x0000_0f01, 0x0000_0000, 0x010a_8000, 0x24fb_e8be, 0x0000_0f01,
    0x0000_0000, 0x0ebe_8000, 0xac02_0000, 0x0000_0f01, 0x0000_0000, 0x0004_8000, 0x0003_e000,
    0x0000_0f00, 0x0000_0000, 0x0000_8000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000,
    0x0000_0000, 0x0000_0038, 0x8443_b80e, 0x0020_3a03, 0x02be_a080, 0xf000_0020, 0xc452_208a,
    0x0420_2b02, 0xf802_9122, 0x07f0_003b, 0xe44b_388e, 0x0220_3a02, 0x081e_8a1c, 0x0411_e92a,
    0xf442_0be0, 0x0124_8202, 0xe814_0414, 0x05d1_04ba, 0xe7c3_b880, 0x0089_3a0a, 0x283c_0e1c,
    0x0450_0902, 0xc440_0080, 0x0044_8002, 0xe820_8422, 0x0450_0002, 0x8040_0000, 0x0520_0002,
    0x083e_8e00, 0x0410_0002, 0x8040_03e0, 0x0700_0042, 0xf800_8400, 0x07f0_0003, 0x8040_0000,
    0x0400_0022, 0x0000_0000, 0x0000_0000, 0x8040_0000, 0x0400_0002, 0x0000_0000, 0x0000_0000,
    0x0000_0000, 0x0000_0000, 0x0080_0702, 0x1848_a0c2, 0x8401_0000, 0x0292_0921, 0x0104_2642,
    0x0000_5121, 0x4202_3f7f, 0x0029_1002, 0xefc0_1422, 0x7efd_fbf7, 0xefdf_a109, 0x03bb_bbf7,
    0x2844_0f12, 0x4285_0a14, 0x2040_8109, 0x0111_1010, 0x2844_0408, 0x4285_0a14, 0x2040_817f,
    0x0111_1010, 0xefc7_8204, 0x7efd_fbf7, 0xe7cf_8109, 0x0111_11f3, 0x2850_a932, 0x4285_0a14,
    0x2040_a109, 0x0111_1010, 0x2850_b840, 0x4285_0a14, 0xefdf_bf79, 0x03bb_bbf7, 0x001f_a020,
    0x0000_0000, 0x0000_1000, 0x0000_0000, 0x0000_2070, 0x0000_0000, 0x0000_0000, 0x0000_0000,
    0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0802_2800, 0x0001_2283, 0x0243_0802,
    0x0101_0001, 0x8404_147c, 0x2000_0144, 0x8004_8404, 0x0082_3f08, 0xdfbf_4284, 0x7e03_f7ef,
    0x1428_50a1, 0x0000_210a, 0x50a1_4684, 0x528a_1428, 0x1428_50a1, 0x03ef_a17a, 0x50a1_4a9e,
    0x5252_1428, 0x1428_50a1, 0x0208_1f4a, 0x50a1_5284, 0x4a22_1428, 0xf428_50a1, 0x03ef_a14b,
    0x50a1_6284, 0x4a52_1428, 0x0428_50a1, 0x0228_a17a, 0xdfbf_427c, 0x7e8b_f7ef, 0xf7ef_dfbf,
    0x03ef_bd0b, 0x0000_0000, 0x0400_0000, 0x0000_0000, 0x0000_0008, 0x0000_0000, 0x0000_0000,
    0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0020_0508,
    0x0084_0400, 0x1145_8122, 0x0001_4210, 0x0051_4294, 0x5142_0800, 0x20a2_2a94, 0x0050_a508,
    0x0020_0000, 0x0000_0000, 0x0005_0000, 0x0800_0000, 0xfefb_efbe, 0xfbef_befb, 0xfbeb_9114,
    0x00fb_efbe, 0x2082_0820, 0x8a28_a20a, 0x8a28_9114, 0x3e8a_28a2, 0xfefb_efbe, 0xfbef_be0b,
    0x8a28_9114, 0x008a_28a2, 0x228a_28a2, 0x0820_8208, 0x8a28_9114, 0x088a_28a2, 0xfefb_efbe,
    0xfbef_befb, 0xfa2f_9114, 0x00fb_efbe, 0x0000_0000, 0x0000_0040, 0x0000_0000, 0x0000_0000,
    0x0000_0000, 0x0000_0020, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000, 0x0000_0000,
    0x0000_0000, 0x0021_0100, 0x0000_0004, 0x0000_0000, 0x0000_0000, 0x1450_8200, 0x0000_1402,
    0x0000_0000, 0x0000_0000, 0x0000_0010, 0x0000_0020, 0x0000_0000, 0x0000_0000, 0xa28a_28be,
    0x0000_2228, 0x0000_0000, 0x0000_0000, 0xa28a_28aa, 0x0000_22e8, 0x0000_0000, 0x0000_0000,
    0xa28a_28aa, 0x0000_22a8, 0x0000_0000, 0x0000_0000, 0xa28a_28aa, 0x0000_22e8, 0x0000_0000,
    0x0000_0000, 0xbefb_efbe, 0x0000_3e2f, 0x0000_0000, 0x0000_0000, 0x0000_0004, 0x0000_2028,
    0x0000_0000, 0x0000_0000, 0x8000_0000, 0x0000_3e0f,
];

#[rustfmt::skip]
const WIDTHS: [u8; 224] = [
    3, 1, 4, 6, 5, 7, 6, 2, 3, 3, 5, 5, 2, 4, 1, 7, 5, 2, 5, 5, 5, 5, 5, 5,
    5, 5, 1, 1, 3, 4, 3, 6, 7, 6, 6, 6, 6, 6, 6, 6, 6, 3, 5, 6, 5, 7, 6, 6,
    6, 6, 6, 6, 7, 6, 7, 7, 6, 6, 6, 2, 7, 2, 3, 5, 2, 5, 5, 5, 5, 5, 4, 5,
    5, 1, 2, 5, 2, 5, 5, 5, 5, 5, 5, 5, 4, 5, 5, 5, 5, 5, 5, 3, 1, 3, 4, 4,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 5, 5, 5, 7, 1, 5, 3, 7, 3, 5, 4, 1, 7, 4,
    3, 5, 3, 3, 2, 5, 6, 1, 2, 2, 3, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 7, 6,
    6, 6, 6, 6, 3, 3, 3, 3, 7, 6, 6, 6, 6, 6, 6, 5, 6, 6, 6, 6, 6, 6, 4, 6,
    5, 5, 5, 5, 5, 5, 9, 5, 5, 5, 5, 5, 2, 2, 3, 3, 5, 5, 5, 5, 5, 5, 5, 5,
    5, 5, 5, 5, 5, 5, 3, 5,
];

/// The picture: white, see-through where nothing is drawn.
pub(crate) fn picture() -> Image {
    let texels = (SIDE * SIDE) as usize;
    let mut data = vec![255; 4 * texels];
    for at in 0..texels {
        let word = BITS.get(at / 32).copied().unwrap_or(0);
        if word & (1 << (at % 32)) == 0 {
            data[4 * at + 3] = 0;
        }
    }
    Image::new(SIDE, SIDE, data)
}

/// The number of a character, the question mark's if there is none.
fn index(character: char) -> usize {
    let at = (character as u32).wrapping_sub(FIRST) as usize;
    if at < WIDTHS.len() {
        at
    } else {
        ('?' as u32 - FIRST) as usize
    }
}

/// A character's width in texels.
pub(crate) fn width(character: char) -> f32 {
    f32::from(WIDTHS[index(character)])
}

/// Where the characters stand on the picture, one after the other, line by line.
pub(crate) fn places() -> Vec<Rectangle> {
    let mut x = GAP;
    let mut line = 0;
    (WIDTHS.iter())
        .map(|&width| {
            let width = i32::from(width);
            if x + width + GAP >= SIDE {
                line += 1;
                x = GAP;
            }
            let y = GAP + line * (HEIGHT + GAP);
            let place = Rectangle::new(x as f32, y as f32, width as f32, HEIGHT as f32);
            x += width + GAP;
            place
        })
        .collect()
}

/// Where a character stands on the picture.
pub(crate) fn place(places: &[Rectangle], character: char) -> Rectangle {
    places[index(character)]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every place holds its character: something drawn, but for the blanks.
    #[test]
    fn the_letters_are_where_they_should_be() {
        let picture = picture();
        let texels = picture.pixels().expect("pixels");
        let places = places();
        let drawn = |character| {
            let place = place(&places, character);
            let (left, top) = (place.x as usize, place.y as usize);
            let rows = top..top + place.height as usize;
            let mut texels = rows
                .flat_map(|y| {
                    (left..left + place.width as usize)
                        .map(move |x| 4 * (y * SIDE as usize + x) + 3)
                })
                .map(|at| texels[at]);
            texels.any(|alpha| alpha != 0)
        };
        assert!(('!'..='~').all(drawn));
        assert!(!drawn(' '));
        assert_eq!(index('é'), 0xE9 - 32);
        assert_eq!(index('€'), index('?'));
    }
}
