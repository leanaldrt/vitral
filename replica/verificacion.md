# Verificación — Vitral

> Solo lo observado. Lo que falta está al final, sin maquillaje.
> Fecha: 2026-11-21. Entorno: CachyOS, Wayland (Hyprland), GTK 4.24,
> libadwaita 1.10, libmpv/FFmpeg n9.0.2 (mpv 0.42).

## Build y tests

- [x] `cargo build` — sin errores ni warnings.
- [x] `cargo test` — 9/9 verdes: clasificación por extensión, orden natural,
      filtro y navegación, salto desde ítem oculto, repetir (off/playlist/file),
      borrado de ítems, timestamps SRT, agrupado de cues, wrap de líneas.
- [x] RED observado antes de corregir: `natural_cmp` con `todo!()` (panic) y
      `step()` con índice fuera de rango; luego GREEN.

## Recorrido principal

- [x] Abrir video por CLI y desde “Open Files” — evidencia: ventana renderiza
      video y audio, controles 0:01/0:07, pausa/reanudar (capturas `vitral*.png`
      durante la sesión).
- [x] Abrir audio — página de audio con icono, título y metadatos; sin área de
      video negra (captura `vitral-audio2.png`).
- [x] Abrir imagen — se muestra fija, sin barra de seek, zoom/pan por teclado
      (`+`, `-`, `0`, flechas) (captura `vitral-img2.png`).
- [x] Playlist de carpeta — carpeta mixta con `Ep 2.mp4`, `Ep 10.mp4`,
      `photo 1.png`, `photo 2.webp`, `song 1.flac`: la playlist muestra los 5 en
      orden natural (Ep 2 antes de Ep 10) (captura `vitral5.png`).
- [x] Filtro Video/Audio/Imágenes — switches persistentes; la navegación y el
      avance automático usan solo los tipos activos (tests + prueba de avance).
- [x] Avance al terminar — `keep-open=always` deja el ítem pausado en EOF y la
      app avanza al siguiente visible (`vitral11.png`: Ep 2 → Ep 10).
- [x] Repeat off/playlist/file — botón en controles, estado persistido.
- [x] Quitar ítem y limpiar playlist desde el diálogo (lógica cubierta por test;
      UI conectada).
- [x] Preferencias persistentes — `~/.config/vitral/settings.json` guarda filtros,
      volumen y repeat; se cargan al iniciar.

## Video, preferencias y subtítulos (2026-11-24)

- [x] Preferencias reales (`Ctrl+,`, y accesos directos a Video/Subtitles desde el menú):
      páginas Playback, Video y Subtitles. Capturas: `vitral-prefs.png`,
      `vitral-prefs-video.png`, `vitral-prefs-subs.png`.
      Playback: hwdec, restaurar sesión, auto-búsqueda de subtítulos.
      Video: brillo/contraste/gamma/saturación/zoom, aspecto, rotación, flips.
      Subtitles: fuente, escala, color, fondo, borde, margen, idioma preferido,
      API key de OpenSubtitles y enlace para obtenerla.
- [x] Menú de video en la barra (`Ctrl+Shift+V`): sliders en vivo, rotar,
      flip H/V, aspecto y screenshot (guardado en `~/Pictures/Vitral`).
- [x] Aplicación real de ajustes verificada: con un `settings.json` de prueba
      (brillo 60, contraste 35, saturación 40, zoom 0.2, subtítulo rojo escala 2,
      borde 4, margen 60) el video se ve más brillante/zoom y el subtítulo rojo
      grande con contorno, cargado desde `long.srt` (captura
      `vitral-style-test2.png`). La página Subtitles muestra fuente, escala,
      color, fondo, borde, margen, idioma y API key (captura
      `vitral-prefs-subs.png`).
- [x] Sincronización de subtítulos: botones −0.1s / +0.1s en el menú de
      subtítulos y atajos `z` / `Z`.
- [x] Captura de pantalla verificada: acción `win.screenshot` (Ctrl+Shift+P)
      escribió `~/Pictures/Vitral/vitral_0001.jpg` (38 KB).
- [x] OpenSubtitles: diálogo con filtro de idioma, consulta precargada con el
      título del elemento, búsqueda automática al abrir, resultados con
      release/idioma/descargas y descarga a `.opensubtitles.srt` + `sub-add`.
      Sin API key muestra el mensaje para configurarla (captura
      `vitral-opensubs.png`).
- [x] OpenSubtitles **en vivo** con la API key configurada:
      búsqueda "Inception" en español devolvió 42 resultados; el diálogo con
      "long" mostró **25 resultados** con idioma, descargas, release y botón
      Download (captura `vitral-os-results.png`).
- [x] Descarga automática: la acción `win.auto-subtitle` (Ctrl+Shift+A) buscó
      el mejor resultado para `Inception.2010.1080p.mp4`, descargó
      `Inception.2010.1080p.es.opensubtitles.srt` (111.723 bytes, SubRip UTF-8)
      y lo cargó con `sub-add` (captura `vitral-live-sub.png`, pista
      `es.opensubtitles.srt` seleccionada).
- [x] Parseo cubierto por tests (`parses_search_results`,
      `parses_download_links`). La API key queda en
      `~/.config/vitral/settings.json` en texto plano.
- [x] `cargo test`: 15/15. `cargo build` sin warnings.

## Historial, sesión, URL y MPRIS

- [x] Historial: `~/.config/vitral/history.jsonl` registra título, ruta, duración
      y hora; el diálogo (Ctrl+H) agrupa por día, permite abrir y borrar entradas
      y limpiar todo. Verificado con dos entradas reales.
- [x] Sesión: al cerrar se guarda `session.json` con rutas e índice; al abrir sin
      argumentos se restaura la playlist y el ítem actual. Verificado con la
      carpeta mixta de 5 ítems.
- [x] Abrir URL: diálogo Ctrl+U; un MP4 por HTTP abrió y reportó
      `format=mov,mp4,...` con `--check-media`. yt-dlp está instalado y habilitado
      en libmpv para sitios soportados (no se probó YouTube en esta sesión).
- [x] MPRIS: servicio `org.mpris.MediaPlayer2.vitral` con PlaybackStatus,
      Metadata (título, duración, artista/álbum), Position, Volume y controles
      PlayPause/Next/Previous/Stop/Seek/SetPosition/SetVolume. Verificado con
      `gdbus`: duración 7.435 s, posición 7.435 s, PlayPause cambia a Paused.

## UI: translucidez, filtros por tipo y preview de scrubbing

- [x] UI translúcida: ventana, header, controles y diálogos con alfa en CSS;
      el video se ve a través del diálogo de playlist (captura de la sesión).
- [x] Filtro por defecto al abrir un ítem: video → solo Video, audio → solo
      Audio, imagen → solo Imágenes. Verificado: abrir `Ep 2.mp4` deja en la
      playlist solo los dos videos; abrir `photo 1.png` deja las dos fotos.
      Los switches de **Types** siguen permitiendo habilitar los tres y se
      sincronizan con el estado real (test `opening_a_kind_selects_only_that_kind`).
- [x] En vista de fotos, ←/→ pasan a la foto anterior/siguiente; el paneo pasó
      a Ctrl+flechas. Verificado: `photo 1.png` → → → `photo 2.png`.
- [x] Preview al pasar el cursor por la barra: popover con fotograma y tiempo.
      Extracción con `ffmpeg -ss` en un hilo, caché en memoria (180 frames),
      debounce de 110 ms. Tarjeta ajustada a la imagen (208×117), sin bordes
      extra: solo el frame con el tiempo en una píldora translúcida.
- [x] Controles flotantes sobre el video (overlay) con efecto vidrio (gradiente +
      borde claro + sombra). En la pantalla vacía se ve el escritorio a través
      de la ventana (captura `vitral-empty-glass2.png`).
- [x] Auto-ocultado: la barra desaparece 2.4 s después de que el cursor queda
      quieto y reaparece al moverse. Se mantiene visible mientras el cursor está
      sobre los controles (para no cortar el preview). Verificado con `long.mp4`:
      oculta a los 2.45 s, reaparece al mover.
- Nota: algunos compositores/engines emiten `motion` repetido en la misma
  coordenada; se ignora si (x,y) no cambió, si no la barra nunca se ocultaba.

## Matriz de formatos (28 archivos)

`./replica/scripts/format-matrix.sh /tmp/vitral-format-matrix` genera los archivos
con FFmpeg y los verifica con `vitral --check-media`.

- [x] Video 10/10: mp4, mkv, webm, avi, mov, ts, ogv, m4v, flv, mpg.
- [x] Audio 8/8: flac, opus, mp3, m4a (AAC), wav, ogg (Vorbis), wma, ac3.
- [x] Imagen 10/10: png, jpg, webp, avif, jxl, tiff, bmp, gif, svg, qoi.
- Reporte completo: `/tmp/vitral-format-matrix/report.txt` (exit 0).
- Cobertura real = la del build de FFmpeg que embebe libmpv. En este equipo:
  378 demuxers, 305 decoders de video, 226 de audio.

### No probado / límites conocidos

- **APE**: verificado con `sh3.ape` (Monkey's Audio, 15.67 s) → OK.
- **DSF/DSD**: verificado con un DSF DSD64 real de 94.43 s (2.8 MHz, estéreo)
  → OK (`format=dsf`, audio DSD LSB planar).
- **HEIC/HEIF**: verificado con un `.heic` real (HEVC en contenedor mov) → OK,
  se muestra en el área de imagen. La conclusión anterior de “sin demuxer” era
  incorrecta: el demuxer `mov` acepta HEIF y el decoder HEVC lo resuelve.
- **DRM** (Netflix y similares): **no es resoluble con libmpv/FFmpeg**. No hay
  soporte de Widevine/PlayReady; no se va a implementar. El reproductor queda
  para contenido sin DRM.
- **HDR/tonemapping**: depende de GPU/compilación; no verificado.
- hwdec: aparece “Failed to open VDPAU backend libvdpau_nvidia.so” y cae a
  software; funciona, pero no se verificó aceleración por hardware.

## Subtítulos automáticos (Parakeet)

- [x] Calidad con el modelo real: `ultra-q8_0.gguf` (898 MB) transcribió un
      artículo hablado en español de 25 s en 7.3 s (CPU, ~3.4× tiempo real) con
      texto correcto: “Blitz en Wikipedia, la enciclopedia libre… El Blitz fue el
      bombardeo sostenido del Reino Unido por la Alemania nazi…”. El modelo 110M
      usado antes era solo para validar la cañería; es inglés y no representa la
      calidad final.
- [x] Cues sin solapamiento: se recorta el fin de cada cue contra el inicio del
      siguiente; test `cues_never_overlap`.

- [x] CLI headless: `vitral --generate-subtitles speech.wav` extrae 16 kHz mono
      con libmpv, transcribe y escribe `speech.auto.srt` (2 cues correctos).
- [x] UI: en `speech-video.mp4`, “Generate Subtitles (Parakeet Ultra)” generó
      `speech-video.auto.srt`, lo cargó con `sub-add` y quedó seleccionado
      (captura `vitral-track.png`, toast “Subtitles generated”).
- [x] Extracción sin ffmpeg externo: instancia libmpv headless `ao=pcm`,
      `audio-samplerate=16000`, `audio-channels=mono`, `untimed`.
- [x] Descarga del pack implementada (curl + tar + modelo GGUF) con progreso y
      cancelación; **no se descargaron los 898 MB de Ultra en esta sesión**.
      La prueba end-to-end usó `tdt_ctc-110m-q8_0.gguf` (178 MB) por el mismo
      contrato de CLI (`--json`, timestamps por palabra). Falta la prueba con el
      peso Ultra real.

## Cambios de UI (2026-11-28)

- [x] Preview de scrubbing reducido a la mitad: 160×90 (antes 320×180) y el
      fotograma se extrae a 160 px de ancho. Verificado con captura: la tarjeta
      aparece sobre la barra con el tiempo en una píldora.
- [x] Barra superior con el mismo vidrio que los controles inferiores: el header
      flota sobre el video (`extend-content-to-top-edge`), con margen, radio 18,
      borde y brillo interno. Verificado con captura: el video se ve a través.
- [x] Popovers sin la caja/sombra cuadrada externa. Causa raíz: la regla global
      `window, .background` del CSS pintaba el gradiente de la ventana también
      sobre los popovers (GTK les pone la clase `.background`) y los sheets de
      diálogo. Ahora el fondo de ventana es solo `window` y los popovers quedan
      transparentes; la tarjeta redondeada la aporta `popover > contents`.
      Verificado con el menú principal y el popover de subtítulos: sin rectángulo
      alrededor.
- [x] Pantalla completa: los controles ya no se desmontan; al mover el mouse
      reaparece la barra y el botón de la esquina cambia a “restaurar” (verificado
      con captura en fullscreen).
- [x] Miniaturas reales en la playlist: fotograma del video, carátula embebida del
      audio y la imagen misma; un solo worker de ffmpeg para no lanzar un proceso
      por fila, caché en memoria y fallback al icono. Verificado con capturas de
      videos e imágenes.
- [x] Abrir una carpeta por CLI ahora arma la playlist con su contenido (antes
      quedaba la carpeta como único ítem). Verificado con `~/Downloads`.
- [x] Espacio pausa/reanuda. Antes el widget con foco se comía la tecla: el
      controlador de teclado de la ventana pasó a fase de captura, con guardas
      para no robar la tecla mientras se escribe en un campo o hay un diálogo
      abierto. Verificado por MPRIS: `Playing → Paused → Playing`.
- [x] Click fuera del cartel lo cierra. Los diálogos flotantes se dibujan en una
      superficie propia sobre el video, así que el observador se instala en el
      `AdwFloatingSheet` de cada diálogo (y en el `AdwDialogHost` para los clics
      sobre header/controles). Un clic sobre el área oscurecida equivale a la X;
      un clic dentro de la tarjeta no cierra. Verificado con Playlist y
      Preferencias: abrir → clic afuera → cerrado; clic en un switch → sigue
      abierto y el switch responde.
- [x] Con una imagen en pantalla la barra muestra solo anterior/siguiente y
      pantalla completa: audio, subtítulos, play/pausa, volumen, ajustes de video
      y repetir se ocultan. Verificado con captura de `el-hueson-hero.jpg`.
- [x] Subtítulos inactivos por defecto aunque el archivo tenga pistas embebidas
      (`sid=no` como opción de libmpv). Se activan a mano desde el menú de
      subtítulos, con el transcript generado o con OpenSubtitles. Verificado:
      con el video que antes mostraba subtítulos, el menú abre con
      “No subtitles” marcado.
- `cargo build` sin warnings; `cargo test` 15/15.

## Paridad con el original

- `python3 replica/scripts/parity.py replica/funciones.csv --markdown`
  → **57.4 / 100**, **18/18 imprescindibles** hechas.
- Ver `replica/parecido.md` para el detalle por zona y lo que falta.

## Marca

- [x] Icono propio `data/icons/hicolor/scalable/apps/io.github.vitral.Vitral.svg`
      y `data/io.github.vitral.Vitral.desktop`; registrado en el IconTheme y usado
      por la ventana y el diálogo About. Sin assets del original.
- [ ] `sweep` de marca sobre capturas — pendiente de la etapa de empaquetado.
- Licencia GPL-3.0-or-later incluida; crédito al original en README.

## Pendiente / incógnitas

- Drag & drop dentro de la playlist y agregar carpeta sin reemplazar.
- Capítulos, velocidad, ajustes de video, capturas y miniaturas.
- Empaquetado: AppImage para Linux (verificable acá) y CI nativo para macOS
  (.app/.dmg) y Windows (.zip/.msi). No se puede compilar GTK/libadwaita/libmpv
  para esas plataformas desde este Linux; requiere runners nativos y firma.
- Prueba de Ultra con GPU (CUDA/Vulkan) — no disponible en este equipo.
- El preview de scrubbing usa el binario `ffmpeg`; si falta, la barra sigue
  funcionando pero sin miniatura. Para AppImage hay que empaquetarlo.
- yt-dlp contra YouTube (depende de cambios del sitio).
