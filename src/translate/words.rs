// Translates single words while a video plays, on a thread that keeps the models loaded.
// SPDX-License-Identifier: GPL-3.0-or-later

use super::{language, models, text};
use fxtranslate::engine::Engine;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;

pub struct Question {
    pub word: String,
    /// The subtitle it belongs to. Its language is only worked out once.
    pub track: String,
    /// The `sub-lines` of libmpv, which tell the language.
    pub lines: String,
    /// A language of the preferences.
    pub target: String,
}

pub enum Answer {
    /// The models are not on this PC yet.
    Downloading,
    Done(Result<String, String>),
}

/// Asks from any thread. The models go away with this.
pub struct Words {
    questions: Sender<Question>,
    cancel: Arc<AtomicBool>,
}

impl Words {
    /// `answer` runs on another thread, with the word that was asked.
    pub fn new(answer: impl Fn(&str, Answer) + Send + 'static) -> Self {
        let (questions, asked) = channel::<Question>();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        std::thread::spawn(move || {
            let mut loaded: Option<(String, String, Vec<Engine>)> = None;
            while let Ok(mut question) = asked.recv() {
                // Only the last word clicked still matters.
                while let Ok(newer) = asked.try_recv() {
                    question = newer;
                }
                let word = question.word.clone();
                let known = loaded.as_ref().is_some_and(|(track, target, _)| {
                    *track == question.track && *target == question.target
                });
                if !known {
                    loaded = None;
                    match load(&question, &stop, &|| answer(&word, Answer::Downloading)) {
                        Ok(engines) => loaded = Some((question.track, question.target, engines)),
                        Err(err) => {
                            answer(&word, Answer::Done(Err(err)));
                            continue;
                        }
                    }
                }
                let Some((_, _, engines)) = &loaded else { continue };
                let translated = catch_unwind(AssertUnwindSafe(|| {
                    engines.iter().fold(word.clone(), |word, engine| {
                        engine
                            .translate_batch(&[word.as_str()])
                            .first()
                            .map(|text| text::join_bytes(text))
                            .unwrap_or_default()
                    })
                }));
                // Signs that the model adds to a word that stands alone.
                let translated = translated
                    .map(|text| text.trim_matches(|c: char| !c.is_alphanumeric()).to_string());
                let translated = translated.map_err(|_| "the translation engine failed".to_string());
                answer(&word, Answer::Done(translated));
            }
        });
        Self { questions, cancel }
    }

    pub fn ask(&self, question: Question) {
        let _ = self.questions.send(question);
    }
}

impl Drop for Words {
    fn drop(&mut self) {
        self.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

fn load(
    question: &Question,
    cancel: &Arc<AtomicBool>,
    downloading: &dyn Fn(),
) -> Result<Vec<Engine>, String> {
    let from = language::detect(&text::lines(&question.lines))
        .ok_or("cannot tell the language of the subtitles")?;
    let route = models::route(from, language::model_code(&question.target))?;
    if !models::ready(&route) {
        downloading();
        models::fetch(&route, cancel, &|_| {})?;
    }
    route.iter().map(|pair| models::load(*pair)).collect()
}

/// A line cut in pieces, and whether each one is a word that can be looked up.
/// Together they are the whole line.
pub fn split(line: &str) -> Vec<(&str, bool)> {
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut inside = None;
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    for (index, (at, c)) in chars.iter().enumerate() {
        let joined = matches!(c, '\'' | '’' | '-')
            && index > 0
            && chars[index - 1].1.is_alphanumeric()
            && chars.get(index + 1).is_some_and(|(_, next)| next.is_alphanumeric());
        // Accents can be characters of their own.
        let word = c.is_alphanumeric() || joined || ('\u{300}'..='\u{36f}').contains(c);
        if inside.is_some_and(|inside| inside != word) {
            pieces.push((&line[start..*at], inside == Some(true)));
            start = *at;
        }
        inside = Some(word);
    }
    if let Some(inside) = inside {
        pieces.push((&line[start..], inside));
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_cut_into_words_without_losing_anything() {
        let line = "“Don't,” she said - well-known…\n¿Año 1984?";
        let pieces = split(line);
        let words: Vec<&str> = pieces.iter().filter(|(_, word)| *word).map(|(text, _)| *text).collect();
        assert_eq!(words, ["Don't", "she", "said", "well-known", "Año", "1984"]);
        assert_eq!(pieces.iter().map(|(text, _)| *text).collect::<String>(), line);
        assert!(split("").is_empty());
    }

    #[test]
    fn a_word_whose_language_is_unknown_gets_an_answer() {
        let (sender, answers) = channel();
        let words = Words::new(move |word, answer| {
            if let Answer::Done(result) = answer {
                let _ = sender.send((word.to_string(), result));
            }
        });
        words.ask(Question {
            word: "x".into(),
            track: "1".into(),
            lines: "[]".into(),
            target: "es".into(),
        });
        let (word, result) = answers.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        assert_eq!(word, "x");
        assert!(result.unwrap_err().contains("language"));
    }
}
