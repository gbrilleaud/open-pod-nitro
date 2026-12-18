// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: the panorama's shaders on a real GPU, in a hidden window: the game's band as
//! drawn, smoothed, and an HD band made from it, which must stand where the game's band stands.
//!
//! Needs a graphics card and OpenGL 3.3, so it is ignored by default:
//! `cargo test -p open-pod-render --test panorama_gpu -- --ignored`.

use std::sync::Mutex;

use glam::Vec3;
use open_pod_mesh::RgbaImage;
use open_pod_mesh::light::RenderProfile;
use open_pod_mesh::sky::{Panorama, PanoramaLayout, SkyStyle, SkyView};
use open_pod_render::GpuSky;
use raylib::prelude::*;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 160;
/// What shows where the band is transparent.
const CLEAR: [u8; 3] = [255, 0, 255];

/// Shader messages from raylib's log: a failed compilation shows here.
static FAILURES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log(level: TraceLogLevel, text: &str) {
    if matches!(
        level,
        TraceLogLevel::LOG_WARNING | TraceLogLevel::LOG_ERROR | TraceLogLevel::LOG_FATAL
    ) {
        FAILURES.lock().unwrap().push(text.to_owned());
    }
}

/// A BL4 page whose band has a wavy skyline over transparent sky, a colour per position.
fn panorama() -> Panorama {
    let mut image = RgbaImage::filled(256, 256, [0; 4]);
    for p in 0..1024usize {
        let skyline = 30.0 + 18.0 * (p as f32 * 0.07).sin() + 8.0 * (p as f32 * 0.31).sin();
        for h in 0..64usize {
            let (x, y) = (p % 256, p / 256 * 64 + 63 - h);
            if (h as f32) < skyline {
                image.row_mut(y)[x] = [(p % 256) as u8, 90 + h as u8, 200, 255];
            }
        }
    }
    Panorama {
        image,
        tan_start: -0.05,
        tan_end: 0.3,
        layout: PanoramaLayout::Strips,
    }
}

/// `band` enlarged `k` times, nearest, its colours premultiplied.
fn enlarged(band: &RgbaImage, factor: usize) -> RgbaImage {
    let mut out = RgbaImage::filled(band.width() * factor, band.height() * factor, [0; 4]);
    for y in 0..out.height() {
        for (x, px) in out.row_mut(y).iter_mut().enumerate() {
            let texel = band.get(x / factor, y / factor);
            let alpha = u32::from(texel[3]);
            *px = texel.map(|c| (u32::from(c) * alpha / 255) as u8);
            px[3] = texel[3];
        }
    }
    out
}

/// One frame of `sky` looking along +x, as RGB rows.
fn render(rl: &mut RaylibHandle, thread: &RaylibThread, sky: &mut GpuSky) -> Vec<[u8; 3]> {
    render_at(rl, thread, sky, 50.0)
}

/// The same with a vertical field of view of `fovy` degrees.
fn render_at(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    sky: &mut GpuSky,
    fovy: f32,
) -> Vec<[u8; 3]> {
    let mut target = rl.load_render_texture(thread, WIDTH, HEIGHT).unwrap();
    let camera = Camera3D::perspective(
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(1.0, 0.12, 0.0),
        Vector3::new(0.0, 1.0, 0.0),
        fovy,
    );
    {
        let mut d = rl.begin_drawing(thread);
        let mut t = d.begin_texture_mode(thread, &mut target);
        t.clear_background(Color::new(CLEAR[0], CLEAR[1], CLEAR[2], 255));
        let mut d3 = t.begin_mode3D(camera);
        sky.draw(&mut d3, Vec3::ZERO, 0.0);
    }
    let image = target.texture().load_image().unwrap();
    image
        .get_image_data()
        .iter()
        .map(|c| [c.r, c.g, c.b])
        .collect()
}

fn view(panorama: &Panorama) -> SkyView {
    SkyView {
        plane: None,
        panorama: Some(panorama.clone()),
        sun: None,
        clear: [0, 0, 0, 255],
        flare_page: None,
    }
}

/// Share of pixels that show the band (not the clear colour), and mean colour difference.
fn compare(a: &[[u8; 3]], b: &[[u8; 3]]) -> (f32, f32, f32) {
    let shown = |p: &[[u8; 3]]| p.iter().filter(|c| **c != CLEAR).count() as f32 / p.len() as f32;
    let diff: f32 = (a.iter().zip(b))
        .map(|(x, y)| (0..3).map(|k| f32::from(x[k].abs_diff(y[k]))).sum::<f32>() / 3.0)
        .sum::<f32>()
        / a.len() as f32;
    (shown(a), shown(b), diff)
}

#[test]
#[ignore = "needs a graphics card"]
fn hd_and_smooth_bands_stand_where_the_game_draws_its_band() {
    raylib::core::callbacks::set_trace_log_callback(log).unwrap();
    let (mut rl, thread) = raylib::init()
        .size(WIDTH as i32, HEIGHT as i32)
        .title("panorama")
        .hidden()
        .build();
    let panorama = panorama();
    let band = enlarged(&panorama.band(), 8);
    for style in [SkyStyle::Original, SkyStyle::Extended] {
        let upload = |rl: &mut RaylibHandle| {
            GpuSky::upload(rl, &thread, &view(&panorama), RenderProfile::Glide, style).unwrap()
        };
        let mut game = upload(&mut rl);
        let as_drawn = render(&mut rl, &thread, &mut game);
        let mut smooth = upload(&mut rl);
        smooth.smooth_panorama(true);
        let smoothed = render(&mut rl, &thread, &mut smooth);
        let mut hd = upload(&mut rl);
        hd.use_hd_panorama(&mut rl, &thread, &panorama, &band, style)
            .unwrap();
        let hd_drawn = render(&mut rl, &thread, &mut hd);
        // `PANORAMA_GPU_SHOTS=<folder>`: the three, close up, as pictures to look at.
        if let Some(dir) = std::env::var_os("PANORAMA_GPU_SHOTS") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            for (name, sky) in [
                ("game", &mut game),
                ("smooth", &mut smooth),
                ("hd", &mut hd),
            ] {
                let pixels = render_at(&mut rl, &thread, sky, 8.0);
                let mut image = Image::gen_image_color(WIDTH as i32, HEIGHT as i32, Color::BLACK);
                for (k, [r, g, b]) in pixels.into_iter().enumerate() {
                    let (x, y) = ((k as u32 % WIDTH) as i32, (k as u32 / WIDTH) as i32);
                    image.draw_pixel(x, HEIGHT as i32 - 1 - y, Color::new(r, g, b, 255));
                }
                let path = dir.join(format!("{style:?}-{name}.png"));
                image.export_image(path.to_str().unwrap());
            }
        }
        // Switching the smoothing off again gives the game's band back, pixel for pixel.
        smooth.smooth_panorama(false);
        assert!(
            render(&mut rl, &thread, &mut smooth) == as_drawn,
            "{style:?}"
        );

        let (shown, shown_smooth, diff_smooth) = compare(&as_drawn, &smoothed);
        let (_, shown_hd, diff_hd) = compare(&as_drawn, &hd_drawn);
        eprintln!(
            "{style:?}: band on {shown:.3} of the frame, smooth {shown_smooth:.3} (mean diff \
             {diff_smooth:.1}), HD {shown_hd:.3} (mean diff {diff_hd:.1})"
        );
        assert!(shown > 0.15 && shown < 0.9, "{style:?}: {shown}");
        // The same skyline: about as much band, and the same colours where it is.
        assert!((shown - shown_smooth).abs() < 0.03, "{style:?}");
        assert!((shown - shown_hd).abs() < 0.03, "{style:?}");
        assert!(diff_smooth < 12.0 && diff_hd < 12.0, "{style:?}");
    }
    let failures = FAILURES.lock().unwrap();
    let shaders: Vec<_> = (failures.iter())
        .filter(|t| t.contains("SHADER") || t.contains("Failed"))
        .collect();
    assert!(shaders.is_empty(), "{shaders:#?}");
}
