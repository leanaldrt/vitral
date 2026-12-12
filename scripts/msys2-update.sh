#!/usr/bin/env bash
# First MSYS2 self-update pass, run by scripts/build-windows.ps1 in its own
# login shell. Updating the core system (bash/runtime/pacman) terminates
# every MSYS2 process including this shell - that abrupt end is EXPECTED
# on a fresh install and is why the caller ignores this exit code and
# continues in a fresh shell. On an already-updated system this is a
# quick no-op sync plus any remaining pending updates.
# SPDX-License-Identifier: GPL-3.0-or-later
pacman -Syu --noconfirm || true
pacman -Su --noconfirm || true