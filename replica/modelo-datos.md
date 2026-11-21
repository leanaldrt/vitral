# Modelo de datos — Clon de Cine

> Derivado del original (GSchema, PlaylistItemObj, history, save_session).
> El clon mantiene la misma forma donde sirve y agrega lo necesario para
> audio/imagen/filtros de carpeta.

## 1. MediaItem (ítem de playlist)

| Campo | Tipo | Origen | Notas |
|---|---|---|---|
| `path` | string | ruta local o URL | Nunca vacío |
| `kind` | enum `video\|audio\|image\|other` | MIME + extensión | Decidido por `Gio.FileInfo` (`standard::content-type`), fallback por extensión |
| `title` | string | basename sin extensión / metadata de mpv | Escapado para markup al mostrar |
| `duration` | double? | mpv `duration` | `null` para imágenes y streams |
| `is_local` | bool | detección de esquema | Afecta títulos y restauración |
| `playing` | bool | mpv `playlist` | Ítem actual |

## 2. Playlist (en memoria)

- Lista ordenada de `MediaItem` gestionada por la app (no delegada a mpv), para
  poder **reconstruir por filtro de tipos** sin perder el ítem actual.
- Operaciones: abrir archivo, abrir carpeta (enumerar + filtrar), agregar archivos,
  agregar carpeta, quitar, mover (drag & drop), buscar, shuffle, repeat
  (`off|playlist|file`), restaurar sesión, guardar m3u8.

## 3. FolderPlaylistContext

| Campo | Tipo | Notas |
|---|---|---|
| `folder` | string | Carpeta de origen |
| `active_types` | set `{video,audio,image}` | Preferencia persistida; default: los tres |
| `entries` | list[MediaItem] | Enumeración filtrada, orden alfabético natural |
| `current_path` | string | Se preserva al cambiar el filtro |

Regla: al abrir **cualquier** ítem de una carpeta, se construye el contexto con
todos los hermanos reproducibles según `active_types`, y el ítem abierto queda
como actual. Cambiar el filtro reconstruye la playlist conservando el actual.

## 4. HistoryEntry (`watch_history.jsonl`)

Una línea JSON por reproducción:

| Campo | Tipo |
|---|---|
| `time` | epoch (segundos) |
| `filename` | ruta o URL |
| `title` | string (opcional, para URLs) |
| `duration` | double (si existe) |

Ubicación: `~/.config/<app>/watch_history.jsonl`. Escritura append + reescritura
atómica al borrar entradas.

## 5. Settings (GSettings)

Extraído del original; el clon conserva lo útil y agrega lo propio.

| Clave | Tipo | Default (original) | Uso |
|---|---|---|---|
| `open-new-windows` | b | false | CLI/escritorio |
| `normalize-volume` | b | — | Audio |
| `subtitle-font` / `subtitle-scale` | s / d | — | Subtítulos |
| `subtitle-languages` / `audio-languages` | s | — | Preferencias de pista |
| `graphics-offload` | b | — | GPU |
| `hwdec` | b | — | Decode por hardware |
| `gpu-next` | b | — | Render mpv |
| `save-video-position` | b | — | Reanudar |
| `subtitle-color` / `subtitle-bg` / `subtitle-bg-color` | s/b/s | — | Estilo |
| `volume` | i | 100 | 0–150 |
| `show-remaining` | b | — | Tiempo restante |
| `thumbnail-preview` | b | — | Miniatura en seekbar |
| `save-session` | b | — | Restaurar playlist |
| `is-maximized` | b | — | Ventana |
| `left-click` / `right-click` | i | — | Acción de click |
| `loop-state` | enum | off | off/playlist/file |
| **`folder-filter-video`** | b | true | **Nuevo** |
| **`folder-filter-audio`** | b | true | **Nuevo** |
| **`folder-filter-image`** | b | true | **Nuevo** |
| **`image-display-seconds`** | d | 0 (infinito) | **Nuevo**; 0 = esperar acción |
| **`audio-show-artwork`** | b | true | **Nuevo** |
| **`auto-subs-enabled`** | b | true | **Nuevo**: mostrar la opción de generar |
| **`auto-subs-device`** | s | `auto` | **Nuevo**: auto/cpu/cuda/vulkan |
| **`auto-subs-model-path`** | s | vacío | **Nuevo**: ruta al GGUF Ultra |
| **`auto-subs-cli-path`** | s | vacío | **Nuevo**: ruta a parakeet-cli |
| **`auto-subs-language`** | s | `auto` | **Nuevo**: idioma forzado o auto |
| **`auto-subs-keep-wav`** | b | false | **Nuevo**: conservar temporales para depurar |

## 6. Archivos en disco

```
~/.config/<app>/
  mpv.conf            # opciones extra de mpv
  input.conf          # atajos extra
  watch_history.jsonl # historial
  last-playlist/last-playlist.m3u8
~/.local/share/<app>/ # datos si hacen falta
XDG_PICTURES/<Marca> Screenshots/
```

## 7. Sesión guardada (m3u8)

```
#EXTM3U
#EXTINF:-1,<título>
<ruta o URL>
```

Se guarda al cerrar si `save-session` está activo; se restaura solo en la primera
ventana y solo si la playlist actual no cambió.

## 8. Tracks y capítulos (desde mpv, no persistidos)

- `track-list` → pistas de audio/video/subtítulo con `id`, `lang`, `title`, `codec`,
  `selected`, `external`.
- `chapter-list` → `title`, `time`.
- `media-title`, `metadata` (título, artista, álbum, carátula embebida).

## 9. SubtitleJob (subtítulos automáticos)

| Campo | Tipo | Notas |
|---|---|---|
| `media_path` | string | Video de origen |
| `wav_path` | string | Temporal 16 kHz mono (mpv `--ao=pcm`) |
| `srt_path` / `vtt_path` | string | Junto al video o en caché si no es escribible |
| `model` | string | `ultra-q8_0.gguf` |
| `device` | enum `auto\|cpu\|cuda\|vulkan` | Se pasa a `PARAKEET_DEVICE` |
| `state` | enum `preparing\|extracting\|transcribing\|formatting\|done\|failed\|cancelled` | UI muestra progreso |
| `progress` | double 0..1 | Estimado por duración procesada |
| `stderr_tail` | string | Para diagnóstico si falla |

Regla: cancelar mata el proceso hijo y borra el WAV temporal; el SRT parcial no se
publica. Si el SRT ya existe, se pregunta antes de sobrescribir.
