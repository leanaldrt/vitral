#!/usr/bin/env bash
# Local Linux build WITHOUT GitHub Actions, for an Arch-based distro
# (WSL2 ArchLinux on Windows, or any Arch machine). Run inside the distro:
#   bash scripts/bootstrap-linux.sh
# Installs the CI package set, builds and tests with --locked, packages
# the AppImage and smoke-tests it with --check-media. Needs sudo/root for
# pacman (in WSL the first user is usually root or has sudo configured).
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if command -v pacman >/dev/null 2>&1; then
  SUDO=""
  if [ "$(id -u)" -ne 0 ]; then SUDO="sudo"; fi
  $SUDO pacman -Syu --noconfirm --needed \
    base-devel rust gtk4 libadwaita mpv cmake \
    vulkan-headers vulkan-icd-loader shaderc spirv-headers ffmpeg curl
else
  echo "error: pacman not found. This script targets Arch-based distros (see .github/workflows/ci.yml for the package list to mirror with your distro's manager)." >&2
  exit 1
fi

cargo build --release --locked
cargo test --locked
bash scripts/package-linux.sh

ffmpeg -y -f lavfi -i sine=frequency=440:duration=1 -ar 16000 -ac 1 /tmp/vitral-smoke.wav
./dist/vitral-x86_64.AppImage --appimage-extract-and-run --check-media /tmp/vitral-smoke.wav

echo "SMOKE OK"
echo "AppImage ready: $ROOT/dist/vitral-x86_64.AppImage"