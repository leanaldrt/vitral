# Vitral

A GTK4 media player for Windows that plays **video, audio and images** with one
engine (libmpv) and one folder playlist. Open any file inside a folder and the
rest of the playable siblings become the playlist, filtered by media type:
Video, Audio and Images, each switchable.

Built with Rust, `gtk4-rs`, `libadwaita` and libmpv's client + OpenGL render
APIs.

## Status

Working end to end: embedded playback (video, audio, images), seek, volume,
play/pause, previous/next, fullscreen, track selection, repeat modes, a
playlist panel over the video with search/remove/clear, a preferences dialog with
live video adjustments, subtitle styling and sync, playback history, session
restore, URL/yt-dlp opening, automatic subtitles with Parakeet v3,
and OpenSubtitles search with a language filter.

Hovering or dragging the seek bar shows the frame at that position, decoded
inside the app by a second libmpv instance. Playlist pictures use the same path.
The picture reaches every edge of the window. The header and the controls lie
over it on a shade, without panels, and hide after 2.4 s without mouse, keyboard
or touch input. Speed and subtitles have their own buttons in the bar, and the
arrow at the top left returns to the home page, which shows the last file large.
Next and previous go around the playlist. Menus, panels and hints always open
inside the window, whatever its size, and scroll when they do not fit.

Files and folders can be dropped on the window. Files of five minutes or more
continue where they were left, and the home page lists them with the recent
files. A card offers the next episode while the current one ends. There are
speeds from 0.25× to 2×, chapters, volume with the mouse wheel and fullscreen
with a double click. The media panel of Windows shows the title and picture, and its buttons and the media keys
control playback. Playing keeps the PC awake. The interface is in English and
Spanish, and F1 lists every shortcut.

Ctrl+F searches what is said in a video or in the whole playlist. The language mode
(L) shows two subtitles, translates the word that is clicked and repeats the last line
slower (R). "What did I miss?" (Ctrl+R) sums up a film before going on with it. A button
skips the intro and the credits, found by the music that episodes share (I). Clearer
voices and a night mode (V) raise the dialogue. The playlist shuffles, is reordered by
dragging or with Alt and the arrows, and is saved as M3U. B marks a part that repeats
and can be saved as a clip or a GIF. P leaves a mini window above the others.

The home page groups the episodes of each series by season, remembers the ones that were
seen and offers the next one. A video can be sent to a television of the same network
that supports DLNA (not Chromecast), with Vitral as its remote control. HDR videos are
adapted to common screens, and can use the brightness of an HDR one (Preferences, Video);
this last part has not been tested on such a screen.

Verified: 28/28 generated formats play (10 video containers, 8 audio, 10 image),
plus real APE, DSF/DSD and HEIC files; 18/18 must-have features from the Cine
parity matrix (90.3 overall). DRM-protected services are out of scope.
Still pending: testing the features since 0.2.0 on a real Windows PC (so far under Wine), a real television and an HDR screen, an .msi and code signing. See
`replica/verificacion.md`.

## Packaging

Build the portable folder locally with
`scripts/package-windows.ps1` (which drives `scripts/package-windows.sh`
inside MSYS2), or the one-command `.\scripts\build-windows.ps1`:
`vitral-windows-x64`. Unzip it and double-click `vitral.exe`; nothing needs to
be installed to play. The bundle includes `curl.exe` (model download and
OpenSubtitles).
A per-user installer (Start menu entry, uninstaller and Windows
default-app associations for 77 media extensions) builds from
`installer/vitral.iss` when Inno Setup is present;
`scripts/build-windows.ps1` compiles it automatically to
`dist/Vitral-Setup-x86_64.exe`. An .msi is still pending.

### Publishing a version

Installed copies look for a new version once a day in the releases of this repository.
Change `version` in `Cargo.toml` and `MyAppVersion` in `installer/vitral.iss`, build the
installer and publish it with its name unchanged:

`gh release create v0.3.0 dist/Vitral-Setup-x86_64.exe`

The repository, or the one named in `src/updates.rs`, has to be public: copies carry no
password to read a private one.

Because `vitral.exe` opens no terminal, PowerShell does not wait for it. Pipe the
command line modes (`.\vitral.exe --check-media file.mp4 | Out-String`) to see
their result in order; batch files wait on their own.

## Build

One command, which installs MSYS2 if it is missing, builds, tests and packages:
`.\scripts\build-windows.ps1`

By hand: MSYS2 UCRT64 is the supported toolchain. In its UCRT64 shell, install
the packages listed in `scripts/build-windows.sh` and run
`cargo build --release --workspace`. From PowerShell,
`.\scripts\package-windows.ps1` then builds the portable bundle.

## Tests

```sh
cargo test --locked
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

## Subtitle translation

Subtitles → Translate to … translates the subtitle on screen, or the first one with
text, to the preferred language of Preferences → Subtitles. A video without any is
transcribed first. It works with the tracks inside the video and with subtitle files;
disc subtitles (PGS, VobSub) are pictures and cannot be translated. The result is
written next to the video as `<name>.auto.<language>.srt`. Nothing is uploaded.

It uses the models of Firefox through **fxtranslate** (MPL-2.0), on the processor only:
an episode takes a few seconds. Each pair of languages is downloaded on first use from
Mozilla's server (15 to 50 MB, checked with SHA-256). That server is meant for Firefox;
if a file goes away, `src/translate/models.tsv` has to be updated. Models translate from
or to English, so Japanese to Spanish takes two of them and is less exact.

`vitral --translate-subtitles <media file> [language]` does the same from a terminal.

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
- `fxtranslate` — MPL-2.0, a copy with changes in `vendor/fxtranslate` (see its
  `VITRAL.md`), with gemmology (MIT) and xsimd (BSD 3-Clause). The Firefox translation
  models are MPL-2.0 (Mozilla).
- The FFmpeg libraries in the Windows bundle (used by libmpv) — their license and build flags are written to
  `ffmpeg-LICENSE.txt` and `ffmpeg-buildconf.txt` when the bundle is built. The
  summary is in `licenses/THIRD-PARTY.txt`.
- Parakeet TDT 0.6B v3 weights — CC-BY-4.0 (NVIDIA; the GGUF file is a Q8_0
  conversion by handy-computer, not a retrained model). Same pinned file Hex
  ships by default.
