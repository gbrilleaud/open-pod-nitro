#!/usr/bin/env bash
# Open-Pod Nitro: the game twice, side by side in target/nitro-opengl (or $OPEN_POD_NITRO_OUT):
#
#   open-pod        OpenGL 3.3, open-pod's
#   open-pod-gl43   OpenGL 4.3 (cargo feature nitro-gl43), the placed lights' shadows
#
# open-pod runs open-pod-gl43 in its place when nitro.toml asks for it ([render] opengl = "4.3"),
# and draws in 3.3 itself without it (docs/nitro/raytracing-study.md §5.5). Copy both into the
# installation's folder. One target folder for both builds: cargo keeps each one's crates apart
# (their features differ), so after the first time switching costs a link; a second folder
# nested in it would make raylib's CMake paths too long for Windows. The 4.3 build comes first,
# so target/release keeps the 3.3 one. Arguments go to both cargo builds (--features
# static-ffmpeg, say). No OpenGL 4.3 on macOS: open-pod only there. Windows (Git Bash), Linux.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
WORKSPACE=$(cd "$HERE/../.." && pwd)
TARGET=${CARGO_TARGET_DIR:-$WORKSPACE/target}
OUT=${OPEN_POD_NITRO_OUT:-$TARGET/nitro-opengl}
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) EXE=.exe ;;
    *) EXE= ;;
esac
build() {
    CARGO_TARGET_DIR=$TARGET \
        cargo build --release -p open-pod --manifest-path "$WORKSPACE/Cargo.toml" "$@"
}

mkdir -p "$OUT"
if [ "$(uname -s)" = Darwin ]; then
    echo "no OpenGL 4.3 on macOS: no open-pod-gl43"
else
    build --features nitro-gl43 "$@"
    cp "$TARGET/release/open-pod$EXE" "$OUT/open-pod-gl43$EXE"
    echo "built $OUT/open-pod-gl43$EXE (OpenGL 4.3)"
fi
build "$@"
cp "$TARGET/release/open-pod$EXE" "$OUT/open-pod$EXE"
echo "built $OUT/open-pod$EXE (OpenGL 3.3)"
