// What is said in a video: the text of its subtitles, wherever it is, and how to
// find words in it.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::media::{classify_path, MediaKind};
use crate::mpv::Player;
use crate::subs::{self, Pack};
use crate::translate::{self, Line};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

/// Seconds between two lines of the same exchange.
const TOGETHER: f64 = 6.0;

/// The text of one video in one language.
pub type Track = Vec<Line>;

/// The subtitle files of `media`, which can be in several languages, and the text
/// that was already read from the video itself.
pub fn known(media: &Path) -> Vec<Track> {
    let mut files = Vec::new();
    if let Some(parent) = media.parent() {
        files.extend(beside(parent, media));
    }
    files.extend(beside(&subs::data_dir().join("subtitles"), media));
    let mut tracks: Vec<Track> =
        files.iter().filter_map(|file| fs::read(file).ok()).map(|bytes| parse(&bytes)).collect();
    tracks.extend(cached(media));
    tracks.retain(|track| !track.is_empty());
    tracks
}

/// The SRT and VTT files in `folder` that belong to `media`: "Film.srt" and
/// "Film.es.srt", but not "Film.2.srt" when there is a "Film.2.mkv".
fn beside(folder: &Path, media: &Path) -> Vec<PathBuf> {
    let Some(stem) = media.file_stem().and_then(|stem| stem.to_str()) else {
        return Vec::new();
    };
    let prefix = format!("{stem}.");
    let mut files = Vec::new();
    let mut longer = Vec::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else { continue };
        if !name.starts_with(&prefix) {
            continue;
        }
        let kind = path.extension().and_then(|kind| kind.to_str()).unwrap_or_default();
        if ["srt", "vtt"].iter().any(|known| kind.eq_ignore_ascii_case(known)) {
            files.push(path);
        } else if path != media && classify_path(&path) == MediaKind::Video {
            if let Some(other) = path.file_stem().and_then(|other| other.to_str()) {
                longer.push(format!("{other}."));
            }
        }
    }
    files.retain(|file| {
        let name = file.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        !longer.iter().any(|other| other.len() > prefix.len() && name.starts_with(other))
    });
    files.sort();
    files
}

/// The lines of an SRT or VTT file, without their formatting.
fn parse(bytes: &[u8]) -> Track {
    // Old files are often in the encoding of Windows, which is close to Latin-1.
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|byte| char::from(*byte)).collect(),
    };
    let mut track: Track = Vec::new();
    let mut open: Option<Line> = None;
    let rows: Vec<&str> = text.lines().map(str::trim).collect();
    for (index, row) in rows.iter().enumerate() {
        if let Some((start, end)) = times(row) {
            track.extend(open.take());
            open = Some(Line { text: String::new(), start, end: Some(end) });
        } else if let Some(line) = &mut open {
            // The number of the next subtitle is not part of this one.
            let number = !row.is_empty()
                && row.chars().all(|c| c.is_ascii_digit())
                && rows.get(index + 1).is_some_and(|next| times(next).is_some());
            let said = plain(row);
            if !number && !said.is_empty() {
                if !line.text.is_empty() {
                    line.text.push('\n');
                }
                line.text.push_str(&said);
            }
        }
    }
    track.extend(open);
    track.retain(|line| !line.text.is_empty());
    track
}

fn times(row: &str) -> Option<(f64, f64)> {
    let (start, end) = row.split_once("-->")?;
    // VTT can say where to show the line after its times.
    Some((seconds(start)?, seconds(end.split_whitespace().next()?)?))
}

fn seconds(text: &str) -> Option<f64> {
    text.trim().split(':').try_fold(0.0, |total, part| {
        let part: f64 = part.replace(',', ".").parse().ok()?;
        Some(total * 60.0 + part)
    })
}

/// A row without the tags of SRT ("<i>") and of ASS ("{\an8}").
fn plain(row: &str) -> String {
    let mut output = String::with_capacity(row.len());
    let mut closing = None;
    for (at, c) in row.char_indices() {
        match (closing, c) {
            (Some(end), c) if c == end => closing = None,
            (Some(_), _) => {}
            (None, '<') if row[at..].contains('>') => closing = Some('>'),
            (None, '{') if row[at..].contains('}') => closing = Some('}'),
            (None, c) => output.push(c),
        }
    }
    output.trim().to_string()
}

/// Where the text read from inside `media` is kept. Another file under the same
/// name has another one.
fn cache_path(media: &Path) -> Option<PathBuf> {
    let data = fs::metadata(media).ok()?;
    let time = data.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let name = format!("{}\n{}\n{time}", media.display(), data.len());
    let hash: String =
        Sha256::digest(name).iter().take(16).map(|byte| format!("{byte:02x}")).collect();
    Some(subs::data_dir().join("dialogue").join(format!("{hash}.json")))
}

/// `None` when nobody looked inside the video yet, no lines when it has none.
fn cached(media: &Path) -> Option<Track> {
    serde_json::from_slice(&fs::read(cache_path(media)?).ok()?).ok()
}

/// The text of the subtitles inside `media`, read the first time and kept.
pub fn embedded(media: &Path, cancel: &Arc<AtomicBool>) -> Result<Track, String> {
    if let Some(track) = cached(media) {
        return Ok(track);
    }
    let track = match source(media, cancel)? {
        Some(source) => translate::read(media, &source, cancel, &|_| {})?,
        None => Track::new(),
    };
    if let Some(file) = cache_path(media) {
        let saved = file.parent().map(fs::create_dir_all).transpose().and_then(|_| {
            fs::write(&file, serde_json::to_vec(&track).unwrap_or_default())
        });
        if let Err(err) = saved {
            eprintln!("Vitral: cannot keep the text of {}: {err}", media.display());
        }
    }
    Ok(track)
}

/// The subtitle with text that `media` has, if any.
fn source(media: &Path, cancel: &AtomicBool) -> Result<Option<translate::Source>, String> {
    let player = Player::new_probe()?;
    player.load_file(&media.to_string_lossy(), "replace")?;
    for _ in 0..200 {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        if player.get_string("file-format").is_some() {
            return Ok(translate::source(&player.get_string("track-list").unwrap_or_default()));
        }
        if let Some(Err(err)) = player.file_ended() {
            return Err(err);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err("the video does not open".into())
}

/// Everything `media` says that can be known without listening to it.
pub fn read(media: &Path, cancel: &Arc<AtomicBool>) -> Vec<Track> {
    let tracks = known(media);
    if !tracks.is_empty() {
        return tracks;
    }
    match embedded(media, cancel) {
        Ok(track) if !track.is_empty() => vec![track],
        Ok(_) => Vec::new(),
        Err(err) => {
            eprintln!("Vitral: cannot read the subtitles of {}: {err}", media.display());
            Vec::new()
        }
    }
}

/// The text in a language of the preferences, or the first one there is.
pub fn in_language(mut tracks: Vec<Track>, language: &str) -> Track {
    let wanted = translate::language::model_code(language);
    let known = |track: &Track| translate::language::detect(track) == Some(wanted);
    // A single one needs no reading to tell its language.
    let index = if tracks.len() > 1 { tracks.iter().position(known) } else { None };
    if tracks.is_empty() { Track::new() } else { tracks.swap_remove(index.unwrap_or(0)) }
}

/// Writes down what `media` says by listening to it.
pub fn listen(
    pack: &Pack,
    media: &Path,
    cancel: &AtomicBool,
    progress: &dyn Fn(f64, &str),
) -> Result<Vec<Track>, String> {
    subs::generate(pack, media, cancel, progress)?;
    Ok(known(media))
}

/// A text ready to be searched: only its letters and digits, all of them in their
/// plain form, so accents, capitals, signs and line breaks do not matter.
pub struct Searchable {
    lines: Track,
    letters: Vec<char>,
    /// Whether a word starts at each letter.
    starts: Vec<bool>,
    /// The first letter of each line.
    offsets: Vec<usize>,
}

/// A place where the words are said.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub start: f64,
    pub text: String,
}

impl Searchable {
    pub fn new(lines: Track) -> Self {
        let mut this =
            Self { lines: Vec::new(), letters: Vec::new(), starts: Vec::new(), offsets: Vec::new() };
        for line in &lines {
            this.offsets.push(this.letters.len());
            for (letter, start) in fold(&line.text) {
                this.letters.push(letter);
                this.starts.push(start);
            }
        }
        this.lines = lines;
        this
    }

    fn line_at(&self, letter: usize) -> usize {
        self.offsets.partition_point(|offset| *offset <= letter).saturating_sub(1)
    }

    /// The lines that say `query`, even when it goes on in the next one. When
    /// nobody says exactly that, those with all its words close together.
    pub fn find(&self, query: &str) -> Vec<Hit> {
        let wanted: Vec<char> = fold(query).into_iter().map(|(letter, _)| letter).collect();
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut found: BTreeMap<usize, usize> = BTreeMap::new();
        for at in 0..self.letters.len().saturating_sub(wanted.len() - 1) {
            if self.starts[at] && self.letters[at..].starts_with(&wanted) {
                let last = self.line_at(at + wanted.len() - 1);
                found.entry(self.line_at(at)).or_insert(last);
            }
        }
        if found.is_empty() {
            found = self.near(query);
        }
        found.into_iter().map(|(first, last)| self.hit(first, last)).collect()
    }

    fn near(&self, query: &str) -> BTreeMap<usize, usize> {
        let words: Vec<Vec<char>> = query
            .split_whitespace()
            .map(|word| fold(word).into_iter().map(|(letter, _)| letter).collect())
            .filter(|word: &Vec<char>| !word.is_empty())
            .collect();
        if words.len() < 2 {
            return BTreeMap::new();
        }
        let says = |line: usize, word: &[char]| {
            let end = self.offsets.get(line + 1).copied().unwrap_or(self.letters.len());
            (self.offsets[line]..end)
                .any(|at| self.starts[at] && self.letters[at..end].starts_with(word))
        };
        let mut found = BTreeMap::new();
        for line in 0..self.lines.len() {
            let last = match self.lines.get(line + 1) {
                Some(next) if next.start - self.lines[line].start < TOGETHER => line + 1,
                _ => line,
            };
            let all = words.iter().all(|word| says(line, word) || says(last, word));
            // Unless the next line has them all and will be found by itself.
            if all && words.iter().any(|word| says(line, word)) {
                let alone = words.iter().all(|word| says(line, word));
                if alone || !words.iter().all(|word| says(last, word)) {
                    found.insert(line, if alone { line } else { last });
                }
            }
        }
        found
    }

    fn hit(&self, first: usize, last: usize) -> Hit {
        let text: Vec<&str> =
            self.lines[first..=last].iter().flat_map(|line| line.text.lines()).collect();
        Hit { start: self.lines[first].start, text: text.join(" ") }
    }
}

/// The letters and digits of a text in their plain form, and whether each one starts
/// a word. Chinese and Japanese do not separate theirs, so any letter does.
fn fold(text: &str) -> Vec<(char, bool)> {
    let mut letters = Vec::with_capacity(text.len());
    let mut start = true;
    for c in text.chars() {
        if ('\u{300}'..='\u{36f}').contains(&c) || matches!(c, '\'' | '’') {
            continue;
        }
        if !c.is_alphanumeric() {
            start = true;
            continue;
        }
        let wide = matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}');
        for c in c.to_lowercase().filter(|c| !('\u{300}'..='\u{36f}').contains(c)) {
            letters.push((base(c), start || wide));
            start = false;
        }
    }
    letters
}

/// The letter without its accent.
fn base(c: char) -> char {
    const FAMILIES: [(char, &str); 17] = [
        ('a', "áàâäãåāăą"), ('c', "çćčĉ"), ('d', "ďđ"), ('e', "éèêëēėęě"), ('g', "ğģĝ"),
        ('i', "íìîïīįı"), ('k', "ķ"), ('l', "łľļĺ"), ('n', "ñńňņ"), ('o', "óòôöõøōő"),
        ('r', "řŕ"), ('s', "śšşș"), ('t', "ťţț"), ('u', "úùûüūůűų"), ('y', "ýÿ"),
        ('z', "źžż"), ('е', "ё"),
    ];
    if c.is_ascii() {
        return c;
    }
    FAMILIES.iter().find(|(_, family)| family.contains(c)).map_or(c, |(plain, _)| *plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: f64, text: &str) -> Line {
        Line { text: text.into(), start, end: Some(start + 1.0) }
    }

    fn starts(text: &Searchable, query: &str) -> Vec<f64> {
        text.find(query).into_iter().map(|hit| hit.start).collect()
    }

    #[test]
    fn accents_capitals_and_line_breaks_do_not_matter() {
        let text = Searchable::new(vec![
            line(1.0, "¿Dónde está\nel niño?"),
            line(2.0, "I don't think so,"),
            line(3.0, "my friend. Not now."),
            line(4.0, "Nowhere to go"),
        ]);
        assert_eq!(starts(&text, "donde esta el NINO"), [1.0]);
        assert_eq!(starts(&text, "dont think"), [2.0]);
        // Over two subtitles.
        let hits = text.find("so my friend");
        assert_eq!(hits, [Hit { start: 2.0, text: "I don't think so, my friend. Not now.".into() }]);
        // The last word may still be half written, but no word starts in its middle.
        assert_eq!(starts(&text, "now"), [3.0, 4.0]);
        assert_eq!(starts(&text, "where"), [] as [f64; 0]);
        assert_eq!(starts(&text, "  ¿? "), [] as [f64; 0]);
    }

    #[test]
    fn words_in_another_order_are_found_when_the_phrase_is_not() {
        let text = Searchable::new(vec![
            line(1.0, "The money is gone"),
            line(2.0, "Who took it?"),
            line(8.0, "Money, money"),
            line(9.0, "He took all"),
        ]);
        assert_eq!(starts(&text, "took money"), [1.0, 8.0]);
        assert_eq!(starts(&text, "money took dog"), [] as [f64; 0]);
    }

    #[test]
    fn languages_without_spaces_are_searched_too() {
        let text = Searchable::new(vec![line(1.0, "何を言っているのか分からない")]);
        assert_eq!(starts(&text, "分からない"), [1.0]);
        let text = Searchable::new(vec![line(1.0, "Ещё раз"), line(2.0, "무슨 말인지")]);
        assert_eq!(starts(&text, "еще"), [1.0]);
        assert_eq!(starts(&text, "말인지"), [2.0]);
    }

    #[test]
    fn subtitle_files_are_read_without_their_formatting() {
        let srt = "\u{feff}1\r\n00:00:01,500 --> 00:00:02,000\r\n<i>Hi</i>,\r\n{\\an8}you\r\n\r\n2\r\n01:00:00,000 --> 01:00:01,000\r\n1984\r\n\r\n3\r\n01:00:02,000 --> 01:00:03,000\r\n2 < 3\r\n";
        let track = parse(srt.as_bytes());
        let read: Vec<_> = track.iter().map(|line| (line.start, line.text.as_str())).collect();
        assert_eq!(read, [(1.5, "Hi,\nyou"), (3600.0, "1984"), (3602.0, "2 < 3")]);
        let vtt = "WEBVTT\n\n00:05.000 --> 00:06.000 line:0\nHello\n";
        assert_eq!(parse(vtt.as_bytes()), [line(5.0, "Hello")]);
        // "año" as Windows writes it.
        let old = b"1\n00:00:01,000 --> 00:00:02,000\na\xf1o\n";
        assert_eq!(parse(old)[0].text, "año");
    }

    #[test]
    fn each_video_gets_its_own_files() {
        let dir = std::env::temp_dir().join(format!("vitral-dialogue-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for name in ["Show.mkv", "Show.2.mkv", "Show.srt", "Show.auto.es.srt", "Show.2.auto.srt", "Showtime.srt"] {
            fs::write(dir.join(name), "1\n00:00:01,000 --> 00:00:02,000\nx\n").unwrap();
        }
        let names = |media: &str| -> Vec<String> {
            beside(&dir, &dir.join(media))
                .iter()
                .map(|file| file.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(names("Show.mkv"), ["Show.auto.es.srt", "Show.srt"]);
        assert_eq!(names("Show.2.mkv"), ["Show.2.auto.srt"]);
        assert_eq!(known(&dir.join("Show.mkv")).len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }
}
