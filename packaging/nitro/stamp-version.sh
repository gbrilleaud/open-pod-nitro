#!/usr/bin/env bash
# Open-Pod Nitro: writes a release's version into Cargo.toml's [workspace.package], for the build
# that follows only: `open-pod --version` and the packages then say it. Never committed, so
# Open-Pod's version stays in the repository and its merges stay simple.
#
#   packaging/nitro/stamp-version.sh 1.3.0-nitro.4
set -euo pipefail

version=${1:?usage: stamp-version.sh <version>}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+-nitro\.[0-9]+$ ]] || { echo "not a Nitro version: $version" >&2; exit 1; }

WORKSPACE=$(cd "$(dirname "$0")/../.." && pwd)
# Through a copy: macOS' sed -i takes other arguments.
sed "/^\[workspace.package\]/,/^\[/s/^version = \".*\"/version = \"$version\"/" \
    "$WORKSPACE/Cargo.toml" > "$WORKSPACE/Cargo.toml.stamped"
mv "$WORKSPACE/Cargo.toml.stamped" "$WORKSPACE/Cargo.toml"
grep -q "^version = \"$version\"" "$WORKSPACE/Cargo.toml" || { echo "Cargo.toml not stamped" >&2; exit 1; }
echo "stamped $version"
