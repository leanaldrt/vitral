# Vitral: speed, subtitles and look

Objective: make every part of Vitral respond at once, make subtitles work end to end, and refresh the interface.
Branch: `feat/multiplatform-platform-layer`. Delivery: ask-on-risk, local commits only. Tests: `cargo test --release --locked` in the MSYS2 UCRT64 shell.

## Specs

- **S1 Language decision.** "ponga a considerar si para hacer que sea más rápido migramos a un lenguaje de programación aún más ligero o más rápido". Answer with measurements.
- **S2 Playlist.** "cuando abro la playlist se demora mucho en abrir". It opens at once with any number of files, and thumbnails also load while a video plays.
- **S3 Seek preview.** "la preview de los fotogramas cuando pasas el cursor por arriba de la barra de reproducción". The picture follows the pointer.
- **S4 Interface.** "la interfaz a una interfaz un poco más bonita".
- **S5 Transcription and translation.** "si la traducción y la transcripción se hace correctamente".
- **S6 OpenSubtitles.** "si busca los subtítulos en Open Subtitles bien y los aplica bien".
- **S7 Playback quality.** "la calidad de la reproducción sea la mejor posible", without losing frames.
- **S8 Responsiveness.** "que funcione mucho más rápido de lo que funciona ahora cada uno de los apartados": the interface never waits for libmpv.

## Findings (measured 2026-12-21, Ryzen 7 5700U, integrated GPU, 60 Hz)

| Part | Cause | Before |
|---|---|---|
| Seek preview | One `ffmpeg` process per frame (147 ms only to start), cancelled whenever the pointer moved | 325 ms at 1080p, 324 to 720 ms at 4K |
| Thumbnails | Same process per file, held while a video plays; pictures decoded at full size on the interface thread | 225 ms per file |
| Seeking | The interface thread asks libmpv for properties while libmpv waits for that thread to draw | up to 200 ms per read |
| Playlist | Every row and its thumbnail built before showing, in an animated dialog | grows with the folder |
| OpenSubtitles | Unsorted parameters: the server answers every search with a 301. Error text dropped by `--fail`. Whole file name used as the query | needs an API key, none is set |
| Translation | Does not exist; `replica/PLAN.md` left it out of scope | none |
| Folder scan (Windows) | Unknown extensions open the file to guess a type, and the result is never a MIME type there | wasted reads |

S1: stay on Rust. The time goes to starting processes, waiting and copying, which any language would repeat. Decoding is already C and assembly (FFmpeg) and drawing is already on the GPU.

## Tasks

- [x] T1 (S3, S8) In-process frame decoder, `src/mpv/frames.rs`; seek preview on it. Inline.
- [x] T2 (S8, S7) libmpv reads from observed values, commands without waiting. Inline.
- [x] T3 (S2, S4) Playlist side panel with recycled rows; thumbnails on the decoder. Inline.
- [x] T4 (S6) OpenSubtitles: file hash, clean title, sorted parameters, readable errors, key entry in the dialog. Inline.
- [x] T5a (S5) Transcription checks and cue splitting. Inline.
- [ ] T5b (S5) Translation of subtitles with a local model. Blocked: Vitral has never had this feature, and it cannot be built and tested without downloading a 735 MB model, which needs the user's permission.
- [x] T6 (S4) Interface refresh. Inline.
- [ ] T7 Final measurements, installer, installed app.

## Log

- L1 (2026-12-21, user, verbatim): "Mira, audita el proyecto por completo y ponga a considerar si para hacer que sea más rápido migramos a un lenguaje de programación aún más ligero o más rápido. Quiero que todos los apartados que veas que están lentos, como la playlist, ya que cuando abro la playlist se demora mucho en abrir, la parte de los fotogramas, la preview de los fotogramas cuando pasas el cursor por arriba de la barra de reproducción, la interfaz a una interfaz un poco más bonita. Quiero que audites todo y mejores y corrijas todos los errores que tienes, veas que funciona, si la traducción y la transcripción se hace correctamente, si busca los subtítulos en Open Subtitles bien y los aplica bien. Quiero que hagas un análisis completo de toda la aplicación y generes un plan para hacer que funcione correctamente todo y que funcione mucho más rápido de lo que funciona ahora cada uno de los apartados, y la calidad de la reproducción sea la mejor posible, obviamente."

L2 (2026-12-21) Results on the user's PC (Ryzen 7 5700U, integrated Radeon, 60 Hz), GPU composition on:

- Playlist with 1023 files: opening held the window for 773 ms with GTK's own row building, 40 ms now that rows are built when they come near.
- Preview, keyframe: 1080p60 325 -> 38 ms, 4K60 324 -> 77 ms. Exact frame: 1080p60 404 -> 215-408 ms.
- Playback in a window: 1080p60 60.0 fps and 4K60 60.0 fps with 0 dropped. While the panel opens: 3 and 10 dropped in 5 s. With 10 previews a second: 0 and 25 dropped in 5 s.
- Transcription: 11 min 34 s of speech in 38 s; 168 cues, none over 42 characters a line.
- OpenSubtitles: parameters in the required order now get an answer from the real API (403 with a dummy key, before a 301). Search, redirect, quota error, download and choice by file hash are tested against a local server. Not tested with a real key: the user has none set.
- Language: no migration. The time went to one ffmpeg process per picture, waiting for libmpv and building widgets, none of which depends on the language.
- Tests: 61 passed. Real mouse input was not simulated, because the user was at the PC: panel, preview and subtitles were opened by a temporary build and captured.

L3 (2026-12-22) "Partí los commits": the main commit was too large for the native review, so it is now ten commits, each one compiled and tested. Reviews of 59cb7dc, a41cdc6, 721b42e and 1da16f1 approved and acknowledged; the other commits were medium risk and not reviewed. One correction in a41cdc6: words typed in the OpenSubtitles search are sent as they are, and a year is also tried as part of the title.

L4 (2026-12-22) "Arreglá los avisos": the five open notes of those reviews are fixed.

- The message says "Subtitles saved for <file>" when another file plays by then, and says so when the subtitle could not be turned on. `apply` has a test with a real player.
- A blank saved API key no longer hides `VITRAL_OPENSUBTITLES_API_KEY`.
- Each transcription deletes the temporary WAV files older than one day that killed runs left. Newer ones stay, since another run may use them; files kept with `VITRAL_KEEP_WAV` are named `kept-audio-*`.
- `--generate-subtitles` shows the extraction percentage again.
- Packaging fails without the FFmpeg DLLs, and the smoke runs with only the Windows folders in PATH. With `avcodec` removed the old smoke passed (exit 0) and the new one fails (exit 127). The CI smoke still called the `ffmpeg.exe` that no longer ships; it uses the MSYS2 one now. The CI job itself has not run yet.

Checks: the five new tests failed first; then 65 unit and 2 integration tests passed, 1 ignored.

L5 (2026-12-22) A downloaded MP4 played with late audio, and Explorer showed the app icon instead of a picture for some videos.

- Audio: the MP4 index started the sound at 11.5 s and had a 10 s gap in the picture at 12:24, although both tracks are complete. Matching the burned-in subtitles to the voices by sample count gives the same 0.12 s in every part of the file. `src/mpv/timeline.rs` recognizes tracks that last the same, end together and still drift apart by a second or more, and corrects the index while reading; the file is not changed.
- Thumbnails: the cause was the codec, not the orientation. This Windows makes no thumbnail for the user's AV1 episode or for their WebM. `thumbnailer/` is a thumbnail handler that uses libmpv, registered by the installer for the video extensions. The handler has to be under `.ext\ShellEx`: Windows reads it before `SystemFileAssociations`.
- The software renderer ignores rotation, so `FrameGrabber` turns the picture itself.
- Registry writes made from the Claude app go to a private copy that Explorer does not see: run the installer from a normal terminal.
- Not tested then: uninstalling (see L7).

L6 (2026-12-22) Thumbnails with the Vitral icon for every video and image format, and Vitral as the default app for them.

- Icon: Windows turns the small icon off for images (`SystemFileAssociations\image` has an empty `TypeOverlay`). `TypeOverlay` on `Vitral.Media` turns it on. Explorer always draws it at the bottom right, and only for the types that open with Vitral.
- Pictures: the handler now covers the images that Windows cannot draw, keeps transparency and receives the file extension, because formats such as TGA have no mark in their content.
- Defaults: the installer task `defaults` (off unless chosen) claims the 56 types. Where the user already had an app, only Windows Settings can change it; that was done by hand in Settings for 20 types. Audio was left alone.
- Checked with the installed build in Explorer: 28 of 29 image and raw video samples, plus avi, mkv, mov, mpg, ts, webm and wmv. `.svgz` does not open in the engine. `.heic`, `.heif`, `.pnm` and `.3gp` had no sample.
- Not tested then: uninstalling (see L7).

L7 (2026-12-22) Three review notes on 13a6e17 fixed.

- Installer: it no longer replaces a thumbnail handler of another app, and uninstalling deletes only the values that are still Vitral's. Checked by installing twice and uninstalling a copy of the installer under a separate registry key. Installations made before this change still delete those values without looking.
- Opening MP4 and MOV: the clock is checked on its own thread, so a slow disk does not hold the interface. A file that changed after the check opens as it is.
- Thumbnails: `access-references=no`. Before this, a playlist named like a video made the handler open what it pointed to.

L8 (2026-12-22, user, verbatim) "Mira, olvídate lo del soporte para Mac y para Linux, así que no vamos a necesitar el problema de GitHub billing, ya que eso era únicamente para el soporte a Linux y Mac, pero eso ya no lo vamos a hacer." Then, on removing it: "Sí, limpialo".

- Vitral is Windows only. Removed: the GitHub workflows, the Linux and macOS scripts, the AppImage metadata, MPRIS and the code for other systems.
- `scripts/build-windows.ps1` builds, tests, packages and runs the bundle, which is what the Windows job of the CI did.
