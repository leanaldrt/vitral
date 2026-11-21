#!/usr/bin/env bash
# Generates a media format matrix with FFmpeg and checks it with Vitral.
# Usage: ./replica/scripts/format-matrix.sh [output-dir]
set -u
OUT="${1:-/tmp/vitral-format-matrix}"
VITRAL="${VITRAL:-./target/debug/vitral}"
rm -rf "$OUT" && mkdir -p "$OUT"
FF="ffmpeg -hide_banner -loglevel error -y"
V="-f lavfi -i testsrc=size=320x240:rate=15:duration=1"
A="-f lavfi -i sine=frequency=440:duration=1"
S="-f lavfi -i sine=frequency=440:duration=1"

echo "Video containers"
$FF $V $A -shortest -c:v libx264 -c:a aac            "$OUT/video.mp4"
$FF $V $A -shortest -c:v libx264 -c:a aac            "$OUT/video.mkv"
$FF $V $A -shortest -c:v libvpx-vp9 -c:a libopus     "$OUT/video.webm"
$FF $V $A -shortest -c:v libx264 -c:a aac            "$OUT/video.avi"
$FF $V $A -shortest -c:v libx264 -c:a aac            "$OUT/video.mov"
$FF $V $A -shortest -c:v libx264 -c:a aac -f mpegts  "$OUT/video.ts"
$FF $V $A -shortest -c:v libtheora -c:a libvorbis    "$OUT/video.ogv"
$FF $V -c:v libx264                                  "$OUT/video.m4v"
$FF $V $A -shortest -c:v flv -c:a libmp3lame         "$OUT/video.flv"
$FF $V $A -shortest -c:v mpeg2video -c:a mp2         "$OUT/video.mpg"

echo "Audio formats"
$FF $S -c:a flac                                     "$OUT/audio.flac"
$FF $S -c:a libopus                                  "$OUT/audio.opus"
$FF $S -c:a libmp3lame                               "$OUT/audio.mp3"
$FF $S -c:a aac                                      "$OUT/audio.m4a"
$FF $S -c:a pcm_s16le                                "$OUT/audio.wav"
$FF $S -c:a libvorbis                                "$OUT/audio.ogg"
$FF $S -c:a wmav2                                    "$OUT/audio.wma"
$FF $S -c:a ac3                                      "$OUT/audio.ac3"

echo "Image formats"
$FF $V -frames:v 1                                   "$OUT/image.png"
$FF $V -frames:v 1                                   "$OUT/image.jpg"
$FF $V -frames:v 1                                   "$OUT/image.webp"
$FF $V -frames:v 1 -c:v libaom-av1 -still-picture 1  "$OUT/image.avif"
$FF $V -frames:v 1 -c:v libjxl                       "$OUT/image.jxl"
$FF $V -frames:v 1                                   "$OUT/image.tiff"
$FF $V -frames:v 1                                   "$OUT/image.bmp"
$FF $V -frames:v 1                                   "$OUT/image.gif"
$FF $V -frames:v 1                                   "$OUT/image.qoi"
cat > "$OUT/image.svg" <<'SVG'
<svg xmlns="http://www.w3.org/2000/svg" width="320" height="240"><rect width="320" height="240" fill="#e8a44c"/><circle cx="160" cy="120" r="80" fill="#17171b"/></svg>
SVG

echo
echo "Checking with $VITRAL --check-media"
"$VITRAL" --check-media "$OUT"/* | tee "$OUT/report.txt"
status=${PIPESTATUS[0]}
echo
echo "Report: $OUT/report.txt (exit $status)"
exit $status
