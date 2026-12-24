// Plays the last line of the subtitles again, slower.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::tr;
use crate::mpv::Player;
use crate::ui::window::Osd;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

const SLOWER: f64 = 0.75;
/// What is repeated when there are no subtitles.
const WITHOUT_LINES: f64 = 5.0;
/// A line that began less than this ago has not been heard: the one before is meant.
const JUST_BEGAN: f64 = 1.0;
const LEAD: f64 = 0.25;
/// libmpv may take this long to get to the line.
const SEEK_LIMIT: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    start: f64,
    end: f64,
}

struct Slow {
    path: Option<String>,
    span: Span,
    /// The speed to go back to.
    speed: f64,
    began: Instant,
    arrived: bool,
}

pub struct RepeatLine {
    player: Rc<Player>,
    osd: Rc<Osd>,
    path: RefCell<Option<String>>,
    last: Cell<Option<Span>>,
    before: Cell<Option<Span>>,
    slow: RefCell<Option<Slow>>,
}

impl RepeatLine {
    pub fn new(player: Rc<Player>, osd: Rc<Osd>) -> Rc<Self> {
        Rc::new(Self {
            player,
            osd,
            path: RefCell::default(),
            last: Cell::default(),
            before: Cell::default(),
            slow: RefCell::default(),
        })
    }

    pub fn repeat(&self) {
        let position = self.player.get_f64("time-pos").unwrap_or(0.0);
        let span = wanted(position, self.last.get(), self.before.get());
        let speed = match self.slow.take() {
            Some(slow) => slow.speed,
            None => self.player.get_f64("speed").unwrap_or(1.0),
        };
        let _ = self.player.set_property_string("speed", &(speed * SLOWER).to_string());
        let start = (span.start - LEAD).max(0.0);
        let _ = self.player.command(&["seek", &format!("{start:.3}"), "absolute+exact"]);
        let _ = self.player.set_flag("pause", false);
        self.osd.show(tr("Again, slower"));
        self.slow.replace(Some(Slow {
            path: self.player.get_string("path"),
            span,
            speed,
            began: Instant::now(),
            arrived: false,
        }));
    }

    /// Remembers the lines that go by, and ends the repetition in time.
    pub fn update(&self) {
        let path = self.player.get_string("path");
        if *self.path.borrow() != path {
            self.path.replace(path.clone());
            self.last.take();
            self.before.take();
        }
        let position = self.player.get_f64("time-pos").unwrap_or(0.0);
        let text = self.player.get_string("sub-text").is_some_and(|text| !text.trim().is_empty());
        if let Some(start) = self.player.get_f64("sub-start").filter(|_| text) {
            let end = self.player.get_f64("sub-end").filter(|end| *end > start);
            let line = Span { start, end: end.unwrap_or(start + WITHOUT_LINES) };
            if self.last.get().map(|last| last.start) != Some(start) {
                self.before.set(self.last.replace(Some(line)));
            }
        }
        let mut slow = self.slow.borrow_mut();
        if slow.as_mut().is_some_and(|slow| slow.is_over(position, &path)) {
            if let Some(slow) = slow.take() {
                let _ = self.player.set_property_string("speed", &slow.speed.to_string());
            }
        }
    }
}

impl Slow {
    fn is_over(&mut self, position: f64, path: &Option<String>) -> bool {
        if self.path != *path {
            return true;
        }
        let inside = position >= self.span.start - 1.0 && position < self.span.end;
        self.arrived |= inside;
        if self.arrived {
            !inside
        } else {
            self.began.elapsed() > SEEK_LIMIT
        }
    }
}

fn wanted(position: f64, last: Option<Span>, before: Option<Span>) -> Span {
    // After going back, the lines that were remembered are still ahead.
    let past = |span: &Span| span.start <= position + 0.1;
    let last = last.filter(past);
    let before = before.filter(past);
    match (last, before) {
        (Some(last), Some(before)) if position - last.start < JUST_BEGAN => before,
        (Some(last), _) => last,
        (None, Some(before)) => before,
        (None, None) => Span { start: (position - WITHOUT_LINES).max(0.0), end: position },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: Span = Span { start: 10.0, end: 12.0 };
    const SECOND: Span = Span { start: 13.0, end: 15.0 };

    #[test]
    fn the_line_that_was_just_heard_is_repeated() {
        assert_eq!(wanted(14.5, Some(SECOND), Some(FIRST)), SECOND);
        assert_eq!(wanted(20.0, Some(SECOND), Some(FIRST)), SECOND);
        // The next one has just begun.
        assert_eq!(wanted(13.3, Some(SECOND), Some(FIRST)), FIRST);
        assert_eq!(wanted(13.3, Some(SECOND), None), SECOND);
        // Gone back since then.
        assert_eq!(wanted(11.5, Some(SECOND), Some(FIRST)), FIRST);
        assert_eq!(wanted(8.0, Some(SECOND), Some(FIRST)), Span { start: 3.0, end: 8.0 });
        assert_eq!(wanted(2.0, None, None), Span { start: 0.0, end: 2.0 });
    }

    #[test]
    fn it_ends_only_after_the_line_was_played() {
        let mut slow =
            Slow { path: None, span: FIRST, speed: 1.0, began: Instant::now(), arrived: false };
        // Still where it was before the seek.
        assert!(!slow.is_over(14.0, &None));
        assert!(!slow.is_over(9.8, &None));
        assert!(!slow.is_over(11.9, &None));
        assert!(slow.is_over(12.0, &None));
        assert!(slow.is_over(11.0, &Some("other".into())));
    }
}
