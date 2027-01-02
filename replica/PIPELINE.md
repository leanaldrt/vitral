# PIPELINE — registro de fases

> **Reconstruido el 2026-11-25** desde `docs/auditorias/2026-11-25-pipeline.md` y la
> evidencia que existe en el proyecto. No es un registro contemporáneo: refleja lo
> que se puede probar hoy. Las fases 0–4 se consideran completas con la evidencia
> mínima; las observaciones de la auditoría quedan en `Notas`. F5–F7 quedan
> incompletas a propósito.
>
> Verificación actual: runs de CI en `leanaldrt/vitral` (ver `replica/verificacion.md` § CI tri-OS) y `parity.py`. El `./bin/pipeline check` del kit no aplica en este clon: no hay `.kit` ni `bin/` en el repo (la ruta del kit registrada era de la máquina Linux original).

Proyecto: Vitral (Clon de Cine)
Kit: /home/cachyos-boot/Projects/kit_craft_anything
Inicio: 2026-11-21

## Fase 0 · Proyecto y preparación

- Estado: hecho
- Fecha: 2026-11-21 (reconstruido 2026-11-25)
- Evidencia: `.kit`, `AGENTS.md`, `replica/`, `odd/tasks/vitral.md`
- bin/check: ok (2026-11-25, verificación actual)
- bin/rea-check: ok (2026-11-25, verificación actual)
- Notas: repo git en la raíz, 14 commits entre 2026-11-21 y 2026-11-24.

## Fase 1 · Análisis

- Estado: hecho
- Fecha: 2026-11-21
- Herramientas: código fuente del original (repo open source); sin REA/Ghidra
- Evidencia: `replica/ANALISIS.md`, `replica/modelo-datos.md`, `replica/funciones.csv` (59 filas), `replica/feedback.md`, 4 capturas originales en `replica/capturas/original/`
- Desvíos: análisis de fuente en vez de REA/Ghidra; reseñas vía GitHub Issues en vez de `reviews.py`; capturas solo del original
- Notas: la auditoría lo marcó parcial porque no hay capturas del clon ni `resenas.csv`. El núcleo del análisis existe y se usó en el PLAN.

## Fase 2 · Parada Rust

- Estado: hecho
- Fecha: 2026-11-21
- Pregunta hecha: sí
- Respuesta del usuario: sí
- Evidencia: `replica/PLAN.md` sección 0; proyecto Rust con gtk4/libadwaita/libmpv
- rust-anything: no se usó; no hay reporte de record/replay; la lógica se verificó con `cargo test`
- Notas: el PLAN menciona rust-anything para lógica pura, pero no hay evidencia de su uso. Es una observación de la auditoría, no un bloqueo de la decisión de Rust.

## Fase 3 · PLAN y aprobación

- Estado: hecho
- Fecha: 2026-11-21
- Evidencia: `replica/PLAN.md` completo (10 secciones)
- Aprobación del usuario: OK (inferida; no hay mensaje registrado)
- Respuesta IA: sí (subtítulos Parakeet Ultra, sección 9)
- Notas: la auditoría marcó la aprobación como inferida por el PLAN y los commits, no como un OK registrado en un archivo.

## Fase 4 · Construcción

- Estado: hecho
- Fecha: 2026-11-21 a 2026-11-24
- Artefacto principal: `src/` (Rust + GTK4 + libadwaita + libmpv)
- Recorrido principal: abrir carpeta → armar playlist → video/audio/imagen → filtros → subtítulos
- Commits: 14 commits, `fac10b6`..`a818d00`
- Notas: `odd/tasks/vitral.md` con specs y criterios; la app no vive dentro de `replica/`.

## Fase 5 · Verificación local

- Estado: en curso
- Fecha: 2026-11-24 (revisado 2026-11-25)
- parity.py: 77,8 / 100; 22/22 imprescindibles en el CSV (el script cuenta 18/18)
- imgdiff.py: no hay comparaciones guardadas en `replica/comparaciones/`
- sweep.py: pendiente según `replica/verificacion.md`
- Prueba real: sí; recorrido principal y matriz de 28 formatos documentados
- verificacion.md: sincronizado el 2026-12-11 (paridad 77,8 en verificacion.md, README y este registro, recalculada con `parity.py`)
- Límites: sin capturas del clon, sin `imgdiff`, sweep pendiente, HDR/hwdec no verificados
- Notas: la auditoría 2026-11-25 marcó esta fase como parcial. La verificación funcional es fuerte; falta la evidencia visual y el candado de marca.
- Actualización 2026-12-11: build+tests `--locked` y paquetes verdes en CI tri-OS (runs 48877507864, 48883460029 y 48894475484, estos dos con smoke dentro del AppImage y de la `.app` en Linux/macOS). La fase sigue en curso porque la evidencia visual (`imgdiff`/capturas del clon y `sweep` de marca) continúa pendiente.

## Fase 6 · CLI nativo (opcional)

- Estado: pendiente
- Fecha: —
- Pregunta hecha: no
- Respuesta del usuario: —
- Si sí: —
- tests: —
- validate: —
- tarea real: —
- Si no: —
- Notas: el pipeline de CLI-Anything se incorporó después de este proyecto; no se preguntó.

## Fase 7 · Cierre

- Estado: en curso
- Fecha: 2026-11-24
- Informe de cierre: parcial, ver `replica/verificacion.md`
- Publicación: versión 0.3.0 en GitHub (2026-12-29); VPS no
- Pendientes: sweep de marca, `imgdiff`/capturas del clon, firma/instaladores (certificados), prueba en CI del wrapper PowerShell de empaquetado Windows (bloqueada por billing de GitHub Actions: run 48897573503 sin jobs arrancados) y smoke en máquinas físicas limpias
- Notas: no hay cierre formal; el proyecto quedó con pendientes documentados.
- Actualización 2026-12-11: empaquetado y paridad cerrados (ver Fase 5 y `replica/verificacion.md` § CI tri-OS). Publicación en VPS: no iniciada (opcional, sin pedido explícito). Plan de resolución de errores: `odd/tasks/vitral-native-error-resolution.md`.
- Actualización 2026-12-21: playlist, previews, miniaturas, interfaz y OpenSubtitles rehechos y medidos en Windows (`replica/verificacion.md` § Velocidad e interfaz). La fase sigue en curso.
- Actualización 2026-12-22: uso diario (arrastrar, retomar, velocidad, capítulos, panel multimedia, español) hecho y probado; ver `replica/verificacion.md` § Uso diario. La fase sigue en curso.
- Actualización 2026-12-23: rediseño visual (inicio, panel único, marcas de capítulos, fondo de música, siguiente episodio) hecho y probado; ver `replica/verificacion.md` § Rediseño visual. La fase sigue en curso.
- Actualización 2026-12-23 (2): diseño minimalista nuevo; ver `replica/verificacion.md` § Diseño minimalista. La fase sigue en curso.
- Actualización 2026-12-24: revisión previa a `master` hecha; ver `replica/verificacion.md` § Revisión antes de publicar en `master`. Falta recompilar el instalador en Windows.
- Actualización 2026-12-25: las nueve propuestas hechas; ver `replica/verificacion.md` § Las nueve propuestas. Probadas en la versión de Windows con Wine; falta una PC real y publicar una versión para que funcionen las actualizaciones.
- Actualización 2026-12-25 (2): biblioteca de series, enviar a la tele y salida HDR; ver `replica/verificacion.md` § Series, tele y HDR. `bin/pipeline check` no se corrió: el kit no está en este entorno. La fase sigue en curso.
- Actualización 2026-12-29: README con logo y capturas reales; ver `replica/verificacion.md` § README y capturas. `bin/pipeline check` no se corrió: el kit no está en este entorno. La fase sigue en curso.
- Actualización 2026-12-31: yt-dlp incluido y "Abrir URL" en Inicio (0.4.0, publicada); ver `replica/verificacion.md` § Videos de sitios sin instalar nada. Probado en la PC real el 2027-01-01. `bin/pipeline check` no se corrió: el kit no está en este entorno. La fase sigue en curso.
- Actualización 2027-01-01: enlaces más rápidos (0.4.1, publicada); ver `replica/verificacion.md` § Enlaces más rápidos. Versión final probada en la PC real. `bin/pipeline check` no se corrió: el kit no está en este entorno. La fase sigue en curso.
- Actualización 2027-01-01 (2): visitante de YouTube guardado entre usos (0.4.2, publicada); ver `replica/verificacion.md` § Visitante guardado. `bin/pipeline check` no se corrió: el kit no está en este entorno.
- Actualización 2027-01-02: listas de video con nombre de foto (0.4.3, sin publicar); ver `replica/verificacion.md`. `bin/pipeline check` no se corrió: el kit no está en este entorno.
- Subtítulos de videos largos (0.4.3, 2027-01-02): el audio se transcribe por tramos; el motor ya transcribió la película del usuario en la PC real; instalada y probada con la película entera; falta publicarla. Ver `replica/verificacion.md`.
