# ANÁLISIS — Clon de Cine

> Evidencia recogida del original **antes** de proponer el PLAN.
> Fecha: 2026-11-21. Fuente: código clonado en `/tmp/opencode/cine-original`
> (commit de `main`, versión 1.8.9), metadatos de GitHub y pruebas locales con mpv 0.42.

## 1. Qué es el original

- **Cine** — “Video Player for Linux”, de Diego Povliuk. Flatpak oficial
  `io.github.diegopvlk.Cine` en Flathub.
- Licencia: **GPL-3.0-or-later** (`LICENSE`, cabeceras SPDX en cada archivo).
- Tamaño del código: **10.005 líneas** entre `.py`, `.blp` y `style.css`.

## 2. Stack del original

| Pieza | Uso |
|---|---|
| Python 3 + PyGObject | Lenguaje y binding GTK |
| GTK 4 + libadwaita | UI |
| Blueprint (`.blp`) | Plantillas compiladas a `.ui` vía Meson |
| libmpv (ctypes) | Reproducción; `src/mpv.py` es un binding propio de 2.186 líneas |
| Gtk.GLArea + shaders | Render de video (`src/mpv_gl_area.py`, `src/shaders/*.glsl`) |
| Meson + Flatpak | Build y empaquetado |
| GSettings (GSchema) | Preferencias persistentes |
| gettext | 26 idiomas en `po/` |
| MPRIS (D-Bus) | Integración con el escritorio |
| yt-dlp | URLs de red (`ytdl=True`) |

## 3. Arquitectura (archivo → responsabilidad)

| Archivo | Líneas | Responsabilidad |
|---|---:|---|
| `src/main.py` | 221 | `Adw.Application`, acciones globales, apertura por CLI (`do_open`), MPRIS |
| `src/window.py` | 2.167 | Todo el control de reproducción y UI principal |
| `src/mpv.py` | 2.186 | Binding libmpv (basado en python-mpv) |
| `src/mpv_gl_area.py` | 222 | Superficie GL, render, captura de frame |
| `src/playlist.py` | 496 | Modelo de playlist, drag & drop, abrir m3u8 |
| `src/options.py` | 416 | Menú de opciones de video/audio/subtítulos |
| `src/preferences.py` | 394 | Preferencias (GSettings) |
| `src/mpris.py` | 416 | MPRIS |
| `src/utils.py` | 423 | Rutas de config, helpers, detección de display |
| `src/history.py` | 313 | Historial (`watch_history.jsonl`) |
| `src/shortcuts.py` | 247 | Atajos y diálogo |
| `src/save_session.py` | 94 | Guarda/restaura playlist en m3u8 |

## 4. Funciones que ya trae

Reproducción de video con libmpv, selección y sincronización de audio/subtítulos,
opciones de imagen (brillo, contraste, gamma, saturación, zoom, aspecto, rotación,
flip, shaders), playlist con drag & drop y búsqueda, m3u8, shuffle/repeat, capítulos,
A-B loop, historial, restauración de sesión, capturas, miniatura en la barra de
progreso, URLs de red + yt-dlp, MPRIS, ventanas múltiples, preferencias (hwdec,
gpu-next, estilo de subtítulos, normalizar volumen, guardar posición).

## 5. Manejo de archivos y carpetas (clave para el pedido)

- El diálogo “Abrir archivos” filtra `video/*`, `audio/*` e `image/*`
  (`src/window.py:774-776`).
- Abrir **carpeta** hace `mpv.loadfile(path, "append-play")`
  (`src/window.py:731-732`) con `autocreate_playlist="filter"`
  (`src/window.py:174`).
- La playlist acepta ítems cuyo MIME empieza con `video/`, `audio/` o `image/`
  (`src/playlist.py:355-358`).
- **No hay UI para elegir qué tipos entran** en la playlist de carpeta; el filtro
  lo decide mpv con `directory-filter-types`.

### Prueba local de capacidades (mpv 0.42.0, FFmpeg n9.0.2)

- `mpv --list-options` → `directory-filter-types` default
  `video,audio,image,archive,playlist`; `image-display-duration` default 5 s;
  `autocreate-playlist=filter` acepta `filter|same|no`.
- Carpeta de prueba con mp4, flac, png, avif, jxl, webp y tiff: los 7 entraron a la
  playlist. Con `--directory-filter-types=video` quedó **solo** el mp4.
- Los 7 archivos reproducen con exit 0; AVIF, JPEG XL, WEBP y TIFF incluidos.
- FFmpeg del sistema: 378 demuxers, 305 decoders de video y 226 de audio
  (AV1, HEVC, VVC, ProRes, FLAC, Opus, ALAC, WMA, APE, DSD, JPEG XL, QOI, EXR…).

**Conclusión técnica:** “todos los formatos” no se programa a mano: es la cobertura
del build de FFmpeg que libmpv embebe. El clon debe (a) no poner filtros que recorten
esa cobertura y (b) mostrar con claridad qué soporta el build en uso.

## 6. Brecha frente al pedido del usuario

| Pedido | Estado en el original | Qué agrega el clon |
|---|---|---|
| Todos los formatos de video | libmpv/FFmpeg ya los cubre | No recortar; visor de info de codec; aviso claro si el build no trae un codec |
| Todos los formatos de audio | libmpv los reproduce, pero la UI es video-céntrica (pista de video vacía, barra de progreso sin carátula) | **Modo audio**: carátula/título/artista, sin área de video vacía, controles de pista; issue abierto #117 “Allow playing only audio” |
| Todos los formatos de imagen | mpv muestra imágenes con `image-display-duration` (5 s por defecto) | **Modo imagen**: duración infinita por defecto, zoom/pan, sin auto-avance, info de dimensiones; el usuario decide si pasa a la siguiente |
| Carpeta → playlist de todo lo reproducible | mpv lo hace, pero sin control de tipos | **Filtro de tipos** Video/Audio/Imágenes en la UI que reconstruye la playlist de la carpeta conservando el ítem actual; m3u8 sigue funcionando |
| Abrir un elemento y ver el resto de la carpeta | Sí, vía autocreate de mpv | Playlist propia enumerada y filtrada en la app (orden natural, estable y testeable) |

## 7. Feedback de usuarios (GitHub Issues, 147 issues)

Temas con más señal para este proyecto:

- **#117 (abierto) Allow playing only audio** — valida el modo audio.
- **#134 (abierto) Disable automatic playlist / auto play videos in same folder** —
  valida que el filtro de carpeta sea explícito y configurable.
- **#142 (abierto) Seek to specific timestamp**; **#120 (abierto) Show cached time**.
- **#123 (abierto) Auto-download/sync subtitles**.
- **#119 (abierto) Ctrl+V agrega a la cola**.
- **#84 (abierto) HDR no funciona**; **#107 (abierto) FSR**; **#80 (abierto)
  configurar capturas**.
- **#127/#106 (cerrados) nombres con `#` o `?`** — cuidado con paths y URIs.

## 8. Incógnitas y riesgos (no afirmar como hecho)

1. **HEIC/HEIF**: el FFmpeg local no trae demuxer `heif`; AVIF sí funciona por el
   demuxer `mov`. Si se quiere HEIC, hace falta libheif o un fallback GdkPixbuf.
2. **“Todos los formatos”** depende del build de FFmpeg/libmpv empaquetado (Flatpak
   puede diferir del sistema). Se debe declarar como “lo que soporte el motor”, con
   prueba por archivo.
3. **DRM** (Netflix, Prime, etc.) no es soportado por mpv/FFmpeg y queda fuera.
4. **HDR/tonemapping** depende de GPU/compilación; el original ya tiene issues.
5. **Flatpak**: permisos de filesystem/portales afectan abrir carpetas y URLs.
6. **Licencia**: el original es GPL-3.0-or-later. Si se reutiliza código, el clon
   debe quedar GPL-3.0-or-later y conservar avisos. Plan: implementación propia con
   marca nueva; se conserva licencia y crédito si algo se deriva.

## 9. Evidencia

- Capturas del original: `replica/capturas/original/{window,video,options,preferences}.png`.
- Código fuente de referencia: `/tmp/opencode/cine-original` (clon temporal, no se
  versiona en este proyecto).
- Pruebas mpv: carpeta con `vid.mp4`, `snd.flac`, `img.{png,avif,jxl,webp,tiff}`;
  filtros por tipo y reproducción verificados con `mpv 0.42.0` + `FFmpeg n9.0.2`.
