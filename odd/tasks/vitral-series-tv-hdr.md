# Vitral: series, television and HDR

Objective: the three proposals the user approved after the nine features. Branch: `feat/multiplatform-platform-layer-1wzni6`. Delivery: one commit per feature, pushed to the branch; `master` needs the user's word. Version 0.3.0.

User, verbatim: "Si, implementa esas 3 mejoras que propones".

## Tasks

- T1. Library of series. `src/series.rs`, `src/ui/series_shelf.rs`. Done; checked in the running app: shelf at home, dialog by season, marking as seen by hand and at the end of an episode, "next" episode. Pending: adding a folder through the dialog of Windows.
- T2. Watch on a television. `src/cast/`, `src/ui/cast.rs`. Done; checked in the running app against a real DLNA receiver (gmediarender): finding it, playing, seeking, pause, volume, next episode by itself, coming back, a television that turns off. Limits: DLNA only, no Chromecast; each television decides which formats and embedded subtitles it plays; subtitles in their own file go if they were on before sending. Pending: a real television and the firewall of Windows.
- T3. HDR output. `src/platform/hdr.rs`, `src/ui/hdr.rs`. Done; see below. Pending: **an HDR screen**.

## How HDR works

- GTK only presents sRGB on Windows. For an HDR video on a screen with HDR on, libmpv draws by itself (`vo=gpu-next`, Direct3D 11) in a child window over the picture. Everything else goes on as before.
- That window covers GTK, so it is cut to the largest rectangle that the bars, panels and notices leave. The picture does not move or shrink, but a strip of it is lost while they are shown. It hides with a dialog open.
- It is off until the user accepts the notice or turns it on in Preferences, Video. The language mode, the mini window and the television use the common path.
- If libmpv does not start drawing in 6 seconds, it goes back to the common path until the app is opened again.
- `VITRAL_HDR_FORCE=1` uses it on any screen, to test the windows and not the brightness.

## Log

- L1: checked in the Windows build under Wine 10 with `VITRAL_HDR_FORCE=1`: bars, playlist, options, fullscreen, pause, changing between HDR and common files, home, preferences, mini window, language mode, television, turning it on and off while playing, and closing. Wine has no HDR screen: the detection ran, and its answer was only checked for shape.
- L2: while paused, the bars that fade out were painted after the picture and left a black strip. The canvas asks for one more drawing 0.5 s after each change.
- L3: tests: 189 pass on Linux, all but the one that needs `cmd`; 191 under Wine, all but the one that needs the media panel, which Wine lacks.
- L4: on a real Windows 11 PC everything passed (see `replica/verificacion.md`). It showed one error that Wine did not: leaving HDR while paused could leave the picture black. The only frame of a paused video was lost during the change, so it is asked for once more 0.6 s later.
