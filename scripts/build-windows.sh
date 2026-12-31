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
  mingw-w64-ucrt-x86_64-quickjs-ng \
  mingw-w64-ucrt-x86_64-cmake \
  mingw-w64-ucrt-x86_64-vulkan-headers \
  mingw-w64-ucrt-x86_64-vulkan-loader \
  mingw-w64-ucrt-x86_64-shaderc \
  mingw-w64-ucrt-x86_64-spirv-headers

# Without this the programs would carry the folders of whoever builds them, with the
# name of that user.
PROFILE="$(cygpath -F 40)"
CARGO_FOLDER="${CARGO_HOME:-$PROFILE/.cargo}"
export CARGO_ENCODED_RUSTFLAGS="$(printf '%s\x1f' \
  "--remap-path-prefix=$(cygpath -w "$PROFILE")=home" \
  "--remap-path-prefix=$(cygpath -w "$CARGO_FOLDER")=cargo" \
  "--remap-path-prefix=$(cygpath -w "$ROOT")=vitral")"
CARGO_ENCODED_RUSTFLAGS="${CARGO_ENCODED_RUSTFLAGS%$'\x1f'}"
# These are split at spaces, so the folder of the project, which may have them, is not here.
PREFIX_MAPS="-ffile-prefix-map=$(cygpath -m "$CARGO_FOLDER")=cargo"
export CFLAGS="${CFLAGS:-} $PREFIX_MAPS" CXXFLAGS="${CXXFLAGS:-} $PREFIX_MAPS"

cargo build --release --locked --workspace
cargo test --locked --workspace

bash scripts/package-windows.sh
test -f dist/vitral-windows-x64/etc/ssl/certs/ca-bundle.crt
./dist/vitral-windows-x64/curl.exe --version
PATH="$(cygpath -S):$(cygpath -W)" ./dist/vitral-windows-x64/yt-dlp.exe --version
PATH="$(cygpath -S):$(cygpath -W)" ./dist/vitral-windows-x64/qjs.exe -e 'console.log("QuickJS", 6 * 7)'

/ucrt64/bin/ffmpeg.exe -y -f lavfi -i sine=frequency=440:duration=1 -ar 16000 -ac 1 /tmp/vitral-smoke.wav
# Only the Windows folders are in PATH here, so a DLL that is missing from the bundle
# fails instead of being found in the MSYS2 prefix.
PATH="$(cygpath -S):$(cygpath -W)" \
  ./dist/vitral-windows-x64/vitral.exe --check-media /tmp/vitral-smoke.wav

echo "SMOKE OK"