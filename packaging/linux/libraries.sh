#!/bin/sh
# The system libraries texterm is compiled with on Debian and Ubuntu.
set -eu
sudo apt-get update
sudo apt-get install -y pkg-config libgtk-3-dev libgl1-mesa-dev \
    libx11-dev libx11-xcb-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev \
    libxcb-xfixes0-dev libxi-dev libxrandr-dev libxcursor-dev libxinerama-dev \
    libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libfontconfig1-dev
