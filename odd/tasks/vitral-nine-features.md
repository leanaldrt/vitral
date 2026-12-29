# Vitral: nine new features

Objective: the nine proposals the user approved, in order. Branch: `feat/multiplatform-platform-layer-1wzni6`. Delivery: one commit per feature, pushed to the branch. Tests: `cargo test --locked --workspace` in MSYS2 UCRT64.

## Specs

User, verbatim: "haz las 9 propuestas en orden".

- S1. Search by what is said: write a phrase and jump to that moment, in one video or the whole folder.
- S2. Language mode: two subtitles at once, click a word to translate it, repeat the last line slower.
- S3. "What did I miss?": when a film is resumed, show its last lines and scenes.
- S4. Skip intro and credits: detect the music that repeats between the episodes of a series.
- S5. Clear voices: dialogue up, explosions down.
- S6. Shuffle, reorder the list by dragging, save lists.
- S7. Repeat a part (A-B) and save it as a clip or GIF.
- S8. Small floating window, always on top.
- S9. Automatic updates.

Everything runs on the PC, without internet, except S9 and the first download of a model.

## Tasks

- T1 (S1). `src/dialogue.rs`, `src/ui/speech_search.rs`. Done; checked in the running app: phrase in the video, whole list, jump to a line of another episode with subtitles inside. The transcription from the dialog was only checked up to its consent dialog.
- T2 (S2). `src/ui/language_mode.rs`, `src/ui/repeat_line.rs`, `src/translate/words.rs`. Done; checked in the running app with the English to Spanish model of Firefox: two lines, word translated, line repeated at 0.75, missing translation generated and paired by itself.
- T3 (S3). `src/ui/recap.rs`. Done; a card replaces the "Continuing at" notice and offers the recap or to start over, also with Ctrl+R. Checked in the running app: card, scenes with their lines, jump to a scene.
- T4 (S4). `src/repeated.rs` (sound codes and comparison), `src/ui/skip.rs`. Done; checked in the running app with three episodes made for it, with the same music at different times and AAC bitrates: the intro ended within half a second, and the credits went on to the next episode. Listening to an episode costs about 1 s of processor, once. Pending: real series, where a voice over the music or a shortened intro may move the edges.
- T5 (S5). `src/voices.rs`. Done: V or the Audio page, Normal, Clearer and Night. Measured with a voice and an explosion: 30 dB apart in 5.1 and 22 dB in stereo, 10 dB with Clearer and 6 dB with Night. Pending: hearing it with real films.
- T6 (S6). `PlaylistState::{set_shuffle, move_item}`, `src/playlist_file.rs`, dragging in `src/ui/playlist_panel.rs`. Done; checked in the running app: a row dragged past two others, shuffle, a list saved and opened again. Fixed on the way: the rows of the list stayed empty while a video played on a slow computer, because they waited for the application to be idle. Pending: dragging on real Windows; Alt with the arrows does the same.
- T7 (S7). `src/clips.rs` (encoding with libmpv itself, nothing new to ship), `src/ui/part_loop.rs`, the marks in `src/ui/chapters.rs`. Done; checked in the running app: a part that repeats, an MP4 and a GIF with the subtitles on screen. Known limit: an HDR video loses its range in the clip without tone mapping. Pending: the encoders of the MSYS2 build (libx264, gif and aac are in its FFmpeg, not run here).
- T8 (S8). `src/ui/mini.rs`, and `keep_above`, `window_place`, `corner_place` and `move_window` in `src/platform/mod.rs`. Done; checked in the running app: size, buttons, dragging, music, and panels that need the full window. Pending, only possible on real Windows: staying above the other windows and going to the corner (their code only passed the type check for Windows).
- T9 (S9). `src/updates.rs`, `src/ui/updater.rs`, `REOPEN` in `installer/vitral.iss`, version 0.2.0. Done; checked in the running app with a local server in place of GitHub and a stand-in installer: notice, download, SHA-256, closing, and the installer started with the right arguments. **It finds nothing until a release is published where anyone can read it: the repository is public since 2026-12-29 at the latest, but has no releases.** The SHA-256 comes from GitHub itself, so it catches a damaged file and not a stolen account; that takes code signing. Pending: the real silent install on Windows.

## Log

- L1: no Windows PC was reachable from this session. The app ran on Linux (GTK 4.22, libadwaita 1.9, libmpv 0.42, Xvfb) with a shim, kept out of the repository, in place of `src/platform`. Every feature was also type checked for `x86_64-pc-windows-gnu`. What only Windows has is pending there.
- L2: libmpv 0.41 has no `sub-lines`; the app needs 0.42 to read subtitle tracks.
- L3: found and fixed on the way: after generating or translating subtitles, the closed progress dialog still counted as open, so space, arrows and every other single key did nothing until a restart. Test `a_closed_dialog_gives_the_keys_back_even_if_something_keeps_it`.
- L4: Mozilla's model server is blocked in this session. Its public bucket has the same files (same sizes), which were used for the tests.
- L5: the Windows build then ran under Wine 10. It showed that GTK ignores `set_default_size` there once a window is open (`gdk_win32_surface` asks for the current size on every layout), so `platform::resize_window` asks Windows; that the drag and drop of GTK did not deliver the row and closed the app under Wine, so the playlist follows the pointer itself; and that a test joined paths with `/`.
