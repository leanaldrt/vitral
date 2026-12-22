#!/usr/bin/env bash
# Local Windows build steps inside MSYS2 UCRT64, invoked by
# scripts/build-windows.ps1 under a login shell (bash -l). Installs
# the packages, then runs the locked build and tests, portable bundle, and a --check-media smoke inside the bundle.
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# The core self-update already ran in scripts/msys2-update.sh (it may
# terminate its own shell); finish any remaining updates in this shell.
pacman -Su --noconfirm

pacman -S --needed --noconfirm \
  git base-devel \
  mingw-w64-ucrt-x86_64-toolchain \
  mingw-w64-ucrt-x86_64-rust \
  mingw-w64-ucrt-x86_64-pkgconf \
  mingw-w64-ucrt-x86_64-gtk4 \
  mingw-w64-ucrt-x86_64-libadwaita \
  mingw-w64-ucrt-x86_64-mpv \
  mingw-w64-ucrt-x86_64-ffmpeg \
  mingw-w64-ucrt-x86_64-curl \
  mingw-w64-ucrt-x86_64-cmake \
  mingw-w64-ucrt-x86_64-vulkan-headers \
  mingw-w64-ucrt-x86_64-vulkan-loader \
  mingw-w64-ucrt-x86_64-shaderc \
  mingw-w64-ucrt-x86_64-spirv-headers

cargo build --release --locked --workspace
cargo test --locked --workspace

bash scripts/package-windows.sh
test -f dist/vitral-windows-x64/etc/ssl/certs/ca-bundle.crt
./dist/vitral-windows-x64/curl.exe --version

/ucrt64/bin/ffmpeg.exe -y -f lavfi -i sine=frequency=440:duration=1 -ar 16000 -ac 1 /tmp/vitral-smoke.wav
# Only the Windows folders are in PATH here, so a DLL that is missing from the bundle
# fails instead of being found in the MSYS2 prefix.
PATH="$(cygpath -S):$(cygpath -W)" \
  ./dist/vitral-windows-x64/vitral.exe --check-media /tmp/vitral-smoke.wav

echo "SMOKE OK"