// Translates the subtitles of a video on this PC, with the models of Firefox.
// SPDX-License-Identifier: GPL-3.0-or-later

pub mod language;
mod models;
pub mod text;
pub mod words;

use crate::mpv::Player;
use fxtranslate::engine::Engine;
use std::collections::HashMap;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
pub use text::Line;

/// The parts of the progress.
const READ: f64 = 0.15;
const FETCHED: f64 = 0.45;

/// Sentences translated between two looks at the cancel button.
const BATCH: usize = 64;

/// A subtitle that can be read as text.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// The number of a track inside the video.
    Track(i64),
    File(String),
}

/// The subtitle to translate, from the `track-list` of libmpv: the one on screen, or
/// the first one with text.
pub fn source(tracks: &str) -> Option<Source> {
    let tracks: serde_json::Value = serde_json::from_str(tracks).ok()?;
    // Disc subtitles are pictures.
    let text = |track: &&serde_json::Value| {
        let codec = track["codec"].as_str().unwrap_or_default();
        track["type"] == "sub"
            && !["hdmv_pgs", "dvd_sub", "dvb_sub", "xsub"].iter().any(|kind| codec.starts_with(kind))
    };
    let mut found = tracks.as_array()?.iter().filter(text);
    let first = found.clone().next()?;
    let track = found.find(|track| track["selected"] == true).unwrap_or(first);
    match track["external-filename"].as_str() {
        Some(file) => Some(Source::File(file.into())),
        None => track["id"].as_i64().map(Source::Track),
    }
}

/// Translates `source` to `target`, a language of the preferences, and returns the new
/// subtitle file.
pub fn translate(
    media: &Path,
    source: &Source,
    target: &str,
    cancel: &Arc<AtomicBool>,
    progress: &dyn Fn(f64, &str),
) -> Result<PathBuf, String> {
    let lines = read(media, source, cancel, &|done| progress(done * READ, "Reading the subtitles"))?;
    let from = language::detect(&lines).ok_or("cannot tell the language of the subtitles")?;
    let route = models::route(from, language::model_code(target))?;
    models::fetch(&route, cancel, &|done| {
        progress(READ + done * (FETCHED - READ), "Downloading the language model");
    })?;
    let show = |done| progress(FETCHED + done * (1.0 - FETCHED), "Translating");
    // The engine panics on a model it cannot use.
    let lines = catch_unwind(AssertUnwindSafe(|| translate_lines(lines, &route, cancel, &show)))
        .unwrap_or_else(|_| Err("the translation engine failed".into()))?;
    // Not the name a subtitle from elsewhere would have, so none is replaced.
    let file = crate::subs::subtitle_path(media, &format!("auto.{target}"));
    fs::write(&file, text::srt(&lines))
        .map_err(|err| format!("cannot write {}: {err}", file.display()))?;
    Ok(file)
}

/// Tells a slow video from one that cannot be read further.
struct Stall {
    position: Option<f64>,
    since: Instant,
}

impl Stall {
    const LIMIT: Duration = Duration::from_secs(30);

    fn new(now: Instant) -> Self {
        Self { position: None, since: now }
    }

    fn stuck(&mut self, position: Option<f64>, now: Instant) -> bool {
        if position != self.position {
            *self = Self { position, since: now };
        }
        now - self.since > Self::LIMIT
    }
}

/// The lines of a subtitle. libmpv lists the ones of a track once it went through the
/// video, which takes seconds without decoding the picture.
pub fn read(
    media: &Path,
    source: &Source,
    cancel: &AtomicBool,
    progress: &dyn Fn(f64),
) -> Result<Vec<Line>, String> {
    const FILE_WAIT: Duration = Duration::from_secs(10);
    let track = match source {
        Source::Track(id) => Some(*id),
        Source::File(_) => None,
    };
    let open = |picture| {
        let player = Player::new_subtitle_reader(track, picture)?;
        player.load_file(&media.to_string_lossy(), "replace")?;
        Ok::<_, String>(player)
    };
    let mut picture = false;
    let mut player = open(picture)?;
    let mut added = None;
    let mut stall = Stall::new(Instant::now());
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        if let Some(Err(err)) = player.file_ended() {
            // With no sound either, there was nothing to play.
            if !picture {
                picture = true;
                player = open(picture)?;
                added = None;
                stall = Stall::new(Instant::now());
                continue;
            }
            return Err(format!("cannot read the subtitles: {err}"));
        }
        if added.is_none() && stall.stuck(player.get_f64("time-pos"), Instant::now()) {
            return Err("cannot read the subtitles: the video stopped responding".into());
        }
        let lines = || text::lines(&player.get_string("sub-lines").unwrap_or_default());
        match (source, added) {
            // Added to the paused video, a file is read whole at once.
            (Source::File(file), None) => {
                if player.get_string("file-format").is_some() {
                    match player.command(&["sub-add", file, "select"]) {
                        Ok(()) => added = Some(Instant::now()),
                        // A video without sound may end right now, and is opened again above.
                        Err(_) if !picture => {}
                        Err(err) => return Err(format!("cannot read the subtitles: {err}")),
                    }
                }
            }
            (Source::File(_), Some(since)) => {
                let lines = lines();
                if !lines.is_empty() {
                    return Ok(lines);
                }
                if since.elapsed() > FILE_WAIT {
                    return Err("the subtitles have no text to translate".into());
                }
            }
            (Source::Track(_), _) => {
                if player.get_flag("eof-reached").unwrap_or(false) {
                    let lines = lines();
                    if lines.is_empty() {
                        return Err("the subtitles have no text to translate".into());
                    }
                    return Ok(lines);
                }
                let duration = player.get_f64("duration").unwrap_or(0.0);
                if duration > 0.0 {
                    let position = player.get_f64("time-pos").unwrap_or(0.0);
                    progress((position / duration).clamp(0.0, 1.0));
                }
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn translate_lines(
    lines: Vec<Line>,
    route: &[models::Pair],
    cancel: &AtomicBool,
    progress: &dyn Fn(f64),
) -> Result<Vec<Line>, String> {
    let groups = text::groups(&lines);
    let mut rest = lines.as_slice();
    let mut spoken: Vec<Vec<text::Turn>> = Vec::with_capacity(groups.len());
    for count in &groups {
        let (group, after) = rest.split_at(*count);
        rest = after;
        let whole: Vec<&str> = group.iter().map(|line| line.text.as_str()).collect();
        spoken.push(text::turns(&whole.join("\n")));
    }
    for (step, pair) in route.iter().enumerate() {
        let engine = models::load(*pair)?.with_threads(threads());
        let mut sentences: Vec<&mut String> =
            spoken.iter_mut().flatten().flat_map(|turn| &mut turn.sentences).collect();
        let translated = translate_all(&engine, &sentences, cancel, &|done| {
            progress((step as f64 + done) / route.len() as f64);
        })?;
        for sentence in &mut sentences {
            if let Some(text) = translated.get(sentence.as_str()) {
                **sentence = text.clone();
            }
        }
    }
    Ok(put_back(lines, &groups, &spoken))
}

/// The subtitles with the translated text of their groups.
fn put_back(lines: Vec<Line>, groups: &[usize], spoken: &[Vec<text::Turn>]) -> Vec<Line> {
    let mut lines = lines.into_iter();
    let mut translated = Vec::new();
    for (count, turns) in groups.iter().zip(spoken) {
        let mut group: Vec<Line> = lines.by_ref().take(*count).collect();
        let cue = text::cue(turns);
        let weights: Vec<usize> = group.iter().map(|line| line.text.chars().count()).collect();
        let parts = if group.len() > 1 { text::share(&cue.replace('\n', " "), &weights) } else { None };
        match parts {
            Some(parts) => {
                for (line, part) in group.iter_mut().zip(parts) {
                    line.text = crate::subs::wrap_cue(&part);
                }
            }
            // One subtitle, or too short a sentence for several: it stays all the time.
            None => {
                let end = group.last().and_then(|line| line.end);
                group.truncate(1);
                for line in &mut group {
                    line.end = end;
                    line.text = cue.clone();
                }
            }
        }
        translated.extend(group);
    }
    translated
}

/// The translation of each different sentence.
fn translate_all(
    engine: &Engine,
    sentences: &[&mut String],
    cancel: &AtomicBool,
    progress: &dyn Fn(f64),
) -> Result<HashMap<String, String>, String> {
    let mut wanted: Vec<&str> = sentences.iter().map(|sentence| sentence.as_str()).collect();
    // Sentences of one length go together: a batch takes as long as its longest one.
    wanted.sort_unstable_by_key(|sentence| (sentence.len(), *sentence));
    wanted.dedup();
    let mut translated = HashMap::with_capacity(wanted.len());
    let total: usize = wanted.iter().map(|sentence| sentence.len()).sum();
    let mut done = 0;
    for batch in wanted.chunks(BATCH) {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        for (sentence, text) in batch.iter().zip(engine.translate_batch(batch)) {
            translated.insert(sentence.to_string(), text::join_bytes(&text));
        }
        done += batch.iter().map(|sentence| sentence.len()).sum::<usize>();
        progress(done as f64 / total as f64);
    }
    Ok(translated)
}

/// Half of the processor at most: the video keeps playing meanwhile.
fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |count| (count.get() / 2).clamp(1, 4))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_subtitle_on_screen_is_translated() {
        let tracks = r#"[{"type":"video","id":1,"selected":true,"codec":"h264"},
            {"type":"sub","id":1,"codec":"hdmv_pgs_subtitle","selected":SHOWN1},
            {"type":"sub","id":2,"codec":"ass","selected":false},
            {"type":"sub","id":3,"codec":"subrip","selected":SHOWN3,"external-filename":"C:\\a.srt"}]"#;
        let with = |one: &str, three: &str| {
            source(&tracks.replace("SHOWN1", one).replace("SHOWN3", three))
        };
        assert_eq!(with("false", "true"), Some(Source::File("C:\\a.srt".into())));
        // Pictures cannot be read, and with nothing on screen the first text will do.
        assert_eq!(with("true", "false"), Some(Source::Track(2)));
        assert_eq!(with("false", "false"), Some(Source::Track(2)));
        assert_eq!(source(r#"[{"type":"sub","id":1,"codec":"dvd_subtitle"}]"#), None);
        assert_eq!(source("[]"), None);
    }

    #[test]
    fn a_sentence_too_short_to_share_stays_all_the_time() {
        let line = |text: &str, start: f64| Line { text: text.into(), start, end: Some(start + 1.0) };
        let lines = vec![line("Come", 0.0), line("on", 1.0), line("I said go", 2.0), line("away now", 3.0)];
        let spoken = [text::turns("Vamos"), text::turns("Dije que te vayas ya")];
        let shown: Vec<_> = put_back(lines, &[2, 2], &spoken)
            .into_iter()
            .map(|line| (line.text, line.start, line.end))
            .collect();
        let expected = [
            ("Vamos".to_string(), 0.0, Some(2.0)),
            ("Dije que te".to_string(), 2.0, Some(3.0)),
            ("vayas ya".to_string(), 3.0, Some(4.0)),
        ];
        assert_eq!(shown, expected);
    }

    #[test]
    fn a_reader_that_stops_moving_is_given_up() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut stall = Stall::new(start);
        assert!(!stall.stuck(None, after(29)));
        // Any step forward starts the wait again, however long the video is.
        assert!(!stall.stuck(Some(0.0), after(31)));
        assert!(!stall.stuck(Some(5.0), after(60)));
        assert!(!stall.stuck(Some(5.0), after(89)));
        assert!(stall.stuck(Some(5.0), after(91)));
    }

    #[test]
    fn a_video_without_sound_is_read_too() {
        let dir = std::env::temp_dir().join(format!("vitral-silent-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (media, file) = (dir.join("silent.y4m"), dir.join("words.srt"));
        let mut video = b"YUV4MPEG2 W16 H16 F25:1 Ip A1:1 C420jpeg\n".to_vec();
        for _ in 0..25 {
            video.extend_from_slice(b"FRAME\n");
            video.extend_from_slice(&[128; 16 * 16 * 3 / 2]);
        }
        fs::write(&media, video).unwrap();
        fs::write(&file, "1\n00:00:00,000 --> 00:00:00,900\nHello\n").unwrap();
        let source = Source::File(file.to_string_lossy().into_owned());
        let lines = read(&media, &source, &AtomicBool::new(false), &|_| {});
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(lines.unwrap()[0].text, "Hello");
    }

    #[test]
    fn a_subtitle_file_is_read_whole() {
        let dir = std::env::temp_dir().join(format!("vitral-translate-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (media, file) = (dir.join("silence.wav"), dir.join("some words.srt"));
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 8000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut wav = hound::WavWriter::create(&media, spec).unwrap();
        (0..8000).for_each(|_| wav.write_sample(0i16).unwrap());
        wav.finalize().unwrap();
        let cues: String = (0..500)
            .map(|n| format!("{0}\n00:{1:02}:{2:02},000 --> 00:{1:02}:{2:02},900\n<i>Word</i> n{0}\n\n", n + 1, n / 60, n % 60))
            .collect();
        fs::write(&file, cues).unwrap();
        let source = Source::File(file.to_string_lossy().into_owned());
        let lines = read(&media, &source, &AtomicBool::new(false), &|_| {});
        let _ = fs::remove_dir_all(&dir);
        let lines = lines.unwrap();
        assert_eq!(lines.len(), 500);
        assert_eq!((lines[499].text.as_str(), lines[499].start), ("Word n500", 499.0));
    }
}
