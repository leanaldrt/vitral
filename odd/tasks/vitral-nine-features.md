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

## Log

- L1: no Windows PC was reachable from this session. The app ran on Linux (GTK 4.22, libadwaita 1.9, libmpv 0.42, Xvfb) with a shim, kept out of the repository, in place of `src/platform`. Every feature was also type checked for `x86_64-pc-windows-gnu`. What only Windows has is pending there.
- L2: libmpv 0.41 has no `sub-lines`; the app needs 0.42 to read subtitle tracks.
