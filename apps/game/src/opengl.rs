// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: `nitro.toml`'s `[render]`, what the game draws with. A build has one, chosen
//! as it is compiled: `open-pod` draws with OpenGL 3.3, as open-pod does; beside it,
//! `open-pod-gl43`, built with the `nitro-gl43` feature, with OpenGL 4.3 and the placed lights'
//! shadows (`docs/nitro/raytracing-study.md` §5.5), and `open-pod-vulkan` with Vulkan, through
//! wgpu (`docs/nitro/vulkan.md`).
//!
//! Asked for another, `open-pod` runs it before its own window, with its own arguments and
//! folder, waits for it and ends with its exit code ([`hand_over`]). When that program is
//! missing, cannot start, or finds no OpenGL 4.3 or no Vulkan on the machine (its window then
//! fails and it ends with [`NO_WINDOW`], [`window`]), `open-pod` says so in the log and goes on:
//! from Vulkan to the OpenGL the file asks for, from OpenGL 4.3 to its own 3.3. The two others
//! never run another program: asked for something else, they say so and draw as they can.

use std::any::Any;
use std::env;
use std::ffi::OsString;
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::Command;

use open_pod_nitro::config::{Engine, OpenGl, RenderSettings};
use raylib::prelude::*;

/// What a build draws with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Api {
    Gl(OpenGl),
    Vulkan,
}

impl fmt::Display for Api {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gl(version) => write!(f, "OpenGL {version}"),
            Self::Vulkan => f.write_str("Vulkan"),
        }
    }
}

impl Api {
    /// What `render` asks for first.
    const fn asked(render: RenderSettings) -> Self {
        match render.engine {
            Engine::Vulkan => Self::Vulkan,
            Engine::OpenGl => Self::Gl(render.opengl),
        }
    }

    /// The build's program, beside the others (with `.exe` on Windows).
    const fn program(self) -> &'static str {
        match self {
            Self::Gl(OpenGl::V3_3) => "open-pod",
            Self::Gl(OpenGl::V4_3) => "open-pod-gl43",
            Self::Vulkan => "open-pod-vulkan",
        }
    }

    /// The line of the file that asks for it.
    const fn key(self) -> &'static str {
        match self {
            Self::Gl(OpenGl::V3_3) => "opengl = \"3.3\"",
            Self::Gl(OpenGl::V4_3) => "opengl = \"4.3\"",
            Self::Vulkan => "engine = \"vulkan\"",
        }
    }
}

/// This build's.
const BUILT: Api = if cfg!(feature = "nitro-vulkan") {
    Api::Vulkan
} else if cfg!(feature = "nitro-gl43") {
    Api::Gl(OpenGl::V4_3)
} else {
    Api::Gl(OpenGl::V3_3)
};

/// The exit code of a build whose window could not be made: no OpenGL 4.3, or no Vulkan, on this
/// machine. The `open-pod` that ran it then goes on without. Not one the game ends with otherwise
/// (0, 1 on an error, 101 on a panic).
const NO_WINDOW: i32 = 75;

/// Set for the program `open-pod` runs in its place. One run that way that is not the build its
/// name says (a 3.3 one renamed, say) runs nothing then: no loop.
const HANDED_OVER: &str = "OPEN_POD_NITRO_HANDED_OVER";

/// Windows' exit codes for a program that never ran: a DLL or one of its functions missing, not
/// a program for this machine.
#[cfg(windows)]
const NEVER_RAN: [u32; 3] = [0xC000_0135, 0xC000_0139, 0xC000_007B];

/// The builds to run in this one's place, the first that can: none when `asked` is what this one
/// (`built`) draws with, when it is not `open-pod`, or was itself run in another's place.
fn others(asked: RenderSettings, built: Api, handed_over: bool) -> Vec<Api> {
    if handed_over || built != Api::Gl(OpenGl::V3_3) {
        return Vec::new();
    }
    let vulkan = (asked.engine == Engine::Vulkan).then_some(Api::Vulkan);
    let gl43 = (asked.opengl == OpenGl::V4_3).then_some(Api::Gl(OpenGl::V4_3));
    vulkan.into_iter().chain(gl43).collect()
}

/// What the log says of a game that draws here, and whether it is a warning: not what was asked.
fn drawn_here(asked: RenderSettings, built: Api, handed_over: bool) -> (String, bool) {
    let wish = Api::asked(asked);
    if wish == built {
        return (format!("Nitro: {built}"), false);
    }
    let why = if built != Api::Gl(OpenGl::V3_3) {
        let program = wish.program();
        format!("this is the {built} build ({program} draws in {wish})")
    } else if handed_over {
        format!("this program, run in open-pod's place, is not the {wish} build")
    } else {
        "it could not run".into()
    };
    let line = format!("Nitro: [render] {} but {why}: {built}", wish.key());
    (line, true)
}

/// As the game starts, before its window: runs the build `nitro.toml` in `save_dir` asks for in
/// this one's place, and ends with its exit code; returns when the game goes on here.
pub(crate) fn hand_over(save_dir: Option<&Path>) {
    let asked = match save_dir.map(RenderSettings::load) {
        Some(Ok(render)) => render,
        Some(Err(error)) => {
            log::warn!("Nitro: [render] unreadable, {BUILT}: {error}");
            return;
        }
        None => RenderSettings::default(),
    };
    #[cfg(feature = "nitro-vulkan")]
    raylib::rays::want(asked.hardware_rays);
    let handed_over = env::var_os(HANDED_OVER).is_some();
    for other in others(asked, BUILT, handed_over) {
        let name = format!("{}{}", other.program(), env::consts::EXE_SUFFIX);
        // Without this program's own path, nowhere to look for it.
        let program = env::current_exe()
            .map_or_else(|_| PathBuf::from(&name), |exe| exe.with_file_name(&name));
        let key = other.key();
        if !program.is_file() {
            log::warn!(
                "Nitro: [render] {key} but {} is not there: no {other}",
                program.display()
            );
            continue;
        }
        log::info!(
            "Nitro: [render] {key}: the game goes on in {}",
            program.display()
        );
        if let Some(code) = run(&program, other, env::args_os().skip(1).collect()) {
            std::process::exit(code);
        }
    }
    match drawn_here(asked, BUILT, handed_over) {
        (line, false) => log::info!("{line}"),
        (line, true) => log::warn!("{line}"),
    }
}

/// Runs a build's `program` with `args`, in this one's folder, and waits for it: its exit code,
/// or none when it could not draw and this program should go on.
fn run(program: &Path, build: Api, args: Vec<OsString>) -> Option<i32> {
    let status = Command::new(program)
        .args(args)
        .env(HANDED_OVER, "1")
        .status();
    let code = match status {
        Ok(status) => status.code(),
        Err(error) => {
            log::warn!("Nitro: {} could not start ({error})", program.display());
            return None;
        }
    };
    match code {
        Some(NO_WINDOW) => {
            log::warn!("Nitro: no {build} on this machine");
            None
        }
        Some(code) if never_ran(code) => {
            log::warn!(
                "Nitro: {} could not start (code {:#x})",
                program.display(),
                code.cast_unsigned()
            );
            None
        }
        Some(code) => Some(code),
        // Ended by a signal (Unix).
        None => Some(1),
    }
}

/// Whether a program's exit code says it never ran.
fn never_ran(code: i32) -> bool {
    #[cfg(windows)]
    return NEVER_RAN.contains(&code.cast_unsigned());
    #[cfg(not(windows))]
    {
        let _ = code;
        false
    }
}

/// The game's window. A build that is not `open-pod` ends with [`NO_WINDOW`] when it cannot make
/// one: no OpenGL 4.3, or no Vulkan, on this machine. raylib panics then; its panic is caught and
/// said in the log.
pub(crate) fn window(builder: &RaylibBuilder<'_>) -> (RaylibHandle, RaylibThread) {
    if BUILT == Api::Gl(OpenGl::V3_3) {
        return builder.build();
    }
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let made = panic::catch_unwind(AssertUnwindSafe(|| builder.build()));
    panic::set_hook(hook);
    match made {
        Ok(window) => window,
        Err(why) => {
            let then = if env::var_os(HANDED_OVER).is_some() {
                "open-pod goes on without"
            } else {
                "run open-pod, which draws in OpenGL 3.3"
            };
            log::error!(
                "Nitro: no {BUILT} window ({}): the graphics card or its driver lacks {BUILT}; \
                 {then}",
                panic_text(why.as_ref())
            );
            std::process::exit(NO_WINDOW);
        }
    }
}

/// A panic's message.
fn panic_text(why: &(dyn Any + Send)) -> &str {
    (why.downcast_ref::<&str>().copied())
        .or_else(|| why.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("raylib")
}

#[cfg(test)]
mod tests {
    use super::*;

    const GL33: Api = Api::Gl(OpenGl::V3_3);
    const GL43: Api = Api::Gl(OpenGl::V4_3);

    fn asked(engine: Engine, opengl: OpenGl) -> RenderSettings {
        RenderSettings {
            engine,
            opengl,
            ..RenderSettings::default()
        }
    }

    /// Every wish the file can hold.
    fn wishes() -> impl Iterator<Item = RenderSettings> {
        [Engine::OpenGl, Engine::Vulkan]
            .into_iter()
            .flat_map(|engine| [OpenGl::V3_3, OpenGl::V4_3].map(|gl| asked(engine, gl)))
    }

    /// `open-pod` runs what is asked, Vulkan before the OpenGL to fall back to, and nothing for
    /// its own OpenGL 3.3 or once run in another's place.
    #[test]
    fn open_pod_hands_over_to_what_is_asked() {
        let run = |engine, gl| others(asked(engine, gl), GL33, false);
        assert_eq!(run(Engine::OpenGl, OpenGl::V3_3), []);
        assert_eq!(run(Engine::OpenGl, OpenGl::V4_3), [GL43]);
        assert_eq!(run(Engine::Vulkan, OpenGl::V3_3), [Api::Vulkan]);
        assert_eq!(run(Engine::Vulkan, OpenGl::V4_3), [Api::Vulkan, GL43]);
        for wish in wishes() {
            assert_eq!(others(wish, GL33, true), []);
        }
    }

    /// The other builds run nothing, whatever is asked: no loop.
    #[test]
    fn the_other_builds_never_hand_over() {
        for built in [GL43, Api::Vulkan] {
            for wish in wishes() {
                for handed_over in [false, true] {
                    assert_eq!(others(wish, built, handed_over), []);
                }
            }
        }
    }

    /// Drawing with something other than what the file asks for is a warning in the log.
    #[test]
    fn a_choice_against_the_file_is_a_warning() {
        for built in [GL33, GL43, Api::Vulkan] {
            for wish in wishes() {
                for handed_over in [false, true] {
                    let (line, warning) = drawn_here(wish, built, handed_over);
                    assert_eq!(warning, Api::asked(wish) != built, "{line}");
                    assert!(line.ends_with(&built.to_string()), "{line}");
                }
            }
        }
        let (line, _) = drawn_here(RenderSettings::default(), Api::Vulkan, false);
        assert_eq!(
            line,
            "Nitro: [render] opengl = \"3.3\" but this is the Vulkan build (open-pod draws in \
             OpenGL 3.3): Vulkan"
        );
    }

    #[test]
    fn the_exit_codes_tell_a_program_that_never_ran() {
        assert!(!never_ran(0) && !never_ran(1) && !never_ran(101) && !never_ran(NO_WINDOW));
        #[cfg(windows)]
        assert!(never_ran(0xC000_0135_u32.cast_signed()));
    }

    #[test]
    fn a_panic_says_what_went_wrong() {
        let text: Box<dyn Any + Send> = Box::new("no window");
        assert_eq!(panic_text(text.as_ref()), "no window");
        let owned: Box<dyn Any + Send> = Box::new(String::from("no context"));
        assert_eq!(panic_text(owned.as_ref()), "no context");
        assert_eq!(panic_text(&5_u8), "raylib");
    }
}
