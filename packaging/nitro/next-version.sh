#!/usr/bin/env bash
# Open-Pod Nitro: prints the next release's version, <Open-Pod's version>-nitro.<number>, such as
# 1.3.0-nitro.4. Open-Pod's version is the workspace's, in Cargo.toml; the number is one more than
# the highest among the tags v<version>-nitro.*, so it starts again at 1 when Nitro takes a new
# Open-Pod. Needs the repository's tags (git fetch --tags).
set -euo pipefail

WORKSPACE=$(cd "$(dirname "$0")/../.." && pwd)
base=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\([0-9.]*\)"\r\{0,1\}$/\1/p' "$WORKSPACE/Cargo.toml")
[ -n "$base" ] || { echo "no plain version in Cargo.toml's [workspace.package]" >&2; exit 1; }

last=$(git -C "$WORKSPACE" tag --list "v$base-nitro.*" \
    | sed -n 's/^v.*-nitro\.\([0-9][0-9]*\)$/\1/p' | sort -n | tail -n 1)
echo "$base-nitro.$((${last:-0} + 1))"
