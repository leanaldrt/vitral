# Vitral: visual redesign (block 2)

Objective: the redesign of the approved proposal, keeping the dark glass and the violet. Branch: `feat/multiplatform-platform-layer`. Delivery: ask-on-risk. Tests: `cargo test --locked --workspace` in MSYS2 UCRT64.

## Specs

- S1. "Inicio: hoy es un ícono gris en una pantalla vacía. Pondría "Seguir viendo", con miniaturas y barra de avance, y los archivos recientes."
- S2. "Reproductor: menos botones a la vista, con velocidad, audio, subtítulos e imagen en un solo panel."
- S3. "También marcas de capítulos en la barra y avisos breves al cambiar volumen o saltar."
- S4. "Música: fondo con los colores de la carátula."
- S5. "Fin del episodio: tarjeta de "Siguiente episodio"."

Assumptions: Vitral opens on the home page, so "Restore the last session" is now off unless the user turns it on; a home button returns there. The card shows in the last 20 seconds of videos of 5 minutes or more, and cancelling it stops at the end of the file. The colours are a gradient and not a blurred cover, to keep the window fast.

## Tasks

- T1. Home (S1). Inline. Done: 116 tests green.
- T2. One options panel (S2). Inline. Done: 116 tests green.
- T3. Chapter marks and jump notes (S3). Inline. Done: 118 tests green.
- T4. Music background (S4). Inline. Done: 122 tests green.
- T5. Next episode card (S5). Inline. Done: 124 tests green.
- T6. Check in the running app; README and `replica/` updated. Inline. Done: 124 tests green.

## Log

- L1 (2026-12-23), user, verbatim: "Arrancá el bloque 2". The block is section 2 of the proposal quoted in S1-S5.
- L2 (2026-12-23), checked in the packaged app with generated videos: home with progress, opening a card, the home button, chapter marks, jump note, the five pages of the panel, music background, card with countdown, "Play Now", "Cancel" (pauses at the end) and going on by itself. Found and fixed there: marks drawn above the bar, a second frame around cards, and `S` opening the panel on the home page. Not checked: removing a card with its button, and small windows. A notice shown during the last seconds overlaps the card.
- L3 (2026-12-23), native review of 20285a1: approved. The user asked "Arreglá los tres" for its follow-ups: the home page shows its open buttons while a lost drive keeps the files waiting, a damaged position cannot break the progress bar, and a test pins that Vitral opens on the home page by default. 126 tests green; checked in the packaged app with an unreachable network path, a zero duration and an empty history.
