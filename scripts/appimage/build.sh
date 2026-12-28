#!/usr/bin/env bash
# Usage: scripts/appimage/build.sh <version> <out-dir>, after `cargo build --release`.
set -euo pipefail

VERSION=${1:?usage: build.sh <version> <out-dir>}
OUT=${2:?usage: build.sh <version> <out-dir>}

mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
cd "$(dirname "$0")/../.."

APP_ID="com.zealsprince.rox"
ASSETS="crates/rox/assets/app"
TOOLS="${RUNNER_TEMP:-/tmp}"

# The binaries and the libraries bundled beside them are this machine's own.
ARCH=$(uname -m)
case "$ARCH" in
    x86_64)
        APPIMAGETOOL_SHA="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"
        RUNTIME_SHA="2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"
        ;;
    aarch64)
        APPIMAGETOOL_SHA="f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158"
        RUNTIME_SHA="00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444"
        ;;
    *)
        echo "no AppImage runtime pinned for $ARCH" >&2
        exit 1
        ;;
esac
APPIMAGETOOL_URL="https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-$ARCH.AppImage"
RUNTIME_URL="https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$ARCH"

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
APPDIR="$WORK/AppDir"

fetch() {
    local url=$1 sha=$2 dest=$3
    if [ ! -f "$dest" ]; then
        curl -fsSL --retry 3 -o "$dest" "$url"
    fi
    echo "$sha  $dest" | sha256sum -c -
}

for bin in rox rox-mcp; do
    if [ ! -x "target/release/$bin" ]; then
        echo "target/release/$bin is missing; build first" >&2
        exit 1
    fi
done

mkdir -p "$APPDIR/licenses"
cp licenses/THIRD-PARTY.txt "$APPDIR/"

# The notices of the Ubuntu package a bundled library comes from. Debian's copyright files name the
# common licenses by path, so the texts they point at come along.
notices() {
    local path=$1 owner="" package notice text candidate
    # On a merged /usr dpkg knows a library by only one of its two paths.
    for candidate in "$path" "/usr$path" "${path#/usr}" "$(readlink -f "$path")"; do
        if owner=$(dpkg -S "$candidate" 2>/dev/null | grep -v '^diversion' | head -n 1) \
            && [ -n "$owner" ]; then
            break
        fi
        owner=""
    done

    package=${owner%%[:,]*}
    notice="/usr/share/doc/$package/copyright"
    if [ -z "$package" ] || [ ! -f "$notice" ]; then
        echo "no copyright file for $path (package '$package')" >&2
        exit 1
    fi
    cp -L "$notice" "$APPDIR/licenses/$package.txt"

    # The path often ends a sentence, so a full stop after it isn't part of it.
    for text in $(grep -oE '/usr/share/common-licenses/[A-Za-z0-9.-]*[A-Za-z0-9]' "$notice" | sort -u); do
        if [ -f "$text" ]; then
            cp -L "$text" "$APPDIR/licenses/$(basename "$text").txt"
        fi
    done
}

mkdir -p "$APPDIR/usr/bin"
cp target/release/rox target/release/rox-mcp "$APPDIR/usr/bin/"
install -m 755 scripts/appimage/AppRun "$APPDIR/AppRun"

# A RUNPATH only covers the object that carries it, so each bundled lib gets $ORIGIN too: that's how
# libxkbcommon-x11 finds the bundled libxcb-xkb.
mkdir -p "$APPDIR/usr/lib"
for lib in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
    path=$(ldd target/release/rox | awk -v lib="$lib" '$1 == lib { print $3 }')
    if [ ! -f "$path" ]; then
        echo "$lib didn't resolve against target/release/rox" >&2
        exit 1
    fi

    cp -L "$path" "$APPDIR/usr/lib/$lib"
    notices "$path"
    patchelf --set-rpath '$ORIGIN' "$APPDIR/usr/lib/$lib"
done
patchelf --set-rpath '$ORIGIN/../lib' "$APPDIR/usr/bin/rox"

# For hosts with no Vulkan driver, where gpui can't open a window. Its deps go in a dir of their
# own so they never shadow what rox resolves from the host.
LVP_SRC=/usr/lib/$ARCH-linux-gnu/libvulkan_lvp.so
LVP_MANIFEST=/usr/share/vulkan/icd.d/lvp_icd.$ARCH.json
LVP_DIR="$APPDIR/usr/lib/lavapipe"
if [ ! -f "$LVP_SRC" ] || [ ! -f "$LVP_MANIFEST" ]; then
    echo "lavapipe is missing; install mesa-vulkan-drivers" >&2
    exit 1
fi

mkdir -p "$LVP_DIR"
for path in "$LVP_SRC" $(ldd "$LVP_SRC" | awk '$3 ~ /^\// { print $3 }'); do
    lib=$(basename "$path")
    case "$lib" in
        libc.so.* | libm.so.* | libpthread.so.* | libstdc++.so.* | libgcc_s.so.* | \
            libz.so.* | libdrm.so.* | libexpat.so.* | libwayland-client.so.* | \
            libxcb.so.* | libxcb-dri3.so.* | libX11-xcb.so.*)
            continue
            ;;
    esac

    cp -L "$path" "$LVP_DIR/$lib"
    notices "$path"
    patchelf --set-rpath '$ORIGIN' "$LVP_DIR/$lib"
done

# A relative library_path resolves against the manifest's own dir, the only way to name a path
# inside the mount point ahead of time.
sed 's|"library_path": *"[^"]*"|"library_path": "./libvulkan_lvp.so"|' \
    "$LVP_MANIFEST" > "$LVP_DIR/lvp_icd.json"
if ! grep -q '"./libvulkan_lvp.so"' "$LVP_DIR/lvp_icd.json"; then
    echo "couldn't rewrite library_path in $LVP_MANIFEST" >&2
    exit 1
fi

mkdir -p "$APPDIR/usr/share/applications"
sed "s/^Icon=rox$/Icon=$APP_ID/" "$ASSETS/rox.desktop" \
    > "$APPDIR/usr/share/applications/$APP_ID.desktop"
ln -s "usr/share/applications/$APP_ID.desktop" "$APPDIR/$APP_ID.desktop"

mkdir -p "$APPDIR/usr/share/icons/hicolor/scalable/apps" \
    "$APPDIR/usr/share/icons/hicolor/256x256/apps"
cp "$ASSETS/rox-music.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/$APP_ID.svg"
png="$APPDIR/usr/share/icons/hicolor/256x256/apps/$APP_ID.png"
# ImageMagick 7 ships the tool as `magick` and 6 as `convert`, so both names are tried.
if command -v magick >/dev/null 2>&1; then
    magick "$ASSETS/rox.png" -resize 256x256 "$png"
elif command -v convert >/dev/null 2>&1; then
    convert "$ASSETS/rox.png" -resize 256x256 "$png"
else
    echo "ImageMagick not found, shipping the 2048px icon as is"
    cp "$ASSETS/rox.png" "$png"
fi
cp "$png" "$APPDIR/$APP_ID.png"
ln -s "$APP_ID.png" "$APPDIR/.DirIcon"

mkdir -p "$APPDIR/usr/share/metainfo"
sed "s|rox\.desktop</launchable>|$APP_ID.desktop</launchable>|" \
    "$ASSETS/rox.metainfo.xml" \
    > "$APPDIR/usr/share/metainfo/$APP_ID.metainfo.xml"

mkdir -p "$APPDIR/usr/share/mime/packages"
cp "$ASSETS/$APP_ID.xml" "$APPDIR/usr/share/mime/packages/"

cp LICENSE scripts/dist/README.txt "$APPDIR/"

fetch "$APPIMAGETOOL_URL" "$APPIMAGETOOL_SHA" "$TOOLS/appimagetool-$ARCH.AppImage"
fetch "$RUNTIME_URL" "$RUNTIME_SHA" "$TOOLS/runtime-$ARCH"
chmod +x "$TOOLS/appimagetool-$ARCH.AppImage"

# "latest" resolves through GitHub's latest endpoint, which skips prereleases, so a candidate would
# be offered the previous stable. Candidates take "latest-all".
case "$VERSION" in
    *-*) CHANNEL=latest-all ;;
    *) CHANNEL=latest ;;
esac
# The major is part of the pattern, so AppImageUpdate never crosses into the next one. Every 1.x
# asked for rox-v*, which no 2.x name matches.
UPDATE_INFO="gh-releases-zsync|zealsprince|rox|$CHANNEL|rox-${VERSION%%.*}.*-linux-$ARCH.AppImage.zsync"

# --appimage-extract-and-run because the build container has no FUSE. -u writes the .zsync into the
# working directory, so it runs from the output dir to keep the pair together.
NAME="rox-$VERSION-linux-$ARCH.AppImage"
(
    cd "$OUT"
    ARCH=$ARCH "$TOOLS/appimagetool-$ARCH.AppImage" --appimage-extract-and-run \
        --runtime-file "$TOOLS/runtime-$ARCH" --comp zstd \
        -u "$UPDATE_INFO" "$APPDIR" "$NAME"
)

if [ ! -f "$OUT/$NAME.zsync" ]; then
    echo "appimagetool didn't write $NAME.zsync" >&2
    exit 1
fi
