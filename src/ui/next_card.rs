// Card that offers the next episode while the current one ends.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::{tr, tr_with};
use crate::media::{MediaItem, MediaKind, PlaylistState, Repeat};
use crate::ui::thumbs;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// How long before the end the card shows up, in seconds of the video.
const SHOW_BEFORE: f64 = 20.0;
/// A shorter video is a clip and not an episode.
const MIN_LENGTH: f64 = 300.0;
const THUMB_WIDTH: i32 = 128;
const THUMB_HEIGHT: i32 = 72;

pub struct NextCard {
    pub widget: gtk::Revealer,
    picture: gtk::Picture,
    title: gtk::Label,
    countdown: gtk::Label,
    /// The file whose picture was asked for.
    shown: RefCell<String>,
    /// The file that must not go on to the next one.
    cancelled: RefCell<Option<String>>,
}

impl NextCard {
    /// `play` goes on to the next episode right away.
    pub fn new(play: impl Fn() + 'static) -> Rc<Self> {
        let picture = gtk::Picture::new();
        picture.set_content_fit(gtk::ContentFit::Cover);
        // The picture lies over this, so its size never matters.
        let space = gtk::Box::new(gtk::Orientation::Vertical, 0);
        space.set_size_request(THUMB_WIDTH, THUMB_HEIGHT);
        let frame = gtk::Overlay::new();
        frame.add_css_class("card-frame");
        frame.set_overflow(gtk::Overflow::Hidden);
        frame.set_valign(gtk::Align::Center);
        frame.set_child(Some(&space));
        frame.add_overlay(&picture);

        let label = |text: Option<&str>, classes: &[&str]| {
            let label = gtk::Label::new(text);
            label.set_xalign(0.0);
            for class in classes {
                label.add_css_class(class);
            }
            label
        };
        let heading = label(Some(tr("Next Episode")), &["caption", "dim-label"]);
        let title = label(None, &["heading"]);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.set_width_chars(24);
        title.set_max_width_chars(24);
        let countdown = label(None, &["caption", "dim-label", "numeric"]);

        let now = gtk::Button::with_label(tr("Play Now"));
        now.add_css_class("suggested-action");
        let cancel = gtk::Button::with_label(tr("Cancel"));
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        buttons.set_margin_top(4);
        buttons.append(&now);
        buttons.append(&cancel);

        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for child in [&heading, &title, &countdown] {
            text.append(child);
        }
        text.append(&buttons);
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        content.add_css_class("next-card");
        content.append(&frame);
        content.append(&text);

        let widget = gtk::Revealer::new();
        widget.set_transition_type(gtk::RevealerTransitionType::SlideLeft);
        widget.set_transition_duration(180);
        widget.set_halign(gtk::Align::End);
        widget.set_valign(gtk::Align::End);
        widget.set_can_target(false);
        widget.set_child(Some(&content));

        let this = Rc::new(Self {
            widget,
            picture,
            title,
            countdown,
            shown: RefCell::default(),
            cancelled: RefCell::default(),
        });
        now.connect_clicked(move |_| play());
        {
            let card = Rc::downgrade(&this);
            cancel.connect_clicked(move |_| {
                if let Some(card) = card.upgrade() {
                    let current = card.shown.borrow().clone();
                    card.cancelled.replace(Some(current));
                    card.reveal(false);
                }
            });
        }
        this
    }

    /// Shows, counts down or hides the card for what plays now.
    pub fn update(&self, state: &PlaylistState, position: f64, length: f64, speed: f64) {
        let ending = ending(state, position, length);
        let Some((current, next)) = ending else {
            // Going back undoes the cancelling, and so does another file.
            self.cancelled.take();
            self.reveal(false);
            return;
        };
        if self.cancels(&current.path) {
            return;
        }
        if *self.shown.borrow() != current.path || self.title.text() != next.title {
            self.shown.replace(current.path.clone());
            self.title.set_text(&next.title);
            self.picture.set_paintable(gdk::Paintable::NONE);
            let picture = self.picture.downgrade();
            thumbs::load(&next.path, next.kind, THUMB_WIDTH * 2, move |texture| {
                if let Some(picture) = picture.upgrade() {
                    picture.set_paintable(texture);
                }
            });
        }
        let seconds = ((length - position) / speed.max(0.01)).ceil();
        self.countdown.set_text(&tr_with("Starts in {} s", seconds));
        self.reveal(true);
    }

    pub fn hide(&self) {
        self.reveal(false);
    }

    /// Whether the user asked to stop when `path` ends.
    pub fn cancels(&self, path: &str) -> bool {
        self.cancelled.borrow().as_deref() == Some(path)
    }

    fn reveal(&self, reveal: bool) {
        self.widget.set_reveal_child(reveal);
        self.widget.set_can_target(reveal);
    }
}

/// The episode that is about to end and the one that follows it.
fn ending(
    state: &PlaylistState,
    position: f64,
    length: f64,
) -> Option<(&MediaItem, &MediaItem)> {
    if length < MIN_LENGTH || length - position > SHOW_BEFORE || state.repeat == Repeat::File {
        return None;
    }
    let current = state.current?;
    let next = state.advance_eof().filter(|next| *next != current)?;
    let (current, next) = (state.items.get(current)?, state.items.get(next)?);
    let videos = current.kind == MediaKind::Video && next.kind == MediaKind::Video;
    videos.then_some((current, next))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlist(names: &[&str]) -> PlaylistState {
        let items = names.iter().map(|name| crate::ui::window::media_item(name)).collect();
        let mut state = PlaylistState::default();
        state.replace_items(None, items, Some(0));
        state
    }

    fn next(state: &PlaylistState, position: f64, length: f64) -> Option<&str> {
        ending(state, position, length).map(|(_, next)| next.path.as_str())
    }

    #[test]
    fn it_shows_only_while_an_episode_ends() {
        let state = playlist(&["1.mkv", "2.mkv"]);
        assert_eq!(next(&state, 1000.0, 1200.0), None);
        assert_eq!(next(&state, 1185.0, 1200.0), Some("2.mkv"));
        assert_eq!(next(&state, 1200.0, 1200.0), Some("2.mkv"));
        // A clip, and a file that is not known yet.
        assert_eq!(next(&state, 50.0, 60.0), None);
        assert_eq!(next(&state, 0.0, 0.0), None);
    }

    #[test]
    fn it_offers_what_would_really_play() {
        let mut state = playlist(&["1.mkv", "song.mp3", "2.mkv"]);
        assert_eq!(next(&state, 1190.0, 1200.0), None);
        state.filter.audio = false;
        assert_eq!(next(&state, 1190.0, 1200.0), Some("2.mkv"));
        state.current = Some(2);
        assert_eq!(next(&state, 1190.0, 1200.0), None);
        state.repeat = Repeat::Playlist;
        assert_eq!(next(&state, 1190.0, 1200.0), Some("1.mkv"));
        state.repeat = Repeat::File;
        assert_eq!(next(&state, 1190.0, 1200.0), None);
    }
}
