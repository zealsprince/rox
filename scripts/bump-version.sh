#!/usr/bin/env bash
# Usage: scripts/bump-version.sh <version>, from the dev shell: it needs cargo for the lock.
# Flathub builds from the tag and wants the metainfo finished, so this is the last commit before it.
set -euo pipefail

version=${1:?usage: $0 <version>}
root=$(cd "$(dirname "$0")/.." && pwd)
metainfo="$root/crates/rox/assets/app/rox.metainfo.xml"

if ! printf '%s' "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$'; then
    echo "$0: not a version: $version" >&2
    exit 1
fi

if ! command -v cargo >/dev/null 2>&1; then
    echo "$0: cargo isn't on the PATH; run this inside nix develop" >&2
    exit 1
fi

# The release entry first, so a refusal leaves Cargo.toml alone. A candidate gets none:
# Flathub rejects a metainfo whose latest release is a prerelease.
case "$version" in
    *-*)
        echo "candidate $version: no release entry"
        ;;
    *)
        if grep -q "<release version=\"$version\"" "$metainfo"; then
            echo "$0: the metainfo already lists $version" >&2
            exit 1
        fi

        # Newer than every entry, or Flathub's order check fails at the next submission.
        newest=$(grep -m1 -o '<release version="[^"]*"' "$metainfo" | cut -d '"' -f2 || true)
        if [ -n "$newest" ] &&
            [ "$(printf '%s\n%s\n' "$newest" "$version" | sort -V | tail -n1)" != "$version" ]; then
            echo "$0: $version is not newer than $newest, the latest release listed" >&2
            exit 1
        fi

        awk -v version="$version" -v date="$(date -u +%F)" '
            /<releases>/ && !done {
                print
                match($0, /^[ \t]*/)
                indent = substr($0, 1, RLENGTH) "  "
                printf "%s<release version=\"%s\" date=\"%s\">\n", indent, version, date
                printf "%s  <url type=\"details\">https://github.com/zealsprince/rox/releases/tag/v%s</url>\n", indent, version
                printf "%s</release>\n", indent
                done = 1
                next
            }
            { print }
        ' "$metainfo" > "$metainfo.tmp"
        mv "$metainfo.tmp" "$metainfo"
        echo "metainfo: added $version"

        # Flathub wants screenshot links on a commit, and one that's on origin by the release.
        shots=$(git -C "$root" log -1 --format=%H -- docs/screenshots)
        if [ -z "$shots" ]; then
            echo "$0: no commit touches docs/screenshots" >&2
            exit 1
        fi
        sed -i "s|/rox/[^/]*/docs/screenshots/|/rox/$shots/docs/screenshots/|" "$metainfo"
        echo "metainfo: screenshots from $shots"
        ;;
esac

# The workspace version is the first version line in the root manifest.
sed -i "0,/^version = \".*\"/s//version = \"$version\"/" "$root/Cargo.toml"
(cd "$root" && cargo update --workspace --offline --quiet)
echo "Cargo.toml and Cargo.lock: $version"
