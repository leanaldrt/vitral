# Vitral: subtítulos con el motor de Hex (Parakeet Ultra)

Objetivo: sustituir parakeet-cli (parakeet.cpp) por transcribe.cpp dentro de la app, con el mismo motor y el mismo modelo que Hex.
Rama: feat/multiplatform-platform-layer · Entrega: ask-on-risk (por defecto) · Pruebas: cargo test en CI (no hay toolchain local).

## Specs

- S1. Usuario, verbatim: "quiero que sustituyas todo el apartado de modelo de transquisición de Parakeet para que lo haga con Hex Parakeet V3 Ultra."
- S2. Usuario, verbatim: "Con hex me refiero al de anomaly que trabaja mejor y mas rapido con parakeet v3 ultra usa ese metodo no el actual"
- S3. Motor: crate `transcribe-cpp` =0.6.0 de crates.io, en proceso, sin subproceso. Vulkan en Linux y Windows; Metal en macOS (default del crate). `Backend::Auto`, como Hex: GPU si existe, CPU si no. Supuesto mío.
- S4. Modelo: `parakeet-ultra-Q8_0.gguf` de `handy-computer/parakeet-ultra-gguf`, revisión `a1539be1b849ea7463b88343e5277b373d0c4ea9`, SHA-256 `007a59761e9258779f189df396b50d12b83bb5b79e66df4b955c230d2f2a0a59`, 740 363 168 bytes. Se verifica al descargar, antes de tomar su nombre definitivo, y otra vez antes de cada carga; un archivo que no coincide se borra. `VITRAL_PARAKEET_MODEL` se usa tal cual: no se verifica ni se borra.
- S5. Se quitan la descarga, la extracción y la lectura JSON de parakeet-cli. El camino palabras → SRT no cambia.
- S6. CI instala cmake y las dependencias de Vulkan (glslc vía shaderc) en Linux y Windows, y cmake en macOS.
- S7. Atribución: Parakeet Ultra es CC-BY-4.0 (Moondream; GGUF convertido por handy-computer); transcribe.cpp es MIT. Va en el README.
- S8. Supuesto mío: los cambios de interfaz (ffmpeg y barras) van en un commit aparte del motor, para poder probar la interfaz aunque falle la compilación del motor.

## Tasks

- T1. Documento ODD y espejo en Engram. Ruta: inline. Estado: hecho.
- T2. Cargo.toml y CI (S3, S6). Ruta: inline. Estado: hecho. `.cargo/config.toml` descartado (L5).
- T3. src/subs/mod.rs y src/main.rs (S3 a S5). Ruta: inline. Estado: hecho en commit 1f02721; API verificada (L6), corregido tras la primera revisión (L10). Compilación pendiente en CI.
- T4. README y textos de UI (S7). Ruta: inline. Estado: hecho en commit 1f02721.
- T5. Revisión de Gentle AI sobre el candidato corregido (L9, L10, L11). Estado: hecho. Aprobada con los lentes riesgo, resiliencia y fiabilidad; acuse hecho y autoridad consumida (L11).

## Log

- L1 (2026-12-10): petición original del usuario, verbatim en S1.
- L2 (2026-12-10): aclaración del usuario, verbatim en S2.
- L3: hallazgos sobre Hex (anomalyco/hex, MIT). Usa transcribe-cpp =0.6.0 con Vulkan en Linux y Windows. Parakeet Ultra es su variante Labs; el v3 por defecto es el oficial. transcribe.cpp no publica releases, así que el motor entra como crate y no como binario.
- L4: riesgo. No hay toolchain local, así que CI valida la compilación. No encontré MinGW ni MSYS en la documentación de transcribe.cpp; el build con MSYS2/GCC no está confirmado.
- L5: decisión. crates.io 0.6.0, no el fork git que usa Hex (rev 48a1006). Sus cuatro parches son vocabulario y biasing, residencia Metal (macOS), un bloque de encoder de otro modelo y el subconjunto de shaders Vulkan. Para transcribir sin vocabulario no hacen falta. El subconjunto de shaders solo existe en el fork, así que el build Vulkan compila todos los shaders y CI tarda más. Si el tiempo es excesivo, adoptar el rev del fork como hace Hex.
- L6: API verificada contra el código de Hex (compila con 0.6.0) y contra el binding del clon de transcribe.cpp (5700f12, no es exactamente 0.6.0): Model::load_with(path, &ModelOptions{backend: Backend::Auto}), capabilities().max_timestamp_kind, model.session(), session.set_cancel_token(&CancelToken), session.run(&[f32], &RunOptions{timestamps}), Transcript.words (text, t0_ms, t1_ms en ms).
- L7: riesgo abierto. El GGUF Ultra no está probado contra 0.6.0 publicado. Si falla la carga, el error llega como "cannot load the Parakeet model".
- L8: cada transcripción carga el modelo de nuevo (~740 MB); Hex lo mantiene cargado. Aceptado por simplicidad; se revisa si la espera molesta.
- L9 (2026-12-10): revisión Gentle AI del primer candidato (lineage review-34ff5ce6be36c32f): aprobada con los lentes riesgo, resiliencia y fiabilidad; acuse hecho y autoridad consumida. Dos capturas fallaron con ENOTFOUND antes del revisor, sin mutación, y se relanzaron una vez. Hallazgos no bloqueantes: R1-001 y R4-004 (integridad: la comprobación sólo miraba que el archivo existiera), R4-001 (la cancelación no se atendía durante la carga), R3-002 (posible cuelgue si el motor entraba en pánico) y R4-003 (motor en proceso: un abort nativo tumba la app; trade-off aceptado).
- L10 (2026-12-10), usuario, verbatim: "Corrige primero y después comitealo todo". Correcciones de L9: integridad (descarga a `.part`, verificación antes de tomar el nombre final y del modelo gestionado antes de cada carga; `VITRAL_PARAKEET_MODEL` no se verifica ni se borra); cancelación (la llamada responde en unos 200 ms aunque el modelo siga cargando; un candado serializa los motores); pánico (el mensaje llega al usuario y no hay hilo colgado). Pruebas nuevas: SHA-256 (acepta un archivo bueno y borra uno alterado) y mensaje de pánico. No ejecutadas localmente; CI es la comprobación. Costo: hashear unos 740 MB en cada transcripción, no medido. Sin corregir: R4-003 (trade-off) y L8.
- L11 (2026-12-10): revisión Gentle AI del candidato corregido (lineage review-0295e63a538eb1b0, target sha256:fe3eea91…, árbol a31ebf24…), consentimiento granted, lentes riesgo, resiliencia y fiabilidad. Resultado: approved; acuse hecho y autoridad consumida. El árbol del commit 1f02721 es el revisado (verificado con git). Hallazgos no bloqueantes, todos informativos: R1-001 (read_samples carga el WAV completo en memoria; crece con la duración del medio); R3-001 (VITRAL_PARAKEET_MODEL con ruta inexistente ahora da error en vez de descargar, y el diálogo sigue ofreciendo descargar); R3-002 y R4-001 (SHA-256 de unos 740 MB en cada transcripción; costo sin medir); R3-003 (faltan pruebas de rechazo de audio, cancelación durante la carga y la rama de modelo no gestionado); R4-002 (un abort nativo del motor tumba la app; trade-off aceptado); R4-003 (inferencial, sin probar: si una carga se cuelga, la cancelación no libera ENGINE_LOCK y las transcripciones siguientes esperan hasta reiniciar). Cargo.lock del commit no incluye transcribe-cpp, hound ni sha2: CI resuelve sin --locked, pero el lock queda desactualizado; regenerarlo cambia el árbol revisado (ítem 5, dependencias) y pide otra revisión. S8 no se aplicó: un solo commit para interfaz y motor, a pedido de comitear todo; separarlos por ruta es posible antes del push. Push pendiente de autorización.
