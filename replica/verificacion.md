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

- **APE y DSF/DSD**: el FFmpeg local no tiene encoder; son decode-only y no se
  probaron con un archivo real. El decoder existe (`ape`, `dsd_*`).
- **HEIC/HEIF**: el FFmpeg local no trae demuxer `heif`; AVIF sí funciona.
- **DRM** (Netflix y similares): fuera de alcance.
- **HDR/tonemapping**: depende de GPU/compilación; no verificado.
- hwdec: aparece “Failed to open VDPAU backend libvdpau_nvidia.so” y cae a
  software; funciona, pero no se verificó aceleración por hardware.

## Subtítulos automáticos (Parakeet)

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

## Paridad con el original

- `python3 replica/scripts/parity.py replica/funciones.csv --markdown`
  → **57.4 / 100**, **18/18 imprescindibles** hechas.
- Ver `replica/parecido.md` para el detalle por zona y lo que falta.

## Marca

- [ ] `sweep` de marca — pendiente: todavía no hay icono propio ni textos
      definitivos; no se copió ningún asset del original.
- Licencia GPL-3.0-or-later incluida; crédito al original en README.

## Pendiente / incógnitas

- Historial de reproducción y restauración de sesión (m3u8).
- MPRIS, abrir URL/yt-dlp desde la UI.
- Drag & drop dentro de la playlist y agregar carpeta sin reemplazar.
- Capítulos, velocidad, ajustes de video, capturas y miniaturas.
- Icono/marca definitiva y Flatpak.
- Prueba con el modelo Ultra real (898 MB) y con GPU (CUDA/Vulkan).
