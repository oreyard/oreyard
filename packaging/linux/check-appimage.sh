#!/bin/bash
# Check that an AppImage really opens on other Linux distributions, using Docker.
#
#   packaging/linux/check-appimage.sh dist/Oreyard-0.1.0-x86_64.AppImage [image…]
#
# Each distribution gets a pretend screen and graphics card, and as a normal user:
# - uses the AppImage as the `oreyard` command, without the screen: lists a (pretend) server,
#   backs up its world, changes the world, puts the backup back, and deletes the server;
# - opens the app, which has to show the Oreyard window and keep it open;
# - finds the `oreyard` command in ~/.local/bin afterwards, made by the app.
set -euo pipefail
appimage=$(realpath "$1"); shift
images=("$@")
[ ${#images[@]} -gt 0 ] || images=(ubuntu:22.04 ubuntu:24.04 debian:12 fedora:latest archlinux:latest)

inside='
set -e
echo "Installing a pretend screen and graphics card"
if command -v apt-get; then
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    apt-get install -y -qq --no-install-recommends xvfb x11-utils ca-certificates \
        libxkbcommon-x11-0 libvulkan1 mesa-vulkan-drivers libegl1 libgl1-mesa-dri
elif command -v dnf; then
    # Fedora'"'"'s mirrors can stall a download for good: give each try 3 minutes, and 3 tries.
    installed=
    for try in 1 2 3; do
        timeout 180 dnf install -y -q --setopt=timeout=30 --setopt=retries=5 \
            xorg-x11-server-Xvfb xwininfo libxkbcommon-x11 \
            vulkan-loader mesa-vulkan-drivers mesa-dri-drivers libglvnd-egl && { installed=1; break; }
        dnf clean all
    done
    [ -n "$installed" ]
else
    pacman -Syu --noconfirm --noprogressbar xorg-server-xvfb xorg-xwininfo libxkbcommon-x11 \
        vulkan-icd-loader vulkan-swrast mesa
fi >/dev/null 2>&1 || { echo "Couldn'"'"'t install them"; exit 1; }
useradd --create-home player
chmod 755 /Oreyard.AppImage
echo "Using it as the oreyard command"
cat > /command.sh <<"COMMAND"
set -e
export APPIMAGE_EXTRACT_AND_RUN=1 OREYARD_HOME=/tmp/oreyard
cd
server=$OREYARD_HOME/servers/test; mkdir -p $server/world
printf "type = \"paper\"\nversion = \"26.3\"\nmemory_mb = 2048\njava = 25\n" > $server/oreyard.toml
echo before > $server/world/level.dat
/Oreyard.AppImage --version | grep "^oreyard "
/Oreyard.AppImage list | grep test
/Oreyard.AppImage backup test
echo after > $server/world/level.dat
file=$(ls $OREYARD_HOME/backups/test | head -1)
/Oreyard.AppImage restore test "$file" --yes
test "$(cat $server/world/level.dat)" = before
/Oreyard.AppImage delete test --with-backups --yes
test ! -e $server
code=0; /Oreyard.AppImage backup nothing-here 2>/dev/null || code=$?
[ $code = 1 ] || { echo "A failed command ended with $code, not 1"; exit 1; }
# The command sets nothing of the app up.
for made in ~/.local/bin/oreyard ~/.local/share/applications/oreyard-desktop.desktop; do
    [ ! -e $made ] || { echo "The command made $made"; exit 1; }
done
COMMAND
su player -s /bin/bash -c "bash /command.sh"
echo "Opening Oreyard"
cat > /open.sh <<"OPEN"
export DISPLAY=:9 XDG_RUNTIME_DIR=/tmp/run APPIMAGE_EXTRACT_AND_RUN=1
mkdir -m 700 /tmp/run; cd
Xvfb :9 -screen 0 1280x800x24 >/dev/null 2>&1 & sleep 2
/Oreyard.AppImage >/tmp/log 2>&1 & app=$!
for try in $(seq 30); do
    sleep 1
    kill -0 $app 2>/dev/null || { echo "It closed by itself:"; cat /tmp/log; exit 1; }
    if xwininfo -root -tree 2>/dev/null | grep -q "\"Oreyard\""; then
        sleep 5
        kill -0 $app 2>/dev/null || { echo "It closed soon after opening:"; cat /tmp/log; exit 1; }
        # Opened once, the AppImage is the oreyard command too.
        [ "$(readlink ~/.local/bin/oreyard)" = /Oreyard.AppImage ] \
            || { echo "No oreyard command in ~/.local/bin:"; ls -la ~/.local/bin; cat /tmp/log; exit 1; }
        ~/.local/bin/oreyard --version | grep "^oreyard " && exit 0
        echo "~/.local/bin/oreyard doesn'"'"'t work:"; cat /tmp/log; exit 1
    fi
done
echo "No window after 30 seconds:"; cat /tmp/log; exit 1
OPEN
su player -s /bin/bash -c "bash /open.sh"
'

failed=0
for image in "${images[@]}"; do
    # Copied in, rather than shared, so this also works from inside another container.
    container=$(docker create "$image" bash -c "$inside")
    docker cp --quiet "$appimage" "$container:/Oreyard.AppImage"
    if output=$(timeout 600 docker start --attach "$container" 2>&1); then
        echo "ok      $image"
    else
        echo "FAILED  $image"
        echo "$output" | tail -40 | sed 's/^/    /'
        failed=1
    fi
    docker rm --force "$container" >/dev/null
done
exit $failed
