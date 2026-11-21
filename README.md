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
filtered playlist dialog with search/remove/clear, persistent preferences, and
automatic subtitles with Parakeet Ultra (pack download, progress, cancel).

Verified: 28/28 generated formats play (10 video containers, 8 audio, 10 image),
18/18 must-have features from the Cine parity matrix. Still pending: history,
session restore, MPRIS, URL/yt-dlp UI, chapters, speed, video adjustments,
screenshots, branding assets and Flatpak. See `replica/verificacion.md`.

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

## Automatic subtitles

Local-only transcription with **Parakeet Ultra** (`moondream/parakeet-ultra`,
CC-BY-4.0) through `parakeet.cpp`'s CLI (MIT). Audio is extracted with mpv to
16 kHz mono WAV, transcribed with word timestamps, grouped into subtitle lines,
written next to the video and loaded as an external track. Nothing is uploaded.

Model and CLI are downloaded on demand; they are not part of this repository.

## License and attribution

Vitral is licensed under the **GNU General Public License v3.0 or later**
(`GPL-3.0-or-later`), same as the project that inspired it:

- **Cine** by Diego Povliuk — <https://github.com/diegopvlk/Cine>, GPL-3.0-or-later.
  Vitral is an independent implementation with its own branding and an extended
  scope (audio, images, folder filters, local subtitles); it reuses no Cine
  assets, icons or texts.

Third-party components keep their own licenses:

- libmpv / mpv — GPL/LGPL; `python-mpv`'s binding informed the FFI shape.
- `parakeet.cpp` — MIT.
- Moondream Parakeet Ultra weights — CC-BY-4.0 (credit Moondream and NVIDIA;
  GGUF files are converted copies, not retrained models).
