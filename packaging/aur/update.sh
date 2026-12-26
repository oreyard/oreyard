#!/usr/bin/env bash
# Points the AUR package at a release: its version, and the AppImage's SHA-256 from the release's
# own SHA256SUMS. Then writes .SRCINFO, which the AUR reads instead of running the PKGBUILD.
#
#   packaging/aur/update.sh 0.1.10
set -euo pipefail
version=${1:?version, like 0.1.10}
here=$(cd "$(dirname "$0")/oreyard-bin" && pwd)
file="Oreyard-$version-x86_64.AppImage"
sums=$(curl --fail --silent --show-error --location --retry 5 \
    "https://github.com/oreyard/oreyard/releases/download/v$version/SHA256SUMS")
sum=$(awk -v f="$file" '$2 == f || $2 == "*" f { print $1 }' <<<"$sums")
[[ $sum =~ ^[0-9a-f]{64}$ ]] || { echo "no checksum for $file in v$version's SHA256SUMS" >&2; exit 1; }

sed -i -e "s/^pkgver=.*/pkgver=$version/" -e "s/^pkgrel=.*/pkgrel=1/" \
    -e "s/^sha256sums=.*/sha256sums=('$sum')/" "$here/PKGBUILD"
"$(dirname "$0")/srcinfo.sh" "$here/PKGBUILD" >"$here/.SRCINFO"
echo "oreyard-bin is now $version ($sum)"
