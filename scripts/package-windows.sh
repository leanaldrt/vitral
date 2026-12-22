#!/usr/bin/env bash
# Builds a portable Windows folder from target/release/vitral.exe.
# Run from the MSYS2 UCRT64 shell after `cargo build --release`.
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PREFIX=/ucrt64
DIST="$ROOT/dist/vitral-windows-x64"

rm -rf "$DIST"
mkdir -p "$DIST/lib" "$DIST/etc/ssl/certs" "$DIST/share/glib-2.0/schemas" "$DIST/share/icons"

cp "$ROOT/target/release/vitral.exe" "$DIST/"
# Model download and OpenSubtitles run curl; ship it flat next to its DLLs
# (a bin/ subdir would break DLL resolution) plus its CA bundle under
# etc/ssl/certs/, which the app points curl at via CURL_CA_BUNDLE (its
# compiled-in default prefix path does not match the flat bundle layout
# and would exit with CURLE_SSL_CACERT (77) before any download starts).
cp "$PREFIX/bin/curl.exe" "$DIST/"
cp "$PREFIX/etc/ssl/certs/ca-bundle.crt" "$DIST/etc/ssl/certs/"
cp -r "$PREFIX/lib/gdk-pixbuf-2.0" "$DIST/lib/"
cp "$PREFIX/share/glib-2.0/schemas/gschemas.compiled" "$DIST/share/glib-2.0/schemas/"
cp -r "$PREFIX/share/icons/Adwaita" "$DIST/share/icons/"

# transcribe.cpp is linked as DLLs on Windows (see Cargo.toml). Cargo stages them next
# to vitral.exe; copy them first so ldd also finds the MinGW runtime they depend on.
cp "$ROOT"/target/release/*.dll "$DIST/"

# Copy every DLL that the app or the image loaders need, taken from the MSYS2
# prefix. ldd resolves the dependencies recursively.
LOADERS=("$DIST"/lib/gdk-pixbuf-2.0/*/loaders/*.dll)
ldd "$DIST/vitral.exe" "$DIST/curl.exe" "${LOADERS[@]}" \
  | awk -v prefix="$PREFIX" 'index($3, prefix) == 1 { print $3 }' \
  | sort -u \
  | while read -r dll; do cp -n "$dll" "$DIST/"; done

# Explorer thumbnails (see thumbnailer/). The *.dll copy above already took it.
[ -f "$DIST/vitral_thumbnails.dll" ] \
  || { echo "vitral_thumbnails.dll missing: build with --workspace" >&2; exit 1; }

# libmpv decodes everything with the FFmpeg DLLs, and the app has no other decoder.
for name in avcodec avformat avutil avfilter swresample swscale; do
  compgen -G "$DIST/$name-*.dll" > /dev/null \
    || { echo "$name DLL missing from the bundle" >&2; exit 1; }
done

# vitral.exe is started directly, with no launcher script: GTK finds schemas
# and icons next to its DLLs, and gdk-pixbuf reads the loader cache shipped
# under lib/, whose entries are relative to this folder. Fail if that changes.
grep -q '^"lib' "$DIST"/lib/gdk-pixbuf-2.0/*/loaders.cache \
  || { echo "loaders.cache does not use relative paths" >&2; exit 1; }

# Licenses: libmpv needs the FFmpeg DLLs. Their license and build flags are read from
# the program of the same package, so the notice matches what ships. transcribe.cpp (MIT) needs its notice with the app.
mkdir -p "$DIST/licenses"
"$PREFIX/bin/ffmpeg.exe" -hide_banner -L > "$DIST/licenses/ffmpeg-LICENSE.txt"
"$PREFIX/bin/ffmpeg.exe" -hide_banner -buildconf > "$DIST/licenses/ffmpeg-buildconf.txt"
cp "$ROOT/licenses/THIRD-PARTY.txt" "$ROOT/licenses/transcribe-cpp-MIT.txt" "$DIST/licenses/"

echo "Bundle ready: $DIST"
ls "$DIST" | head -50
