# Feedback — qué piden los usuarios del original

> Fuente: GitHub Issues de `diegopvlk/Cine` (147 issues al 2026-11-21), consultadas
> con `gh issue list --repo diegopvlk/Cine --state all --limit 80`.
> `replica/scripts/reviews.py` espera reseñas con rating; las issues no lo tienen,
> así que el ranking se hace por relevancia al pedido, no por puntaje.

## Señal directa para este clon

| Issue | Estado | Qué pide | Impacto |
|---|---|---|---|
| #117 | abierto | “Allow playing only audio” | Confirma el modo audio como necesidad real |
| #134 | abierto | Desactivar playlist automática y auto-play de videos de la misma carpeta | Confirma que el filtro de carpeta debe ser explícito y configurable |
| #142 | abierto | Saltar a un timestamp específico | Nice-to-have del reproductor |
| #120 | abierto | Mostrar tiempo en caché | Solo streams |
| #123 | abierto | Auto-descarga/sincronización de subtítulos | Fuera del alcance inicial |
| #119 | abierto | Ctrl+V agrega a la cola | Atajo útil |
| #84 | abierto | HDR no funciona | Incógnita de GPU/tonemapping |
| #107 | abierto | FSR integrado | Opcional |
| #80 | abierto | Configurar capturas | Ya previsto en el PLAN |
| #127, #106 | cerrados | Nombres con `#` o `?` no abren | Cuidar escaping de paths/URIs en la implementación |

## Patrones repetidos (agrupados)

1. **Control de pista y audio**: solo audio, pistas múltiples, passthrough SPDIF
   (#117, #128, #122, #114).
2. **Playlist y cola**: desactivar auto-playlist (#134), agregar a la cola (#119),
   pre-cache del siguiente (#124), limpiar sesión al terminar (#132).
3. **Subtítulos**: auto-carga (#83, #137), estilo (#82, #87, #95), sync (#123).
4. **Video/GPU**: HDR (#84), FSR (#107), stutter/frames (#100, #77, #102), negros
   con Intel/Wayland (#126, #89).
5. **UI/atajos**: seek a timestamp (#142), scroll de volumen (#93), ocultar cursor
   (#143, #66), saltar capítulos (#129, #130), historial ordenable (#108).

## Lectura para el PLAN

- El diferencial del clon no es “otro reproductor de video”: es **un reproductor
  unificado de video, audio e imágenes con playlist de carpeta filtrable**, que es
  justo lo que los usuarios piden en #117 y #134 y lo que el original no expone.
- Lo que el original ya resuelve bien (MPRIS, subtítulos, capítulos, historial,
  sesión, shaders) se conserva; no se reinventa.
