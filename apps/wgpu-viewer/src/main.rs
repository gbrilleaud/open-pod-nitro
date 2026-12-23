// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro spike: a POD track drawn with wgpu and winit (pure Rust) instead of raylib,
//! to judge a portable third program (Vulkan, DX12, Metal; WebGPU or WebGL2 in a browser).
//! See docs/nitro/wgpu-essai.md.

mod app;
#[cfg(not(target_arch = "wasm32"))]
mod load;
mod renderer;
#[cfg(not(target_arch = "wasm32"))]
mod rt_probe;
mod scene;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::path::PathBuf;

    use anyhow::Result;
    use clap::{Parser, ValueEnum};
    use open_pod_formats::AssetVariant;
    use winit::event_loop::EventLoop;

    use crate::app::{App, Options};
    use crate::load::{Source, load};

    /// A POD track in wgpu: free camera (drag the mouse, WASD or ZQSD, E/Q up and down, Shift
    /// faster, Alt slower), L shading by the normals, K sky, T top view, R start, P prints the
    /// camera, Esc quits.
    #[derive(Debug, Parser)]
    #[command(version, about)]
    // Command-line switches.
    #[allow(clippy::struct_excessive_bools)]
    struct Cli {
        #[arg(
            long,
            value_name = "DIR",
            help = "The game's DATA directory [default: $OPEN_POD_DATA_DIR, else DATA beside the program or in the current directory]"
        )]
        data: Option<PathBuf>,
        /// Track, by file name (e.g. BELTANE); default the first.
        #[arg(long, value_name = "NAME")]
        track: Option<String>,
        /// Asset set: software renderer (BL3) or 3dfx (BL4).
        #[arg(long, value_enum, default_value_t = Variant::Bl4)]
        variant: Variant,
        /// An HD texture pack's folder (with pack.toml).
        #[arg(long, value_name = "DIR")]
        pack: Option<PathBuf>,
        /// A sky pack's folder (with pack.toml); else the game's sky.
        #[arg(long, value_name = "DIR")]
        skies: Option<PathBuf>,
        /// Start with the top view.
        #[arg(long)]
        overview: bool,
        /// Present as fast as possible (no vertical sync).
        #[arg(long)]
        no_vsync: bool,
        /// Run this many seconds without vertical sync, log the frame rate and quit.
        #[arg(long, value_name = "SECONDS")]
        bench: Option<f32>,
        /// Render a frame into this PNG file and quit.
        #[arg(long, value_name = "FILE")]
        screenshot: Option<PathBuf>,
        /// Show the test scene (no game data needed), as the browser build does.
        #[arg(long)]
        test_scene: bool,
        /// Run the ray-tracing compute probe (a BVH in WGSL) and quit.
        #[arg(long)]
        rt_probe: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
    enum Variant {
        Bl3,
        Bl4,
    }

    pub(crate) fn main() -> Result<()> {
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
        let cli = Cli::parse();
        let source = Source {
            data: cli.data.as_deref(),
            track: cli.track.as_deref(),
            variant: match cli.variant {
                Variant::Bl3 => AssetVariant::Software,
                Variant::Bl4 => AssetVariant::Voodoo,
            },
            pack: cli.pack.as_deref(),
            skies: cli.skies.as_deref(),
        };
        if cli.rt_probe {
            let loaded = crate::load::track_scene(&source)?;
            return pollster::block_on(crate::rt_probe::run(&loaded.scene));
        }
        let started = std::time::Instant::now();
        let scene = if cli.test_scene {
            crate::scene::test_scene()
        } else {
            load(&source)?
        };
        log::info!("loaded in {:.2} s", started.elapsed().as_secs_f32());
        let options = Options {
            vsync: !cli.no_vsync && cli.bench.is_none(),
            bench: cli.bench,
            screenshot: cli.screenshot,
            overview: cli.overview,
        };
        let event_loop = EventLoop::with_user_event().build()?;
        let mut app = App::new(scene, options);
        event_loop.run_app(&mut app)?;
        Ok(())
    }
}

/// Makes the window's renderer: at once on the desktop.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn make_renderer(app: &mut app::App, window: std::sync::Arc<winit::window::Window>) {
    let made = pollster::block_on(renderer::Renderer::new(
        window,
        &app.scene,
        app.options.vsync,
    ));
    match made {
        Ok(renderer) => app.ready(renderer),
        Err(e) => {
            log::error!("{e:#}");
            std::process::exit(1);
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) use web::make_renderer;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> anyhow::Result<()> {
    native::main()
}

#[cfg(target_arch = "wasm32")]
fn main() {
    web::main();
}

#[cfg(test)]
mod tests {
    /// Every shader parses and validates (as wgpu would on any back end), without a GPU.
    #[test]
    fn shaders_are_valid_wgsl() {
        for (name, source) in [
            ("track.wgsl", include_str!("track.wgsl")),
            ("sky.wgsl", include_str!("sky.wgsl")),
            ("rt_probe.wgsl", include_str!("rt_probe.wgsl")),
        ] {
            let module = naga::front::wgsl::parse_str(source)
                .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::default(),
            )
            .validate(&module)
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        }
    }
}
