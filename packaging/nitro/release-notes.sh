#!/usr/bin/env bash
# Open-Pod Nitro: prints a release's notes: what to download, then the commits since the release
# before. Needs the whole history and the tags.
#
#   packaging/nitro/release-notes.sh 1.3.0-nitro.4
set -euo pipefail

version=${1:?usage: release-notes.sh <version>}
base=${version%%-*}
url=https://github.com/${GITHUB_REPOSITORY:-gbrilleaud/open-pod-nitro}

cat <<END
Open-Pod Nitro $version, based on [Open-Pod $base](https://github.com/wberger/open-pod/releases/tag/v$base).

**You need your own copy of POD**: nothing of the original game is included, nor any HD pack.
[Installation]($url#installation) · [Installation en français]($url/blob/main/README.fr.md#installation)

| System | Download |
|---|---|
| Windows | \`open-pod-nitro-windows-x86_64.zip\` |
| Linux | \`open-pod-nitro-x86_64.AppImage\` or \`open-pod-nitro-linux-x86_64.tar.gz\` |
| macOS (Apple Silicon) | \`open-pod-nitro-macos-arm64.zip\`, added later, once its checks pass |

\`ffmpeg-*.tar.xz\` is the source of the FFmpeg libraries, as their licence asks; you do not need it to play.
END

previous=$(git tag --merged HEAD --list 'v*-nitro.*' --sort=-creatordate | grep -vx "v$version" | head -n 1 || true)
if [ -n "$previous" ]; then
    printf '\n## Changes since %s\n\n' "${previous#v}"
    # Open-Pod's own commits come with a merge, whose title says so.
    git log -n 100 --first-parent --format='- %s' "$previous..HEAD"
    printf '\n[All commits](%s/compare/%s...v%s)\n' "$url" "$previous" "$version"
else
    printf '\nThe first automatic release. [What Nitro adds](%s#what-nitro-adds)\n' "$url"
fi
