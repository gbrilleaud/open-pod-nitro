#!/usr/bin/env bash
# Builds target/appimage/open-pod-x86_64.AppImage: open-pod with its own FFmpeg (LGPL, only
# the films' and music's codecs) linked in, so the host needs no FFmpeg. Not as shared libraries:
# virus scanners took the small libavformat.so for a trojan. Beside it,
# open-pod-linux-x86_64.tar.gz: the same program without AppImage's runtime, also flagged.
#
#  AppDir/
#    AppRun                 runs usr/bin/open-pod
#    open-pod.desktop, open-pod.png
#    usr/bin/open-pod
#    usr/bin/open-pod-gl43, open-pod-vulkan   Open-Pod Nitro: the other renderers
#    usr/share/licenses/ffmpeg/
#    usr/bin/realesrgan/    Open-Pod Nitro: the HD textures' upscaler, with NITRO_REALESRGAN_DIR
#    usr/share/licenses/realesrgan/
#  open-pod/                the archive's folder
#    open-pod, open-pod-gl43, open-pod-vulkan
#    LICENSE, NOTICE, nitro.toml.example
#    licenses/ffmpeg/
#
# Needs: cargo, a C compiler, make, curl. Downloads FFmpeg's source and appimagetool once.
# OPEN_POD_PACKAGE_OUT replaces target/appimage (the container uses its own).
set -euo pipefail

TOOL_URL=https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage

HERE=$(cd "$(dirname "$0")" && pwd)
WORKSPACE=$(cd "$HERE/../.." && pwd)
OUT=${OPEN_POD_PACKAGE_OUT:-$WORKSPACE/target/appimage}
FFMPEG=$OUT/ffmpeg
APPDIR=$OUT/AppDir
TOOL=$OUT/appimagetool
IMAGE=$OUT/open-pod-x86_64.AppImage
DIST=$OUT/open-pod
ARCHIVE=$OUT/open-pod-linux-x86_64.tar.gz

# shellcheck source=../ffmpeg.sh
. "$HERE/../ffmpeg.sh"
# shellcheck source=../realesrgan/ship.sh
. "$HERE/../realesrgan/ship.sh"

# 1. FFmpeg, built once.
build_ffmpeg "$OUT" "${FFMPEG_STATIC[@]}"

# 2. The game with it. Its own target dir: another FFMPEG_DIR would rebuild the everyday one.
# Open-Pod Nitro: three times (docs/nitro/vulkan.md), the OpenGL 4.3 build before the 3.3 one,
# whose name it has.
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin"
build() {
    local program=$1 package=$2 features=$3
    FFMPEG_DIR=$FFMPEG \
    CARGO_TARGET_DIR=$OUT/cargo \
        cargo build --release -p "$package" --features "$features" --manifest-path "$WORKSPACE/Cargo.toml"
    cp "$OUT/cargo/release/$package" "$APPDIR/usr/bin/$program"
    strip "$APPDIR/usr/bin/$program"
}
build open-pod-gl43 open-pod static-ffmpeg,nitro-gl43
build open-pod open-pod static-ffmpeg
build open-pod-vulkan open-pod-vulkan static-ffmpeg

# 3. The AppDir.
cp "$HERE/AppRun" "$HERE/open-pod.desktop" "$HERE/open-pod.png" "$APPDIR/"
chmod +x "$APPDIR/AppRun"

ffmpeg_license "$OUT" "$APPDIR/usr/share/licenses/ffmpeg" "linked into it"
# Open-Pod Nitro: the vector font embedded in the game (SIL OFL 1.1) travels with its licence.
mkdir -p "$APPDIR/usr/share/licenses/saira"
cp "$WORKSPACE/crates/open-pod-nitro/fonts/OFL.txt" "$APPDIR/usr/share/licenses/saira/"
# Open-Pod Nitro: the upscaler the game finds in realesrgan/ beside it.
ship_realesrgan realesrgan-ncnn-vulkan "$APPDIR/usr/bin/realesrgan" "$APPDIR/usr/share/licenses/realesrgan"

# 4. The image, and FFmpeg's source beside it.
if [ ! -x "$TOOL" ]; then
    curl -fL -o "$TOOL" "$TOOL_URL"
    chmod +x "$TOOL"
fi
ARCH=x86_64 "$TOOL" --appimage-extract-and-run "$APPDIR" "$IMAGE"

# 5. The archive.
rm -rf "$DIST"
mkdir -p "$DIST/licenses"
cp "$APPDIR"/usr/bin/open-pod* "$DIST/"
cp "$WORKSPACE/LICENSE" "$WORKSPACE/NOTICE" "$WORKSPACE/docs/nitro/nitro.toml.example" "$DIST/"
cp -r "$APPDIR/usr/share/licenses/ffmpeg" "$DIST/licenses/"
cp -r "$APPDIR/usr/share/licenses/saira" "$DIST/licenses/"
if [ -d "$APPDIR/usr/bin/realesrgan" ]; then
    cp -r "$APPDIR/usr/bin/realesrgan" "$DIST/"
    cp -r "$APPDIR/usr/share/licenses/realesrgan" "$DIST/licenses/"
fi
tar -czf "$ARCHIVE" --owner=0 --group=0 -C "$OUT" open-pod
echo "built $IMAGE, $ARCHIVE (ship $OUT/ffmpeg-$FFMPEG_VERSION.tar.xz with it)"
