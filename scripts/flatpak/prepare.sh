#!/usr/bin/env bash
# Usage: scripts/flatpak/prepare.sh <version> <commit> <out-dir>, with python3, aiohttp and tomlkit.
# The checked-in manifest is never touched: it keeps pointing at the newest published tag.
set -euo pipefail

version=${1:?usage: $0 <version> <commit> <out-dir>}
commit=${2:?usage: $0 <version> <commit> <out-dir>}
out=${3:?usage: $0 <version> <commit> <out-dir>}

here=$(cd "$(dirname "$0")" && pwd)
manifest=com.zealsprince.rox.yml

# flatpak/flatpak-builder-tools has no tags. The generator is a single file with no local imports.
tools_sha=de2225a6dee4818c1339b3cdbf29f90c471fcb7e

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$out/build"

# The lock comes from the commit: a manual dispatch's checkout may carry a newer one. gpui and
# gpui-component are path deps with no source there, so the manifest fetches those two itself.
curl -fsSLo "$tmp/flatpak-cargo-generator.py" \
    "https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/$tools_sha/cargo/flatpak-cargo-generator.py"
curl -fsSLo "$tmp/Cargo.lock" \
    "https://raw.githubusercontent.com/zealsprince/rox/$commit/Cargo.lock"
python3 "$tmp/flatpak-cargo-generator.py" "$tmp/Cargo.lock" -o "$out/cargo-sources.json"

cp "$here/flathub.json" "$out/"

# projectM's own commit line further down is out of the range. The build copy drops the tag:
# the bundle is built before the release creates it, and flatpak-builder refuses a missing tag.
rox='\|url: https://github.com/zealsprince/rox.git|,/commit:/'
sed -e "$rox{s|tag: .*|tag: v$version|;s|commit: .*|commit: $commit|;}" \
    "$here/$manifest" > "$out/$manifest"
sed -e "$rox{/tag: /d;}" "$out/$manifest" > "$out/build/$manifest"

# The crate list resolves beside the manifest, so the build copy needs it too.
cp "$out/flathub.json" "$out/cargo-sources.json" "$out/build/"
