#!/usr/bin/env bash
# Builds a macOS app bundle (Vitral.app) from target/release/vitral.
# Run on macOS after `cargo build --release` (e.g. the CI macOS runner).
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DIST="$ROOT/dist/Vitral.app"
MACOS_DIR="$DIST/Contents/MacOS"
RESOURCES_DIR="$DIST/Contents/Resources"
SCHEMAS_DIR="$RESOURCES_DIR/share/glib-2.0/schemas"
LIB_DIR="$DIST/Contents/lib"

# All scratch state (pair list, visited list, scan queue) lives under this
# temp dir and is removed on exit. macOS ships /bin/bash 3.2, so this script
# deliberately uses only features available in bash 3.2.
WORK="$(mktemp -d "${TMPDIR:-/tmp}/vitral-package.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

PAIRS="$WORK/pairs.txt"
VISITED="$WORK/visited.txt"
QUEUE="$WORK/queue.txt"
touch "$PAIRS" "$VISITED" "$QUEUE"

PREFIX="$(brew --prefix 2>/dev/null || echo /opt/homebrew)"

rm -rf "$DIST"
mkdir -p "$MACOS_DIR" "$SCHEMAS_DIR" "$LIB_DIR"

if [ ! -f "$ROOT/target/release/vitral" ]; then
  echo "error: $ROOT/target/release/vitral not found; run 'cargo build --release' first" >&2
  exit 1
fi
cp "$ROOT/target/release/vitral" "$MACOS_DIR/vitral"

# Helpers sit next to the executable, the same convention as the Windows
# bundle. ffmpeg is required (seek preview / thumbnails); curl is optional.
if [ ! -f "$PREFIX/bin/ffmpeg" ]; then
  echo "error: ffmpeg not found at $PREFIX/bin/ffmpeg; install it first (e.g. 'brew install ffmpeg')" >&2
  exit 1
fi
cp "$PREFIX/bin/ffmpeg" "$MACOS_DIR/ffmpeg"

HAS_CURL=0
if [ -f "$PREFIX/bin/curl" ]; then
  cp "$PREFIX/bin/curl" "$MACOS_DIR/curl"
  HAS_CURL=1
elif [ -x /usr/bin/curl ]; then
  cp /usr/bin/curl "$MACOS_DIR/curl"
  HAS_CURL=1
else
  echo "warning: curl not found (brew prefix or /usr/bin); continuing without a bundled curl" >&2
fi

# GSettings schemas: the app looks under Contents/Resources/share/glib-2.0/schemas
# relative to the executable. Prefer the precompiled schemas from the brew
# prefix; otherwise compile the XML shipped there.
if [ -f "$PREFIX/share/glib-2.0/schemas/gschemas.compiled" ]; then
  cp "$PREFIX/share/glib-2.0/schemas/gschemas.compiled" "$SCHEMAS_DIR/"
elif command -v glib-compile-schemas >/dev/null 2>&1; then
  found_xml=0
  for xml in "$PREFIX/share/glib-2.0/schemas/"*.xml; do
    [ -f "$xml" ] || continue
    cp "$xml" "$SCHEMAS_DIR/"
    found_xml=1
  done
  if [ "$found_xml" -eq 1 ]; then
    glib-compile-schemas "$SCHEMAS_DIR"
  else
    echo "warning: no .xml schemas under $PREFIX/share/glib-2.0/schemas to compile" >&2
  fi
else
  echo "warning: no compiled GSettings schemas and no glib-compile-schemas; bundle ships without schemas" >&2
fi

cat > "$DIST/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key>
  <string>io.github.vitral.Vitral</string>
  <key>CFBundleName</key>
  <string>Vitral</string>
  <key>CFBundleDisplayName</key>
  <string>Vitral</string>
  <key>CFBundleExecutable</key>
  <string>vitral</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>0.1.0</string>
  <key>CFBundleVersion</key>
  <string>0.1.0</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
PLIST

# --- Dylib closure (bash 3.2 compatible) ------------------------------------
# queue   = staged files still to scan with `otool -L`
# visited = basenames already copied into Contents/lib (grep on a temp file)
# pairs   = dependent<TAB>original-dep<TAB>resolved-source, one per dependency;
#           saved to a temp file BEFORE any install_name_tool rewriting.
if ! command -v otool >/dev/null 2>&1; then
  echo "error: otool not found; install the Xcode command line tools" >&2
  exit 1
fi
if ! command -v install_name_tool >/dev/null 2>&1; then
  echo "error: install_name_tool not found; install the Xcode command line tools" >&2
  exit 1
fi

scan_file() {
  local file="$1"
  local line dep rel resolved base
  local raw="$WORK/otool-raw.txt"
  local deps="$WORK/otool-deps.txt"

  if ! otool -L "$file" > "$raw" 2>/dev/null; then
    echo "error: otool -L failed for $file" >&2
    exit 1
  fi
  # First line is the "<file>:" header; dependencies follow, one per line.
  tail -n +2 "$raw" > "$deps"

  while IFS= read -r line || [ -n "$line" ]; do
    dep="$(printf '%s\n' "$line" | awk '{print $1}')"
    [ -n "$dep" ] || continue

    resolved=""
    case "$dep" in
      "$PREFIX"/*)
        resolved="$dep"
        ;;
      @rpath/*)
        rel="${dep#@rpath/}"
        if [ -f "$PREFIX/lib/$rel" ]; then
          resolved="$PREFIX/lib/$rel"
        else
          continue
        fi
        ;;
      *)
        continue
        ;;
    esac

    # Record the pair now; rewriting happens only after closure is complete.
    printf '%s\t%s\t%s\n' "$file" "$dep" "$resolved" >> "$PAIRS"

    base="$(basename "$resolved")"
    if grep -Fxq "$base" "$VISITED"; then
      continue
    fi
    printf '%s\n' "$base" >> "$VISITED"
    cp "$resolved" "$LIB_DIR/$base"
    printf '%s\n' "$LIB_DIR/$base" >> "$QUEUE"
  done < "$deps"
}

printf '%s\n' "$MACOS_DIR/vitral" "$MACOS_DIR/ffmpeg" >> "$QUEUE"
if [ "$HAS_CURL" -eq 1 ]; then
  printf '%s\n' "$MACOS_DIR/curl" >> "$QUEUE"
fi

# Drain the queue, recursing into each copied lib until the closure is complete.
while [ -s "$QUEUE" ]; do
  current="$(head -n 1 "$QUEUE")"
  sed '1d' "$QUEUE" > "$WORK/queue.next"
  mv "$WORK/queue.next" "$QUEUE"
  scan_file "$current"
done

# Rewrite install names. @executable_path is Contents/MacOS, so
# @executable_path/../lib/<basename> resolves to Contents/lib/<basename>
# both for the executables in MacOS/ and for the libs in lib/.
for lib in "$LIB_DIR"/*; do
  [ -f "$lib" ] || continue
  install_name_tool -id "@executable_path/../lib/$(basename "$lib")" "$lib"
done

if [ -s "$PAIRS" ]; then
  sort -u "$PAIRS" > "$WORK/pairs.sorted"
  mv "$WORK/pairs.sorted" "$PAIRS"
  while IFS=$'\t' read -r dependent orig_dep resolved_dep || [ -n "$dependent" ]; do
    [ -n "$dependent" ] || continue
    install_name_tool -change "$orig_dep" "@executable_path/../lib/$(basename "$resolved_dep")" "$dependent"
  done < "$PAIRS"
fi

# install_name_tool breaks signatures; arm64 needs a valid signature, so
# re-sign ad-hoc (deep covers the bundle and everything inside it).
if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep -s - "$DIST"
else
  echo "warning: codesign not found; bundle is not re-signed after install_name_tool rewrites" >&2
fi

ZIP_PATH="$ROOT/dist/Vitral-macos.zip"
if command -v ditto >/dev/null 2>&1; then
  rm -f "$ZIP_PATH"
  (cd "$ROOT/dist" && ditto -c -k --keepParent Vitral.app Vitral-macos.zip)
else
  echo "warning: ditto not found; skipping zip, bundle is at $DIST" >&2
fi

echo "Bundle ready: $DIST"
if [ -f "$ZIP_PATH" ]; then
  echo "Zip ready: $ZIP_PATH"
fi
ls "$ROOT/dist"