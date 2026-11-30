#!/usr/bin/env bash
# The nix shellHook runs this on shell entry; run it by hand once before building without nix.
set -euo pipefail
cd "$(dirname "$0")/.."

# Same collation pin as vendor-gpui.sh, for the tar and find calls below.
export LC_ALL=C

# projectM master, not 4.1.7, whose RenderFrame rebinds the default framebuffer a surfaceless
# context doesn't have. Columns: repo commit sha256-of-the-codeload-tarball.
projectm_commit="88f23c76743a38c6d8456a8c354c62186270f661"
projectm_sha256="4b6bf022dafbb8eba86bb150bd46e7fabc175ab2cc9279e521b30dd980f1ec70"

eval_commit="22fb0cfd8f2dfbcd2b68f2443e7f44e19b32c09a"
eval_sha256="48002253353392393a1a5a4d2b0fc04497cfff774f3a9df084ef5078aa4f28ee"

out="vendor/projectm"
stamp="$out/.rox-stamp"
# flake.nix applies the same directory to its own fetch of the source.
patches=(patches/projectm/*.patch)

checksum() {
    if command -v sha256sum >/dev/null; then
        sha256sum
    else
        shasum -a 256
    fi | cut -d' ' -f1
}

want="$projectm_commit-$eval_commit-$(cat "${patches[@]}" | checksum)"

if [[ -f $stamp && $(<"$stamp") == "$want" ]]; then
    exit 0
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

fetch() {
    local repo=$1 commit=$2 sha256=$3 dest=$4
    curl -fsSL "https://codeload.github.com/projectM-visualizer/$repo/tar.gz/$commit" \
        -o "$tmp/$repo.tar.gz"
    if [[ $(checksum <"$tmp/$repo.tar.gz") != "$sha256" ]]; then
        echo "vendor-projectm: checksum mismatch for $repo at $commit" >&2
        exit 1
    fi
    mkdir -p "$dest"

    tar -xzf "$tmp/$repo.tar.gz" -C "$dest" --strip-components=1
}

rm -rf "$out"
mkdir -p vendor
fetch projectm "$projectm_commit" "$projectm_sha256" "$out"
# The build falls back to these sources, so an empty directory here is a link error far downstream.
fetch projectm-eval "$eval_commit" "$eval_sha256" "$out/vendor/projectm-eval"

for p in "${patches[@]}"; do
    patch -p1 -F0 -d "$out" --no-backup-if-mismatch --quiet <"$p"
done

echo "$want" >"$stamp"
echo "vendor-projectm: projectM $projectm_commit patched into $out"
