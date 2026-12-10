#!/bin/bash
# Pack a built Oreyard Desktop into an AppImage: one file that runs on most Linux systems.
#
#   packaging/linux/appimage.sh target/release/oreyard-desktop 0.1.0 dist
#
# Nothing but the app goes inside. Its fonts, icons and logo are in the program already, and
# the few system libraries it uses (libxcb, libxkbcommon) come with every Linux desktop.
set -euo pipefail
binary=$(realpath "$1"); version=$2
mkdir -p "$3"; out=$(realpath "$3")
cd "$(dirname "$0")/../.."

arch=x86_64
tools=target/appimage-tools
app=target/AppDir

# One of the AppImage project's tools, at an exact version, checked before it's run.
fetch() {
    local file=$tools/$1 url=$2 sum=$3
    if ! echo "$sum  $file" | sha256sum --check --status 2>/dev/null; then
        mkdir -p "$tools"
        curl --fail --silent --show-error --location --retry 5 --retry-all-errors -o "$file" "$url"
        echo "$sum  $file" | sha256sum --check --quiet
    fi
    chmod +x "$file"
}
fetch appimagetool \
    https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
fetch runtime \
    https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

rm -rf "$app"
install -Dm755 "$binary" "$app/usr/bin/oreyard-desktop"
install -Dm644 packaging/linux/oreyard-desktop.desktop -t "$app/usr/share/applications"
install -Dm644 LICENSE THIRD-PARTY-LICENSES.txt -t "$app/usr/share/doc/oreyard-desktop"
for size in 32 64 128 256; do
    install -Dm644 "crates/oreyard-desktop/assets/logo/oreyard-$size.png" \
        "$app/usr/share/icons/hicolor/${size}x$size/apps/oreyard-desktop.png"
done
# What an AppImage has at its top: what to run, and how it looks.
ln -s usr/bin/oreyard-desktop "$app/AppRun"
ln -s usr/share/applications/oreyard-desktop.desktop "$app/oreyard-desktop.desktop"
cp "$app/usr/share/icons/hicolor/256x256/apps/oreyard-desktop.png" "$app/oreyard-desktop.png"
ln -s oreyard-desktop.png "$app/.DirIcon"

image="$out/Oreyard-$version-$arch.AppImage"
rm -f "$image"
# The tool is an AppImage too; unpacking itself works where FUSE doesn't (containers, CI).
# It would put $VERSION into the .desktop file, so it doesn't get one.
env -u VERSION ARCH=$arch APPIMAGE_EXTRACT_AND_RUN=1 \
    "$tools/appimagetool" --no-appstream --runtime-file "$tools/runtime" "$app" "$image"
echo "Made $image ($(du -h "$image" | cut -f1))"
