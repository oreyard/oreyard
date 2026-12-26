#!/bin/sh
# Pack a built `oreyard` for download, with its licence, its README and what's new (and
# what was new while it had its own repository).
#
#   packaging/cli/package.sh target/x86_64-unknown-linux-musl/release/oreyard v0.1.0 dist
set -eu
binary=$(realpath "$1"); name="oreyard-$2-linux-x86_64"
mkdir -p "$3"; out=$(realpath "$3")
cd "$(dirname "$0")/../.."
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir "$work/$name"
install -m 755 "$binary" "$work/$name/oreyard"
install -m 644 crates/oreyard-cli/README.md "$work/$name/README.md"
install -m 644 CHANGELOG.md LICENSE THIRD-PARTY-LICENSES.txt "$work/$name/"
install -m 644 crates/oreyard-cli/CHANGELOG.md "$work/$name/CHANGELOG-until-0.1.9.md"
tar -C "$work" --owner=0 --group=0 -czf "$out/$name.tar.gz" "$name"
echo "Made $out/$name.tar.gz ($(du -h "$out/$name.tar.gz" | cut -f1))"
