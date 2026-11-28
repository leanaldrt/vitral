# PIPELINE — registro de fases

> **Reconstruido el 2026-11-25** desde `docs/auditorias/2026-11-25-pipeline.md` y la
> evidencia que existe en el proyecto. No es un registro contemporáneo: refleja lo
> que se puede probar hoy. Las fases 0–4 se consideran completas con la evidencia
> mínima; las observaciones de la auditoría quedan en `Notas`. F5–F7 quedan
> incompletas a propósito.
>
> Verificación: `./bin/pipeline check "projects/Clon de Cine"`.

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
- verificacion.md: sí, pero con cifras desincronizadas (57,4 en el texto, 67,6 en el README)
- Límites: sin capturas del clon, sin `imgdiff`, sweep pendiente, HDR/hwdec no verificados
- Notas: la auditoría 2026-11-25 marcó esta fase como parcial. La verificación funcional es fuerte; falta la evidencia visual y el candado de marca.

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
- Publicación: no
- Pendientes: sweep de marca, `imgdiff`/capturas del clon, empaquetado, sincronizar cifras de paridad
- Notas: no hay cierre formal; el proyecto quedó con pendientes documentados.
