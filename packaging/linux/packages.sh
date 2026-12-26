#!/usr/bin/env bash
# Makes Oreyard's .deb (Ubuntu, Debian, Mint…) and .rpm (Fedora, openSUSE…) from a release build:
#
#   packaging/linux/packages.sh target/release/oreyard-desktop 0.1.10 dist
#
# A version that isn't a release (a commit, in CI) is given as <Cargo version>+git<commit>.
set -euo pipefail
binary=$(realpath "$1"); version=$2
mkdir -p "$3"; out=$(realpath "$3")
cd "$(dirname "$0")/../.."
repo=$(pwd)

tools=target/package-tools
nfpm=$tools/nfpm
# nfpm 2.49.2 (MIT, https://github.com/goreleaser/nfpm), checked against its release's SHA-256.
archive=$tools/nfpm_2.49.2_Linux_x86_64.tar.gz
sum=494554fc9105c0bcea5c5e8e6cb9b4ac155ff5b22f27501c9e9e8d8803ca1c15
if ! echo "$sum  $archive" | sha256sum --check --status 2>/dev/null; then
    mkdir -p "$tools"
    curl --fail --silent --show-error --location --retry 5 --retry-all-errors -o "$archive" \
        https://github.com/goreleaser/nfpm/releases/download/v2.49.2/nfpm_2.49.2_Linux_x86_64.tar.gz
    echo "$sum  $archive" | sha256sum --check --quiet
fi
tar -xzf "$archive" -C "$tools" nfpm

# nfpm fills in ${VERSION} by itself, but not paths: put those in first.
config=$tools/nfpm.yaml
sed -e "s|\${BINARY}|$binary|g" -e "s|\${REPO}|$repo|g" -e "s|\${VERSION}|$version|g" \
    packaging/linux/nfpm.yaml >"$config"
"$nfpm" package --config "$config" --packager deb --target "$out/Oreyard-$version-amd64.deb"
"$nfpm" package --config "$config" --packager rpm --target "$out/Oreyard-$version-x86_64.rpm"
ls -l "$out"/Oreyard-"$version"-*.{deb,rpm}
