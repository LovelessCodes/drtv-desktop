#!/usr/bin/env bash
# Builds the Linux tarball on a pinned image, so the glibc floor of the artifact is a decision
# rather than whatever `ubuntu-latest` happens to be this month. Left to the runner image, a tarball
# keeps working right up until the image moves and then silently stops on last year's distribution.
#
# Run it from the repository root, either in CI (`docker run … ./.github/linux-release.sh`) or by
# hand to see the same artifact locally.
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive

say() { printf '\n== %s\n' "$*"; }

say "packages"
apt-get update -qq
apt-get install -y -qq --no-install-recommends \
    build-essential ca-certificates curl pkg-config \
    libmpv-dev libasound2-dev libxkbcommon-dev libxkbcommon-x11-0 libwayland-dev \
    libwayland-cursor0 libx11-dev libxi-dev libxcursor-dev libxrandr-dev libxfixes3 \
    libgl1-mesa-dev libgl1-mesa-dri patchelf xvfb > /dev/null

say "rust"
if ! command -v cargo > /dev/null; then
    curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable > /dev/null
    . "$HOME/.cargo/env"
fi

say "bundle"
cargo xtask bundle

# Opening a window here would prove the least interesting thing — this container has the `-dev`
# packages, so a runtime library could be missing and still be found. `.github/linux-clean-room.sh`
# is what starts the artifact on a machine that is not this one; this stage only has to produce it.
say "done: $(find target/drtv-desktop-linux/lib -name '*.so*' | wc -l) libraries in target/drtv-desktop-linux"
