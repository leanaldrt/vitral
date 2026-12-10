# Vitral — tareas de la feature

Objetivo: reproductor GTK4/Rust (video + audio + imágenes) con playlist de carpeta
filtrable y subtítulos automáticos Parakeet Ultra.
Branch: `main` (repo nuevo). Entrega: `single-pr` equivalente local; commits por unidad.
Test runner: `cargo test` + `cargo clippy` + pruebas manuales en `replica/verificacion.md`.

## Specs

- **S1** — Video: *“que tambien reproduzca todos los formatos de video posibles”*
  (pedido verbatim L1). Acepta: todo archivo cuyo MIME sea `video/*` o cuya extensión
  esté en la lista de video; reproducible con libmpv/FFmpeg del sistema. Verificación:
  matriz de 10 contenedores.
- **S2** — Audio: *“todos los formatos de audio pasibles”* (L1). Acepta `audio/*`,
  reproduce con libmpv; modo audio con carátula/metadatos. Verificación: matriz de 8.
- **S3** — Imágenes: *“todos los formatos de imagenes posibles”* (L1). Acepta
  `image/*`; muestra con zoom/pan y sin auto-avance por defecto. Verificación:
  matriz de 10 (png, jpg, webp, avif, jxl, tiff, bmp, gif, svg, qoi).
- **S4** — Playlist de carpeta: *“que una vez abierto cualquier elemento dentro de una
  carpeta se puedan visualizar en playlist todos los que se puedan reproducir segun su
  filtro de audio, video e imagen”* (L2). Acepta: al abrir un archivo, se enumeran los
  hermanos reproducibles; toggles Video/Audio/Imágenes reconstruyen la playlist
  conservando el ítem actual.
- **S5** — Marca propia: nada del original visible (nombre, iconos, textos). Vitral.
- **S6** — Stack: *“Sí a Rust”* (L3). Rust + gtk4-rs + libadwaita + libmpv por FFI.
- **S7** — Subtítulos automáticos: *“tambien quiero incluir en el apartado de
  subtituos ofrecer subtitulos automaticos generados por el modelo parakeet v4 Ultra”*
  (L4). Acepta: desde el menú de subtítulos, generar SRT/VTT local con Parakeet Ultra
  (`parakeet.cpp` v0.6.1 + `ultra-q8_0.gguf`), con progreso/cancelación, y cargarlo
  como pista externa.
- **S8** — Paridad con el original en lo imprescindible de `replica/funciones.csv`
  (abrir archivo/carpeta, pistas, subtítulos, capítulos, historial, sesión, MPRIS,
  CLI, preferencias). Sin regresiones de comportamiento.
- **S9** — Barra superior: *“la barra de arriba cuando dejo el video sin usar se
  debería esconder también, igual que la de abajo, al menos que mueve mouse o cosas
  así”* (L18). Acepta: tras 2.4 s sin mouse/teclado/touch sobre un video o imagen
  cargada se ocultan header y barra, y vuelven con actividad. El header queda en la
  pantalla vacía, en audio, con el puntero encima o con un menú abierto.
- **S10** — Reproducción: *“no me está reproduciendo los videos”* (L18). Acepta: el
  video restaurado de la sesión anterior se ve, igual que el abierto a mano.
- **S11** — App de Windows: *“me parece que es un ejecutable determinal, no es la
  aplicación exe original”* (L18). Acepta: `vitral.exe` abre con doble clic, sin
  consola ni `.bat`, con ícono propio; los programas auxiliares no abren ventanas.
- **S12** — Entrega: *“cada vez que hagas una prueba, lánzalo para ello poder
  revisarlo”* (L18).

## Tasks

| ID | Qué | Specs | Ruta | Estado |
|---|---|---|---|---|
| T1 | Scaffold Cargo + ventana mínima gtk4/libadwaita + CSS | S6 | inline | hecho (fac10b6) |
| T2 | FFI libmpv (client + render) + GLArea que reproduce un archivo | S1,S6 | inline | hecho (fac10b6) |
| T3 | Ventana de reproducción: controles, seek, volumen, pistas, fullscreen | S1,S2,S8 | inline | parcial: falta capítulos/opciones/atajos completos |
| T4 | Clasificación de media + FolderPlaylistContext + filtros | S1-S4 | inline | hecho (fac10b6) |
| T5 | Modo audio (carátula/metadatos) y modo imagen (zoom/pan, duración) | S2,S3 | inline | hecho (14d7e36) |
| T6 | Diálogo Playlist (búsqueda, drag & drop, quitar, m3u8) | S4,S8 | inline | parcial: búsqueda, quitar y limpiar hechos; falta drag & drop/m3u8 |
| T7 | Preferencias, historial, sesión | S8 | inline | hecho: settings.json, historial JSONL, sesión |
| T8 | Subtítulos automáticos Parakeet Ultra (pack, extracción, SRT, sub-add) | S7 | inline | hecho, probado con 110M; falta prueba con Ultra real |
| T9 | URL + yt-dlp, MPRIS, CLI/abrir-con | S8 | inline | hecho: URL, MPRIS, CLI; yt-dlp habilitado |
| T10 | Verificación: matriz de formatos, paridad, sweep, recorrido real | S1-S8 | inline | parcial: matriz 28/28, APE/DSF/HEIC, paridad 67.6; falta sweep |
| T11 | Video negro al restaurar la sesión y al abrir desde la ventana vacía | S10 | inline | probado en 2d504bc (`9cdf305`): imagen al restaurar y al abrir a mano |
| T12 | Auto-ocultado del header junto con la barra | S9 | inline | probado en 2d504bc (`3eadbda`): ocultan con puntero fuera, vuelven al mover |
| T13 | App de Windows sin consola ni `.bat`, con ícono | S11 | inline | probado en 2d504bc (`2d504bc`): subsystem ventana, ícono, redirección |

## Log

- **L19** (verificación, 2026-12-09): un verificador independiente encontró tres
  bloqueos sobre `512ebb3`; se corrigieron en una sola tanda.
  - S10: abrir a mano desde la ventana vacía dejaba la imagen negra, porque la
    página de video no estaba realizada y `loadfile` corría sin contexto de
    render. Reproducido en el exe de `512ebb3` con el botón “Open Files”.
    `present()` ahora realiza el área de video (`9cdf305`).
  - S9: las barras no se ocultaban con el puntero junto al borde inferior, porque
    la zona de retención era el revealer, que incluye el margen del panel. Ahora
    es el panel, y los menús de la barra cuentan como abiertos (`3eadbda`).
  - S8: la salida redirigida o por tubería se perdía en `cmd.exe`, porque
    `AttachConsole` reemplazaba los handles. Reproducido contra el exe de
    `512ebb3` (0 bytes). Se guardan y reponen, con `tests/windows_redirect.rs`
    (`2d504bc`).
  - Auto-ocultado medido en `512ebb3`: con el puntero fuera de la ventana no
    quedan header ni barra. Las capturas con barras visibles eran con el puntero
    apoyado en la ventana.
  - Pendientes que no bloquean (revisión nativa): el paquete de Windows no trae
    `ffmpeg`; `ls | head` bajo `pipefail` en `package-windows.sh`; sin consola, los
    errores de arranque no se ven.

- **L18** (usuario, 2026-12-09, verbatim): “La interfaz está medianamente bien, pero
  ¿qué pasa? Que la barra de arriba cuando dejo el video sin usar se debería
  esconder también, igual que la de abajo, al menos que mueve mouse o cosas así. Y
  lo otro es que no me está reproduciendo los videos y me parece que es un
  ejecutable determinal, no es la aplicación exe original. Entonces quiero que
  solucione todo eso y vamos a ver cómo sigue. El proyecto y cada vez que hagas una
  prueba, lánzalo para ello poder revisarlo.”
  Causa del video negro (reproducida con una sesión aislada y un video sintético):
  `restore_session()` cargaba el archivo antes de `present()`, sin contexto de
  render de mpv todavía. El mismo archivo abierto por línea de comandos se veía.

- **L17** (multiplataforma, 2026-12-09): el usuario pidió una sola aplicación para
  Linux, Windows y macOS, sin ramas por sistema. Se agregó `src/platform/`
  (rutas con GLib, `.exe`, locale por libc, cargador GL por SO: EGL en Linux,
  WGL en Windows, OpenGL.framework en macOS). Se quitaron los `HOME`/`XDG` y el
  fallback `"."` de settings/session/history/subs/capturas. Parakeet ahora baja
  el asset correcto por SO (verificado con la API de GitHub: win `.zip`,
  macOS `cpu-x64` y `metal-arm64`, Linux `cpu-x64`/`arm64`) y extrae con `tar -xf`
  (bsdtar en Windows). MPRIS queda detrás de `cfg(unix)`. CI en
  `.github/workflows/ci.yml`: Arch, macOS (brew) y Windows (MSYS2 UCRT64).
  **No compilado ni probado todavía**: esta máquina no tiene toolchain y no se
  instaló por decisión del usuario; la verificación real es el CI. Riesgo
  abierto: que el cargador WGL funcione con el contexto de GTK en Windows, y que
  `parakeet-cli.exe` esté dentro del zip con ese nombre.
- **L16** (UI, 2026-11-28): preview de scrubbing a 160×90; header flotante con
  vidrio sobre el video (`extend-content-to-top-edge`); miniaturas en la playlist
  (ffmpeg en un worker + caché + fallback al icono); abrir una carpeta por CLI
  arma la playlist; controles que siguen apareciendo al mover el mouse en
  fullscreen y botón “restaurar”. Segunda pasada: la sombra cuadrada de los
  popovers era la regla global `.background` pintando el gradiente de ventana
  sobre ellos (ahora solo `window`); espacio pausa/reanuda (controlador de teclas
  en fase de captura con guardas); clic fuera del cartel cierra el diálogo
  (observador en `AdwFloatingSheet` + `AdwDialogHost`, porque la superficie del
  diálogo está encima del video); con imágenes la barra deja solo anterior,
  siguiente y pantalla completa; subtítulos apagados por defecto (`sid=no`),
  se activan a mano, por transcript o por OpenSubtitles. Todo verificado con
  capturas y con clics sintéticos por `/dev/uinput`.

- **L15** (OpenSubtitles en vivo, 2026-11-24): con la API key del usuario, el
  diálogo mostró 25 resultados en español para "long" y 42 para "Inception";
  `win.auto-subtitle` descargó y cargó
  `Inception.2010.1080p.es.opensubtitles.srt` (111.723 bytes). Se agregó `-L` a
  curl porque la API redirige 301. La key queda en
  `~/.config/vitral/settings.json` (texto plano).
- **L14** (captura, 2026-11-24): acción `win.screenshot` y verificación del
  archivo `~/Pictures/Vitral/vitral_0001.jpg`. Páginas de preferencias Video y
  Subtitles verificadas por captura; `present_at` permite abrirlas directo.
- **L13** (video/prefs/subtítulos, 2026-11-24): preferencias con páginas
  Playback/Video/Subtitles; menú de video en vivo (brillo, contraste, gamma,
  saturación, zoom, aspecto, rotación, flips, screenshot); estilo y
  sincronización de subtítulos; OpenSubtitles con filtro de idioma,
  auto-búsqueda y descarga. Paridad 77.8%, 18/18 imprescindibles. OpenSubtitles
  sin prueba en vivo por falta de API key del usuario; parseo cubierto por tests.
- **L12** (UI glass, 2026-11-24): controles en overlay con revealer y
  auto-ocultado a los 2.4 s (sin resetear por `motion` repetido en la misma
  coordenada), vidrio en ventana/header/controles/diálogos, y preview de
  scrubbing ajustado a la imagen (208×117, sin borde de tarjeta). Verificado en
  vivo con `long.mp4` y con la pantalla vacía sobre el navegador.
- **L11** (UI, 2026-11-24): translucidez en CSS, filtro por tipo al abrir un
  ítem (Types sigue habilitando todo y se sincroniza), flechas en fotos para
  navegar (paneo con Ctrl), y preview de scrubbing con `ffmpeg` en hilo,
  debounce y caché. Verificado en vivo con la carpeta demo.
- **L10** (T7/T9, 2026-11-21): historial JSONL con diálogo (abrir/borrar/limpiar),
  sesión restaurada desde `session.json`, abrir URL con diálogo, y MPRIS completo
  verificado por `gdbus` (metadata, duración, posición, PlayPause). Icono propio
  SVG + desktop entry. APE (`sh3.ape`) y DSF DSD64 (94 s) verificados; HEIC real
  abre por el demuxer mov + HEVC. Ultra real probado en español (25 s → 7.3 s en
  CPU) con cues sin solapamiento.

- **L8** (T5/T8, 2026-11-21): modo audio con metadatos y modo imagen con
  zoom/pan; subtítulos Parakeet verificados de punta a punta, por CLI y por UI
  (`speech-video.auto.srt` cargado como `auto.srt`), usando el modelo 110M por el
  mismo contrato de CLI que Ultra. Descarga del pack implementada; los 898 MB de
  Ultra no se descargaron en esta sesión.
- **L9** (T4/T7/T10, 2026-11-21): repeat off/playlist/file, quitar/limpiar
  playlist y `settings.json` persistente (filtros, volumen, repeat). Matriz de
  formatos 28/28 con `--check-media`; paridad honesta 57.4% y 18/18
  imprescindibles en `replica/parecido.md`; evidencia en
  `replica/verificacion.md`.

- **L1** (usuario, verbatim): “https://github.com/diegopvlk/Cine Quiero replicar este
  software pero que tambien reproduzca todos los formatos de video posibles, todos los
  formatos de audio pasibles y todos los formatos de imagenes posibles, y que una vez
  abierto cualquier elemento dentro de una carpeta se puedan visualizar en playlist
  todos los que se puedan reproducir segun su filtro de audio, video e imagen.”
- **L2** (usuario): eligió **Nuevo** proyecto; nombre “Clon de Cine”.
- **L3** (usuario): “Sí a Rust”.
- **L4** (usuario): “Lo apruebo pero tambien quiero incluir en el apartado de
  subtituos ofrecer subtitulos automaticos generados por el modelo parakeet v4 Ultra”.
- **L5** (decisión técnica, evidencia): análisis en `replica/ANALISIS.md`; el original
  es GPL-3.0-or-later, Python/GTK4/libmpv; mpv 0.42 reproduce avif/jxl/webp/tiff y
  filtra carpetas por `directory-filter-types`; `parakeet.cpp` v0.6.1 publica
  `ultra-q8_0.gguf` (898 MB) y CLI con `--json` de timestamps; la extracción WAV
  16 kHz mono con mpv funciona (`--vid=no --ao=pcm`).
- **L6** (decisión de stack): se usa **UI en Rust puro** (sin Blueprint) para no
  depender de `blueprint-compiler` en el build; se conserva gtk4-rs + libadwaita + CSS.
- **L7** (evidencia T1-T4, 2026-11-21): `cargo build` sin warnings; `cargo test`
  4/4 verdes. RED observado en `natural_cmp` (panic `todo!`) y en `step()`
  (índice fuera de rango) antes de corregir. Verificado en Wayland con grim:
  video renderiza, carpeta mixta arma playlist natural (Ep 2, Ep 10, photo 1,
  photo 2, song 1), diálogo de playlist con búsqueda, avance automático por filtro
  con `keep-open=always` (probado por IPC: queda en pos 0, eof-reached, pause).
  Imagen se muestra fija; audio reproduce con área negra (modo audio pendiente).
