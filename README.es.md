<h1 align="center">
  <img src="docs/images/banner.webp" alt="Vitral" width="760">
</h1>

<p align="center">
  <b>Videos, música e imágenes en un solo reproductor para Windows.</b><br>
  Sin publicidad, sin cuenta y sin subir nada sin preguntar.
</p>

<p align="center"><a href="README.md">English</a> · <b>Español</b> · <a href="https://github.com/leanaldrt/vitral/releases/latest/download/Vitral-Setup-x86_64.exe">Descargar</a></p>

<p align="center"><img src="docs/images/es/player.webp" alt="Una película en Vitral, con la vista previa de otro momento sobre la barra" width="860"></p>

Abrís un archivo y el resto de la carpeta pasa a ser la lista. Vitral reproduce
prácticamente cualquier formato, recuerda dónde quedaste, lleva la cuenta de tus series, y
crea, busca y traduce subtítulos en tu propia PC.

## Cómo se ve

<table>
<tr><td width="50%"><img src="docs/images/es/home.webp" alt="Página de inicio"></td><td width="50%"><img src="docs/images/es/library.webp" alt="Series en Inicio"></td></tr>
<tr><td><b>Inicio</b><br>Seguís lo que estabas viendo, desde el minuto en que lo dejaste.</td><td><b>Series</b><br>Agrupa los episodios de una carpeta y te dice cuál sigue.</td></tr>
</table>

<table>
<tr><td width="50%"><img src="docs/images/es/series.webp" alt="Episodios de una serie"></td><td width="50%"><img src="docs/images/es/playlist.webp" alt="Lista junto a una foto"></td></tr>
<tr><td><b>Temporadas y episodios</b><br>Mirá qué ya viste, o marcalo a mano.</td><td><b>Lista</b><br>Con imágenes, búsqueda, orden aleatorio y filtro por tipo: video, audio, imágenes.</td></tr>
</table>

<table>
<tr><td width="50%"><img src="docs/images/es/languages.webp" alt="Dos subtítulos a la vez"></td><td width="50%"><img src="docs/images/es/search.webp" alt="Buscar en los diálogos"></td></tr>
<tr><td><b>Modo idiomas</b><br>Dos subtítulos a la vez. Clic en una palabra para traducirla, R para repetir la frase más lento.</td><td><b>Buscar lo que se dice</b><br>Escribí una palabra y saltá al momento en que alguien la dice.</td></tr>
</table>

<table>
<tr><td width="50%"><img src="docs/images/es/music.webp" alt="Una canción con su tapa"></td><td width="50%"><img src="docs/images/es/options.webp" alt="Opciones de subtítulos"></td></tr>
<tr><td><b>Música</b><br>La tapa del disco le da el color a la ventana.</td><td><b>Opciones</b><br>Audio, subtítulos, imagen y capítulos en un solo panel.</td></tr>
</table>

<sub>Capturas reales de Vitral con archivos de muestra. Las películas, series y canciones son inventadas; los créditos de las fotos están en <a href="docs/images/CREDITS.md">docs/images/CREDITS.md</a>. En Windows la letra se ve apenas distinta.</sub>

## Qué hace

**Reproducción**
- Videos, audio e imágenes con un solo motor (libmpv), incluidos MKV, MP4, HEVC, AV1, FLAC, APE, DSD, HEIC, AVIF y SVG.
- Vista previa sobre la barra, capítulos, velocidades de 0,25× a 2× y una ventana mini que queda encima de las demás.
- Salta la intro y los créditos de una serie: los encuentra por la música que comparten los episodios.
- Voces más claras y modo noche, para diálogos que cuesta escuchar.
- Repite un tramo y lo guarda como clip o GIF.
- "¿Qué me perdí?" resume la película con sus propias frases antes de seguirla.
- Abre videos, canciones y listas de YouTube y muchos otros sitios desde su dirección. No hay que instalar nada más: [yt-dlp](https://github.com/yt-dlp/yt-dlp) viene con Vitral y se mantiene al día solo.

**Subtítulos**
- Los crea a partir del audio, en tu PC. El modelo de voz (unos 740 MB) se descarga la primera vez.
- Los traduce, también en tu PC. Cada par de idiomas es una descarga de 15 a 50 MB.
- Busca en OpenSubtitles con tu propia clave gratuita.

**Windows**
- Reproductor predeterminado de 83 tipos de archivo, si lo elegís al instalar.
- Teclas multimedia, panel multimedia de Windows y miniaturas en el Explorador.
- Envía un video a una tele compatible con DLNA (no Chromecast).
- Video HDR adaptado a pantallas comunes, o enviado como HDR a una pantalla que lo tenga.
- En español e inglés.

## Atajos

`F1` los muestra todos.

| Tecla | Acción | Tecla | Acción |
|---|---|---|---|
| `Espacio` | Reproducir / pausar | `Ctrl+F` | Buscar lo que se dice |
| `←` `→` | 5 segundos atrás / adelante | `L` | Modo idiomas |
| `↑` `↓` o rueda | Volumen | `R` | Repetir la última frase, más lento |
| `F` o doble clic | Pantalla completa | `Ctrl+R` | ¿Qué me perdí? |
| `[` `]` | Más lento / más rápido | `I` | Saltar la intro o los créditos |
| `S` / `A` | Subtítulos / pistas de audio | `V` | Voces claras, modo noche |
| `Ctrl+P` | Lista | `B` | Repetir un tramo, guardar un clip |
| `Ctrl+O` | Abrir archivos | `P` | Ventana mini |

## Instalar

Para Windows de 64 bits; probado en Windows 11.

1. Descargá [Vitral-Setup-x86_64.exe](https://github.com/leanaldrt/vitral/releases/latest/download/Vitral-Setup-x86_64.exe) (120 MB).
2. Abrilo. Se instala para tu usuario, sin permisos de administrador. Todavía no está
   firmado, así que Windows puede mostrar un aviso: "Más información" → "Ejecutar de todas
   formas".

Vitral te avisa cuando hay una [versión](https://github.com/leanaldrt/vitral/releases/latest) nueva.

Windows no deja que un programa reemplace un reproductor que ya elegiste: esos tipos se
cambian en Configuración → Aplicaciones → Aplicaciones predeterminadas → Vitral.

## Privacidad

Reproducir, crear subtítulos y traducir ocurre en tu PC. Vitral se conecta a Internet solo
para buscar una versión nueva una vez por día (se puede apagar), descargar los modelos que
pidas, buscar en OpenSubtitles y abrir las direcciones que escribas (ahí también busca un
yt-dlp más nuevo, una vez por día).
Para abrir YouTube más rápido, Vitral guarda las cookies que da a un visitante sin cuenta, en
`%LOCALAPPDATA%\vitral\yt-dlp\youtube-cookies.txt`. Podés borrar ese archivo.

## Estado

Versión 0.4.3. Probada en una PC real con Windows 11: pruebas automáticas, 40 archivos de
muestra de distintos formatos, reproducción, series, ventana mini e instalador. **Sin
probar:** una tele real, una pantalla HDR y OpenSubtitles con una clave real. No
disponible: servicios con DRM como Netflix, y Chromecast. El detalle está en
[`replica/verificacion.md`](replica/verificacion.md).

La información para desarrolladores está en el [README en inglés](README.md#for-developers).

## Licencia

Vitral es software libre: **GNU GPL v3 o posterior** (`GPL-3.0-or-later`). Se inspira en
[Cine](https://github.com/diegopvlk/Cine), de Diego Povliuk, con la misma licencia; es una
implementación independiente y no usa sus imágenes, iconos ni textos. Los componentes de
terceros están en [`licenses/`](licenses).
