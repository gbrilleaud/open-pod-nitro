// SPDX-License-Identifier: GPL-3.0-or-later
//! Builds the tracks' parameter files into the program, each folder a list of `(track, text)`:
//! `dynamic-skies/*.toml` for `open_pod_nitro::dynamic_sky::embedded`, `track-lights/*.toml` for
//! `open_pod_nitro::lights::LightsFile::built_in`.

use std::fmt::Write as _;
use std::path::Path;
use std::{env, fs};

fn main() {
    list("dynamic-skies", "DYNAMIC_SKIES", "dynamic_skies.rs");
    list("track-lights", "TRACK_LIGHTS", "track_lights.rs");
}

/// Writes the list `name` of `folder`'s files to `target` in the build's folder.
fn list(folder: &str, name: &str, target: &str) {
    let dir = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("cargo sets it")).join(folder);
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<_> = fs::read_dir(&dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "toml"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut out = format!(
        "/// The files of `{folder}`: (track, file text).\npub(super) static {name}: &[(&str, &str)] = &[\n",
    );
    for path in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        let track = path
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("UTF-8 file name");
        writeln!(
            out,
            "    ({track:?}, include_str!({:?})),",
            path.display().to_string()
        )
        .expect("write to a string");
    }
    out.push_str("];\n");
    let target = Path::new(&env::var("OUT_DIR").expect("cargo sets it")).join(target);
    fs::write(target, out).expect("write the list");
}
