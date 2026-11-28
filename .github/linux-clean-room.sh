#!/usr/bin/env bash
# Opens the packaged tarball on an image that is not the one that built it.
#
# `linux-release.sh` proves the bundle can be *assembled*; it cannot prove it can be *started*
# anywhere else, because the container it builds in has every `-dev` package on the list and a
# missing runtime library hides there perfectly. So the artifact is unpacked in a second, clean
# container that carries a desktop's worth of libraries and nothing more, and if the loader has to
# guess, this fails and names what it could not find.
#
# Run it from the repository root, after packaging:
#
#   docker run --rm -v "$PWD/DRTV-0.2.0-linux-x86_64.tar.gz:/tmp/app.tar.gz" \
#     ubuntu:24.04 ./.github/linux-clean-room.sh
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive

say() { printf '\n== %s\n' "$*"; }

say "a desktop's worth of libraries"
apt-get update -qq
# This is the list `HOST-LIBS.txt` promises the machine provides, as packages. It is deliberately
# a runtime list — no `-dev` packages — so nothing here can be what the build machine had.
apt-get install -y -qq --no-install-recommends \
    libegl1 libgl1 libglx-mesa0 libgl1-mesa-dri \
    libx11-6 libx11-xcb1 libxcb1 libxcb-dri3-0 libxcb-render0 libxcb-shape0 libxcb-shm0 \
    libxcb-xfixes0 libxcursor1 libxext6 libxfixes3 libxi6 libxrandr2 libxrender1 \
    libdrm2 libgbm1 libvdpau1 libvulkan1 \
    libwayland-client0 libwayland-cursor0 libwayland-egl1 libxkbcommon0 libxkbcommon-x11-0 \
    xvfb > /dev/null

say "unpack it where it lies"
mkdir -p /work
tar xzf /tmp/app.tar.gz -C /work
cd /work/drtv-desktop-linux

say "the loader can find everything it asks for"
if ! ldd ./drtv-desktop > /tmp/ldd.txt 2>&1; then
    cat /tmp/ldd.txt >&2
    exit 1
fi
if grep -q 'not found' /tmp/ldd.txt; then
    echo "not on this machine, and not in the tarball:" >&2
    grep 'not found' /tmp/ldd.txt | sed 's/^\s*/  /' >&2
    echo "HOST-LIBS.txt lists what this build expects the machine to bring." >&2
    exit 1
fi

say "it opens a window and stays open"
log="$(mktemp)"
xvfb-run -a --server-args="-screen 0 1440x900x24" ./drtv-desktop > "$log" 2>&1 &
pid=$!
sleep 15
alive=0
kill -0 "$pid" 2>/dev/null || alive=$?
kill "$pid" 2>/dev/null
wait "$pid" 2>/dev/null || true
if [ "$alive" -ne 0 ]; then
    echo "the app is not running; it said:" >&2
    cat "$log" >&2
    exit 1
fi
if grep -qiE 'panicked|could not be loaded|error while loading' "$log"; then
    echo "the app started, but complained:" >&2
    cat "$log" >&2
    exit 1
fi

say "done: $(find lib -type f -name '*.so*' | wc -l) libraries travel, and the host was enough"
