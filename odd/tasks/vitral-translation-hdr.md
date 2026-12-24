# Vitral: subtitle translation and HDR colours

Objective: translate subtitles on the user's PC, fast even on a slow one, and show HDR videos with good colours. Branch: `feat/multiplatform-platform-layer`. Delivery: ask-on-risk. Tests: `cargo test --locked --workspace` in MSYS2 UCRT64.

## Specs

- S1. "integra dentro de Vitral el que mejor consideres y que funcione más rápido": the model is chosen by measured speed and quality.
- S2. "si se utiliza toda la transcripción y traducción en una PC de pocos recursos, tampoco queremos complicarle la vida a los usuarios": one press translates; it also works on processors without AVX2; a video without subtitles is transcribed first with the Parakeet v3 that Vitral already has.
- S3. Block 3 as proposed to the user: subtitle translation and HDR. HDR videos show natural colours on a normal screen (assumption: the user's screen has no HDR, so HDR output is out of scope).

## Tasks

- T1. Translation engine: patched copy of fxtranslate in `vendor/fxtranslate`, with a kernel for AVX2 and one for older processors (S1, S2). Inline. Done, `54176ac`; test `the_fast_kernel_is_built`.
- T2. `src/translate`: read the lines, find the language, download the models, translate, write the file; `--translate-subtitles` (S1, S2). Inline. Done, `06782ae`; 16 tests in `src/translate`.
- T3. "Translate to …" in the Subtitles page (S2). Inline. Done, `dfa328b`.
- T4. HDR tone mapping (S3). Inline. Done; test `fast_scaling_leaves_the_colours_alone`.
- T5. Check in the packaged app, docs. Inline. Done.

## Log

- L1 (2026-12-23), user, verbatim: "Arrancá el bloque 3".
- L2, user, verbatim: "Bien, primero que nada quiero que revises dentro del mismo proyecto de Vitral para las transcripciones usábamos para Git v3 Ultra, que tiene varios idiomas. No se puede utilizar ese mismo modelo que ya viene instalado dentro del proyecto de Vitral para hacer las transcripciones y traducciones, ya que eso tenía varios lenguajes de transcripción."
- L3: it cannot. Parakeet v3 only transcribes: the engine reports `supports_translate = false`.
- L4, user, verbatim: "Sí, sí, integra dentro de Vitral el que mejor consideres y que funcione más rápido, porque tampoco se puede, un ejemplo, si se utiliza toda la transcripción y traducción en una PC de pocos recursos, tampoco queremos complicarle la vida a los usuarios, ¿entiendes? Así que busca el rendimiento y el mejor que encuentres y intégralo dentro de Vitral."
- L5: measured on a Ryzen 7 5700U, English to Spanish, 300 film lines. Firefox's models through fxtranslate 0.5.1: 24 MB to download, 7.8 s with one thread, 2.2 s with four, chrF 35.7 over the first 40 lines. Hy-MT3 1.8B Q4: 1.35 GB, about 2 GB of memory, about 1 s per line, chrF 32.8 over the same lines. Canary-1b-v2 only translates speech and has no Japanese. Firefox's models were chosen.
- L6: fxtranslate builds a slow kernel on MinGW and only warns, because `std::aligned_alloc` does not exist there; it is 7 times slower. Its fast kernel needs AVX2. The copy in `vendor/` fixes both; the kernel for older processors gives the same text and takes about 1.2 to 1.5 times as long.
- L7: libmpv lists the lines of a subtitle track (`sub-lines`) once the file was read: 1.3 s for a 20 minute episode of 465 MB. No other program is needed.
- L8: one short line does not tell Spanish from Portuguese; ten lines of film dialogue always did. The text decides the language, not the tag of the track.
- L9: a sentence spread over several subtitles is translated whole and shared again: "he would come back to us" gave "Nos vendría a volver" alone and "volvería a nosotros" joined.
- L10: HDR. The tone mapping of libmpv was already right (1 to 3 of 255 from the reference on a synthetic HDR10 scene). Above 1440p Vitral turned off dithering and peak detection: the shadows kept 51 levels, and white was 203 on a film mastered at 4000 nits. In the packaged app they are now about 227 levels and 223. The cost on 4K is 0.2 ms a frame, and 0.5 ms more on HDR only.
- L11: packaged app, 20 minute episode with English subtitles, no models on the PC: one press, 3.6 s with the download. From a terminal with the models: 3.4 s and 162 MB of memory; 4.0 s with the kernel for older processors. A spoken video without subtitles was transcribed and translated with one press.
- L12: known limits. Japanese to Spanish goes through English and makes real mistakes. Spoken English also gets some wrong ("get in the car" gave "sale al coche"). Dolby Vision profile 5 needs libplacebo, which the render API of libmpv does not offer: not checked. No real PC without AVX2 was tried, only its kernel. HDR was checked on synthetic scenes, not on a film.
- L13: the user asked to fix two notes of the review ("Arreglá los dos"). Reading a track gives up after 30 s without any step forward, and `--translate-subtitles` says when a file does not open (0.4 s, it took 15 s). Checking them showed that a video without sound could not be translated at all: it now goes through the picture, key frames only.
