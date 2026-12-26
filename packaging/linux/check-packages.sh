#!/usr/bin/env bash
# Installs Oreyard's .deb and .rpm with each distro's own package manager (so it fetches the
# libraries they name), uses it as the `oreyard` command, opens the app on a pretend screen, and
# removes it again:
#
#   packaging/linux/check-packages.sh dist/Oreyard-0.1.10-amd64.deb dist/Oreyard-0.1.10-x86_64.rpm
set -euo pipefail
deb=$(realpath "$1"); rpm=$(realpath "$2")

# Run inside each container, so it expands there.
# shellcheck disable=SC2016
inside='
set -e
kind=$(ls /oreyard.deb /oreyard.rpm 2>/dev/null | sed "s/.*\\.//")
echo "Installing Oreyard and a pretend screen"
if command -v apt-get; then
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    apt-get install -y -qq /oreyard.$kind xvfb x11-utils
    remove="apt-get remove -y -qq oreyard"
elif command -v dnf; then
    installed=
    for try in 1 2 3; do
        timeout 300 dnf install -y -q --setopt=timeout=30 --setopt=retries=5 \
            /oreyard.$kind xorg-x11-server-Xvfb xwininfo mesa-vulkan-drivers && { installed=1; break; }
        dnf clean all
    done
    [ -n "$installed" ]
    remove="dnf remove -y -q oreyard"
else
    zypper --non-interactive install --allow-unsigned-rpm /oreyard.$kind xvfb-run xwininfo \
        Mesa-vulkan-device-select libvulkan_lvp
    remove="zypper --non-interactive remove oreyard"
fi >/dev/null 2>&1 || { echo "Couldn'"'"'t install it"; exit 1; }
test "$(readlink -f /usr/bin/oreyard)" = /usr/bin/oreyard-desktop
useradd --create-home player
echo "Using it as the oreyard command"
cat > /command.sh <<"COMMAND"
set -e
export OREYARD_HOME=/tmp/oreyard
cd
server=$OREYARD_HOME/servers/test; mkdir -p $server/world
printf "type = \"paper\"\nversion = \"26.3\"\nmemory_mb = 2048\njava = 25\n" > $server/oreyard.toml
echo before > $server/world/level.dat
oreyard --version | grep "^oreyard "
oreyard list | grep test
oreyard backup test
echo after > $server/world/level.dat
file=$(ls $OREYARD_HOME/backups/test | head -1)
oreyard restore test "$file" --yes
test "$(cat $server/world/level.dat)" = before
oreyard delete test --with-backups --yes
test ! -e $server
code=0; oreyard backup nothing-here 2>/dev/null || code=$?
[ $code = 1 ] || { echo "A failed command ended with $code, not 1"; exit 1; }
COMMAND
su player -s /bin/bash -c "bash /command.sh"
echo "Opening Oreyard"
cat > /open.sh <<"OPEN"
export DISPLAY=:9 XDG_RUNTIME_DIR=/tmp/run
mkdir -m 700 /tmp/run; cd
Xvfb :9 -screen 0 1280x800x24 >/dev/null 2>&1 & sleep 2
oreyard-desktop >/tmp/log 2>&1 & app=$!
for try in $(seq 30); do
    sleep 1
    kill -0 $app 2>/dev/null || { echo "It closed by itself:"; cat /tmp/log; exit 1; }
    if xwininfo -root -tree 2>/dev/null | grep -q "\"Oreyard\""; then
        sleep 5
        kill -0 $app 2>/dev/null || { echo "It closed soon after opening:"; cat /tmp/log; exit 1; }
        # Installed by a package, it leaves the menu entry and the command to the package.
        for made in ~/.local/bin/oreyard ~/.local/share/applications/oreyard-desktop.desktop; do
            [ ! -e $made ] || { echo "It made $made"; exit 1; }
        done
        kill $app; exit 0
    fi
done
echo "No window after 30 seconds:"; cat /tmp/log; exit 1
OPEN
su player -s /bin/bash -c "bash /open.sh"
echo "Removing it"
$remove >/dev/null 2>&1
for gone in /usr/bin/oreyard /usr/bin/oreyard-desktop /usr/share/applications/oreyard-desktop.desktop; do
    [ ! -e $gone ] || { echo "$gone is still there"; exit 1; }
done
'

failed=0
for pair in "ubuntu:22.04 $deb" "ubuntu:24.04 $deb" "debian:12 $deb" "fedora:latest $rpm" \
            "opensuse/tumbleweed:latest $rpm"; do
    read -r image file <<<"$pair"
    # Copied in, rather than shared, so this also works from inside another container.
    container=$(docker create ${DOCKER_NETWORK:+--network "$DOCKER_NETWORK"} "$image" bash -c "$inside")
    # Named by its kind: apt and dnf only install a file whose name says what it is.
    docker cp --quiet "$file" "$container:/oreyard.${file##*.}"
    if output=$(timeout 900 docker start --attach "$container" 2>&1); then
        echo "ok      $image ($(basename "$file"))"
    else
        echo "FAILED  $image ($(basename "$file"))"
        echo "$output" | tail -40 | sed 's/^/    /'
        failed=1
    fi
    docker rm --force "$container" >/dev/null
done
exit $failed
