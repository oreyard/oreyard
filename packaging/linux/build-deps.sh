#!/bin/sh
# Install what Oreyard Desktop needs to be built, on Ubuntu or Debian. Run it as root.
set -eu
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends \
    build-essential pkg-config cmake curl file desktop-file-utils \
    libfontconfig1-dev libfreetype-dev \
    libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev
