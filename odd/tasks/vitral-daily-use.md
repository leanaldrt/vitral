# Vitral daily use

Objective: close the gaps of everyday playback before the redesign. Branch: `feat/multiplatform-platform-layer`. Delivery: ask-on-risk. Tests: `cargo test --locked --workspace` in MSYS2 UCRT64.

## Specs

- S1. "Arrastrar archivos no está hecho: la pantalla de inicio dice "Drop in something to play", pero no hay código que reciba el archivo." Dropping files or folders on the window plays them; a subtitle file goes to the current video.
- S2. "La PC podría suspenderse en plena película: no encontré nada que lo evite." Playing video keeps the screen and the PC awake, playing audio only the PC; paused, ended or showing an image, neither.
- S3. "No retoma donde dejaste: recuerda qué archivo veías, pero no el minuto."
- S4. "Faltan controles habituales: velocidad, capítulos, volumen con la rueda y pantalla completa con doble clic."
- S5. "No se integra con los controles multimedia de Windows: faltan el panel de Windows con título y carátula, y el manejo desde auriculares."
- S6. "La interfaz está solo en inglés: le falta el español. Además, "Keyboard Shortcuts" muestra apenas un aviso con cuatro atajos."

Assumptions: files under 5 minutes always start at the beginning; the last 5% counts as finished; the interface follows the first preferred language of Windows and can be set in Preferences (on this PC the first one is en-US, so Spanish is chosen there).

## Tasks

- T1. Drop and stay awake (S1, S2). Inline. Done: 95 tests green.
- T2. Resume (S3). Inline. Done: 100 tests green.
- T3. Speed, chapters, wheel, double click (S4). Inline. Done: 102 tests green.
- T4. Windows media controls (S5). Inline. Done: 105 tests green.
- T5. Spanish and shortcut list (S6). Inline. Done: 109 tests green.
- T6. Check in the running app; README and `replica/` updated. Inline. Done, except dropping a real file from Explorer (needs the mouse).

## Log

- L1 (2026-12-22), user, verbatim: "Arrancá con el bloque 1". The block is the first section of the proposal quoted in S1-S6.
- L2: libmpv 0.42 can drive the Windows media controls by itself, but the MSYS2 build has `media-controls=no`, so S5 talks to Windows directly.
- L3 (2026-12-23), user, verbatim: "Arreglá las tres". Review of 3598487 approved with notes; three fixed in `src/positions.rs` (failed read, late save, reopening the same file), RED with 4 failing tests, GREEN with 113.
