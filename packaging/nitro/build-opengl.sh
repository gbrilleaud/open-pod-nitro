#!/usr/bin/env bash
# Open-Pod Nitro: the game three times, side by side in target/nitro-opengl (or
# $OPEN_POD_NITRO_OUT):
#
#   open-pod        OpenGL 3.3, open-pod's
#   open-pod-gl43   OpenGL 4.3 (cargo feature nitro-gl43), the placed lights' shadows
#   open-pod-vulkan Vulkan through wgpu (package open-pod-vulkan), those shadows too
#
# open-pod runs one of the others in its place when nitro.toml asks for it ([render]
# engine = "vulkan" or opengl = "4.3"), and draws in 3.3 itself without it
# (docs/nitro/raytracing-study.md §5.5, docs/nitro/vulkan.md). Copy all into the installation's
# folder. One target folder for the builds: cargo keeps each one's crates apart (their features
# differ), so after the first time switching costs a link; a second folder nested in it would
# make raylib's CMake paths too long for Windows. The 4.3 build comes before the 3.3 one, so
# target/release keeps the latter. Arguments go to every cargo build (--features static-ffmpeg,
# say). No OpenGL 4.3 on macOS: no open-pod-gl43 there. Windows (Git Bash), Linux.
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
        cargo build --release --manifest-path "$WORKSPACE/Cargo.toml" "$@"
}

mkdir -p "$OUT"
if [ "$(uname -s)" = Darwin ]; then
    echo "no OpenGL 4.3 on macOS: no open-pod-gl43"
else
    build -p open-pod --features nitro-gl43 "$@"
    cp "$TARGET/release/open-pod$EXE" "$OUT/open-pod-gl43$EXE"
    echo "built $OUT/open-pod-gl43$EXE (OpenGL 4.3)"
fi
build -p open-pod "$@"
cp "$TARGET/release/open-pod$EXE" "$OUT/open-pod$EXE"
echo "built $OUT/open-pod$EXE (OpenGL 3.3)"
build -p open-pod-vulkan "$@"
cp "$TARGET/release/open-pod-vulkan$EXE" "$OUT/open-pod-vulkan$EXE"
echo "built $OUT/open-pod-vulkan$EXE (Vulkan)"
