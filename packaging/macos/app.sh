#!/bin/bash
# Pack a built Oreyard into Oreyard.app, and that into a .dmg to drag to Applications.
#
#   packaging/macos/app.sh <arm64 program> <x86_64 program> 0.1.0 dist
#
# The two programs (built with --target aarch64-apple-darwin and x86_64-apple-darwin) become
# one that runs on Apple's chips and on Intel Macs. Needs a Mac: lipo, sips, iconutil,
# codesign and hdiutil come with it.
#
# With MACOS_SIGNING_IDENTITY set ("Developer ID Application: …", in the keychain), the app
# and the .dmg are signed with it. Without it the app gets an ad-hoc signature, which is all
# an Apple chip needs to run it; macOS then asks the person to allow it once.
set -euo pipefail
arm=$(realpath "$1"); intel=$(realpath "$2"); version=$3
mkdir -p "$4"; out=$(realpath "$4")
cd "$(dirname "$0")/../.."

work=target/macos-app
app=$work/Oreyard.app
rm -rf "$work"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

# One program with both halves.
lipo -create -output "$app/Contents/MacOS/Oreyard" "$arm" "$intel"
archs=$(lipo -archs "$app/Contents/MacOS/Oreyard")
for arch in arm64 x86_64; do
    [[ " $archs " == *" $arch "* ]] || { echo "The program has no $arch half (it has: $archs)"; exit 1; }
done

# Info.plist wants a plain version (0.1.10), even when the file is named after a commit.
plain=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
sed "s/@VERSION@/$plain/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
printf 'APPL????' > "$app/Contents/PkgInfo"

# The icon, in every size macOS asks for, from the 1024-pixel logo.
icons=$work/Oreyard.iconset
mkdir -p "$icons"
logo=crates/oreyard-desktop/assets/logo/oreyard-1024.png
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "$logo" --out "$icons/icon_${size}x$size.png" >/dev/null
    sips -z $((size * 2)) $((size * 2)) "$logo" --out "$icons/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/Oreyard.icns"

# The licences come with every copy of the program.
cp LICENSE THIRD-PARTY-LICENSES.txt "$app/Contents/Resources/"

# Signing refuses files with extra attributes (Finder info and the like).
xattr -cr "$app"
if [ -n "${MACOS_SIGNING_IDENTITY:-}" ]; then
    codesign --force --options runtime --timestamp --sign "$MACOS_SIGNING_IDENTITY" "$app"
else
    codesign --force --sign - "$app"
fi
codesign --verify --strict --verbose=2 "$app"

# The .dmg: the app and a link to Applications, to drag it onto.
stage=$work/dmg
mkdir -p "$stage"
ditto "$app" "$stage/Oreyard.app"
ln -s /Applications "$stage/Applications"
dmg="$out/Oreyard-$version-macOS.dmg"
rm -f "$dmg"
# hdiutil on a busy machine sometimes says "Resource busy": try again.
for try in 1 2 3 4 5; do
    if hdiutil create -volname Oreyard -srcfolder "$stage" -fs HFS+ -format UDZO -ov "$dmg"; then
        break
    fi
    [ "$try" -lt 5 ] || { echo "hdiutil failed 5 times"; exit 1; }
    sleep $((try * 5))
done
if [ -n "${MACOS_SIGNING_IDENTITY:-}" ]; then
    codesign --force --timestamp --sign "$MACOS_SIGNING_IDENTITY" "$dmg"
fi
echo "Made $dmg ($(du -h "$dmg" | cut -f1))"
