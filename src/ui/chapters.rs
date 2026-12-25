// Chapters of the file that plays: reading them, moving between them and their
// list.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::ui::popups::Popup;
use crate::i18n::tr_with;
use crate::mpv::Player;
use crate::ui::options::build_list;
use crate::ui::window::{format_time, x_of, Osd};
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Debug, PartialEq)]
pub struct Chapter {
    pub title: String,
    pub time: f64,
}

pub fn chapters(player: &Player) -> Vec<Chapter> {
    parse_chapters(&player.get_string("chapter-list").unwrap_or_default())
}

fn parse_chapters(json: &str) -> Vec<Chapter> {
    let value: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let Some(list) = value.as_array() else {
        return Vec::new();
    };
    list.iter()
        .enumerate()
        .filter_map(|(index, chapter)| {
            let title = chapter["title"].as_str().filter(|title| !title.trim().is_empty());
            Some(Chapter {
                title: title.map_or_else(|| tr_with("Chapter {}", index + 1), Into::into),
                time: chapter["time"].as_f64()?,
            })
        })
        .collect()
}

/// The chapter that `position` is in.
pub fn chapter_at(chapters: &[Chapter], position: f64) -> Option<usize> {
    // An exact seek may land a moment before the chapter it went to.
    chapters.iter().rposition(|chapter| chapter.time <= position + 0.1)
}

/// The chapter to go to from `position`. Going back returns to the start of
/// the current one first, unless it has just begun.
fn chapter_from(chapters: &[Chapter], position: f64, direction: i32) -> Option<usize> {
    let current = chapter_at(chapters, position);
    if direction > 0 {
        let next = current.map_or(0, |index| index + 1);
        return (next < chapters.len()).then_some(next);
    }
    let current = current?;
    if position - chapters[current].time > 3.0 {
        Some(current)
    } else {
        current.checked_sub(1)
    }
}

/// Cuts in the seek bar where each chapter begins.
pub struct Marks {
    /// The bar with the marks over it.
    pub widget: gtk::Overlay,
    area: gtk::DrawingArea,
    chapters: RefCell<Vec<Chapter>>,
    duration: Cell<f64>,
    /// The part that repeats, in seconds.
    part: Cell<Option<(f64, f64)>>,
}

impl Marks {
    const WIDTH: f64 = 3.0;
    const HEIGHT: f64 = 8.0;

    pub fn new(seek: &gtk::Scale) -> Rc<Self> {
        let area = gtk::DrawingArea::new();
        area.set_can_target(false);
        let widget = gtk::Overlay::new();
        widget.set_hexpand(true);
        widget.set_child(Some(seek));
        widget.add_overlay(&area);
        let this = Rc::new(Self {
            widget,
            area,
            chapters: RefCell::default(),
            duration: Cell::default(),
            part: Cell::default(),
        });
        {
            let marks = Rc::downgrade(&this);
            let seek = seek.downgrade();
            this.area.set_draw_func(move |_, context, _, _| {
                if let (Some(marks), Some(seek)) = (marks.upgrade(), seek.upgrade()) {
                    marks.draw(&seek, context);
                }
            });
        }
        {
            let marks = Rc::downgrade(&this);
            seek.connect_value_changed(move |_| {
                // The marks under the handle change as it moves.
                if let Some(marks) = marks.upgrade().filter(|marks| marks.any()) {
                    marks.area.queue_draw();
                }
            });
        }
        this
    }

    pub fn update(&self, chapters: Vec<Chapter>, duration: f64) {
        if *self.chapters.borrow() != chapters || self.duration.get() != duration {
            self.chapters.replace(chapters);
            self.duration.set(duration);
            self.area.queue_draw();
        }
    }

    pub fn set_part(&self, part: Option<(f64, f64)>) {
        self.part.set(part);
        self.area.queue_draw();
    }

    pub fn any(&self) -> bool {
        !self.chapters.borrow().is_empty()
    }

    /// The name of the chapter at `position`.
    pub fn title_at(&self, position: f64) -> Option<String> {
        let chapters = self.chapters.borrow();
        chapter_at(&chapters, position).map(|index| chapters[index].title.clone())
    }

    fn draw(&self, seek: &gtk::Scale, context: &gtk::cairo::Context) {
        // The bar runs through the middle of its widget.
        let middle = f64::from(self.area.height()) / 2.0;
        let (start, end) = seek.slider_range();
        let handle = f64::from(start)..=f64::from(end);
        if let Some((from, to)) = self.part.get().filter(|_| self.duration.get() > 0.0) {
            let x = |second: f64| x_of(seek, (second / self.duration.get()).clamp(0.0, 1.0));
            context.set_source_rgba(1.0, 1.0, 1.0, 0.9);
            for second in [from, to] {
                context.rectangle(x(second) - 1.0, middle - 7.0, 2.0, 14.0);
            }
            context.rectangle(x(from), middle - 7.0, x(to) - x(from), 2.0);
            let _ = context.fill();
        }
        context.set_source_rgb(0.0, 0.0, 0.0);
        for part in mark_fractions(&self.chapters.borrow(), self.duration.get()) {
            let x = x_of(seek, part);
            if !handle.contains(&x) {
                context.rectangle(
                    x - Self::WIDTH / 2.0,
                    middle - Self::HEIGHT / 2.0,
                    Self::WIDTH,
                    Self::HEIGHT,
                );
            }
        }
        let _ = context.fill();
    }
}

/// Where the chapters begin, from 0 to 1. The start and the end of the file
/// need no mark.
fn mark_fractions(chapters: &[Chapter], duration: f64) -> Vec<f64> {
    chapters
        .iter()
        .filter(|chapter| chapter.time > 0.5 && chapter.time < duration - 0.5)
        .map(|chapter| chapter.time / duration)
        .collect()
}

pub fn step_chapter(player: &Player, osd: &Rc<Osd>, direction: i32) {
    let chapters = chapters(player);
    let position = player.get_f64("time-pos").unwrap_or(0.0);
    if let Some(index) = chapter_from(&chapters, position, direction) {
        let chapter = &chapters[index];
        let _ = player.command(&["seek", &format!("{:.3}", chapter.time), "absolute+exact"]);
        osd.show(&chapter.title);
    }
}

pub fn build_page(player: Rc<Player>, popup: &Popup) -> gtk::ScrolledWindow {
    let reader = player.clone();
    build_list(
        popup,
        move || {
            let chapters = chapters(&reader);
            let position = reader.get_f64("time-pos").unwrap_or(0.0);
            let current = chapter_at(&chapters, position);
            chapters
                .iter()
                .enumerate()
                .map(|(index, chapter)| {
                    let text = format!("{}  {}", format_time(chapter.time), chapter.title);
                    (text, current == Some(index))
                })
                .collect()
        },
        move |index| {
            if let Some(chapter) = chapters(&player).get(index) {
                let time = format!("{:.3}", chapter.time);
                let _ = player.command(&["seek", &time, "absolute+exact"]);
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ends_of_the_file_have_no_mark() {
        let list = parse_chapters(r#"[{"time":0.0},{"time":25.0},{"time":50.0},{"time":100.0}]"#);
        assert_eq!(mark_fractions(&list, 100.0), [0.25, 0.5]);
        assert!(mark_fractions(&list, 0.0).is_empty());
    }

    #[test]
    fn chapters_step_from_the_current_position() {
        let list = parse_chapters(
            r#"[{"title":"Intro","time":0.0},{"title":"","time":90.0},{"time":600.5}]"#,
        );
        assert_eq!(list[1], Chapter { title: "Chapter 2".into(), time: 90.0 });
        assert_eq!(list[2].title, "Chapter 3");
        assert_eq!(chapter_from(&list, 10.0, 1), Some(1));
        assert_eq!(chapter_from(&list, 700.0, 1), None);
        assert_eq!(chapter_from(&list, 100.0, -1), Some(1));
        assert_eq!(chapter_from(&list, 91.0, -1), Some(0));
        assert_eq!(chapter_from(&list, 1.0, -1), None);
        // Right after a jump that landed a moment early.
        assert_eq!(chapter_from(&list, 89.95, 1), Some(2));
        assert!(parse_chapters("").is_empty());
        assert_eq!(chapter_from(&[], 5.0, 1), None);
    }
}
