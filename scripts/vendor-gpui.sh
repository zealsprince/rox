#!/usr/bin/env bash
# The nix shellHook runs this on shell entry; run it by hand once before building without nix.
set -euo pipefail
cd "$(dirname "$0")/.."

# Later patches diff against earlier ones' output, so glob order is load bearing, and en_US.UTF-8
# collation shuffles user-shader-* against user-shaders-*. Pin C so the sort is byte order.
export LC_ALL=C

# name version sha256-of-the-.crate-tarball. flake.nix duplicates this table in its vendoredCrate
# calls: bump both together.
crates=(
    "gpui 0.2.2 979b45cfa6ec723b6f42330915a1b3769b930d02b2d505f9697f8ca602bee707"
    "gpui-component 0.5.1 d021d46b4088d3d93a57ccdf443da85695a77272108caca2f6fe5369f584966a"
    "blade-graphics 0.7.1 e71cfb73b98eb9f58ee84048aa1bdf4e7497fd20c141b57523499fa066b48fed"
    "souvlaki 0.8.3 5855c8f31521af07d896b852eaa9eca974ddd3211fc2ae292e58dda8eb129bc8"
)

checksum() {
    if command -v sha256sum >/dev/null; then
        sha256sum
    else
        shasum -a 256
    fi | cut -d' ' -f1
}

vendor_one() {
    local name=$1 version=$2 sha256=$3
    local crate="$name-$version.crate"
    local out="vendor/$name"
    local stamp="$out/.rox-stamp"
    # The ${a[@]+...} expansions are for macOS's bash 3.2, which calls an empty array unbound under
    # set -u, and /dev/null keeps an empty set's cat off stdin.
    local patches=() p
    for p in patches/"$name"/*.patch; do
        if [[ -f $p ]]; then
            patches+=("$p")
        fi
    done

    local want="$version-$(cat /dev/null ${patches[@]+"${patches[@]}"} | checksum)"
    if [[ -f $stamp && $(<"$stamp") == "$want" ]]; then
        return 0
    fi

    local tmp
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' RETURN

    # The nix dev shell lists the store's copies of the tarballs, named <hash>-<crate>. Outside nix
    # the list is empty and the cargo cache or crates.io serve it.
    local cached="" c
    for c in ${ROX_VENDOR_CRATES:-}; do
        if [[ $c == */*-"$crate" ]]; then
            cached=$c
            break
        fi
    done

    if [[ -z $cached ]]; then
        cached=$(find "${CARGO_HOME:-$HOME/.cargo}/registry/cache" -name "$crate" 2>/dev/null | head -1 || true)
    fi

    if [[ -n $cached ]]; then
        cp "$cached" "$tmp/$crate"
    else
        curl -fsSL "https://static.crates.io/crates/$name/$crate" -o "$tmp/$crate"
    fi
    if [[ $(checksum <"$tmp/$crate") != "$sha256" ]]; then
        echo "vendor-gpui: checksum mismatch for $crate" >&2
        exit 1
    fi

    tar -xzf "$tmp/$crate" -C "$tmp"
    for p in ${patches[@]+"${patches[@]}"}; do
        # -F0 forbids fuzz: GNU patch and macOS's BSD patch land a drifted hunk in different places.
        patch -p1 -F0 -d "$tmp/$name-$version" --no-backup-if-mismatch --quiet <"$p"
    done

    rm -rf "$out"
    mkdir -p vendor
    mv "$tmp/$name-$version" "$out"
    echo "$want" >"$stamp"
    echo "vendor-gpui: $name $version patched into $out"
}

for entry in "${crates[@]}"; do
    # shellcheck disable=SC2086
    vendor_one $entry
done
