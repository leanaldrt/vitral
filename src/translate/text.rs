// The text of subtitles around the translation: the lines libmpv lists, the
// sentences to translate, and the SRT file at the end.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::subs::{srt_timestamp, wrap_cue};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// How long a line without an end stays.
const OPEN_LINE: f64 = 4.0;
/// Two equal lines this close are one: signs are often written frame by frame.
const SAME_LINE_GAP: f64 = 0.1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    pub start: f64,
    #[serde(default)]
    pub end: Option<f64>,
}

/// The lines in the `sub-lines` property of libmpv, in order, without the ones that
/// say nothing and with repeated ones joined.
pub fn lines(json: &str) -> Vec<Line> {
    let mut all: Vec<Line> = serde_json::from_str(json).unwrap_or_default();
    all.retain(|line| line.text.chars().any(char::is_alphabetic));
    all.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut kept: Vec<Line> = Vec::new();
    let mut last: HashMap<String, usize> = HashMap::new();
    for mut line in all {
        line.text = line.text.trim().to_string();
        let end = line.end.unwrap_or(line.start + OPEN_LINE);
        line.end = Some(end);
        if let Some(earlier) = last.get(&line.text).map(|index| &mut kept[*index]) {
            let until = earlier.end.unwrap_or(earlier.start);
            if line.start <= until + SAME_LINE_GAP {
                earlier.end = Some(until.max(end));
                continue;
            }
        }
        last.insert(line.text.clone(), kept.len());
        kept.push(line);
    }
    kept
}

/// What one speaker says in a subtitle.
#[derive(Debug, PartialEq)]
pub struct Turn {
    /// Written with a dash because another speaker shares the subtitle.
    pub dash: bool,
    pub sentences: Vec<String>,
}

/// Splits a subtitle into speakers and sentences. The model was trained on single
/// sentences and drops some when it gets several at once.
pub fn turns(text: &str) -> Vec<Turn> {
    let mut spoken: Vec<(bool, String)> = Vec::new();
    for row in text.lines().map(str::trim).filter(|row| !row.is_empty()) {
        let said = row.trim_start_matches(['-', '–', '—', '‐']).trim_start();
        let dash = said.len() < row.len();
        match spoken.last_mut() {
            Some((_, before)) if !dash => {
                if !before.chars().last().is_some_and(is_cjk) {
                    before.push(' ');
                }
                before.push_str(said);
            }
            _ => spoken.push((dash, said.to_string())),
        }
    }
    spoken
        .into_iter()
        .map(|(dash, said)| Turn { dash, sentences: sentences(&said) })
        .collect()
}

fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}')
}

fn sentences(text: &str) -> Vec<String> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut found = Vec::new();
    let mut start = 0;
    let mut index = 0;
    while index < chars.len() {
        let (_, c) = chars[index];
        index += 1;
        let wide = matches!(c, '。' | '！' | '？' | '｡');
        if !wide && !matches!(c, '.' | '!' | '?' | '…') {
            continue;
        }
        // The rest of "?!" or "...", and the quotes that close here.
        while index < chars.len()
            && matches!(
                chars[index].1,
                '.' | '!' | '?' | '…' | '。' | '！' | '？' | '"' | '\'' | '”' | '’' | '»' | ')' | '」' | '』' | '）'
            )
        {
            index += 1;
        }
        let end = chars.get(index).map_or(text.len(), |(at, _)| *at);
        let rest = &text[end..];
        let next = rest.trim_start().chars().next();
        let ends = wide
            || (rest.starts_with(char::is_whitespace)
                && !next.is_some_and(char::is_lowercase)
                && !(c == '.' && is_abbreviation(&text[start..end])));
        if ends || rest.is_empty() {
            push_sentence(&mut found, &text[start..end]);
            start = end;
        }
    }
    push_sentence(&mut found, &text[start..]);
    found
}

fn push_sentence(found: &mut Vec<String>, text: &str) {
    let text = text.trim();
    if !text.is_empty() {
        found.push(text.to_string());
    }
}

/// Whether the text ends in a title or an initial, whose dot ends no sentence.
fn is_abbreviation(text: &str) -> bool {
    const TITLES: [&str; 18] = [
        "mr", "mrs", "ms", "dr", "st", "jr", "sr", "prof", "lt", "sgt", "capt", "gen", "col",
        "rev", "vs", "sra", "srta", "dra",
    ];
    let word = text.trim_end_matches('.').rsplit(char::is_whitespace).next().unwrap_or("");
    let word = word.trim_start_matches(|c: char| !c.is_alphanumeric());
    let single = word.chars().count() == 1 && word.chars().all(char::is_uppercase) && word != "I";
    single || TITLES.contains(&word.to_lowercase().as_str())
}

/// How far apart two subtitles of one sentence can be.
const SENTENCE_GAP: f64 = 1.0;
/// The most subtitles taken as one sentence.
const SENTENCE_LINES: usize = 3;

/// Groups the subtitles that one sentence is spread over, as numbers of lines. On its
/// own, half a sentence is translated badly.
pub fn groups(lines: &[Line]) -> Vec<usize> {
    let mut groups: Vec<usize> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let goes_on = index > 0 && groups.last().is_some_and(|count| *count < SENTENCE_LINES) && {
            let before = &lines[index - 1];
            let gap = line.start - before.end.unwrap_or(before.start);
            (0.0..=SENTENCE_GAP).contains(&gap)
                && before.text.ends_with(|c: char| c.is_alphanumeric() || c == ',')
                && !before.text.starts_with(['-', '–', '—'])
                && line.text.starts_with(char::is_lowercase)
        };
        match groups.last_mut() {
            Some(count) if goes_on => *count += 1,
            _ => groups.push(1),
        }
    }
    groups
}

/// Splits a translated sentence between its subtitles, in proportion to what each one
/// had. `None` when there are not enough words for all.
pub fn share(text: &str, weights: &[usize]) -> Option<Vec<String>> {
    let total: usize = weights.iter().sum();
    let length = text.chars().count();
    let mut parts = Vec::with_capacity(weights.len());
    let (mut start, mut taken) = (0, 0);
    for weight in &weights[..weights.len().checked_sub(1)?] {
        taken += weight;
        let ideal = length * taken / total.max(1);
        let cut = text
            .char_indices()
            .enumerate()
            .filter(|(_, (at, c))| *at > start && *c == ' ')
            // A comma nearby is a better place than the middle of a phrase.
            .min_by_key(|(position, (at, _))| {
                let pause = text[..*at].ends_with([',', ';', ':', '.', '?', '!']);
                position.abs_diff(ideal) + if pause { 0 } else { 8 }
            })
            .map(|(_, (at, _))| at)?;
        parts.push(text[start..cut].to_string());
        start = cut + 1;
    }
    parts.push(text[start..].to_string());
    parts.iter().all(|part| !part.trim().is_empty()).then_some(parts)
}

/// The model writes a character it has no piece for as its bytes: `<0xC3><0x89>l` is "Él".
pub fn join_bytes(text: &str) -> String {
    let mut joined = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("<0x") {
        joined.extend_from_slice(rest[..at].as_bytes());
        let piece = rest.get(at + 3..at + 6).filter(|piece| piece.ends_with('>'));
        match piece.and_then(|piece| u8::from_str_radix(&piece[..2], 16).ok()) {
            Some(byte) => {
                joined.push(byte);
                rest = &rest[at + 6..];
            }
            None => {
                joined.extend_from_slice(b"<0x");
                rest = &rest[at + 3..];
            }
        }
    }
    joined.extend_from_slice(rest.as_bytes());
    String::from_utf8_lossy(&joined).into_owned()
}

/// The subtitle of some speakers, with one row for each when there are several.
pub fn cue(turns: &[Turn]) -> String {
    let said = |turn: &Turn| {
        let wide = turn.sentences.iter().any(|text| text.chars().last().is_some_and(is_cjk));
        turn.sentences.join(if wide { "" } else { " " })
    };
    match turns {
        [only] if !only.dash => wrap_cue(&said(only)),
        _ => turns
            .iter()
            .map(|turn| format!("{}{}", if turn.dash { "- " } else { "" }, said(turn)))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

pub fn srt(lines: &[Line]) -> String {
    let mut output = String::new();
    for (index, line) in lines.iter().enumerate() {
        output.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            index + 1,
            srt_timestamp(line.start),
            srt_timestamp(line.end.unwrap_or(line.start + OPEN_LINE)),
            line.text
        ));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, start: f64, end: f64) -> Line {
        Line { text: text.into(), start, end: Some(end) }
    }

    #[test]
    fn lines_are_sorted_and_repeated_ones_joined() {
        let json = r#"[{"text":"Later","start":9},
            {"text":"Sign","start":1.0,"end":1.04},{"text":"♪ ♪","start":1,"end":2},
            {"text":"Hi","start":1.02,"end":3},{"text":"Sign","start":1.04,"end":1.08},
            {"text":"Sign","start":5,"end":6}]"#;
        let expected = [
            line("Sign", 1.0, 1.08),
            line("Hi", 1.02, 3.0),
            line("Sign", 5.0, 6.0),
            line("Later", 9.0, 13.0),
        ];
        assert_eq!(lines(json), expected);
        assert_eq!(lines("nonsense"), []);
    }

    fn split(text: &str) -> Vec<Vec<String>> {
        turns(text).into_iter().map(|turn| turn.sentences).collect()
    }

    #[test]
    fn a_subtitle_is_split_into_sentences() {
        assert_eq!(split("Are you OK? You look\npale."), [["Are you OK?", "You look pale."]]);
        assert_eq!(split("Mr. Smith called J. Doe. Go!"), [["Mr. Smith called J. Doe.", "Go!"]]);
        assert_eq!(split("Wait... what?!"), [["Wait... what?!"]]);
        assert_eq!(split("\"Stop.\" Now 3.14 it is"), [["\"Stop.\"", "Now 3.14 it is"]]);
        assert_eq!(split("待って。\nどこ？行く"), [["待って。", "どこ？", "行く"]]);
        assert_eq!(split("So did I. Yes."), [["So did I.", "Yes."]]);
    }

    #[test]
    fn each_speaker_keeps_a_row() {
        let spoken = turns("- Where?\n- Over there,\nbehind you.");
        assert_eq!(spoken.len(), 2);
        assert_eq!(cue(&spoken), "- Where?\n- Over there, behind you.");
        assert_eq!(cue(&turns("- Alone.")), "- Alone.");
    }

    #[test]
    fn a_long_subtitle_takes_two_rows() {
        let text = "This one is far too long to stay in one row of the screen.";
        assert_eq!(cue(&turns(text)).lines().count(), 2);
    }

    #[test]
    fn a_sentence_over_several_subtitles_is_one_group() {
        let subtitles = [
            line("I thought that if we waited", 0.0, 1.0),
            line("long enough,", 1.1, 2.0),
            line("he would come back.", 2.1, 3.0),
            line("so what?", 3.1, 4.0),
            line("Yes", 4.1, 5.0),
            line("Never", 5.1, 6.0),
            line("in my life", 9.0, 10.0),
            line("- Who", 10.1, 11.0),
            line("knows", 11.1, 12.0),
        ];
        assert_eq!(groups(&subtitles), [3, 1, 1, 1, 1, 1, 1]);
        assert_eq!(groups(&vec![line("and on", 0.0, 0.0); 4]), [3, 1]);
        assert_eq!(groups(&[]), [] as [usize; 0]);
    }

    #[test]
    fn a_translated_sentence_is_shared_between_its_subtitles() {
        let text = "Pensé que si esperábamos lo suficiente, volvería con nosotros.";
        let parts = share(text, &[38, 25]).unwrap();
        assert_eq!(parts, ["Pensé que si esperábamos lo suficiente,", "volvería con nosotros."]);
        assert_eq!(share("uno dos tres", &[4, 4, 4]).unwrap(), ["uno", "dos", "tres"]);
        assert_eq!(share("uno dos", &[4, 4, 4]), None);
        assert_eq!(share("uno", &[4]).unwrap(), ["uno"]);
    }

    #[test]
    fn characters_written_as_bytes_are_joined() {
        assert_eq!(join_bytes("<0xC3><0x81>brelo, <0xC3><0x89>l"), "Ábrelo, Él");
        assert_eq!(join_bytes("a <0xZZ> <0x"), "a <0xZZ> <0x");
        assert_eq!(join_bytes("<0xé>"), "<0xé>");
    }

    #[test]
    fn the_file_keeps_the_times() {
        let expected = "1\n00:00:01,500 --> 00:01:02,000\nHola\n\n";
        assert_eq!(srt(&[line("Hola", 1.5, 62.0)]), expected);
    }
}
