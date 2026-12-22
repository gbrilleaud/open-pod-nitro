// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: the bloom's passes on a real GPU, in a hidden window: how strong the glow of
//! a white square is around it. The same numbers are asked of raylib and of the Vulkan build
//! (`docs/nitro/vulkan.md`), whose package runs this file too.
//!
//! Needs a graphics card, so it is ignored by default:
//! `cargo test -p open-pod-render -p open-pod-render-wgpu --test bloom_gpu -- --ignored`.

#[cfg(not(feature = "nitro-vulkan"))]
use open_pod_render::{BloomLook, GpuBloom, Viewport};
#[cfg(feature = "nitro-vulkan")]
use open_pod_render_wgpu::{BloomLook, GpuBloom, Viewport};
use raylib::prelude::*;

const WIDTH: i32 = 640;
const HEIGHT: i32 = 320;
/// The square: its left edge, its upper edge, its side.
const SQUARE: [i32; 3] = [280, 120, 80];

#[test]
#[ignore = "needs a graphics card"]
fn a_white_square_glows() {
    #[cfg(feature = "nitro-vulkan")]
    let (mut rl, thread) = raylib::init_unseen(WIDTH, HEIGHT);
    #[cfg(not(feature = "nitro-vulkan"))]
    let (mut rl, thread) = raylib::init()
        .size(WIDTH, HEIGHT)
        .title("bloom")
        .msaa_4x()
        .hidden()
        .build();
    let look = BloomLook {
        intensity: 1.0,
        threshold: 0.75,
        everywhere: true,
    };
    let mut bloom = GpuBloom::new(&mut rl, &thread, look).unwrap();
    let whole = Viewport {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    };
    for _ in 0..3 {
        let mut d = rl.begin_drawing(&thread);
        d.clear_background(Color::BLACK);
        d.draw_rectangle(SQUARE[0], SQUARE[1], SQUARE[2], SQUARE[2], Color::WHITE);
        bloom.draw(&mut d, &thread, [(whole, 0.0)]);
    }
    let image = rl.load_image_from_screen(&thread);
    // Inside the square, then further and further from it.
    let glow = [-8, 2, 8, 16, 32, 64, 128]
        .map(|away| image.get_color(SQUARE[0] - away, HEIGHT / 2).g);
    // As raylib draws it on an RTX 5070; another card may round otherwise.
    let expected = [255, 33, 21, 13, 7, 3, 1];
    let near = |(got, wanted): (&u8, &u8)| got.abs_diff(*wanted) <= 2;
    assert!(
        glow.iter().zip(&expected).all(near),
        "{glow:?}, not {expected:?}"
    );
}
