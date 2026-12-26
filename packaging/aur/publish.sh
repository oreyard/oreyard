#!/usr/bin/env bash
# Sends packaging/aur/oreyard-bin (PKGBUILD + .SRCINFO, after update.sh) to the AUR. Run by the
# release workflow with the AUR account's private SSH key in AUR_SSH_KEY.
set -euo pipefail
: "${AUR_SSH_KEY:?the private SSH key of the AUR account}"
here=$(cd "$(dirname "$0")/oreyard-bin" && pwd)
version=$(sed -n 's/^pkgver=//p' "$here/PKGBUILD")
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT

# The AUR's own key, as https://aur.archlinux.org shows it: never trust whatever answers.
known=SHA256:RFzBCUItH9LZS0cKB5UE6ceAYhBD5C8GeOBip8Z11+4
ssh-keyscan -t ed25519 aur.archlinux.org 2>/dev/null >"$work/known_hosts"
[ "$(ssh-keygen -lf "$work/known_hosts" | awk '{print $2}')" = "$known" ] \
    || { echo "aur.archlinux.org's key isn't the one the AUR publishes" >&2; exit 1; }
printf '%s\n' "$AUR_SSH_KEY" >"$work/key"; chmod 600 "$work/key"
export GIT_SSH_COMMAND="ssh -i $work/key -o IdentitiesOnly=yes -o UserKnownHostsFile=$work/known_hosts"

git clone --quiet ssh://aur@aur.archlinux.org/oreyard-bin.git "$work/aur"
cp "$here/PKGBUILD" "$here/.SRCINFO" "$work/aur/"
cd "$work/aur"
git add PKGBUILD .SRCINFO
if git diff --cached --quiet; then echo "the AUR already has oreyard-bin $version"; exit 0; fi
git -c user.name="Oreyard releases" \
    -c user.email="41898282+github-actions[bot]@users.noreply.github.com" \
    commit --quiet -m "Update to $version"
git push --quiet origin HEAD:master
echo "oreyard-bin $version is on the AUR"
