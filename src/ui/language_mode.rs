// Language mode: two subtitles at once, the one of the video with words that can be
// clicked to translate them, and the one of the user's language below it.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::{tr, tr_message, tr_with};
use crate::mpv::Player;
use crate::settings::Settings;
use crate::subs;
use crate::translate::words::{self, Answer, Question, Words};
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

/// What the strip needs to get a subtitle that is missing: a translation to the
/// language, or a transcription without one.
pub type GetSubtitle = Box<dyn Fn(Option<String>)>;

pub struct LanguageMode {
    pub widget: gtk::Box,
    player: Rc<Player>,
    settings: Rc<RefCell<Settings>>,
    on: Cell<bool>,
    said: gtk::Label,
    meaning: gtk::Label,
    word: gtk::Label,
    tools: gtk::Box,
    get: gtk::Button,
    get_subtitle: GetSubtitle,
    /// What is on the labels.
    shown: RefCell<(String, String)>,
    /// The word whose translation is awaited or on screen.
    asked: RefCell<Option<String>>,
    /// The tracks that the subtitles were chosen from.
    tracks: RefCell<(String, String)>,
    /// The file whose generated subtitles were looked for.
    looked: RefCell<String>,
    pair: Cell<Pair>,
    /// Loads its models with the first word.
    words: RefCell<Option<Words>>,
    answers: UnboundedSender<(String, Answer)>,
}

impl LanguageMode {
    pub fn new(
        player: Rc<Player>,
        settings: Rc<RefCell<Settings>>,
        get_subtitle: impl Fn(Option<String>) + 'static,
    ) -> Rc<Self> {
        let label = |class: &str| {
            let label = gtk::Label::new(None);
            label.add_css_class(class);
            label.set_wrap(true);
            label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            label.set_justify(gtk::Justification::Center);
            label.set_visible(false);
            label
        };
        let word = label("language-word");
        word.set_halign(gtk::Align::Center);
        let said = label("language-said");
        let meaning = label("language-meaning");
        let lines = gtk::Box::new(gtk::Orientation::Vertical, 2);
        lines.set_halign(gtk::Align::Center);
        lines.append(&said);
        lines.append(&meaning);

        let again = gtk::Button::with_label(tr("Repeat slower (R)"));
        again.set_action_name(Some("win.repeat-line"));
        let get = gtk::Button::with_label(tr("Get the other subtitle"));
        let leave = gtk::Button::with_label(tr("Leave language mode"));
        leave.set_action_name(Some("win.language-mode"));
        let tools = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        tools.set_halign(gtk::Align::Center);
        tools.add_css_class("language-tools");
        for button in [&again, &get, &leave] {
            tools.append(button);
        }

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 8);
        widget.add_css_class("language");
        widget.set_halign(gtk::Align::Center);
        widget.set_valign(gtk::Align::End);
        widget.set_visible(false);
        // The lines come last: what shows up above them does not move their words
        // away from the pointer.
        widget.append(&tools);
        widget.append(&word);
        widget.append(&lines);

        let (answers, mut answered) = unbounded_channel::<(String, Answer)>();
        let this = Rc::new(Self {
            widget,
            player,
            settings,
            on: Cell::new(false),
            said,
            meaning,
            word,
            tools,
            get,
            get_subtitle: Box::new(get_subtitle),
            shown: RefCell::default(),
            asked: RefCell::default(),
            tracks: RefCell::default(),
            looked: RefCell::default(),
            pair: Cell::default(),
            words: RefCell::default(),
            answers,
        });
        {
            let mode = Rc::downgrade(&this);
            this.said.connect_activate_link(move |_, link| {
                if let Some(mode) = mode.upgrade() {
                    mode.ask(link);
                }
                glib::Propagation::Stop
            });
        }
        // GTK offers to copy the address of a link in a menu, which would be the word
        // as an address, in a window of its own.
        let secondary = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        secondary.connect_pressed(|click, _, _, _| {
            click.set_state(gtk::EventSequenceState::Claimed);
        });
        this.said.add_controller(secondary);
        {
            let mode = Rc::downgrade(&this);
            this.get.connect_clicked(move |_| {
                if let Some(mode) = mode.upgrade() {
                    mode.get_missing();
                }
            });
        }
        let mode = Rc::downgrade(&this);
        glib::spawn_future_local(async move {
            while let Some((word, answer)) = answered.recv().await {
                let Some(mode) = mode.upgrade() else { return };
                mode.answer(&word, answer);
            }
        });
        this
    }

    pub fn is_on(&self) -> bool {
        self.on.get()
    }

    pub fn set_on(&self, on: bool) {
        if self.on.replace(on) == on {
            return;
        }
        self.tracks.take();
        self.looked.take();
        if on {
            self.choose_tracks();
            if self.pair.get().is_incomplete() {
                self.get_missing();
            }
        } else {
            self.words.take();
            self.clear_word();
            self.widget.set_visible(false);
            let _ = self.player.set_property_string("secondary-sid", "no");
            let _ = self.player.set_property_string("sub-visibility", "yes");
        }
        self.update(true);
    }

    /// Shows what is said now. The tools go away with the bars.
    pub fn update(&self, bars: bool) {
        if !self.on.get() {
            return;
        }
        self.choose_tracks();
        let pair = self.pair.get();
        if pair == Pair::default() {
            self.widget.set_visible(false);
            return;
        }
        self.widget.set_visible(true);
        if self.tools.is_visible() != bars {
            self.tools.set_visible(bars);
        }
        self.get.set_visible(pair.is_incomplete());
        let text = |property: &str, track: Option<i64>| {
            let text = track.and_then(|_| self.player.get_string(property)).unwrap_or_default();
            text.trim().to_string()
        };
        // With one subtitle only, it is the main one of libmpv.
        let (said, meaning) = match (pair.said, pair.meaning) {
            (None, meaning) => (String::new(), text("sub-text", meaning)),
            (said, meaning) => (text("sub-text", said), text("secondary-sub-text", meaning)),
        };
        let now = (said, meaning);
        if *self.shown.borrow() == now {
            return;
        }
        // The word stays while the line is only gone because of a pause in the talk.
        if !now.0.is_empty() {
            self.clear_word();
        }
        self.said.set_markup(&links(&now.0));
        self.said.set_visible(!now.0.is_empty());
        self.meaning.set_text(&now.1);
        self.meaning.set_visible(!now.1.is_empty());
        self.shown.replace(now);
    }

    fn native(&self) -> String {
        self.settings.borrow().subtitle_language()
    }

    fn choose_tracks(&self) {
        let path = self.player.get_string("path").unwrap_or_default();
        let list = self.player.get_string("track-list").unwrap_or_default();
        let now = (path, list);
        if *self.tracks.borrow() == now {
            return;
        }
        let (path, list) = &now;
        let native = self.native();
        let pair = Pair::of(&tracks(list), &native, audio_language(list).as_deref());
        // What was generated before for this video may not be loaded.
        if pair.is_incomplete() && !path.is_empty() && !path.contains("://") && *self.looked.borrow() != *path {
            self.looked.replace(path.clone());
            let media = Path::new(path);
            for (wanted, kind) in
                [(pair.said, "auto".to_string()), (pair.meaning, format!("auto.{native}"))]
            {
                let file = subs::subtitle_path(media, &kind);
                let file = file.to_string_lossy();
                if wanted.is_none() && Path::new(&*file).is_file() && !list.contains(&*json_text(&file)) {
                    let _ = self.player.command(&["sub-add", &file, "auto"]);
                }
            }
        }
        self.pair.set(pair);
        let id = |track: Option<i64>| track.map_or("no".to_string(), |id| id.to_string());
        let (main, second) = match (pair.said, pair.meaning) {
            (None, meaning) => (meaning, None),
            both => both,
        };
        if main.is_some() {
            // libmpv does not take one track twice.
            let _ = self.player.set_property_string("secondary-sid", "no");
            let _ = self.player.set_property_string("sid", &id(main));
            let _ = self.player.set_property_string("secondary-sid", &id(second));
        }
        // Subtitles that are pictures can only be drawn by libmpv.
        let visible = if main.is_some() { "no" } else { "yes" };
        let _ = self.player.set_property_string("sub-visibility", visible);
        let _ = self.player.set_property_string("secondary-sub-visibility", "no");
        self.tracks.replace(now);
    }

    /// Without the original, listening to the video gives it. Its translation needs it.
    fn get_missing(&self) {
        let pair = self.pair.get();
        let only_original_missing = pair.said.is_none() && pair.meaning.is_some();
        (self.get_subtitle)((!only_original_missing).then(|| self.native()));
    }

    fn ask(&self, link: &str) {
        let Some(word) = link.strip_prefix("word:").and_then(|n| n.parse::<usize>().ok()) else {
            return;
        };
        let said = self.shown.borrow().0.clone();
        let Some((word, _)) = words::split(&said).get(word).copied() else { return };
        let _ = self.player.set_flag("pause", true);
        self.asked.replace(Some(word.into()));
        self.say(word, "…");
        let mut words = self.words.borrow_mut();
        let words = words.get_or_insert_with(|| {
            let answers = self.answers.clone();
            Words::new(move |word, answer| {
                let _ = answers.send((word.into(), answer));
            })
        });
        let path = self.player.get_string("path").unwrap_or_default();
        words.ask(Question {
            word: word.into(),
            track: format!("{path}\n{:?}", self.pair.get().said),
            lines: self.player.get_string("sub-lines").unwrap_or_default(),
            target: self.native(),
        });
    }

    fn answer(&self, word: &str, answer: Answer) {
        if self.asked.borrow().as_deref() != Some(word) {
            return;
        }
        match answer {
            Answer::Downloading => self.say(word, tr("Downloading the language model")),
            Answer::Done(Ok(meaning)) => self.say(word, &meaning),
            Answer::Done(Err(err)) => {
                eprintln!("Vitral: cannot translate the word: {err}");
                // The address of a failed download says nothing to the reader.
                let reason = err.split(": http").next().unwrap_or(&err);
                self.say(word, &tr_with("Not translated: {}", tr_message(reason)));
            }
        }
    }

    fn say(&self, word: &str, meaning: &str) {
        let escape = glib::markup_escape_text;
        self.word.set_markup(&format!("<b>{}</b>   {}", escape(word), escape(meaning)));
        self.word.set_visible(true);
    }

    fn clear_word(&self) {
        self.asked.take();
        self.word.set_visible(false);
    }
}

fn json_text(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// The line with each of its words as a link.
fn links(line: &str) -> String {
    words::split(line)
        .iter()
        .enumerate()
        .map(|(index, (text, word))| {
            let text = glib::markup_escape_text(text);
            if *word { format!("<a href=\"word:{index}\">{text}</a>") } else { text.into() }
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Track {
    id: i64,
    /// Two letters, if anything tells them.
    language: Option<String>,
    /// On screen as the main subtitle.
    selected: bool,
}

/// The subtitles to show, as numbers of their tracks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pair {
    said: Option<i64>,
    meaning: Option<i64>,
}

impl Pair {
    fn is_incomplete(self) -> bool {
        self.said.is_none() || self.meaning.is_none()
    }

    fn of(tracks: &[Track], native: &str, audio: Option<&str>) -> Self {
        let native = short(native);
        let is_native = |track: &&Track| track.language.as_deref() == Some(native.as_str());
        let mut meanings = tracks.iter().filter(is_native);
        let meaning = meanings.clone().find(|track| track.selected).or_else(|| meanings.next());
        // The one that the user chose, the one of the voices, a known one, any.
        let said = tracks.iter().filter(|track| !is_native(track)).min_by_key(|track| {
            let voices = audio.is_some() && track.language.as_deref() == audio;
            (!track.selected, !voices, track.language.is_none())
        });
        Self { said: said.map(|track| track.id), meaning: meaning.map(|track| track.id) }
    }
}

/// The subtitles with text in the `track-list` of libmpv.
fn tracks(list: &str) -> Vec<Track> {
    let list: serde_json::Value = serde_json::from_str(list).unwrap_or_default();
    let pictures = ["hdmv_pgs", "dvd_sub", "dvb_sub", "xsub"];
    list.as_array()
        .into_iter()
        .flatten()
        .filter(|track| {
            let codec = track["codec"].as_str().unwrap_or_default();
            // The forced ones only have the signs and the foreign parts.
            track["type"] == "sub"
                && track["forced"] != true
                && !pictures.iter().any(|kind| codec.starts_with(kind))
        })
        .filter_map(|track| {
            let named = track["external-filename"].as_str().and_then(language_of_file);
            Some(Track {
                id: track["id"].as_i64()?,
                language: named.or_else(|| track["lang"].as_str().map(short)),
                selected: track["selected"] == true && track["main-selection"].as_i64() != Some(1),
            })
        })
        .collect()
}

fn audio_language(list: &str) -> Option<String> {
    let list: serde_json::Value = serde_json::from_str(list).ok()?;
    let audio = list.as_array()?.iter().find(|it| it["type"] == "audio" && it["selected"] == true)?;
    audio["lang"].as_str().map(short)
}

/// "Film.es.srt" is in Spanish, and so is "Film.auto.es.srt".
fn language_of_file(file: &str) -> Option<String> {
    let stem = Path::new(file).file_stem()?.to_str()?;
    let (_, tag) = stem.rsplit_once('.')?;
    let known = crate::opensubtitles::LANGUAGES.iter().any(|(code, _)| short(code) == short(tag));
    known.then(|| short(tag))
}

/// The two letters of a language, from any of the ways to write it.
fn short(code: &str) -> String {
    const LONG: &[(&str, &str)] = &[
        ("spa", "es"), ("eng", "en"), ("por", "pt"), ("fre", "fr"), ("fra", "fr"), ("ger", "de"),
        ("deu", "de"), ("ita", "it"), ("rus", "ru"), ("jpn", "ja"), ("chi", "zh"), ("zho", "zh"),
        ("ara", "ar"), ("dut", "nl"), ("nld", "nl"), ("pol", "pl"), ("tur", "tr"), ("kor", "ko"),
        ("cat", "ca"), ("swe", "sv"), ("ukr", "uk"),
    ];
    let code = code.to_lowercase();
    let first = code.split(['-', '_']).next().unwrap_or_default();
    LONG.iter().find(|(long, _)| *long == first).map_or(first, |(_, short)| short).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: i64, language: &str, selected: bool) -> Track {
        Track { id, language: (!language.is_empty()).then(|| language.into()), selected }
    }

    #[test]
    fn the_language_of_the_user_goes_below_the_other_one() {
        let pair = |tracks: &[Track], audio| {
            let pair = Pair::of(tracks, "es", audio);
            (pair.said, pair.meaning)
        };
        let all = [track(1, "es", true), track(2, "fr", false), track(3, "en", false)];
        assert_eq!(pair(&all, Some("en")), (Some(3), Some(1)));
        assert_eq!(pair(&all, None), (Some(2), Some(1)));
        // The user picked another one.
        let chosen = [track(1, "es", false), track(2, "fr", true), track(3, "en", false)];
        assert_eq!(pair(&chosen, Some("en")), (Some(2), Some(1)));
        assert_eq!(pair(&[track(1, "", false), track(2, "en", false)], None), (Some(2), None));
        assert_eq!(pair(&[track(1, "es", true)], Some("en")), (None, Some(1)));
        assert_eq!(pair(&[], None), (None, None));
    }

    #[test]
    fn languages_are_known_by_their_tag_or_by_the_name_of_the_file() {
        let list = r#"[
            {"type":"video","id":1},
            {"type":"audio","id":1,"lang":"eng","selected":true},
            {"type":"sub","id":1,"lang":"spa","codec":"subrip","selected":true},
            {"type":"sub","id":2,"lang":"eng","codec":"hdmv_pgs_subtitle"},
            {"type":"sub","id":3,"lang":"eng","codec":"subrip","forced":true},
            {"type":"sub","id":4,"codec":"subrip","external-filename":"C:\\a\\Film.auto.pt-BR.srt","selected":true,"main-selection":1},
            {"type":"sub","id":5,"codec":"subrip","external-filename":"C:\\a\\Film.auto.srt"}
        ]"#;
        let expected = [track(1, "es", true), track(4, "pt", false), track(5, "", false)];
        assert_eq!(tracks(list), expected);
        assert_eq!(audio_language(list).as_deref(), Some("en"));
    }

    #[test]
    fn every_word_is_a_link_and_signs_are_safe() {
        assert_eq!(
            links("Tom & <I>"),
            "<a href=\"word:0\">Tom</a> &amp; &lt;<a href=\"word:2\">I</a>&gt;"
        );
    }
}
