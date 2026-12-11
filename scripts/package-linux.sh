#!/usr/bin/env bash
# Builds a Linux AppImage from target/release/vitral.
# Run on Arch Linux (or in the Arch CI container) after `cargo build --release`,
# with rust, gtk4, libadwaita and mpv installed for the build and ffmpeg/curl
# installed to be bundled next to the binary.
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APPDIR="$ROOT/dist/AppDir"
OUT="$ROOT/dist/vitral-x86_64.AppImage"

rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib" "$APPDIR/usr/share/glib-2.0/schemas" \
  "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/scalable/apps"

# The app looks for helper binaries (ffmpeg, curl) next to its own executable,
# so they ship inside usr/bin/ next to vitral instead of relying on the host.
if [[ ! -f "$ROOT/target/release/vitral" ]]; then
  echo "error: $ROOT/target/release/vitral not found; run 'cargo build --release' first" >&2
  exit 1
fi
cp "$ROOT/target/release/vitral" "$APPDIR/usr/bin/vitral"

if [[ ! -x /usr/bin/ffmpeg ]]; then
  echo "error: /usr/bin/ffmpeg not found; install the ffmpeg package" >&2
  exit 1
fi
cp /usr/bin/ffmpeg "$APPDIR/usr/bin/ffmpeg"

BINARIES=("$APPDIR/usr/bin/vitral" "$APPDIR/usr/bin/ffmpeg")
if [[ -x /usr/bin/curl ]]; then
  cp /usr/bin/curl "$APPDIR/usr/bin/curl"
  BINARIES+=("$APPDIR/usr/bin/curl")
else
  echo "warning: /usr/bin/curl not found; continuing without a bundled curl" >&2
fi

# Copy every shared library the bundled binaries need from the host system
# paths. The ld-linux interpreter and linux-vdso lines carry no usable path
# in column 3; the interpreter is also skipped explicitly.
LIBS=()
while read -r lib; do
  LIBS+=("$lib")
done < <(ldd "${BINARIES[@]}" \
  | awk '$1 !~ /ld-linux/ && $3 !~ /ld-linux/ && ($3 ~ /^\/usr\/lib\// || $3 ~ /^\/lib\//) { print $3 }' \
  | sort -u)
for lib in "${LIBS[@]}"; do
  cp "$lib" "$APPDIR/usr/lib/$(basename "$lib")"
done

# Image loader modules (png, jpeg, ...) ship as plugins with a generated
# loaders.cache; copy the whole tree as the host provides it.
LOADER_VERSION=""
if [[ -d /usr/lib/gdk-pixbuf-2.0 ]]; then
  cp -r /usr/lib/gdk-pixbuf-2.0 "$APPDIR/usr/lib/"
  shopt -s nullglob
  for dir in /usr/lib/gdk-pixbuf-2.0/*/; do
    LOADER_VERSION="$(basename "$dir")"
    break
  done
  shopt -u nullglob
fi

# Generate loaders.cache from inside the AppDir with a relative loader
# directory, so the cache entries stay relative to the AppImage root
# instead of pointing at host paths (same trick as the Windows bundle).
if [[ -n "$LOADER_VERSION" && -x /usr/bin/gdk-pixbuf-query-loaders ]]; then
  (cd "$APPDIR" && /usr/bin/gdk-pixbuf-query-loaders "usr/lib/gdk-pixbuf-2.0/$LOADER_VERSION/loaders" \
    > "usr/lib/gdk-pixbuf-2.0/$LOADER_VERSION/loaders.cache")
elif [[ -n "$LOADER_VERSION" ]]; then
  echo "warning: /usr/bin/gdk-pixbuf-query-loaders not found; loaders.cache not generated" >&2
fi

# GSettings schemas GTK needs at runtime. When the schema XML ships too,
# recompile from it so the staged gschemas.compiled matches the staged set.
if [[ -f /usr/share/glib-2.0/schemas/gschemas.compiled ]]; then
  cp /usr/share/glib-2.0/schemas/gschemas.compiled "$APPDIR/usr/share/glib-2.0/schemas/"
fi
if command -v glib-compile-schemas >/dev/null 2>&1; then
  shopt -s nullglob
  SCHEMA_XML=(/usr/share/glib-2.0/schemas/*.xml)
  shopt -u nullglob
  if (( ${#SCHEMA_XML[@]} > 0 )); then
    cp "${SCHEMA_XML[@]}" "$APPDIR/usr/share/glib-2.0/schemas/"
    glib-compile-schemas "$APPDIR/usr/share/glib-2.0/schemas"
  fi
fi

cp "$ROOT/data/io.github.vitral.Vitral.desktop" "$APPDIR/usr/share/applications/"
cp "$ROOT/data/io.github.vitral.Vitral.desktop" "$APPDIR/"
cp "$ROOT/data/icons/hicolor/scalable/apps/io.github.vitral.Vitral.svg" \
  "$APPDIR/usr/share/icons/hicolor/scalable/apps/"
# appimagetool requires a PNG .DirIcon (newer builds refuse SVG); render one
# from the SVG with ffmpeg when it can, otherwise keep the SVG fallback.
if command -v ffmpeg >/dev/null 2>&1 && ffmpeg -y -loglevel error \
    -i "$ROOT/data/icons/hicolor/scalable/apps/io.github.vitral.Vitral.svg" \
    -vf scale=256:256 "$APPDIR/.DirIcon.png" 2>/dev/null; then
  mkdir -p "$APPDIR/usr/share/icons/hicolor/256x256/apps"
  cp "$APPDIR/.DirIcon.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/io.github.vitral.Vitral.png"
  cp "$APPDIR/.DirIcon.png" "$APPDIR/.DirIcon"
  rm "$APPDIR/.DirIcon.png"
else
  echo "warning: could not render PNG icon with ffmpeg; keeping SVG .DirIcon" >&2
  cp "$ROOT/data/icons/hicolor/scalable/apps/io.github.vitral.Vitral.svg" "$APPDIR/.DirIcon"
fi
mkdir -p "$APPDIR/usr/share/metainfo"
cp "$ROOT/data/io.github.vitral.Vitral.appdata.xml" "$APPDIR/usr/share/metainfo/"

# AppRun is the AppImage entry point. $APPDIR is set by the AppImage runtime
# to the mount point, so it expands when the AppImage runs, not here; the
# loader version, however, is a literal known now.
if [[ -n "$LOADER_VERSION" ]]; then
  cat > "$APPDIR/AppRun" <<EOF
#!/bin/sh
export LD_LIBRARY_PATH="\$APPDIR/usr/lib\${LD_LIBRARY_PATH:+:\$LD_LIBRARY_PATH}"
export XDG_DATA_DIRS="\$APPDIR/usr/share\${XDG_DATA_DIRS:+:\$XDG_DATA_DIRS}"
export GDK_PIXBUF_MODULEDIR="\$APPDIR/usr/lib/gdk-pixbuf-2.0/$LOADER_VERSION"
exec "\$APPDIR/usr/bin/vitral" "\$@"
EOF
else
  cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
export LD_LIBRARY_PATH="$APPDIR/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export XDG_DATA_DIRS="$APPDIR/usr/share${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"
exec "$APPDIR/usr/bin/vitral" "$@"
EOF
fi
chmod +x "$APPDIR/AppRun"

# appimagetool turns the AppDir into a single AppImage. Reuse an explicitly
# provided tool when executable; otherwise fetch the continuous build.
# APPIMAGE_EXTRACT_AND_RUN lets it run inside containers without FUSE.
if [[ -n "${APPIMAGETOOL:-}" && -x "${APPIMAGETOOL:-}" ]]; then
  TOOL="$APPIMAGETOOL"
else
  TOOL="$ROOT/dist/.appimagetool"
  if command -v curl >/dev/null 2>&1; then
    curl -L -o "$TOOL" "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"
  elif command -v wget >/dev/null 2>&1; then
    wget -O "$TOOL" "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"
  else
    echo "error: curl or wget is required to download appimagetool, or set APPIMAGETOOL" >&2
    exit 1
  fi
  chmod +x "$TOOL"
fi

ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$TOOL" "$APPDIR" "$OUT"

echo "AppImage ready: $OUT"
ls -lh "$OUT"
