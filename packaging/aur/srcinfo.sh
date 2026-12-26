#!/usr/bin/env bash
# Prints the .SRCINFO of a PKGBUILD, as `makepkg --printsrcinfo` would, for machines without
# makepkg (GitHub's runners). Only the fields packaging/aur's PKGBUILDs use.
#
#   packaging/aur/srcinfo.sh packaging/aur/oreyard-bin/PKGBUILD >.SRCINFO
# The fields below come from the PKGBUILD this reads.
# shellcheck disable=SC2154
set -euo pipefail
CARCH=${CARCH:-x86_64}
# shellcheck disable=SC1090
source "${1:?PKGBUILD}"
each() { local key=$1; shift; for value in "$@"; do printf '\t%s = %s\n' "$key" "$value"; done; }
echo "pkgbase = $pkgname"
each pkgdesc "$pkgdesc"
each pkgver "$pkgver"
each pkgrel "$pkgrel"
each url "$url"
each arch "${arch[@]}"
each license "${license[@]}"
each depends "${depends[@]}"
each optdepends "${optdepends[@]}"
each provides "${provides[@]}"
each conflicts "${conflicts[@]}"
each noextract "${noextract[@]}"
each options "${options[@]}"
each source "${source[@]}"
each sha256sums "${sha256sums[@]}"
echo
echo "pkgname = $pkgname"
