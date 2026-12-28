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

# Flathub takes only the languages a person has checked, and a build that forgets to ask for them
# ships them all without a word. A commit from before the feature can't be asked.
curl -fsSLo "$tmp/rox.toml" \
    "https://raw.githubusercontent.com/zealsprince/rox/$commit/crates/rox/Cargo.toml"
feature=verified-languages
builds=$(grep -E '^[^#]*cargo .*build' "$here/$manifest" || true)
if grep -q "^$feature *=" "$tmp/rox.toml"; then
    if ! grep -qE -- "--features[= ][^ ]*$feature" <<< "$builds"; then
        echo "::error::$manifest builds rox without --features rox/$feature, so it would ship every language" >&2
        exit 1
    fi
elif grep -q "$feature" <<< "$builds"; then
    echo "::error::$manifest asks for $feature, which $commit doesn't have" >&2
    exit 1
fi

python3 "$tmp/flatpak-cargo-generator.py" "$tmp/Cargo.lock" -o "$out/cargo-sources.json"

# projectM's own commit line further down is out of the range. The build copy drops the tag:
# the bundle is built before the release creates it, and flatpak-builder refuses a missing tag.
rox='\|url: https://github.com/zealsprince/rox.git|,/commit:/'
sed -e "$rox{s|tag: .*|tag: v$version|;s|commit: .*|commit: $commit|;}" \
    "$here/$manifest" > "$out/$manifest"
sed -e "$rox{/tag: /d;}" "$out/$manifest" > "$out/build/$manifest"

# The crate list resolves beside the manifest, so the build copy needs it too.
cp "$out/cargo-sources.json" "$out/build/"
