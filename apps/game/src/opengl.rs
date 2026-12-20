// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: `nitro.toml`'s `[render] opengl`, the OpenGL the game draws with. A build has
//! one, chosen as it is compiled (raylib's backend): `open-pod` draws with OpenGL 3.3, as
//! open-pod does, and `open-pod-gl43` beside it, built with the `nitro-gl43` feature, with OpenGL
//! 4.3 and the placed lights' shadows (`docs/nitro/raytracing-study.md` §5.5).
//!
//! Asked for 4.3, `open-pod` runs `open-pod-gl43` before its own window, with its own arguments
//! and folder, waits for it and ends with its exit code ([`hand_over`]). It draws in 3.3 itself,
//! saying why in the log, when that program is missing, cannot start, or finds no OpenGL 4.3 on
//! the machine: its window then fails and it ends with [`NO_OPENGL_43`] ([`window`]).
//! `open-pod-gl43` never runs another program: asked for 3.3, it says so and draws in 4.3.

use std::any::Any;
use std::env;
use std::ffi::OsString;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::Command;

use open_pod_nitro::config::{OpenGl, RenderSettings};
use raylib::prelude::*;

/// This build's OpenGL.
const BUILT: OpenGl = if cfg!(feature = "nitro-gl43") {
    OpenGl::V4_3
} else {
    OpenGl::V3_3
};

/// The OpenGL 4.3 build's program, beside `open-pod` (with `.exe` on Windows).
const GL43_PROGRAM: &str = "open-pod-gl43";

/// The OpenGL 4.3 build's exit code when its window could not be made: no OpenGL 4.3 on this
/// machine. The `open-pod` that ran it then draws in 3.3. Not one the game ends with otherwise
/// (0, 1 on an error, 101 on a panic).
const NO_OPENGL_43: i32 = 75;

/// Set for `open-pod-gl43` by the `open-pod` that runs it. A program run under that name that is
/// not the OpenGL 4.3 build (a 3.3 one renamed, say) runs nothing then: no loop.
const HANDED_OVER: &str = "OPEN_POD_NITRO_HANDED_OVER";

/// Windows' exit codes for a program that never ran: a DLL or one of its functions missing, not
/// a program for this machine.
#[cfg(windows)]
const NEVER_RAN: [u32; 3] = [0xC000_0135, 0xC000_0139, 0xC000_007B];

/// Where the game draws.
#[derive(Debug, PartialEq, Eq)]
enum Start {
    /// Here, in this build's OpenGL.
    Here,
    /// In the OpenGL 4.3 build, this program, run in this one's place.
    HandOver(PathBuf),
}

/// What the log says of the choice.
#[derive(Debug, PartialEq, Eq)]
enum Note {
    Info(String),
    Warn(String),
}

/// Where the game draws: `asked` by the player's file, `built` in this program; the OpenGL 4.3
/// program `gl43`, there or not; `handed_over` when this program was run in another's place.
fn choose(
    asked: OpenGl,
    built: OpenGl,
    gl43: &Path,
    gl43_there: bool,
    handed_over: bool,
) -> (Start, Note) {
    match (built, asked) {
        (OpenGl::V3_3, OpenGl::V3_3) => (Start::Here, Note::Info("Nitro: OpenGL 3.3".into())),
        (OpenGl::V4_3, OpenGl::V4_3) => (Start::Here, Note::Info("Nitro: OpenGL 4.3".into())),
        (OpenGl::V4_3, OpenGl::V3_3) => (
            Start::Here,
            Note::Warn(
                "Nitro: [render] opengl = \"3.3\" but this is the OpenGL 4.3 build: OpenGL 4.3 \
                 (open-pod draws in 3.3)"
                    .into(),
            ),
        ),
        (OpenGl::V3_3, OpenGl::V4_3) if handed_over => (
            Start::Here,
            Note::Warn(format!(
                "Nitro: run as the OpenGL 4.3 build, but this program is a 3.3 one: OpenGL 3.3 \
                 (is {} a build with the nitro-gl43 feature?)",
                gl43.display()
            )),
        ),
        (OpenGl::V3_3, OpenGl::V4_3) if !gl43_there => (
            Start::Here,
            Note::Warn(format!(
                "Nitro: [render] opengl = \"4.3\" but {} is not there: OpenGL 3.3, without the \
                 placed lights' shadows",
                gl43.display()
            )),
        ),
        (OpenGl::V3_3, OpenGl::V4_3) => (
            Start::HandOver(gl43.to_path_buf()),
            Note::Info(format!(
                "Nitro: [render] opengl = \"4.3\": the game goes on in {}",
                gl43.display()
            )),
        ),
    }
}

/// As the game starts, before its window: runs the OpenGL 4.3 build in this one's place when
/// `nitro.toml` in `save_dir` asks for it, and ends with its exit code; returns when the game
/// goes on here.
pub(crate) fn hand_over(save_dir: Option<&Path>) {
    let asked = match save_dir.map(RenderSettings::load) {
        Some(Ok(render)) => render.opengl,
        Some(Err(error)) => {
            log::warn!("Nitro: [render] unreadable, OpenGL {BUILT}: {error}");
            BUILT
        }
        None => OpenGl::default(),
    };
    let gl43 = match env::current_exe() {
        Ok(exe) => exe.with_file_name(format!("{GL43_PROGRAM}{}", env::consts::EXE_SUFFIX)),
        // Nowhere to look for it.
        Err(_) => PathBuf::from(GL43_PROGRAM),
    };
    let (start, note) = choose(
        asked,
        BUILT,
        &gl43,
        gl43.is_file(),
        env::var_os(HANDED_OVER).is_some(),
    );
    match note {
        Note::Info(line) => log::info!("{line}"),
        Note::Warn(line) => log::warn!("{line}"),
    }
    let Start::HandOver(program) = start else {
        return;
    };
    if let Some(code) = run(&program, env::args_os().skip(1).collect()) {
        std::process::exit(code);
    }
}

/// Runs the OpenGL 4.3 program with `args`, in this one's folder, and waits for it: its exit
/// code, or none when it could not draw and this program should.
fn run(program: &Path, args: Vec<OsString>) -> Option<i32> {
    let status = Command::new(program)
        .args(args)
        .env(HANDED_OVER, "1")
        .status();
    let code = match status {
        Ok(status) => status.code(),
        Err(error) => {
            log::warn!(
                "Nitro: {} could not start ({error}): OpenGL 3.3",
                program.display()
            );
            return None;
        }
    };
    match code {
        Some(NO_OPENGL_43) => {
            log::warn!(
                "Nitro: no OpenGL 4.3 on this machine: OpenGL 3.3, without the placed lights' \
                 shadows"
            );
            None
        }
        Some(code) if never_ran(code) => {
            log::warn!(
                "Nitro: {} could not start (code {:#x}): OpenGL 3.3",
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

/// The game's window. The OpenGL 4.3 build ends with [`NO_OPENGL_43`] when it cannot make one:
/// no OpenGL 4.3 on this machine. raylib panics then; its panic is caught and said in the log.
pub(crate) fn window(builder: &RaylibBuilder<'_>) -> (RaylibHandle, RaylibThread) {
    if BUILT == OpenGl::V3_3 {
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
                "open-pod goes on in OpenGL 3.3"
            } else {
                "run open-pod, which draws in OpenGL 3.3"
            };
            log::error!(
                "Nitro: no OpenGL 4.3 window ({}): the graphics card or its driver lacks OpenGL \
                 4.3; {then}",
                panic_text(why.as_ref())
            );
            std::process::exit(NO_OPENGL_43);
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

    fn choice(asked: OpenGl, built: OpenGl, there: bool, handed_over: bool) -> Start {
        choose(asked, built, Path::new("gl43"), there, handed_over).0
    }

    /// The 3.3 build hands over to the 4.3 one only when 4.3 is asked, the program is there, and
    /// it was not itself run in another's place.
    #[test]
    fn the_3_3_build_hands_over_when_4_3_is_asked_and_there() {
        let gl43 = Start::HandOver(PathBuf::from("gl43"));
        assert_eq!(choice(OpenGl::V4_3, OpenGl::V3_3, true, false), gl43);
        assert_eq!(choice(OpenGl::V3_3, OpenGl::V3_3, true, false), Start::Here);
        assert_eq!(
            choice(OpenGl::V4_3, OpenGl::V3_3, false, false),
            Start::Here
        );
        assert_eq!(choice(OpenGl::V4_3, OpenGl::V3_3, true, true), Start::Here);
    }

    /// The 4.3 build runs nothing, whatever is asked: no loop.
    #[test]
    fn the_4_3_build_never_hands_over() {
        for asked in [OpenGl::V3_3, OpenGl::V4_3] {
            for there in [false, true] {
                for handed_over in [false, true] {
                    let start = choice(asked, OpenGl::V4_3, there, handed_over);
                    assert_eq!(start, Start::Here);
                }
            }
        }
    }

    /// A choice that is not the player's says so in the log as a warning.
    #[test]
    fn a_choice_against_the_file_is_a_warning() {
        let note = |asked, built, there, handed_over| {
            choose(asked, built, Path::new("gl43"), there, handed_over).1
        };
        assert!(matches!(
            note(OpenGl::V3_3, OpenGl::V3_3, false, false),
            Note::Info(_)
        ));
        assert!(matches!(
            note(OpenGl::V4_3, OpenGl::V4_3, true, true),
            Note::Info(_)
        ));
        assert!(matches!(
            note(OpenGl::V4_3, OpenGl::V3_3, true, false),
            Note::Info(_)
        ));
        assert!(matches!(
            note(OpenGl::V3_3, OpenGl::V4_3, true, false),
            Note::Warn(_)
        ));
        let Note::Warn(missing) = note(OpenGl::V4_3, OpenGl::V3_3, false, false) else {
            panic!("a missing 4.3 build is a warning");
        };
        assert!(missing.contains("gl43 is not there"), "{missing}");
        assert!(matches!(
            note(OpenGl::V4_3, OpenGl::V3_3, true, true),
            Note::Warn(_)
        ));
    }

    #[test]
    fn the_exit_codes_tell_a_program_that_never_ran() {
        assert!(!never_ran(0) && !never_ran(1) && !never_ran(101) && !never_ran(NO_OPENGL_43));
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
