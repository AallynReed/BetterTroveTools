#!/usr/bin/env bash
# build-linux.sh <binary> <tag> <out dir> <appimagetool>
# Makes BetterTroveTools-<tag>-linux-amd64.deb and BetterTroveTools-<tag>-x86_64.AppImage (+ .zsync).
set -euo pipefail

bin=$(realpath "$1")
tag=$2
out=$(realpath -m "$3")
appimagetool=$(realpath "$4")
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

# metadata.json's YYYY.MM.XX[a|b] as a Debian version: 2026.10.07b -> 2026.10.7~beta.
app_version=$(sed -n 's/.*"APP_VERSION": *"\([^"]*\)".*/\1/p' "$repo/metadata.json")
if [[ ! $app_version =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)([ab]?)$ ]]; then
    echo "Unrecognised APP_VERSION: $app_version" >&2
    exit 1
fi
deb_version="$((10#${BASH_REMATCH[1]})).$((10#${BASH_REMATCH[2]})).$((10#${BASH_REMATCH[3]}))"
case ${BASH_REMATCH[4]} in
    a) deb_version+="~alpha" ;;
    b) deb_version+="~beta" ;;
esac

stage_usr() {
    local usr=$1
    local lib="$usr/lib/BetterTroveTools"
    mkdir -p "$lib/web/assets" "$usr/bin" "$usr/share/applications"
    install -m 755 "$bin" "$lib/BetterTroveTools"
    cp "$repo/metadata.json" "$repo/LICENSE" "$repo/NOTICE" "$lib/"
    cp -r "$repo/data" "$lib/"
    for dir in data locale images gems; do
        cp -r "$repo/web/assets/$dir" "$lib/web/assets/"
    done
    ln -s ../lib/BetterTroveTools/BetterTroveTools "$usr/bin/BetterTroveTools"
    install -m 644 "$here/BetterTroveTools.desktop" "$usr/share/applications/BetterTroveTools.desktop"
    for size in 32 128; do
        install -D -m 644 "$repo/native/assets/icons/${size}x${size}.png" "$usr/share/icons/hicolor/${size}x${size}/apps/BetterTroveTools.png"
    done
    chmod -R u=rwX,go=rX "$usr"
}

# deb: same package name as the Tauri build, so apt replaces it and dpkg drops its old files.
deb_root="$work/deb"
stage_usr "$deb_root/usr"
mkdir -p "$deb_root/DEBIAN"
installed_size=$(du -sk --exclude=DEBIAN "$deb_root" | cut -f1)
sed -e "s/@VERSION@/$deb_version/" -e "s/@SIZE@/$installed_size/" "$here/control" > "$deb_root/DEBIAN/control"
deb="$out/BetterTroveTools-$tag-linux-amd64.deb"
dpkg-deb --root-owner-group -Zxz --build "$deb_root" "$deb"
dpkg-deb --info "$deb"

appdir="$work/BetterTroveTools.AppDir"
stage_usr "$appdir/usr"
ln -s usr/lib/BetterTroveTools/BetterTroveTools "$appdir/AppRun"
cp "$here/BetterTroveTools.desktop" "$appdir/"
cp "$repo/native/assets/icons/128x128.png" "$appdir/BetterTroveTools.png"
ln -s BetterTroveTools.png "$appdir/.DirIcon"
appimage="$out/BetterTroveTools-$tag-x86_64.AppImage"
(
    cd "$out"
    ARCH=x86_64 "$appimagetool" -u "gh-releases-zsync|AallynReed|BetterTroveTools|latest|BetterTroveTools-*-x86_64.AppImage.zsync" "$appdir" "$appimage"
)
test -f "$appimage.zsync"
