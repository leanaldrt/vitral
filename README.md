<h1 align="center">
  <img src="docs/images/banner.webp" alt="Vitral" width="760">
</h1>

<p align="center">
  <b>Video, music and images in one player for Windows.</b><br>
  No ads, no account, nothing uploaded without asking.
</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a> · <a href="https://github.com/leanaldrt/vitral/releases/latest/download/Vitral-Setup-x86_64.exe">Download</a></p>

<p align="center"><img src="docs/images/en/player.webp" alt="A film playing in Vitral, with the preview of another moment over the seek bar" width="860"></p>

Open any file and the rest of its folder becomes the playlist. Vitral plays practically
every format, remembers where you left off, keeps track of your series, and creates,
searches and translates subtitles on your own PC.

## What it looks like

<table>
<tr><td width="50%"><img src="docs/images/en/home.webp" alt="Home page"></td><td width="50%"><img src="docs/images/en/library.webp" alt="Series on the home page"></td></tr>
<tr><td><b>Home</b><br>Goes on with what you were watching, from the minute you left it.</td><td><b>Series</b><br>Groups the episodes of a folder and tells you which one comes next.</td></tr>
</table>

<table>
<tr><td width="50%"><img src="docs/images/en/series.webp" alt="Episodes of a series"></td><td width="50%"><img src="docs/images/en/playlist.webp" alt="Playlist beside a photo"></td></tr>
<tr><td><b>Seasons and episodes</b><br>See what you have watched, or mark it by hand.</td><td><b>Playlist</b><br>With pictures, search, shuffle and a filter by type: video, audio, images.</td></tr>
</table>

<table>
<tr><td width="50%"><img src="docs/images/en/languages.webp" alt="Two subtitles at once"></td><td width="50%"><img src="docs/images/en/search.webp" alt="Searching the dialogue"></td></tr>
<tr><td><b>Language mode</b><br>Two subtitles at once. Click a word to translate it, press R to hear the line again, slower.</td><td><b>Search what is said</b><br>Type a word and jump to the moment someone says it.</td></tr>
</table>

<table>
<tr><td width="50%"><img src="docs/images/en/music.webp" alt="A song with its cover"></td><td width="50%"><img src="docs/images/en/options.webp" alt="Subtitle options"></td></tr>
<tr><td><b>Music</b><br>The cover sets the colours of the window.</td><td><b>Options</b><br>Audio, subtitles, picture and chapters in one panel.</td></tr>
</table>

<sub>Real captures of Vitral with sample files. The films, series and songs are made up; the photos are credited in <a href="docs/images/CREDITS.md">docs/images/CREDITS.md</a>. Fonts look slightly different on Windows.</sub>

## What it does

**Playback**
- Video, audio and images with one engine (libmpv), including MKV, MP4, HEVC, AV1, FLAC, APE, DSD, HEIC, AVIF and SVG.
- Preview over the seek bar, chapters, speeds from 0.25× to 2×, and a mini window that stays above the others.
- Skips the intro and the credits of a series, which it finds by the music that episodes share.
- Clearer voices and a night mode for dialogue that is hard to hear.
- Repeats a part, and saves it as a clip or a GIF.
- "What did I miss?" sums up a film with its own lines before you go on with it.
- Opens videos, songs and lists of YouTube and many other sites from their address. Nothing else to install: [yt-dlp](https://github.com/yt-dlp/yt-dlp) comes with Vitral and stays up to date by itself.

**Subtitles**
- Creates them from the audio, on your PC. The speech model (about 740 MB) is downloaded the first time.
- Translates them, also on your PC. Each pair of languages is a download of 15 to 50 MB.
- Searches OpenSubtitles with your own free key.

**Windows**
- Default player for 83 file types, if you choose so when installing.
- Media keys, the Windows media panel, and thumbnails in File Explorer.
- Sends a video to a television that supports DLNA (not Chromecast).
- HDR video adapted to common screens, or sent as HDR to a screen that has it.
- In English and Spanish.

## Shortcuts

`F1` shows all of them.

| Key | Action | Key | Action |
|---|---|---|---|
| `Space` | Play / pause | `Ctrl+F` | Search what is said |
| `←` `→` | 5 seconds back / forward | `L` | Language mode |
| `↑` `↓` or wheel | Volume | `R` | Repeat the last line, slower |
| `F` or double click | Fullscreen | `Ctrl+R` | What did I miss? |
| `[` `]` | Slower / faster | `I` | Skip the intro or the credits |
| `S` / `A` | Subtitles / audio tracks | `V` | Clear voices, night mode |
| `Ctrl+P` | Playlist | `B` | Repeat a part, save a clip |
| `Ctrl+O` | Open files | `P` | Mini window |

## Install

For 64-bit Windows; tested on Windows 11.

1. Download [Vitral-Setup-x86_64.exe](https://github.com/leanaldrt/vitral/releases/latest/download/Vitral-Setup-x86_64.exe) (120 MB).
2. Open it. It installs for your user, without administrator rights. It is not signed yet,
   so Windows may show a warning: "More info" → "Run anyway".

Vitral tells you when there is a new [version](https://github.com/leanaldrt/vitral/releases/latest).

Windows does not let any program replace a default player you already chose: change those
types in Settings → Apps → Default apps → Vitral.

## Privacy

Playing, creating subtitles and translating happen on your PC. Vitral connects to the
Internet only to look for a new version once a day (it can be turned off), to download
the models you ask for, to search OpenSubtitles, and to open the addresses you type
(which also looks for a new yt-dlp once a day).
To open YouTube sooner, Vitral keeps the cookies that it gives to a visitor without an
account, in `%LOCALAPPDATA%\vitral\yt-dlp\youtube-cookies.txt`. You can delete that file.

## State

Version 0.4.3. Tested on a real Windows 11 PC: automatic tests, 40 sample files of
different formats, playback, series, mini window, installer. **Not tested yet:** a real
television, an HDR screen, and OpenSubtitles with a real key. Not available: DRM services
such as Netflix, Chromecast. Details in [`replica/verificacion.md`](replica/verificacion.md) (in Spanish).

# For developers

Rust, `gtk4-rs`, `libadwaita`, and the client and render APIs of libmpv.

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

## Package and publish

`scripts/package-windows.ps1` builds the portable folder `vitral-windows-x64`: unzip it
and open `vitral.exe`. `scripts/build-windows.ps1` also compiles the installer from
`installer/vitral.iss` when Inno Setup is present.

Installed copies look for a new version in the releases of this repository. Change
`version` in `Cargo.toml` and `MyAppVersion` in `installer/vitral.iss`, build the
installer and publish it with its name unchanged:

`gh release create v<version> dist/Vitral-Setup-x86_64.exe`

## Command line

```powershell
.\vitral.exe --check-media file.mp4 | Out-String
.\vitral.exe --generate-subtitles file.mp4 | Out-String
.\vitral.exe --translate-subtitles file.mp4 es | Out-String
```

`vitral.exe` opens no terminal, so PowerShell does not wait for it without the pipe.

## Design notes

- The playlist is owned by the application, not by mpv, so the type filter and
  natural ordering are testable and stable. mpv is used as a single-player
  engine; previous/next and end-of-file advance follow the active filter.
- Images are shown through mpv (`image-display-duration=inf`) so they share the
  same pipeline and playlist as video and audio.
- `LC_NUMERIC=C` is pinned at startup because libmpv requires it while GTK wants
  the user locale for everything else.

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
- `yt-dlp` and Deno — separate programs in the Windows bundle; see
  `licenses/THIRD-PARTY.txt`.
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
