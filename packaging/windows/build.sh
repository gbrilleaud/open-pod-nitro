#!/usr/bin/env bash
# Cross-builds target/windows/open-pod-windows-x86_64.zip on Linux with MinGW-w64: open-pod.exe with
# its own FFmpeg (LGPL, shared) as DLLs beside it.
#
#  open-pod/
#    open-pod.exe
#    open-pod-gl43.exe      Open-Pod Nitro: the game in OpenGL 4.3
#    open-pod-vulkan.exe    Open-Pod Nitro: the game in Vulkan
#    LICENSE, NOTICE, nitro.toml.example
#    av*.dll, sw*.dll       replaceable (LGPL)
#    licenses/ffmpeg/
#    licenses/saira/        Open-Pod Nitro: the vector font's licence (SIL OFL 1.1)
#    realesrgan/            Open-Pod Nitro: the HD textures' upscaler, with NITRO_REALESRGAN_DIR
#    licenses/realesrgan/   its licences (packaging/realesrgan/ship.sh)
#
# Needs: rustup's x86_64-pc-windows-gnu target, x86_64-w64-mingw32-gcc (win32 threads), make, curl,
# zip. Downloads FFmpeg's source once. OPEN_POD_PACKAGE_OUT replaces target/windows.
set -euo pipefail

TARGET=x86_64-pc-windows-gnu
CROSS=x86_64-w64-mingw32-

HERE=$(cd "$(dirname "$0")" && pwd)
WORKSPACE=$(cd "$HERE/../.." && pwd)
OUT=${OPEN_POD_PACKAGE_OUT:-$WORKSPACE/target/windows}
FFMPEG=$OUT/ffmpeg
DIST=$OUT/open-pod
ZIP=$OUT/open-pod-windows-x86_64.zip

# shellcheck source=../ffmpeg.sh
. "$HERE/../ffmpeg.sh"
# shellcheck source=../realesrgan/ship.sh
. "$HERE/../realesrgan/ship.sh"

# 1. FFmpeg, built once. Windows threads and a static libgcc: no MinGW DLLs to ship.
build_ffmpeg "$OUT" \
    --target-os=mingw32 --arch=x86_64 --cross-prefix=$CROSS \
    --enable-w32threads --disable-pthreads \
    --extra-ldflags=-static-libgcc

# Installed though not built (no D3D). ffmpeg-sys-next binds them when MinGW has <d3d11.h>,
# <d3d12.h>, which fails: D3D12's needs <d3d12video.h>, not in MinGW; D3D11's pulls in <windows.h>,
# whose packing breaks the bindings of clang's AMX intrinsics (__tile1024i).
rm -f "$FFMPEG"/include/libavutil/hwcontext_d3d1*.h

# 2. The game against it. Open-Pod Nitro: three times (docs/nitro/vulkan.md), the OpenGL 4.3
# build before the 3.3 one, whose name it has.
rm -rf "$DIST"
mkdir -p "$DIST"
build() {
    local program=$1 package=$2
    shift 2
    FFMPEG_DIR=$FFMPEG \
    CARGO_TARGET_DIR=$OUT/cargo \
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=${CROSS}gcc \
        cargo build --release --target $TARGET --manifest-path "$WORKSPACE/Cargo.toml" -p "$package" "$@"
    cp "$OUT/cargo/$TARGET/release/$package.exe" "$DIST/$program.exe"
    ${CROSS}strip "$DIST/$program.exe"
}
build open-pod-gl43 open-pod --features nitro-gl43
build open-pod open-pod
build open-pod-vulkan open-pod-vulkan

# 3. The folder.
cp "$WORKSPACE/LICENSE" "$WORKSPACE/NOTICE" "$WORKSPACE/docs/nitro/nitro.toml.example" "$DIST/"
cp "$FFMPEG"/bin/*.dll "$DIST/"
ffmpeg_license "$OUT" "$DIST/licenses/ffmpeg"
# Open-Pod Nitro: the vector font embedded in the game (SIL OFL 1.1) travels with its licence.
mkdir -p "$DIST/licenses/saira" && cp "$WORKSPACE/crates/open-pod-nitro/fonts/OFL.txt" "$DIST/licenses/saira/"
# Open-Pod Nitro: the upscaler the game finds in realesrgan/ beside it.
ship_realesrgan realesrgan-ncnn-vulkan.exe "$DIST/realesrgan" "$DIST/licenses/realesrgan"

# Every DLL needed must be Windows' own or shipped: a MinGW one would be missing on the player's PC.
for file in "$DIST"/*.exe "$DIST"/*.dll; do
    ${CROSS}objdump -p "$file" | sed -n 's/^\s*DLL Name: //p'
done | sort -u | while read -r dll; do
    [ -f "$DIST/$dll" ] && continue
    case ${dll,,} in
        lib*.dll) echo "not shipped: $dll" >&2; exit 1 ;;
    esac
done

# The exports asking hybrid-graphics laptops for the dedicated GPU (`apps/game/build.rs`).
for program in "$DIST"/open-pod*.exe; do
    EXPORTED=$(${CROSS}objdump -p "$program")
    for name in NvOptimusEnablement AmdPowerXpressRequestHighPerformance; do
        grep -qw "$name" <<<"$EXPORTED" || { echo "not exported by ${program##*/}: $name" >&2; exit 1; }
    done
done

# 4. The zip, and FFmpeg's source beside it.
rm -f "$ZIP"
(cd "$OUT" && zip -qr "$ZIP" open-pod)
echo "built $ZIP (ship $OUT/ffmpeg-$FFMPEG_VERSION.tar.xz with it)"
