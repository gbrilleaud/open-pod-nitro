# Open-Pod Nitro: realesrgan-ncnn-vulkan beside the game, for the HD textures the game makes from
# the player's copy (docs/nitro/hd-generation.md). Sourced by the packaging scripts.
#
# The program is never in the repository: NITRO_REALESRGAN_DIR names, at build time, the
# unpacked official build for the package's platform (realesrgan-ncnn-vulkan-20220424-
# windows.zip, -ubuntu.zip or -macos.zip from Real-ESRGAN's release v0.2.5.0), which holds the
# program and models/. NITRO_REALESRGAN_MODEL picks the model (default realesrgan-x4plus).
# Without NITRO_REALESRGAN_DIR the package goes without the program (the game then keeps its
# textures unless the player brings one); NITRO_REALESRGAN_REQUIRED=1 makes that an error.

REALESRGAN_HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)

# ship_realesrgan <program file name> <folder beside the game's program> <licences folder>
# Copies the program, the model and (Windows) the OpenMP runtime into the folder, and the
# licences into theirs.
ship_realesrgan() {
    local name=$1 dest=$2 licenses=$3
    local from=${NITRO_REALESRGAN_DIR:-}
    local model=${NITRO_REALESRGAN_MODEL:-realesrgan-x4plus}
    if [ -z "$from" ]; then
        if [ "${NITRO_REALESRGAN_REQUIRED:-0}" = 1 ]; then
            echo "NITRO_REALESRGAN_DIR not set" >&2
            return 1
        fi
        echo "NITRO_REALESRGAN_DIR not set: packaged without realesrgan-ncnn-vulkan" >&2
        return 0
    fi
    local file
    for file in "$name" "models/$model.param" "models/$model.bin"; do
        [ -f "$from/$file" ] || { echo "missing: $from/$file" >&2; return 1; }
    done
    mkdir -p "$dest/models" "$licenses"
    cp "$from/$name" "$dest/"
    chmod +x "$dest/$name"
    cp "$from/models/$model.param" "$from/models/$model.bin" "$dest/models/"
    case $name in
        *.exe)
            # The release OpenMP runtime only: vcomp140d.dll, the debug one, may not be shipped.
            [ -f "$from/vcomp140.dll" ] || { echo "missing: $from/vcomp140.dll" >&2; return 1; }
            cp "$from/vcomp140.dll" "$dest/"
            ;;
    esac
    cp "$REALESRGAN_HERE"/licenses/*.txt "$licenses/"
}
