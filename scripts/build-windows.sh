#!/usr/bin/env bash
# Local Windows build steps inside MSYS2 UCRT64, invoked by
# scripts/build-windows.ps1 under a login shell (bash -l). Mirrors the
# windows job of the former GitHub Actions CI: packages, locked build and
# tests, portable bundle, and a --check-media smoke inside the bundle.
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# Two self-update passes: the first may update the core runtime and ask
# for a shell restart, which in this scripted context is the second pass.
pacman -Syu --noconfirm || true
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

cargo build --release --locked
cargo test --locked

bash scripts/package-windows.sh

./dist/vitral-windows-x64/ffmpeg.exe -y -f lavfi -i sine=frequency=440:duration=1 -ar 16000 -ac 1 /tmp/vitral-smoke.wav
./dist/vitral-windows-x64/vitral.exe --check-media /tmp/vitral-smoke.wav

echo "SMOKE OK"