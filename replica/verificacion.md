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
  → **77.8 / 100**, **18/18 imprescindibles** hechas (recalculado 2026-12-11 con `python replica/scripts/parity.py replica/funciones.csv --markdown`).
- Ver `replica/parecido.md` para el detalle por zona y lo que falta.

## Marca

- [x] Icono propio `data/icons/hicolor/scalable/apps/io.github.vitral.Vitral.svg`
      y `data/io.github.vitral.Vitral.desktop`; registrado en el IconTheme y usado
      por la ventana y el diálogo About. Sin assets del original.
- [x] `sweep.py . --avoid "Cine"` corrido el 2026-12-12: 7 coincidencias, todas documentación/atribución (README: crédito GPL al autor de Cine y "Cine parity matrix"; documentos de planificación en `odd/`). **Cero** en `src/`, `data/` y textos de la app empaquetada. Las capturas del clon como superficie visual siguen sin hacerse (Fase 5).
- Licencia GPL-3.0-or-later incluida; crédito al original en README.

## CI tri-OS y paquetes nativos (2026-12-11)

- Build y tests con `--locked` verdes en Linux (Arch), macOS y Windows (MSYS2 UCRT64): runs 48767177764, 48877507864 y, para Linux/macOS con smoke, 48883460029 y 48894475484. Total de tests en el run 48838718201: 34 passed / 1 failed; el fallo era un test nuevo mal armado (archivo no creado), corregido en `499d7a5` y verde desde el run siguiente.
- Artefactos por push (run 48877507864): `vitral-windows-x64` (104,5 MB, con ffmpeg.exe y curl.exe), `vitral-linux-x86_64-appimage` (107,5 MB) y `vitral-macos` (38,3 MB, el `.app` zippeado con sus dylibs adentro).
- Smoke dentro del paquete: el AppImage y la `.app` ejecutan `--check-media` en sus runners de CI (verdes en 48883460029 y 48894475484); en la `.app` se aserta además que no queden referencias a Homebrew en binarios ni dylibs. El bundle de Windows se probó vía el script bash de MSYS2 (verde en 48877507864); la vía PowerShell (`scripts/package-windows.ps1`, hoy el paso de CI) falló dos veces eligiendo la raíz MSYS2 de stock en vez de la de `setup-msys2`, y quedó corregida pasando el output oficial `msys2-location` (`c4d7ec7`). Esa corrección no pudo verificarse en CI: los runs 48897573503 y su rerun no arrancaron ningún job por límite de facturación de la cuenta de GitHub Actions ("The job was not started because recent account payments have failed"). Pendiente: rerun al restablecer el billing.
- Modelo de subtítulos vigente: Parakeet TDT 0.6B v3 oficial (el default de Hex), fijado por SHA-256 en `src/subs/mod.rs`; reemplaza al Ultra de las secciones históricas de este documento. Detalle: `odd/tasks/vitral-native-error-resolution.md`.
- Recorrido principal en local: verificado históricamente en Linux (matriz de 28 formatos, secciones anteriores). En esta oleada, la evidencia nueva es de CI (build/test/smoke en runners limpios); el smoke en una Mac y un Windows físicos sin toolchain del proyecto sigue pendiente.

## Velocidad e interfaz (2026-12-21)

- 61 tests verdes en Windows. Abrir la playlist con 1023 archivos: 773 → 40 ms. Preview por keyframe: 325 → 38 ms (1080p60), 324 → 77 ms (4K60). Reproducción en ventana: 60 fps sin cuadros perdidos en 1080p60 y 4K60.
- Transcripción: 11 min 34 s de voz en 38 s. Detalle y límites: `odd/tasks/vitral-speed-and-subtitles.md`.

## Solo Windows (2026-12-22)

- Se retiró el soporte para Linux y macOS por decisión del usuario; lo que las secciones anteriores dicen de esos sistemas y del CI es historial. Tests en Windows: 92 verdes.

## Uso diario (2026-12-22)

- Paridad: 83,3 / 100. Tests en Windows: 113 verdes. Lo siguiente se probó en la app empaquetada:
  - Retoma en el minuto guardado, con aviso y "Desde el principio".
  - Panel multimedia de Windows: título, miniatura y estado; pausa, reproducir, siguiente y anterior llegan a la app.
  - Rueda (volumen), doble clic (pantalla completa), velocidad, capítulos y lista de atajos con F1.
  - Suspensión: bloqueada solo mientras reproduce; libre en pausa y al cerrar.
  - Interfaz en español elegida en Preferencias.
- Sin probar: soltar un archivo real desde el Explorador y los botones de unos auriculares.

## Rediseño visual (2026-12-23)

- Tests en Windows: 126 verdes. Probado en la app empaquetada, con videos generados:
  - Inicio con "Seguir viendo" y "Recientes"; abrir desde una tarjeta y volver con el botón Inicio.
  - Panel único con Reproducción, Audio, Subtítulos, Imagen y Capítulos.
  - Marcas de capítulos en la barra y aviso al saltar.
  - Fondo de la página de música con los colores de la carátula.
  - "Siguiente episodio": cuenta regresiva, "Ver ahora", "Cancelar" (queda en pausa al final) y paso automático.
- "Restaurar la última sesión" viene apagado: la app abre en Inicio salvo que se active en Preferencias.
- Sin probar: quitar una tarjeta con su botón y ventanas chicas. Un aviso durante los últimos segundos tapa parte de la tarjeta.

## Diseño minimalista (2026-12-23)

- Reemplaza el estilo de vidrio: imagen de borde a borde, blanco y negro con un acento coral, controles en una sola fila.
- Velocidad y subtítulos tienen botón propio en la barra; el filtro de tipos está dentro de la lista.
- Inicio muestra el último archivo en grande, con "Continuar" o "Reproducir".
- "Siguiente" y "anterior" dan la vuelta a la lista y avisan si no hay nada más.
- El aviso ya no tapa la tarjeta "Siguiente episodio". Probado también en una ventana de 560×420.

## Paneles dentro de la ventana y clics con la barra escondida (2026-12-23)

- Con la barra escondida, el primer clic sobre un botón se perdía: 0 de 5 antes, 5 de 5 ahora. La barra ya no se desliza, solo se vuelve transparente.
- Opciones, menú principal, tipos, volumen y ayudas ya no son ventanas aparte (`src/ui/popups.rs`). Con 458×430, 560×430, 980×640 y 1500×900 el proceso tiene una sola ventana.
- Achicar o agrandar la ventana con un panel abierto lo vuelve a ubicar.
- Las listas de Preferencias se abren dentro del diálogo.
- Siguen aparte: los diálogos de Windows para elegir archivos y el menú del clic derecho en los campos de texto.

## Revisión antes de publicar en `master` (2026-12-24)

- `vendor/fxtranslate` comparado con fxtranslate 0.5.1 de crates.io (SHA-256 igual al del índice): solo difieren los archivos que lista su `VITRAL.md`.
- Sus 144 tests pasan con el núcleo AVX2 y con el SSSE3 (en Linux). El objeto SSSE3 no contiene instrucciones AVX y no comparte funciones con el otro.
- `cargo audit`: ruzstd 0.7.3 tenía RUSTSEC-2026-0344 (agotar la memoria con un archivo chico). No era explotable en Vitral, porque el SHA-256 del modelo se comprueba antes de descomprimir. Actualizado a 0.9.1; sin avisos ahora.
- Revisados `c0a943f` (Inicio) y `2802519` (español), sin hallazgos.
- `cargo check --workspace --tests` para Windows: sin errores ni avisos.
- Pendiente: compilar el instalador en Windows con ruzstd 0.9.1 y repetir ahí los tests y una traducción que descargue un modelo.

## Las nueve propuestas (2026-12-25)

- Hechas: buscar por lo que se dice, modo idiomas, "¿Qué me perdí?", saltar intro y créditos, voces claras, orden aleatorio con reordenar y guardar listas, repetir un tramo y guardarlo como clip o GIF, ventana mini y actualizaciones. Detalle: `odd/tasks/vitral-nine-features.md`.
- Paridad: 89,8 / 100. Tests: 169 verdes en Linux con un sustituto de las llamadas a Windows; `cargo check` para Windows sin errores ni avisos. El único test que falla ahí necesita `cmd` de Windows.
- Cada función se usó en la app en marcha (Linux, pantalla virtual, sin sonido).
- Corregido de paso: tras generar o traducir subtítulos, las teclas dejaban de responder hasta reiniciar; y las filas de la lista quedaban vacías mientras corría un video en una PC lenta.
- **La versión de Windows, probada con Wine 10** (compilada con clang contra los paquetes de MSYS2, sin Vulkan y en modo debug): 171 tests verdes de 172. El que falla usa el panel multimedia, que Wine no tiene. En la app se usaron la búsqueda, el modo idiomas, "¿Qué me perdí?", el cambio de voces, clip y GIF, arrastrar filas (también en una lista de 30), el diálogo de guardar lista, la ventana mini y la actualización completa con el instalador real de Inno Setup, contra un servidor local.
- Errores que aparecieron ahí, corregidos: la ventana mini no se achicaba; soltar una fila no la movía; con la barra escondida se perdía el primer clic en "Guardar clip"; y un test con barras de Linux habría cortado `scripts/build-windows.ps1`.
- **Sin probar:** un Windows de verdad, `scripts/build-windows.ps1` completo, el botón de saltar la intro en la versión de Windows (solo sus tests), que la ventana mini quede por encima de otras apps, soltar archivos desde el Explorador, y todo lo que se oye. Sin placa de sonido, un clip se guarda sin audio.
- **Las actualizaciones no encuentran nada todavía:** resuelto el 2026-12-29: el repositorio es público y la 0.3.0 está publicada. Falta ver una actualización real, que recién será posible con la próxima versión.

## Series, tele y HDR (2026-12-25)

- Hechas: biblioteca de series, enviar a la tele por DLNA y salida HDR. Versión 0.3.0. Detalle: `odd/tasks/vitral-series-tv-hdr.md`.
- Paridad: 90,3 / 100. Tests: 189 verdes en Linux (falla solo el que necesita `cmd` de Windows) y 191 con Wine (falla solo el del panel multimedia, que Wine no tiene). `cargo check` para Windows sin errores ni avisos.
- Series: usada en la app en marcha: sección en Inicio, temporadas, marcar visto a mano y al terminar, episodio que sigue.
- Tele: usada contra un receptor DLNA real por programa (gmediarender): encontrar, reproducir, saltar, pausar, siguiente episodio, volver a la PC y tele apagada.
- HDR: en la versión de Windows con Wine se probó todo menos lo que se ve en una pantalla HDR: barras, paneles, pantalla completa, pausa, cambio entre archivos, Inicio, diálogos, ventana mini, modo idiomas, tele, activar y desactivar en marcha, y cerrar.
- Corregido de paso: en pausa, la barra que se escondía dejaba una franja negra sobre el video HDR.
- **Sin probar:** una pantalla HDR (brillo, colores y detección), una tele de verdad, el permiso del firewall de Windows, elegir la carpeta de series con el diálogo de Windows y todo lo que se oye.
- **Windows 11 real (2026-12-26)**, compilada, empaquetada e instalada ahí sobre la 0.1.0, con la configuración y el historial intactos: 192 + 3 + 20 tests verdes, 40 de 40 formatos con `--check-media`, y en la app instalada pausa, saltos, pantalla completa, ventana mini, música, imágenes, Inicio con series y cierre (el proceso termina en menos de 0,4 s). La ventana aparece en unos 2 s.
- Consumo con 1080p a 60 cuadros: 1,6 núcleos de 16, igual que la 0.1.0.
- HDR en esa PC, forzado con `VITRAL_HDR_FORCE=1`: funciona con su placa. Corregido: al salir de HDR en pausa la imagen quedaba negra 3 de cada 8 veces; ahora 0 de 16.
- El instalador ya puede dejar a Vitral como predeterminado también para la música (83 tipos). Windows no deja que un programa reemplace lo que el usuario eligió: en esa PC 72 tipos quedaron con Vitral y 11 de música se eligen en Configuración.
- Límite conocido: con HDR activado, las barras y los paneles tapan una franja del video mientras se ven, en lugar de quedar transparentes encima.

## README y capturas (2026-12-29)

- README rehecho en inglés y español, con logo, capturas reales en los dos idiomas y créditos de las fotos (`docs/images/CREDITS.md`).
- Capturas: la app 0.3.0 en marcha en Linux (pantalla virtual, doble resolución), con archivos de muestra. En Windows cambia la letra.
- Tests repetidos con el último código: 191 verdes en Linux; falla solo el que necesita `cmd` de Windows.
- Publicada la versión 0.3.0 con el instalador probado en la PC real (SHA-256 `ca3d832a…50d930`). Sus programas contienen rutas de compilación con el usuario de Windows; conviene quitarlas en la próxima.
- Visto de paso: sin ninguna salida de sonido, una canción con tapa se da por terminada y pasa a la siguiente.

## Videos de sitios sin instalar nada (2026-12-31)

- yt-dlp 2026.12.12 y Deno 2.9.10 vienen en el paquete, fijados por SHA-256. yt-dlp se renueva una vez por día, solo si se abren direcciones, y también en el momento si un sitio deja de abrir. Detalle: `odd/tasks/vitral-sites.md`.
- Inicio tiene "Abrir URL" junto a "Abrir archivos" y "Abrir carpeta".
- Usado en la app en marcha en Linux, con un yt-dlp simulado: video, canción, lista de tres, video privado, sitio que se arregla al actualizar, falta de yt-dlp. Ahí se corrigió: el cursor no estaba en el campo del diálogo; el motivo del error se perdía a veces; el título quedaba en la dirección; y el aviso de un error seguía sobre el video siguiente.
- Tests en Linux: 196 verdes; falla solo el que necesita `cmd` de Windows. En la PC con Windows 11: 199 + 3 + 20 verdes, paquete e instalador armados.
- Deno en lugar de QuickJS: resolver un video de YouTube tarda 3,3 s contra 13,4 s, medido en Linux. Suma unos 32 MB al instalador.
- Los programas ya no contienen la carpeta del usuario que compila.
- Corregido de paso: leer los subtítulos de un video sin sonido fallaba a veces si terminaba justo al agregarlos.
- **En la PC real (2027-01-01)**, instalada sobre la 0.3.0 con la configuración intacta: 199 + 3 + 20 tests verdes. En la app instalada se reprodujeron un video y una lista de YouTube, con sus títulos.
- Espera hasta que arranca el video: más de 18 s la primera vez después de instalar y unos 12 s las siguientes, con el arranque de Vitral incluido. De eso, unos 4 s son solo el arranque de `yt-dlp.exe`.
- Corregido ahí: `vitral https://…` no abría la dirección.
- Instalador probado: SHA-256 `40a27f20…0a8482a0`, 120 MB. Publicado como versión 0.4.0.
- **Sin probar:** una actualización de yt-dlp con una versión más nueva de verdad (todavía no hay) y sitios que no sean YouTube.

## Enlaces más rápidos (0.4.1, 2027-01-01)

Medido en la PC real con la app compilada ahí, del Enter a la primera imagen (registro de libmpv, `VITRAL_LOG`):

| Caso | Antes (0.4.0) | Ahora |
|---|---|---|
| Enlace copiado y abierto con Ctrl+U | sin medir aparte | 0,5–0,7 s; 1,4 s el primero |
| Enlace tecleado | unos 8 s calculados (arranque de yt-dlp, acertijo de YouTube y apertura) | 1,7–1,8 s |
| Transmisión en vivo de YouTube | sin medir | unos 3,5 s, con el pedido adelantado |

- yt-dlp queda abierto dentro de Vitral (`src/sites/service.rs`, `src/sites/plugin.py`); libmpv le pregunta a través de `vitral-ask.exe`.
- El primer video tarda unos 0,8 s más porque Windows despierta la salida de sonido.
- Se quitaron esperas de 0,2 s en las que la ventana y libmpv se trababan entre sí (`sid` y la respuesta de yt-dlp se leían de forma directa).
- Para direcciones se decodifica con DXVA2: en esta placa AMD arranca 0,3 s antes, con el mismo formato de imagen. Sin probar en NVIDIA e Intel; si falla, libmpv sigue con el modo de siempre.
- YouTube rechaza (403) el pedido de 10 MB de libmpv a algunos visitantes: pasó con una lista entera, que saltaba de video en video. Ahora el servicio lo comprueba antes de contestar y prueba con otro visitante. Con ese arreglo, 10 visitantes nuevos dieron videos válidos (3 rechazos resueltos; en esos casos el primer video tardó 2,7 y 4,1 s).
- Telefe (mdstrm): el servidor entrega la lista pero responde 403 a cada parte del video, también pidiéndolo como un navegador que viene de mitelefe.com. No se sabe por qué. Vitral ahora lo avisa a los 20 s en vez de quedarse en "Abriendo".
- El vivo oficial de Telefe en YouTube (`https://www.youtube.com/@telefe/live`) sí se ve en la 0.4.1 instalada. libmpv lo abre a 15 s del vivo y deja retroceder una hora.
- Versión final (`95f8aae`) instalada en la PC real el 2027-01-01: 200 + 3 + 1 + 20 tests verdes. Una lista de YouTube se reprodujo sin saltos, pero tardó 12 s en mostrar imagen; el video siguiente, 0,7 s. El aviso de Telefe se vio en pantalla.
- La demora de la lista no se registró por dentro; lo más probable son varios rechazos seguidos. En 12 visitantes nuevos, 10 pasaron sin rechazo, uno tuvo 1 y otro 3 (1,2 s cada uno). Una vez aceptado, el visitante sirve hasta cerrar Vitral.
- Instalador probado: SHA-256 `ae5307ee…038edd6f`, 120 MB. Publicado como versión 0.4.1.

### Visitante guardado (0.4.2, 2027-01-01)

- Aprobado por el usuario: el servicio guarda las cookies de YouTube del último visitante aceptado (`youtube-cookies.txt`, sin cuenta) y arranca con ellas. Si el archivo está dañado, se ignora y se rehace.
- En la PC real, 4 visitantes con 6 arranques cada uno: 1 rechazo en los 4 primeros arranques y ninguno en los 20 con el visitante guardado (1,0 a 1,7 s por consulta).
- 0.4.2 (`dacc475`) instalada en la PC real: 200 + 3 + 1 + 20 tests verdes. La misma lista, en tres aperturas seguidas de Vitral: 12,2 s la primera vez después de instalar, y luego 2,4 y 3,1 s hasta la imagen.
- Las dos esperas de 12 s (0.4.1 y 0.4.2) fueron justo después de instalar. Puede ser el antivirus revisando los programas nuevos y no los rechazos de YouTube; sin confirmar.
- El vivo de Telefe en YouTube arranca en el vivo dentro de la app (59:45 de 1:00:00, con el reloj del canal en hora). El 8:55 visto antes no se repitió.
- Instalador probado: SHA-256 `e213f04b…b26088d9`, 120 MB. Publicado como versión 0.4.2.

### Listas de video con nombre de foto (0.4.3, 2027-01-02)

- Algunos servidores llaman `.jpg` o `.png` a la lista HLS y a sus trozos. libmpv se guía por el nombre y las abría como foto. Ahora, si la dirección termina en una extensión que no es de video ni de lista, Vitral mira cómo empieza el archivo (`#EXTM3U`).
- Estas listas se abren sin el protocolo `file`: se comprobó que sin esa restricción una lista falsa podía abrir un archivo de la PC, y que con ella no.
- Probado con el motor en la PC real y el enlace del usuario (sin cifrado ni control de acceso): abre en 0,2 s, 2 h 29 min, y adelantar a la hora funciona. En la app, con una lista propia disfrazada y una foto real (entorno Linux).
- 201 + 3 + 1 + 20 tests verdes en la PC real. Instalador: SHA-256 `5dbd9489…43d85e98`. Sin publicar.
- En la 0.4.3 instalada en la PC real, el enlace del usuario se vio en tres aperturas seguidas (imagen a los 1,7 a 2,5 s). En la primera apertura después de instalar seguía en "Abriendo" a los 15 s: causa sin confirmar.
- **Límite:** una lista sin extensión en su nombre no se reconoce.

### Subtítulos de videos largos (0.4.3, 2027-01-02)

- El usuario vio "Subtitles failed: transcription failed: out of memory: run: out of memory (status 7)" con una película de 2 h 29 min. Reproducido en su PC con el mismo mensaje: el motor recibía todo el audio junto y su memoria crece con el cuadrado de la duración (1,3 GB con 1 minuto, 2,3 con 5, 3,7 con 10; con la película pedía 44 GB).
- Ahora recibe tramos de hasta 30 segundos, cortados en el momento más silencioso de su segunda mitad, y la barra muestra el avance real.
- Motor real en el entorno Linux, con una grabación pública de voz repetida durante 5 minutos: 594 palabras de 594, en orden, con 1,4 GB; en 30 minutos, 3608 de 3608, con la misma memoria (tramos de un minuto).
- 205 tests verdes en Linux, más el que solo pasa en Windows.
- En la PC real, 30 s de audio toman 1,6 s y 60 s toman 5,8: por eso los tramos son de 30 s.
- La película entera en la PC real, en dos mitades de 75 minutos (por el límite de tiempo de los comandos): 9936 palabras en orden, 364 + 454 s con la PC en uso, 1,5 GB. En los mismos 10 minutos salieron 964 palabras, contra 891 de una sola vez: aparecen frases que antes faltaban. Los tiempos difieren 0,04 s en promedio.
- 203 + 3 + 1 + 20 tests verdes en la PC real (`806d40e`). Instalador 0.4.3: SHA-256 `dad0dbba…e192dc7e`. Instalado; sin publicar. Reemplaza al `5dbd9489…`.
- El Vitral instalado creó los subtítulos de la película entera de una vez (`--generate-subtitles`, el mismo proceso que usa la ventana): 1901 líneas en orden, en 7 min 49 s.
- 23 de esas 1901 líneas duraban más de 8 s, hasta 23 s: con música o ruido el motor ponía tarde el final de una palabra. Ahora ninguna palabra dura más de 2 s (`6336592`). Repetido con la 0.4.3 reinstalada: 1836 líneas en orden, 9929 palabras, la más larga de 6,6 s, en 8 min 14 s. Hay menos líneas porque esas palabras ya no obligan a partir frases que entran enteras (inferido del código).
- 204 + 3 + 1 + 20 tests verdes en la PC real. Instalador final: SHA-256 `804a8adf…ffc264b5`, instalado y publicado como versión 0.4.3. Reemplaza al `dad0dbba…`.
- **Sin probar:** el botón de la ventana. No se revisó a mano que el texto sea correcto.

## Pendiente / incógnitas

- Agregar una carpeta a la playlist sin reemplazarla.
- Instalador `.msi` y firma de código en Windows.
- Prueba del modelo v3 con GPU dedicada (Vulkan) en hardware real — no disponible en este equipo.
- Desde 2026-12-21 el preview y las miniaturas se decodifican dentro de la app con libmpv. El paquete de Windows ya no incluye `ffmpeg.exe`.
- OpenSubtitles con una clave real: sin probar (no hay clave configurada). El cliente está probado contra un servidor local.
- Traducción de subtítulos: hecha y probada en la app empaquetada (2026-12-23). Un episodio de 20 minutos tarda 3,4 s y usa 162 MB de memoria. Del japonés al español comete errores, porque pasa por el inglés. Sin probar en una PC real sin AVX2.
- HDR: probado con escenas sintéticas HDR10, sin una película real. Dolby Vision perfil 5 sin verificar.
- YouTube y los demás sitios cambian seguido: un yt-dlp al día puede no alcanzar por unas horas.
