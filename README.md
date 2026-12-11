# Vitral

A GTK4 media player for Linux that plays **video, audio and images** with one
engine (libmpv) and one folder playlist. Open any file inside a folder and the
rest of the playable siblings become the playlist, filtered by media type:
Video, Audio and Images, each switchable.

Built with Rust, `gtk4-rs`, `libadwaita` and libmpv's client + OpenGL render
APIs.

## Status

Working end to end: embedded playback (video, audio, images), seek, volume,
play/pause, previous/next, fullscreen, track selection, repeat modes, a
filtered playlist dialog with search/remove/clear, a preferences dialog with
live video adjustments, subtitle styling and sync, playback history, session
restore, URL/yt-dlp opening, MPRIS, automatic subtitles with Parakeet v3,
and OpenSubtitles search with a language filter.

Hovering the seek bar shows a tight frame preview (uses the `ffmpeg` binary).
The header and the controls float over the video as glass panels and hide after
2.4 s without mouse, keyboard or touch input; the window and dialogs are
translucent.

Verified: 28/28 generated formats play (10 video containers, 8 audio, 10 image),
plus real APE, DSF/DSD and HEIC files; 18/18 must-have features from the Cine
parity matrix (67.6 overall). DRM-protected services are out of scope.
Still pending: chapters, speed, video adjustments, screenshots, playlist drag &
drop, packaging (AppImage, macOS, a Windows installer). See
`replica/verificacion.md`.

## Packaging

Linux: AppImage is the target; it must bundle GTK4, libadwaita, libmpv and the
FFmpeg libraries.

Windows: CI runs `scripts/package-windows.sh` and publishes a portable folder,
`vitral-windows-x64`. Unzip it and double-click `vitral.exe`; nothing needs to
be installed to play. The bundle includes `ffmpeg.exe`, which the playlist
thumbnails and the seek-bar preview use. On Linux and macOS those two features
need `ffmpeg` on the `PATH`. An installer (.msi) is still pending.

Because `vitral.exe` opens no terminal, PowerShell does not wait for it. Pipe the
command line modes (`.\vitral.exe --check-media file.mp4 | Out-String`) to see
their result in order; batch files wait on their own.

macOS (.app/.dmg) needs a native runner and bundling of the GTK stack;
cross-compiling from Linux is not realistic. Code signing on Windows and macOS
needs the respective certificates.

## Build

System dependencies (Arch package names):

```sh
sudo pacman -S --needed base-devel rust gtk4 libadwaita mpv
cargo build --release
```

Run it:

```sh
./target/release/vitral /path/to/media-or-folder
```

or open files from the window.

## Tests

```sh
cargo test
cargo clippy --all-targets
```

## Design notes

- The playlist is owned by the application, not by mpv, so the type filter and
  natural ordering are testable and stable. mpv is used as a single-player
  engine; previous/next and end-of-file advance follow the active filter.
- Images are shown through mpv (`image-display-duration=inf`) so they share the
  same pipeline and playlist as video and audio.
- `LC_NUMERIC=C` is pinned at startup because libmpv requires it while GTK wants
  the user locale for everything else.

## OpenSubtitles

Subtitles → Search OpenSubtitles opens a language-filtered search for the
current video. Add an API key in Preferences → Subtitles (opensubtitles.com,
free consumer key). The search auto-fills from the item title and downloads the
selected subtitle next to the video, or download the best match directly from
the subtitles menu / `Ctrl+Shift+A`.

## Automatic subtitles

Local-only transcription with **Parakeet v3** through **transcribe.cpp**
(MIT), the engine Hex uses. Audio is extracted with mpv to 16 kHz mono WAV,
transcribed by a separate engine process with word timestamps (cancelling kills
it at once), grouped into subtitle lines,
written next to the video and loaded as an external track. Nothing is uploaded.

The model is downloaded on demand from Hugging Face (about 740 MB, checked with
SHA-256); it is not part of this repository.

## License and attribution

Vitral is licensed under the **GNU General Public License v3.0 or later**
(`GPL-3.0-or-later`), same as the project that inspired it:

- **Cine** by Diego Povliuk — <https://github.com/diegopvlk/Cine>, GPL-3.0-or-later.
  Vitral is an independent implementation with its own branding and an extended
  scope (audio, images, folder filters, local subtitles); it reuses no Cine
  assets, icons or texts.

Third-party components keep their own licenses:

- libmpv / mpv — GPL/LGPL; `python-mpv`'s binding informed the FFI shape.
- `transcribe.cpp` (Rust binding `transcribe-cpp`) — MIT; the notice is in
  `licenses/transcribe-cpp-MIT.txt` and ships with the Windows bundle.
- `ffmpeg.exe` in the Windows bundle — its license and build flags are written to
  `ffmpeg-LICENSE.txt` and `ffmpeg-buildconf.txt` when the bundle is built. The
  summary is in `licenses/THIRD-PARTY.txt`.
- Parakeet TDT 0.6B v3 weights — CC-BY-4.0 (NVIDIA; the GGUF file is a Q8_0
  conversion by handy-computer, not a retrained model). Same pinned file Hex
  ships by default.
