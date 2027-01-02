# PLAN — Vitral (clon de Cine, ampliado a video + audio + imágenes)

> Este PLAN es la única aprobación para construir. Se muestra, se pide OK (o cambios)
> y recién después se escribe código.
> Evidencia: `replica/ANALISIS.md`, `replica/modelo-datos.md`, `replica/funciones.csv`,
> `replica/feedback.md`, `replica/capturas/original/`.

## 0. Decisión de Rust (parada 1)

- [x] El usuario dijo **sí** a Rust con rust-anything.
- Rust con `gtk4-rs` + `libadwaita` + Blueprint; `rust-anything` se usa para portar y
  verificar por comportamiento las unidades de lógica puras (clasificación de media,
  orden natural, m3u8, historial, filtros de carpeta), no para la UI.

## 1. Qué es y para quién

Un reproductor de escritorio para Linux que reproduce **video, audio e imágenes** con
un solo motor (libmpv/FFmpeg) y una sola playlist. Al abrir cualquier archivo de una
carpeta, la app lista todos los hermanos reproducibles y permite filtrarlos por tipo:
video, audio e imágenes.

Para quién: quien tiene una carpeta con temporadas, música y capturas mezcladas y no
quiere tres aplicaciones distintas ni pelear con formatos.

El original (Cine 1.8.9) es un reproductor de video excelente pero video-céntrico:
no expone modo audio ni modo imagen, y la playlist de carpeta la decide mpv sin
control visible. Los issues #117 (“Allow playing only audio”) y #134 (“Disable
automatic playlist…”) confirman esa necesidad.

Además, en subtítulos ofrece **subtítulos automáticos generados con el modelo
Parakeet Ultra** (pedido explícito del usuario), ejecutados localmente, sin subir
el audio a ningún servicio.

## 2. Mapa de pantallas y recorridos

1. **Ventana principal** — una sola superficie que cambia según el ítem actual:
   - *Modo video*: video + controles (seek, volumen, pista audio/subtítulo, capítulos).
   - *Modo audio*: carátula, título/artista/álbum, waveform simple o fondo, controles.
   - *Modo imagen*: imagen a tamaño nativo con zoom/pan, sin auto-avance.
2. **Playlist** (diálogo) — lista, búsqueda, drag & drop, quitar, mover, agregar.
3. **Filtro de tipos** — tres toggles (Video / Audio / Imágenes) que reconstruyen la
   playlist de la carpeta conservando el ítem actual.
4. **Opciones de video/audio/subtítulos** — menús de pista y ajustes en vivo.
5. **Preferencias** — hwdec, gpu-next, subtítulos, volumen, sesión, historial,
   duración de imagen, filtros por defecto.
6. **Historial** — por día, abrir/eliminar entradas.
7. **Atajos** — diálogo + `input.conf` propio.
8. **Abrir URL** — con yt-dlp para sitios soportados.
9. **Subtítulos automáticos** — desde el menú de subtítulos: “Generar subtítulos”
   con Parakeet Ultra local, con progreso y cancelación; al terminar se agrega y
   selecciona como pista externa, y queda guardado junto al video.

### Recorrido principal (lo primero que se construye, de punta a punta)

Abrir la app → **Abrir carpeta** → se arma la playlist con video+audio+imágenes
según los toggles → se reproduce el primer ítem → siguiente/anterior → cambiar el
filtro y ver que la playlist se reconstruye sin perder el ítem actual → abrir una
imagen (queda fija, con zoom) → abrir un audio (carátula y metadatos) →
generar subtítulos automáticos de un video y verlos aparecer.

## 3. Modelo de datos

Detalle en `replica/modelo-datos.md`. Núcleo:

- `MediaItem { path, kind(video|audio|image|other), title, duration?, is_local }`
- `Playlist` propia (no delegada a mpv) para poder reconstruir por filtro.
- `FolderPlaylistContext { folder, active_types, entries, current_path }`
- `HistoryEntry { time, filename, title?, duration? }` en JSONL.
- `Settings` en GSettings (claves del original + `folder-filter-*`,
  `image-display-seconds`, `audio-show-artwork`).
- Sesión en m3u8 (`#EXTM3U`), restaurada solo si la playlist no cambió.

## 4. Funciones

Matriz completa en `replica/funciones.csv` (64 filas). Resumen:

- **Imprescindibles (29)**: abrir archivo/carpeta, reproducir todo formato que soporte
  FFmpeg, modo audio, modo imagen, clasificación por MIME, playlist y filtros,
  selección de pistas, repeat, historial, sesión, MPRIS, CLI, **subtítulos
  automáticos locales**.
- **Importantes (19)**: subtítulos externos y estilo, capítulos, velocidad, ajustes de
  imagen, hwdec, capturas, info de media, búsqueda en playlist, ventana, **pack de IA
  (descarga/gestión)**.
- **Opcionales (16)**: doble subtítulo, shaders, HDR, FSR, skip silence, multi-ventana,
  traducciones, Flatpak.

## 5. Stack

| Pieza | Elección | Por qué |
|---|---|---|
| Lenguaje | Rust (edition 2021) | Pedido del usuario; binario único y seguridad de memoria |
| UI | `gtk4` 0.11 + `libadwaita` 0.9 + Blueprint | Mismo look GNOME que el original, con código nuevo |
| Motor | libmpv vía FFI (`client.h` + `render_gl.h`) | Cobertura de formatos de FFmpeg y paridad de funciones |
| Render | `Gtk.GLArea` + render API OpenGL de libmpv | Video embebido en GTK4 (mismo enfoque que el original) |
| Procedimientos GL | `libEGL.so.1` → `eglGetProcAddress`; `libGL.so.1` → `glGetIntegerv` | Probado por el original en GTK4/Wayland |
| Detección de tipo | `gio::File::query_info("standard::content-type")` + fallback por extensión | MIME real, no adivinanza |
| Settings | GSettings | Persistencia estándar |
| Build | Cargo + `glib-build-tools` (gresource) + `blueprint-compiler` | Integración GTK4 estándar en Rust |
| Port verificado | `rust-anything` | Record/replay de la lógica pura del original |
| Subtítulos IA | `parakeet-cli` v0.6.1 + `ultra-q8_0.gguf` (parakeet.cpp, MIT; pesos CC-BY-4.0) | Parakeet Ultra local, timestamps por palabra, CPU/GPU |
| Extracción de audio | `mpv --vid=no --ao=pcm` → WAV 16 kHz mono | Sin dependencia extra: ya usamos libmpv |
| Empaque | Flatpak (al final, opcional) | Distribución |

Notas de licencia: el original es **GPL-3.0-or-later**; `python-mpv` es
GPLv2+/LGPL2.1+. El proyecto se licencia **GPL-3.0-or-later**, conserva el aviso del
original y no reutiliza su marca ni sus iconos. `parakeet.cpp` es MIT; los pesos
`moondream/parakeet-ultra` son **CC-BY-4.0**: se acredita a Moondream y NVIDIA, se
enlaza la licencia y se aclara que el GGUF es una copia convertida, no un modelo
reentrenado.

## 6. Marca propia

- **Nombre: Vitral** (propuesta; se cambia si el usuario quiere).
- Tagline: “Video, audio e imágenes. Una sola lista.”
- Paleta: grafito `#17171B`, ámbar `#E8A44C`, texto hueso `#F2EFE9`.
- Icono: cuadrado redondeado con triángulo de play en vitral (3 vidrios), SVG propio.
- Tono de textos: sobrio, cálido, sin tecnicismos innecesarios.
- Nada del original visible: ni nombre, ni logos, ni textos, ni iconos.

## 7. Lo que el original no tiene y este proyecto sí

1. **Modo audio real**: carátula, metadatos, sin área de video vacía.
2. **Modo imagen**: duración infinita, zoom/pan, sin auto-avance accidental.
3. **Filtro de carpeta explícito**: Video / Audio / Imágenes, persistido y aplicado al
   abrir cualquier ítem; reconstruye sin perder el actual.
4. **Playlist propia enumerada** (orden natural, testeable) en vez de depender del
   autocreate de mpv.
5. **Panel de info de media**: contenedor, codecs, resolución, duración, pistas.
6. **Diagnóstico de formato**: si el build no puede con un archivo, dice por qué.
7. **Subtítulos automáticos locales con Parakeet Ultra**: un clic, sin subir audio a
   ningún servicio, con timestamps reales y pista externa lista para editar.

## 8. Costo honesto

- **Construcción**: 2–4 semanas de trabajo enfocado para el recorrido completo
  (FFI de libmpv + render GL es la parte más cara: 2–4 días solo eso). Los subtítulos
  IA agregan 2–4 días (pipeline de audio → CLI → SRT/VTT → pista de mpv, progreso y
  cancelación). Con sesiones asistidas puede bajar, pero no a “una tarde”.
- **Primer uso de subtítulos IA**: descargar ~900 MB del modelo `ultra-q8_0.gguf` y
  ~30 MB del binario `parakeet-cli`. El pack no se versiona en el repo.
- **Velocidad de transcripción**: depende del equipo. GPU (CUDA/Vulkan) es el camino
  recomendado para Ultra; en CPU q8_0 es usable pero una película de 2 h puede tardar
  del orden de una hora o más. Se muestra progreso y se puede cancelar.
- **Mantenimiento**: seguir la API de libmpv/FFmpeg del sistema; actualizar el binario
  y el modelo de parakeet.cpp; Flatpak; drivers GPU/Wayland. Es un proyecto vivo, no
  un script.
- **Queda afuera**: DRM (Netflix & cía.), edición de video, biblioteca con base de
  datos tipo Plex, sincronización en la nube, apps móviles, traducción de subtítulos.
- **Costo económico**: $0 en licencias; VPS solo si se publica (opcional).

## 9. IA: subtítulos automáticos con Parakeet Ultra

Pedido explícito del usuario: ofrecer, en subtítulos, la generación automática con el
modelo **Parakeet Ultra**.

- **Modelo**: `moondream/parakeet-ultra` (0.6B, TDT, 25 idiomas europeos incluido
  español, timestamps por palabra, CC-BY-4.0).
- **Runtime**: `parakeet-cli` de `parakeet.cpp` v0.6.1 (MIT), con backends CPU, CUDA
  y Vulkan. Sin Python ni PyTorch en tiempo de ejecución.
- **Flujo**:
  1. Desde el menú de subtítulos → “Generar subtítulos automáticos”.
  2. Se extrae el audio con mpv (`--vid=no --ao=pcm`, 16 kHz mono) a un temporal.
  3. Se ejecuta `parakeet-cli transcribe --model ultra-q8_0.gguf --input audio.wav
     --json` en un proceso hijo, con progreso y botón Cancelar.
  4. Se agrupan palabras en líneas (pausas + puntuación, máx. ~42 caracteres) y se
     escribe `.srt` (y `.vtt` opcional) junto al video, en caché si la carpeta no es
     escribible.
  5. Se agrega como pista externa con `sub-add` y se selecciona; toast con
     “Subtítulos generados”.
- **Ajustes**: activar/desactivar, dispositivo (auto/cpu/cuda/vulkan), ruta del pack,
  idioma forzado o auto, y “borrar temporales”.
- **Sin red en la transcripción**: la descarga del pack es la única operación de red,
  explícita y cancelable.
- **Fuera de alcance**: traducción, diarización, etiquetado de sonidos y cualquier
  otra función de IA. No se agregan.

> **Actualización 2026-12-11**: por decisión del usuario, el modelo vigente es el Parakeet TDT 0.6B v3 oficial que Hex trae por defecto (`parakeet-tdt-0.6b-v3-Q8_0.gguf`, SHA-256 fijado en `src/subs/mod.rs`), no el Ultra de esta sección; y el runtime es transcribe.cpp en proceso propio, no `parakeet-cli`. Detalle: `odd/tasks/vitral-native-error-resolution.md` (S3/D1) y `odd/tasks/vitral-hex-transcription.md` (S4/L15).

> **Actualización 2026-12-21**: el usuario preguntó por la traducción de subtítulos, que este plan dejaba afuera. Sigue sin existir; queda a su decisión (tarea T5b de `odd/tasks/vitral-speed-and-subtitles.md`).

## 10. Verificación

- `python3 replica/scripts/parity.py replica/funciones.csv --markdown`.
- `python3 replica/scripts/imgdiff.py <original> <vitral> --out …` para comparar
  pantallas equivalentes (no copiar, comparar comportamiento visual).
- `python3 replica/scripts/sweep.py . --avoid "Cine" --domains "<dominio>"` para
  asegurar que no quedó marca del original.
- **Matriz de formatos** reproducible: 10 contenedores de video (mp4, mkv, webm, avi,
  mov, ts, ogv, m4v, flv, mpg), 8 de audio (flac, opus, mp3, aac, wav, ogg, ape, dsf)
  y 10 de imagen (png, jpg, webp, avif, jxl, tiff, bmp, gif, svg, qoi) generados con
  FFmpeg; cada uno debe abrir y reproducir/mostrar.
- **Recorrido real**: carpeta mixta → filtros → navegación → sesión → historial.
- **Subtítulos automáticos**: clip con voz conocido → generar → verificar que el SRT
  existe, que los tiempos caen dentro del audio, que se carga como pista externa y
  que el texto coincide con lo hablado (comparación manual acotada).
- Evidencia en `replica/verificacion.md`, con comando y resultado observado.
- **Solo Windows (2026-12-22)**: por decisión del usuario se retiró el soporte para Linux y macOS, con su CI, scripts y paquetes. Reemplaza al punto siguiente, que queda como historial.
- **Multiplataforma (2026-12-11)**: CI nativo en Linux/macOS/Windows con build `--locked`, tests, paquetes por OS (carpeta Windows, `.app` macOS, AppImage) y smoke `--check-media` dentro del AppImage y de la `.app`. Pendientes externos: firma/instaladores (certificados), smoke en máquinas físicas limpias y la prueba en CI del wrapper PowerShell de Windows, bloqueada por el billing de GitHub Actions (run 48897573503). Detalle: `replica/verificacion.md` § CI tri-OS y `odd/tasks/vitral-native-error-resolution.md`.
- **Uso diario (2026-12-22)**: bloque 1 de la propuesta de mejoras, terminado (`odd/tasks/vitral-daily-use.md`). Quedan a decisión del usuario el rediseño visual (bloque 2) y la traducción de subtítulos con HDR (bloque 3).
- **Rediseño visual (2026-12-23)**: bloque 2 terminado (`odd/tasks/vitral-visual-redesign.md`). Queda a decisión del usuario el bloque 3 (traducción de subtítulos y HDR).
- **Traducción y HDR (2026-12-23)**: bloque 3 terminado (`odd/tasks/vitral-translation-hdr.md`). Los subtítulos se traducen en la PC con los modelos de Firefox (unos 24 MB por par de idiomas), no con el modelo de 735 MB que figuraba antes. HDR se muestra con tono natural en pantallas comunes; la salida HDR sigue afuera.
- **Publicación en `master` (2026-12-24)**: motor de traducción revisado y ruzstd actualizado por seguridad. Falta recompilar el instalador en Windows.
- **Nueve propuestas (2026-12-25)**: terminadas (`odd/tasks/vitral-nine-features.md`), versión 0.2.0. La 0.3.0 se publicó el 2026-12-29.
- **Series, tele y HDR (2026-12-25)**: terminadas (`odd/tasks/vitral-series-tv-hdr.md`), versión 0.3.0. La salida HDR, que antes quedaba afuera, existe y viene apagada: falta probarla en una pantalla HDR.
- **README y capturas (2026-12-29)**: hechos, en inglés y español. Publicada la versión 0.3.0 con su instalador.
- **Videos de sitios (2026-12-31)**: yt-dlp y Deno incluidos y "Abrir URL" en Inicio (`odd/tasks/vitral-sites.md`), versión 0.4.0, publicada el 2027-01-01. Probado en la PC real el 2027-01-01.
- **Enlaces más rápidos (2027-01-01)**: yt-dlp queda abierto y los videos de YouTube arrancan en 0,5 a 1,8 s. Versión 0.4.1, probada en la PC real y publicada el 2027-01-01.
- **Visitante guardado (2027-01-01)**: menos demoras en el primer video de YouTube. Versión 0.4.2, publicada el 2027-01-01.
- **Listas de video con nombre de foto (2027-01-02)**: Vitral las reconoce por su contenido. Versión 0.4.3, sin publicar: falta probarla instalada en la PC real.
- Subtítulos de videos largos (0.4.3, 2027-01-02): el audio se transcribe por tramos; el motor ya transcribió la película del usuario en la PC real; instalada y probada con la película entera; falta publicarla. Ver `replica/verificacion.md`.
