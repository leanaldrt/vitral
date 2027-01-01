# Videos de sitios sin instalar nada

Pedido del 2026-12-30: que yt-dlp venga con Vitral y funcione, y que Inicio ofrezca abrir una URL.

| # | Tarea | Estado |
|---|---|---|
| 1 | "Abrir URL" en Inicio; el diálogo toma la dirección del portapapeles | hecho |
| 2 | yt-dlp y Deno en el paquete, con sus licencias (`scripts/package-windows.sh`) | hecho |
| 3 | yt-dlp al día sin reinstalar Vitral; el instalador no pisa uno más nuevo | hecho; falta ver una actualización real |
| 4 | Indicador de carga, títulos, listas y motivo del error (`src/sites.rs`, `src/ui/opening.rs`) | hecho, con un yt-dlp simulado |
| 5 | Prueba en Windows: instalar, abrir un video y una lista de YouTube, medir la espera | hecho (`replica/verificacion.md`) |
| 6 | Abrir en cerca de un segundo: yt-dlp abierto, pedido adelantado, comprobación del 403 (`src/sites/`, `asker/`) | hecho; falta probar la versión final en la PC |

Decisiones: Deno y no QuickJS, porque QuickJS suma 10 s a cada video. Se pide la calidad de la pantalla (1080p como mínimo) y se deja AV1 para el final, porque muchas placas no lo aceleran.
