#!/bin/bash
# Check that an AppImage really opens on other Linux distributions, using Docker.
#
#   packaging/linux/check-appimage.sh dist/Oreyard-0.1.0-x86_64.AppImage [image…]
#
# Each distribution gets a pretend screen and graphics card, opens the app as a normal user,
# and has to show the Oreyard window and keep it open.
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
echo "Opening Oreyard"
useradd --create-home player
chmod 755 /Oreyard.AppImage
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
        kill -0 $app 2>/dev/null && exit 0
        echo "It closed soon after opening:"; cat /tmp/log; exit 1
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
