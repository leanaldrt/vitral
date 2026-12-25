// Button that skips the intro and the credits of an episode. The chapters tell where
// they are when they have names; otherwise, the music shared with the next episodes.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::tr;
use crate::media::{MediaKind, PlaylistState};
use crate::mpv::Player;
use crate::repeated::{self, Repeated, Span};
use crate::settings::Settings;
use crate::ui::chapters::{chapters, Chapter};
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

/// The search waits for this much of the episode, so opening it stays fast.
const WAIT: f64 = 8.0;
/// Less than this left is not worth a button.
const WORTH: f64 = 3.0;
/// Credits that end this close to the end have nothing after them.
const NOTHING_AFTER: f64 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Skip {
    Intro(Span),
    Credits(Span),
}

impl Skip {
    fn span(self) -> Span {
        match self {
            Self::Intro(span) | Self::Credits(span) => span,
        }
    }
}

pub struct SkipButton {
    pub widget: gtk::Revealer,
    button: gtk::Button,
    player: Rc<Player>,
    settings: Rc<RefCell<Settings>>,
    /// Goes on to the next episode, and tells whether there is one.
    next: Box<dyn Fn() -> bool>,
    known: RefCell<HashMap<String, Repeated>>,
    /// The file that is being listened to.
    working: RefCell<Option<(String, Arc<AtomicBool>)>>,
    found: UnboundedSender<(String, Repeated)>,
    offered: Cell<Option<Skip>>,
    /// Skipped by itself already: going back there is on purpose.
    skipped: RefCell<Option<(String, Skip)>>,
}

impl SkipButton {
    pub fn new(
        player: Rc<Player>,
        settings: Rc<RefCell<Settings>>,
        next: impl Fn() -> bool + 'static,
    ) -> Rc<Self> {
        let button = gtk::Button::new();
        button.add_css_class("skip-button");
        button.set_action_name(Some("win.skip"));
        let widget = gtk::Revealer::new();
        widget.set_transition_type(gtk::RevealerTransitionType::Crossfade);
        widget.set_transition_duration(180);
        widget.set_halign(gtk::Align::End);
        widget.set_valign(gtk::Align::End);
        widget.set_can_target(false);
        widget.set_child(Some(&button));
        let (found, mut results) = unbounded_channel();
        let this = Rc::new(Self {
            widget,
            button,
            player,
            settings,
            next: Box::new(next),
            known: RefCell::default(),
            working: RefCell::default(),
            found,
            offered: Cell::default(),
            skipped: RefCell::default(),
        });
        let skip = Rc::downgrade(&this);
        glib::spawn_future_local(async move {
            while let Some((path, repeated)) = results.recv().await {
                let Some(skip) = skip.upgrade() else { return };
                skip.working.borrow_mut().take_if(|(working, _)| *working == path);
                skip.known.borrow_mut().insert(path, repeated);
            }
        });
        this
    }

    /// Looks for the parts of the episode that plays, and offers the one it is in.
    pub fn update(&self, state: &PlaylistState, position: f64, length: f64) {
        let current = state.current.and_then(|index| state.items.get(index));
        let episode = current.filter(|item| {
            item.kind == MediaKind::Video
                && length >= repeated::MIN_LENGTH
                && self.player.get_string("path").as_ref() == Some(&item.path)
        });
        let Some(episode) = episode else {
            self.stop();
            self.offer(None);
            return;
        };
        let wanted = self.settings.borrow().skip_intros.unwrap_or(true);
        if !wanted {
            self.stop();
            self.offer(None);
            return;
        }
        let named = named(&chapters(&self.player), length);
        let listened = self.known.borrow().get(&episode.path).copied();
        if listened.is_none() && named == Repeated::default() && position > WAIT {
            self.listen(state, &episode.path, length);
        }
        let parts = Repeated {
            intro: named.intro.or(listened.and_then(|found| found.intro)),
            credits: named.credits.or(listened.and_then(|found| found.credits)),
        };
        let offered = at(parts, position);
        self.offer(offered);
        let Some(skip) = offered else { return };
        let alone = self.settings.borrow().skip_by_itself.unwrap_or(false);
        let done = Some((episode.path.clone(), skip));
        if alone && *self.skipped.borrow() != done {
            self.skipped.replace(done);
            // Another file may play next, and that changes the list.
            glib::timeout_add_local_once(std::time::Duration::from_millis(1), {
                let button = self.button.clone();
                move || drop(button.activate_action("win.skip", None))
            });
        }
    }

    pub fn hide(&self) {
        self.stop();
        self.offer(None);
    }

    /// Goes to the end of the part that is offered, if there is one.
    pub fn skip(&self) {
        let Some(skip) = self.offered.get() else { return };
        self.offer(None);
        let length = self.player.get_f64("duration").unwrap_or(0.0);
        if let Skip::Credits(credits) = skip {
            if length - credits.end < NOTHING_AFTER && (self.next)() {
                return;
            }
        }
        // Short of the very end, where the next file would start by itself.
        let end = skip.span().end.min(length - 1.0);
        let _ = self.player.command(&["seek", &format!("{end:.3}"), "absolute+exact"]);
    }

    fn offer(&self, skip: Option<Skip>) {
        if self.offered.replace(skip) == skip {
            return;
        }
        match skip {
            Some(Skip::Intro(_)) => self.button.set_label(tr("Skip Intro (I)")),
            Some(Skip::Credits(_)) => self.button.set_label(tr("Skip Credits (I)")),
            None => {}
        }
        self.widget.set_reveal_child(skip.is_some());
        self.widget.set_can_target(skip.is_some());
    }

    fn listen(&self, state: &PlaylistState, path: &str, length: f64) {
        if self.working.borrow().as_ref().is_some_and(|(working, _)| working == path) {
            return;
        }
        self.stop();
        let neighbours = neighbours(state);
        if neighbours.is_empty() {
            self.known.borrow_mut().insert(path.into(), Repeated::default());
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.working.replace(Some((path.into(), cancel.clone())));
        let (path, found) = (path.to_string(), self.found.clone());
        std::thread::spawn(move || {
            let result = repeated::find(Path::new(&path), length, &neighbours, &cancel);
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let repeated = result.unwrap_or_else(|err| {
                eprintln!("Vitral: cannot look for the intro of {path}: {err}");
                Repeated::default()
            });
            let _ = found.send((path, repeated));
        });
    }

    fn stop(&self) {
        if let Some((_, cancel)) = self.working.take() {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for SkipButton {
    fn drop(&mut self) {
        self.stop();
    }
}

fn at(parts: Repeated, position: f64) -> Option<Skip> {
    let inside = |span: &Span| position >= span.start - 0.2 && position < span.end - WORTH;
    let intro = parts.intro.filter(inside).map(Skip::Intro);
    intro.or_else(|| parts.credits.filter(inside).map(Skip::Credits))
}

/// The episodes to compare with: the next ones, which will need it too, and then the
/// one before. All of them are in the same folder.
fn neighbours(state: &PlaylistState) -> Vec<String> {
    let Some(current) = state.current else { return Vec::new() };
    let folder = |index: usize| {
        let item = state.items.get(index)?;
        let local = item.kind == MediaKind::Video && !item.path.contains("://");
        local.then(|| Path::new(&item.path).parent()).flatten()
    };
    let own = folder(current);
    if own.is_none() {
        return Vec::new();
    }
    [Some(current + 1), current.checked_sub(1), Some(current + 2)]
        .into_iter()
        .flatten()
        .filter(|index| folder(*index) == own)
        .map(|index| state.items[index].path.clone())
        .collect()
}

/// The parts that the names of the chapters tell.
fn named(chapters: &[Chapter], length: f64) -> Repeated {
    let find = |names: &[&str]| {
        let index = chapters.iter().position(|chapter| {
            let title = chapter.title.trim().to_lowercase();
            names.contains(&title.as_str())
        })?;
        let end = chapters.get(index + 1).map_or(length, |next| next.time);
        let span = Span { start: chapters[index].time, end };
        // A chapter with that name can also be a whole first part.
        (5.0..=300.0).contains(&(span.end - span.start)).then_some(span)
    };
    Repeated {
        intro: find(&["intro", "opening", "op", "opening credits", "main title", "main titles", "introducción", "introduccion", "apertura"]),
        credits: find(&["credits", "end credits", "ending", "ed", "outro", "closing credits", "créditos", "creditos", "cierre"]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTRO: Span = Span { start: 60.0, end: 150.0 };
    const CREDITS: Span = Span { start: 1300.0, end: 1400.0 };

    #[test]
    fn the_button_shows_only_while_there_is_something_to_skip() {
        let parts = Repeated { intro: Some(INTRO), credits: Some(CREDITS) };
        assert_eq!(at(parts, 10.0), None);
        assert_eq!(at(parts, 60.0), Some(Skip::Intro(INTRO)));
        assert_eq!(at(parts, 148.0), None);
        assert_eq!(at(parts, 1350.0), Some(Skip::Credits(CREDITS)));
        assert_eq!(at(Repeated::default(), 60.0), None);
    }

    #[test]
    fn episodes_are_compared_with_the_ones_around_them() {
        let mut state = PlaylistState::default();
        let names = ["/a/1.mkv", "/a/2.mkv", "/a/3.mkv", "/a/x.mp3", "/b/4.mkv", "http://a/5.mkv"];
        let items = names.map(crate::ui::window::media_item).to_vec();
        state.replace_items(None, items, Some(0));
        assert_eq!(neighbours(&state), ["/a/2.mkv", "/a/3.mkv"]);
        state.current = Some(2);
        assert_eq!(neighbours(&state), ["/a/2.mkv"]);
        for alone in [4, 5] {
            state.current = Some(alone);
            assert!(neighbours(&state).is_empty());
        }
    }

    #[test]
    fn chapters_with_known_names_need_no_listening() {
        let chapter = |title: &str, time| Chapter { title: title.into(), time };
        let list = [
            chapter("Prologue", 0.0),
            chapter("Opening", 60.0),
            chapter("Part A", 150.0),
            chapter("Ending", 1300.0),
        ];
        let expected = Repeated { intro: Some(INTRO), credits: Some(CREDITS) };
        assert_eq!(named(&list, 1400.0), expected);
        // The whole first half is not an intro.
        assert_eq!(named(&[chapter("Intro", 0.0), chapter("End", 700.0)], 1400.0), Repeated::default());
    }
}
