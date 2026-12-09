#!/usr/bin/env bash
# Builds a portable Windows folder from target/release/vitral.exe.
# Run from the MSYS2 UCRT64 shell after `cargo build --release`.
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PREFIX=/ucrt64
DIST="$ROOT/dist/vitral-windows-x64"

rm -rf "$DIST"
mkdir -p "$DIST/lib" "$DIST/share/glib-2.0/schemas" "$DIST/share/icons"

cp "$ROOT/target/release/vitral.exe" "$DIST/"
cp "$PREFIX/bin/gdk-pixbuf-query-loaders.exe" "$DIST/"
cp -r "$PREFIX/lib/gdk-pixbuf-2.0" "$DIST/lib/"
cp "$PREFIX/share/glib-2.0/schemas/gschemas.compiled" "$DIST/share/glib-2.0/schemas/"
cp -r "$PREFIX/share/icons/Adwaita" "$DIST/share/icons/"

# Copy every DLL that the app, the loaders or the query tool need, taken from
# the MSYS2 prefix. ldd resolves the dependencies recursively.
LOADERS=("$DIST"/lib/gdk-pixbuf-2.0/*/loaders/*.dll)
ldd "$DIST/vitral.exe" "$DIST/gdk-pixbuf-query-loaders.exe" "${LOADERS[@]}" \
  | awk -v prefix="$PREFIX" 'index($3, prefix) == 1 { print $3 }' \
  | sort -u \
  | while read -r dll; do cp -n "$dll" "$DIST/"; done

# Launcher: points GTK at the bundled schemas, icons and loaders, and builds
# gdk-pixbuf's loader cache for this folder on every start (paths differ per PC).
cat > "$DIST/run-vitral.bat" <<'BAT'
@echo off
set "HERE=%~dp0"
set "GSETTINGS_SCHEMA_DIR=%HERE%share\glib-2.0\schemas"
set "XDG_DATA_DIRS=%HERE%share"
set "GDK_PIXBUF_MODULEDIR=%HERE%lib\gdk-pixbuf-2.0\2.10.0\loaders"
"%HERE%gdk-pixbuf-query-loaders.exe" > "%HERE%loaders.cache" 2>nul
set "GDK_PIXBUF_MODULE_FILE=%HERE%loaders.cache"
start "" "%HERE%vitral.exe" %*
BAT

echo "Bundle ready: $DIST"
ls "$DIST" | head -50
