// The texts of the interface in English, which are written in the code, and in
// Spanish, which are looked up here.
// SPDX-License-Identifier: GPL-3.0-or-later

use std::sync::atomic::{AtomicBool, Ordering};

static SPANISH: AtomicBool = AtomicBool::new(false);

/// Picks the language: `choice` from the preferences ("en" or "es"), or the
/// first preferred language of Windows. Call it before building the interface.
pub fn init(choice: Option<&str>) {
    let language = match choice {
        Some(choice @ ("en" | "es")) => choice.to_string(),
        _ => crate::platform::preferred_language().unwrap_or_default(),
    };
    SPANISH.store(is_spanish(&language), Ordering::Relaxed);
}

fn is_spanish(language: &str) -> bool {
    language.split(['-', '_']).next().is_some_and(|main| main.eq_ignore_ascii_case("es"))
}

/// The text in the language of the interface.
pub fn tr(text: &'static str) -> &'static str {
    if SPANISH.load(Ordering::Relaxed) {
        spanish(text).unwrap_or(text)
    } else {
        text
    }
}

/// Like `tr`, with `value` in place of the `{}` of the text.
pub fn tr_with(text: &'static str, value: impl std::fmt::Display) -> String {
    tr(text).replacen("{}", &value.to_string(), 1)
}

/// A message made elsewhere, such as an error. One that ends in a detail is
/// found by its beginning; an unknown one stays as it is.
pub fn tr_message(text: &str) -> String {
    if SPANISH.load(Ordering::Relaxed) {
        spanish_message(text)
    } else {
        text.into()
    }
}

fn spanish(text: &str) -> Option<&'static str> {
    TEXTS.iter().find(|(english, _)| *english == text).map(|(_, spanish)| *spanish)
}

fn spanish_message(text: &str) -> String {
    if let Some(text) = spanish(text) {
        return text.into();
    }
    TEXTS
        .iter()
        .filter_map(|(english, spanish)| {
            let detail = text.strip_prefix(english.strip_suffix("{}")?)?;
            Some((english.len(), spanish.replacen("{}", detail, 1)))
        })
        .max_by_key(|(length, _)| *length)
        .map_or_else(|| text.into(), |(_, text)| text)
}

const TEXTS: &[(&str, &str)] = &[
    // Window and menus.
    ("Video, audio and images in one playlist", "Video, audio e imágenes en una sola lista"),
    ("Vitral contributors", "Colaboradores de Vitral"),
    ("Open Files…", "Abrir archivos…"),
    ("Open Folder…", "Abrir carpeta…"),
    ("Open URL…", "Abrir URL…"),
    ("History", "Historial"),
    ("Preferences", "Preferencias"),
    ("Video Settings", "Ajustes de video"),
    ("Subtitle Settings", "Ajustes de subtítulos"),
    ("Keyboard Shortcuts", "Atajos de teclado"),
    ("About Vitral", "Acerca de Vitral"),
    ("Quit", "Salir"),
    ("Main menu", "Menú principal"),
    ("Playlist (Ctrl+P)", "Lista (Ctrl+P)"),
    ("Types", "Tipos"),
    ("Media types in the playlist", "Tipos de contenido en la lista"),
    ("Show in the playlist", "Mostrar en la lista"),
    ("Drop in something to play", "Arrastra algo para reproducir"),
    (
        "Video, audio and images from the same folder become one playlist.",
        "Los videos, audios e imágenes de una misma carpeta forman una sola lista.",
    ),
    ("Open Files", "Abrir archivos"),
    ("Open Folder", "Abrir carpeta"),
    ("Open URL", "Abrir URL"),
    (
        "The address of a video, a song or a list: YouTube, Vimeo, SoundCloud and many other sites.",
        "La dirección de un video, una canción o una lista: YouTube, Vimeo, SoundCloud y muchos otros sitios.",
    ),
    ("Opening the address…", "Abriendo la dirección…"),
    (
        "The site does not send the video. The link may have expired, or work only on its own page.",
        "El sitio no envía el video. El enlace puede haber vencido, o funcionar solo en su propia página.",
    ),
    ("Updating what opens this site…", "Actualizando lo que abre este sitio…"),
    ("Cannot open the address: {}", "No se puede abrir la dirección: {}"),
    ("yt-dlp is missing. Install Vitral again.", "falta yt-dlp. Vuelve a instalar Vitral."),
    ("The site asks to sign in to show it", "el sitio pide iniciar sesión para mostrarlo"),
    ("There is no connection with the site", "no hay conexión con el sitio"),
    ("There is no video that Vitral can open there", "ahí no hay ningún video que Vitral pueda abrir"),
    ("It is private", "es privado"),
    ("It is protected against copies (DRM)", "está protegido contra copias (DRM)"),
    ("It is not available in your country", "no está disponible en tu país"),
    ("It is not available any more", "ya no está disponible"),
    ("The site did not give the video", "el sitio no entregó el video"),
    ("Open", "Abrir"),
    ("Cancel", "Cancelar"),
    ("Media", "Contenido multimedia"),
    // Home.
    ("Home", "Inicio"),
    ("Continue watching", "Seguir viendo"),
    ("Recent", "Recientes"),
    ("Continue", "Continuar"),
    ("Play", "Reproducir"),
    ("{} left", "Quedan {}"),
    ("Remove from this list", "Quitar de esta lista"),
    // The card at the end of an episode.
    ("Next Episode", "Siguiente episodio"),
    ("Starts in {} s", "Empieza en {} s"),
    ("Play Now", "Ver ahora"),
    // Kinds of media.
    ("Video", "Video"),
    ("Audio", "Audio"),
    ("Image", "Imagen"),
    ("Images", "Imágenes"),
    ("Other", "Otro"),
    // Playback bar.
    ("Subtitles", "Subtítulos"),
    ("Chapters", "Capítulos"),
    ("Chapter {}", "Capítulo {}"),
    ("Previous", "Anterior"),
    ("Play / Pause", "Reproducir / Pausar"),
    ("Next", "Siguiente"),
    ("There is nothing else in the playlist", "No hay nada más en la lista"),
    ("Volume", "Volumen"),
    ("Volume {}%", "Volumen {}%"),
    ("Playback options", "Opciones de reproducción"),
    ("Speed", "Velocidad"),
    ("Repeat", "Repetir"),
    ("Off", "No"),
    ("This file", "Este archivo"),
    ("Video adjustments", "Ajustes de imagen"),
    ("Fullscreen (F11)", "Pantalla completa (F11)"),
    ("Exit fullscreen (F11)", "Salir de pantalla completa (F11)"),
    ("No audio", "Sin audio"),
    ("No subtitles", "Sin subtítulos"),
    ("Track", "Pista"),
    ("Add Subtitle File…", "Agregar archivo de subtítulos…"),
    ("Generate Subtitles (Parakeet v3)", "Generar subtítulos (Parakeet v3)"),
    ("Search OpenSubtitles…", "Buscar en OpenSubtitles…"),
    ("Download Best Match", "Descargar el más parecido"),
    ("Add Subtitle", "Agregar subtítulos"),
    // Picture.
    ("Picture", "Imagen"),
    ("Brightness", "Brillo"),
    ("Contrast", "Contraste"),
    ("Gamma", "Gamma"),
    ("Saturation", "Saturación"),
    ("Zoom", "Zoom"),
    ("Rotate 90°", "Girar 90°"),
    ("Rotate {}°", "Girar {}°"),
    ("Flip horizontally", "Voltear horizontalmente"),
    ("Flip vertically", "Voltear verticalmente"),
    ("Auto aspect", "Proporción automática"),
    ("Screenshot", "Captura de pantalla"),
    ("Screenshot saved to Pictures/Vitral", "Captura guardada en Imágenes/Vitral"),
    // Notices.
    ("No playable media found", "No se encontró nada para reproducir"),
    (
        "No playable media found in this folder",
        "No se encontró nada para reproducir en esta carpeta",
    ),
    ("Cannot play the file: {}", "No se puede reproducir el archivo: {}"),
    ("loading failed", "falló la carga"),
    ("unrecognized file format", "formato de archivo no reconocido"),
    ("no audio or video data played", "no tiene audio ni video que reproducir"),
    ("audio output initialization failed", "no se pudo iniciar la salida de audio"),
    ("Continuing at {}", "Continúa en {}"),
    ("Start Over", "Desde el principio"),
    ("Unknown title", "Título desconocido"),
    // Playlist and history.
    ("Playlist", "Lista"),
    ("Clear the playlist", "Vaciar la lista"),
    ("Close (Esc)", "Cerrar (Esc)"),
    ("Search", "Buscar"),
    ("Nothing to show", "Nada para mostrar"),
    ("Remove from the playlist", "Quitar de la lista"),
    ("Now playing · {}", "Reproduciendo · {}"),
    ("Recently played", "Reproducido recientemente"),
    ("Clear", "Borrar"),
    ("Clear the history", "Borrar el historial"),
    ("Nothing played yet", "Todavía no se reprodujo nada"),
    ("Remove from history", "Quitar del historial"),
    // Preferences.
    ("Playback", "Reproducción"),
    ("Language", "Idioma"),
    ("Applies the next time Vitral starts", "Se aplica la próxima vez que se abra Vitral"),
    ("Same as Windows", "El de Windows"),
    ("Hardware decoding", "Decodificación por hardware"),
    (
        "Decode video on the graphics card when possible",
        "Decodifica el video en la tarjeta gráfica cuando es posible",
    ),
    ("Restore the last session", "Restaurar la última sesión"),
    ("Reopen the last playlist on startup", "Vuelve a abrir la última lista al iniciar"),
    ("Continue where you left off", "Continuar desde el último punto"),
    (
        "Long videos and audio open at the last position",
        "Los videos y audios largos se abren en la última posición",
    ),
    ("Search subtitles automatically", "Buscar subtítulos automáticamente"),
    (
        "Pre-fill the OpenSubtitles search for the current video",
        "Completa la búsqueda de OpenSubtitles con el video actual",
    ),
    ("Geometry", "Geometría"),
    ("Aspect ratio", "Relación de aspecto"),
    ("Auto", "Automática"),
    ("Rotation", "Rotación"),
    ("Style", "Estilo"),
    ("Font", "Fuente"),
    ("Scale", "Escala"),
    ("Text color", "Color del texto"),
    ("Background", "Fondo"),
    ("Outline size", "Tamaño del contorno"),
    ("Bottom margin", "Margen inferior"),
    ("Preferred language", "Idioma preferido"),
    ("API key", "Clave de API"),
    ("Get an API key", "Obtener una clave de API"),
    // Languages of the subtitles.
    ("Spanish", "Español"),
    ("English", "Inglés"),
    ("Portuguese (Brazil)", "Portugués (Brasil)"),
    ("Portuguese", "Portugués"),
    ("French", "Francés"),
    ("German", "Alemán"),
    ("Italian", "Italiano"),
    ("Russian", "Ruso"),
    ("Japanese", "Japonés"),
    ("Chinese (Simplified)", "Chino (simplificado)"),
    ("Arabic", "Árabe"),
    ("Dutch", "Neerlandés"),
    ("Polish", "Polaco"),
    ("Turkish", "Turco"),
    // OpenSubtitles.
    ("Search subtitles for this item", "Buscar subtítulos para este video"),
    ("Title or release name", "Título o nombre de la versión"),
    (
        "API key (free at opensubtitles.com/consumers)",
        "Clave de API (gratis en opensubtitles.com/consumers)",
    ),
    (
        "OpenSubtitles needs a free API key to search.",
        "OpenSubtitles necesita una clave de API gratuita para buscar.",
    ),
    ("Type a title or release name.", "Escribe un título o nombre de versión."),
    ("Searching…", "Buscando…"),
    ("No subtitles found for that language.", "No se encontraron subtítulos en ese idioma."),
    ("no subtitles found for that language", "no se encontraron subtítulos en ese idioma"),
    ("{} results", "{} resultados"),
    ("{} downloads", "{} descargas"),
    ("Matches this file", "Coincide con este archivo"),
    ("Download", "Descargar"),
    ("Download failed: {}", "Falló la descarga: {}"),
    ("Missing OpenSubtitles API key", "Falta la clave de API de OpenSubtitles"),
    ("missing API key", "falta la clave de API"),
    ("Open a video first", "Abre un video primero"),
    ("Open a local video first", "Abre un video de esta PC primero"),
    ("Open a local video first.", "Abre un video de esta PC primero."),
    (
        "Add your OpenSubtitles API key in Preferences → Subtitles",
        "Agrega tu clave de API de OpenSubtitles en Preferencias → Subtítulos",
    ),
    ("Searching OpenSubtitles…", "Buscando en OpenSubtitles…"),
    ("Subtitle downloaded", "Subtítulos descargados"),
    ("Subtitle: {}", "Subtítulos: {}"),
    ("Subtitles: {}", "Subtítulos: {}"),
    ("Subtitles saved for {}", "Subtítulos guardados para {}"),
    (
        "Subtitles saved, but they could not be turned on",
        "Los subtítulos se guardaron, pero no se pudieron activar",
    ),
    (
        "OpenSubtitles rejected the API key",
        "OpenSubtitles rechazó la clave de API",
    ),
    (
        "OpenSubtitles rejected the API key: {}",
        "OpenSubtitles rechazó la clave de API: {}",
    ),
    (
        "OpenSubtitles: too many requests, try again in a moment",
        "OpenSubtitles: demasiadas solicitudes, intenta de nuevo en un momento",
    ),
    ("cannot reach OpenSubtitles: {}", "no se puede conectar con OpenSubtitles: {}"),
    ("cannot run curl: {}", "no se puede ejecutar curl: {}"),
    // Automatic subtitles.
    (
        "Automatic subtitles need a video file",
        "Los subtítulos automáticos necesitan un archivo de video",
    ),
    ("Download the Parakeet v3 pack?", "¿Descargar el modelo Parakeet v3?"),
    (
        "Subtitles run locally: nothing is uploaded. The app needs the Parakeet v3 model (about 740 MB), downloaded once and checked with SHA-256.",
        "Los subtítulos se generan en esta PC: no se sube nada. La app necesita el modelo Parakeet v3 (unos 740 MB), que se descarga una sola vez y se verifica con SHA-256.",
    ),
    ("Preparing…", "Preparando…"),
    (
        "Downloading the Parakeet v3 model (about 740 MB)",
        "Descargando el modelo Parakeet v3 (unos 740 MB)",
    ),
    ("Downloading", "Descargando"),
    ("Checking the model", "Verificando el modelo"),
    ("Parakeet model ready", "Modelo Parakeet listo"),
    ("Extracting audio", "Extrayendo el audio"),
    ("Transcribing with Parakeet v3", "Transcribiendo con Parakeet v3"),
    ("Subtitles generated", "Subtítulos generados"),
    ("Translate to {}", "Traducir al {}"),
    ("Subtitles translated", "Subtítulos traducidos"),
    (
        "Subtitles generated, but not translated: {}",
        "Subtítulos generados, pero sin traducir: {}",
    ),
    ("Reading the subtitles", "Leyendo los subtítulos"),
    ("Downloading the language model", "Descargando el modelo del idioma"),
    ("Translating", "Traduciendo"),
    ("the subtitles are already in that language", "los subtítulos ya están en ese idioma"),
    (
        "the subtitles have no text to translate",
        "los subtítulos no tienen texto para traducir",
    ),
    (
        "cannot tell the language of the subtitles",
        "no se reconoce el idioma de los subtítulos",
    ),
    ("no translation model for {}", "no hay modelo de traducción para {}"),
    ("cannot read the subtitles: {}", "no se pueden leer los subtítulos: {}"),
    (
        "cannot load the translation model: {}",
        "no se puede cargar el modelo de traducción: {}",
    ),
    ("the translation engine failed", "falló el motor de traducción"),
    ("Subtitles failed: {}", "Fallaron los subtítulos: {}"),
    ("cancelled", "cancelado"),
    ("download failed", "falló la descarga"),
    ("download failed: {}", "falló la descarga: {}"),
    ("no words recognized{}", "no se reconoció ninguna palabra{}"),
    ("cannot extract audio: {}", "no se puede extraer el audio: {}"),
    ("cannot load the Parakeet model: {}", "no se puede cargar el modelo Parakeet: {}"),
    ("transcription failed: {}", "falló la transcripción: {}"),
    // Search in the dialogues.
    ("Search what is said (Ctrl+F)", "Buscar lo que se dice (Ctrl+F)"),
    ("Search What Is Said…", "Buscar lo que se dice…"),
    ("Search what is said", "Buscar lo que se dice"),
    ("Words of a dialogue", "Palabras de un diálogo"),
    ("This video", "Este video"),
    ("Whole playlist", "Toda la lista"),
    ("Transcribe ({})", "Transcribir ({})"),
    ("Listening to {}", "Escuchando {}"),
    (
        "Videos without subtitles: {}. Transcribe them to search in them.",
        "Videos sin subtítulos: {}. Transcríbelos para buscar en ellos.",
    ),
    ("Videos ready to search: {}", "Videos listos para buscar: {}"),
    ("Results: {}", "Resultados: {}"),
    ("Nobody says that", "Nadie dice eso"),
    (
        "Write something that you remember being said",
        "Escribe algo que recuerdes que se dice",
    ),
    // Language mode.
    ("Language mode: two subtitles (L)", "Modo idiomas: dos subtítulos (L)"),
    ("Language mode: two subtitles", "Modo idiomas: dos subtítulos"),
    ("Repeat slower (R)", "Repetir más lento (R)"),
    ("Repeat the last line, slower", "Repetir la última frase, más lento"),
    ("Again, slower", "Otra vez, más lento"),
    ("Get the other subtitle", "Obtener el otro subtítulo"),
    ("Leave language mode", "Salir del modo idiomas"),
    ("Not translated: {}", "Sin traducir: {}"),
    // What did I miss?
    ("What Did I Miss?", "¿Qué me perdí?"),
    ("What did I miss?", "¿Qué me perdí?"),
    ("Continue at {}", "Seguir en {}"),
    // Intros and credits.
    ("Skip Intro (I)", "Saltar intro (I)"),
    ("Skip Credits (I)", "Saltar créditos (I)"),
    ("Skip the intro or the credits", "Saltar la intro o los créditos"),
    ("Skip intros and credits", "Saltar intros y créditos"),
    (
        "Finds the music that the episodes of a folder share, and offers to skip it",
        "Encuentra la música que comparten los episodios de una carpeta y ofrece saltarla",
    ),
    ("Skip them without asking", "Saltarlos sin preguntar"),
    // Voices.
    ("Voices in videos (V)", "Voces en los videos (V)"),
    ("Voices: normal, clear or night", "Voces: normales, claras o noche"),
    ("Voices: {}", "Voces: {}"),
    ("Normal", "Normales"),
    ("Clearer", "Claras"),
    ("Night", "Noche"),
    (
        "Clearer raises the dialogue. Night also keeps the explosions low.",
        "Claras sube los diálogos. Noche además baja las explosiones.",
    ),
    // Order and saved playlists.
    ("Shuffle", "Orden aleatorio"),
    ("Shuffle the playlist", "Reproducir en orden aleatorio"),
    ("Shuffle on", "Orden aleatorio activado"),
    ("Shuffle off", "Orden aleatorio desactivado"),
    ("Save the playlist", "Guardar la lista"),
    ("Save the playlist (Ctrl+S)", "Guardar la lista (Ctrl+S)"),
    ("Save Playlist", "Guardar lista"),
    ("Move the selected row of the playlist", "Mover la fila elegida de la lista"),
    ("Playlist saved. Open it like any other file.", "Lista guardada. Ábrela como cualquier otro archivo."),
    ("Could not save the playlist", "No se pudo guardar la lista"),
    ("Could not open the playlist", "No se pudo abrir la lista"),
    ("There is nothing in the playlist", "No hay nada en la lista"),
    ("Files of this playlist that are gone: {}", "Archivos de esta lista que ya no están: {}"),
    // Repeating a part and clips.
    ("Repeat a part: start and end (B)", "Repetir un tramo: inicio y fin (B)"),
    ("Repeat a part, and save it as a clip or GIF", "Repetir un tramo y guardarlo como clip o GIF"),
    ("Repeat from {}. Press B again at the end", "Repetir desde {}. Pulsa B otra vez en el final"),
    ("Repeating {}", "Repitiendo {}"),
    ("Repeat off", "Sin repetir"),
    ("Stop repeating", "Dejar de repetir"),
    ("Save clip", "Guardar clip"),
    ("Save GIF", "Guardar GIF"),
    ("Saving…", "Guardando…"),
    ("Saving… {}%", "Guardando… {}%"),
    ("Saved: {}", "Guardado: {}"),
    ("Show", "Mostrar"),
    ("Could not save the clip", "No se pudo guardar el clip"),
    (
        "Only files on this computer can be saved as a clip",
        "Solo se pueden guardar como clip los archivos de este equipo",
    ),
    (
        "A GIF can be up to {} seconds long. Save a clip instead",
        "Un GIF puede durar hasta {} segundos. Guarda un clip en su lugar",
    ),
    // Mini window.
    ("Close", "Cerrar"),
    ("Mini Window", "Ventana mini"),
    ("Mini window, always visible", "Ventana mini, siempre visible"),
    ("Back to the full window (P)", "Volver a la ventana completa (P)"),
    ("Open a file first", "Abre un archivo primero"),
    // Updates.
    ("Check for Updates", "Buscar actualizaciones"),
    ("Look for new versions", "Buscar versiones nuevas"),
    (
        "Asks GitHub once a day. Nothing is downloaded without asking you",
        "Pregunta a GitHub una vez al día. No descarga nada sin preguntarte",
    ),
    ("Looking for a new version…", "Buscando una versión nueva…"),
    ("You have the latest version", "Tienes la última versión"),
    ("Could not check for new versions", "No se pudo buscar versiones nuevas"),
    ("Vitral {} is available", "Vitral {} está disponible"),
    ("Update", "Actualizar"),
    ("Downloading the update…", "Descargando la actualización…"),
    ("Downloading the update… {}%", "Descargando la actualización… {}%"),
    ("Could not download the update", "No se pudo descargar la actualización"),
    (
        "The update will be installed when you close Vitral",
        "La actualización se instalará al cerrar Vitral",
    ),
    ("Restart now", "Reiniciar ahora"),
    // Series.
    ("Series", "Series"),
    ("S{} E{}", "T{} E{}"),
    ("Add a folder with series", "Agregar una carpeta con series"),
    ("Add a Series Folder…", "Agregar carpeta de series…"),
    ("Next: {}", "Sigue: {}"),
    ("All seen", "Todo visto"),
    ("Mark the season as seen, or as not seen", "Marcar la temporada como vista o no vista"),
    ("Specials", "Especiales"),
    ("Season {}", "Temporada {}"),
    ("Episode {}", "Episodio {}"),
    ("{} of {} seen", "{} de {} vistos"),
    ("Play {}", "Ver {}"),
    ("Seen", "Visto"),
    ("Folders with series", "Carpetas con series"),
    (
        "Series that you already played show up by themselves",
        "Las series que ya viste aparecen solas",
    ),
    ("Remove the folder", "Quitar la carpeta"),
    // HDR.
    ("This video and your screen are HDR", "Este video y tu pantalla son HDR"),
    ("Turn On HDR", "Activar HDR"),
    ("Use the HDR of the screen", "Usar el HDR de la pantalla"),
    (
        "For HDR videos, when HDR is on in the settings of Windows",
        "Para los videos HDR, cuando el HDR está activado en la configuración de Windows",
    ),
    // Television.
    ("Watch on the TV", "Ver en la tele"),
    ("Looking for televisions…", "Buscando teles…"),
    ("No television was found", "No se encontró ninguna tele"),
    ("Search Again", "Buscar de nuevo"),
    (
        "It has to be on and in the same network as this PC. If Windows asks, let Vitral use the private network.",
        "Tiene que estar encendida y en la misma red que esta PC. Si Windows pregunta, permite que Vitral use la red privada.",
    ),
    ("Watching on {}", "Viendo en {}"),
    ("Position", "Posición"),
    ("Back 10 seconds", "Retroceder 10 segundos"),
    ("Forward 10 seconds", "Avanzar 10 segundos"),
    ("Volume of the television", "Volumen de la tele"),
    ("Go On Here", "Seguir aquí"),
    ("Connecting…", "Conectando…"),
    ("Paused", "En pausa"),
    ("Open something to watch it there", "Abre algo para verlo allí"),
    ("The television stopped", "La tele dejó de reproducir"),
    ("Open a file of this PC first", "Abre primero un archivo de esta PC"),
    (
        "Only files of this PC can go to the television",
        "Solo se pueden enviar a la tele archivos de esta PC",
    ),
    ("the television cannot play this file", "la tele no puede reproducir este archivo"),
    (
        "the television cannot reach this computer",
        "la tele no puede conectarse con esta PC: revisa el permiso de red privada de Vitral en el Firewall de Windows",
    ),
    ("the television is not in this network", "la tele no está en esta red"),
    ("the television does not answer", "la tele no responde"),
    ("the television refused: {}", "la tele rechazó el pedido: {}"),
    ("the television answers too much", "la tele dio una respuesta demasiado larga"),
    ("the television gives a strange answer", "la tele dio una respuesta que no se entiende"),
    ("cannot offer the file on the network: {}", "no se puede ofrecer el archivo en la red: {}"),
    // Shortcuts.
    ("General", "General"),
    ("Images only", "Solo en imágenes"),
    ("Back / forward 5 seconds", "Retroceder / avanzar 5 segundos"),
    ("Slower / faster", "Más lento / más rápido"),
    ("Normal speed", "Velocidad normal"),
    ("Previous / next chapter", "Capítulo anterior / siguiente"),
    ("Volume up / down", "Subir / bajar el volumen"),
    ("Mouse wheel", "Rueda del mouse"),
    ("Fullscreen", "Pantalla completa"),
    ("Double click", "Doble clic"),
    ("Close a panel or leave fullscreen", "Cerrar un panel o salir de pantalla completa"),
    ("Audio tracks", "Pistas de audio"),
    ("Subtitle tracks", "Pistas de subtítulos"),
    ("Subtitles earlier / later", "Adelantar / atrasar los subtítulos"),
    ("Generate subtitles", "Generar subtítulos"),
    ("Search OpenSubtitles", "Buscar en OpenSubtitles"),
    ("Download the best match", "Descargar el más parecido"),
    ("Previous / next image", "Imagen anterior / siguiente"),
    ("Zoom in / out", "Acercar / alejar"),
    ("Original size", "Tamaño original"),
    ("Move the image", "Mover la imagen"),
    ("Space", "Espacio"),
    ("Backspace", "Retroceso"),
    ("Page Up", "Re Pág"),
    ("Page Down", "Av Pág"),
    ("Arrows", "Flechas"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_of_spanish_count_and_other_languages_do_not() {
        for language in ["es", "es-US", "es_AR", "ES-mx"] {
            assert!(is_spanish(language), "{language}");
        }
        for language in ["", "en-US", "est", "pt-BR"] {
            assert!(!is_spanish(language), "{language}");
        }
    }

    #[test]
    fn errors_keep_their_detail() {
        assert_eq!(spanish_message("cannot run curl: 5"), "no se puede ejecutar curl: 5");
        assert_eq!(spanish_message("cancelled"), "cancelado");
        assert_eq!(spanish_message("something else: 5"), "something else: 5");
        assert_eq!(spanish_message("OpenSubtitles rejected the API key"), "OpenSubtitles rechazó la clave de API");
    }

    #[test]
    fn every_text_has_one_translation_with_the_same_gaps() {
        for (index, (english, spanish)) in TEXTS.iter().enumerate() {
            assert!(!spanish.is_empty(), "{english}");
            assert_eq!(english.matches("{}").count(), spanish.matches("{}").count(), "{english}");
            let again = TEXTS[..index].iter().any(|(earlier, _)| earlier == english);
            assert!(!again, "twice: {english}");
        }
    }

    /// Reads the interface code: a new text without a translation fails here.
    #[test]
    fn every_text_of_the_interface_is_translated() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/src/ui");
        let mut found = 0;
        for file in std::fs::read_dir(folder).unwrap() {
            let code = std::fs::read_to_string(file.unwrap().path()).unwrap();
            for call in ["tr(", "tr_with("] {
                for (start, _) in code.match_indices(call) {
                    let rest = code[start + call.len()..].trim_start();
                    let Some(text) = rest.strip_prefix('"').and_then(|rest| rest.split('"').next())
                    else {
                        continue;
                    };
                    assert!(spanish(text).is_some(), "not translated: {text}");
                    found += 1;
                }
            }
        }
        assert!(found > 100, "only {found} texts found");
    }
}
