// Chapters of the file that plays: reading them, moving between them and their
// list.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::tr_with;
use crate::mpv::Player;
use crate::ui::options::build_list;
use crate::ui::window::{format_time, Osd};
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

pub fn step_chapter(player: &Player, osd: &Rc<Osd>, direction: i32) {
    let chapters = chapters(player);
    let position = player.get_f64("time-pos").unwrap_or(0.0);
    if let Some(index) = chapter_from(&chapters, position, direction) {
        let chapter = &chapters[index];
        let _ = player.command(&["seek", &format!("{:.3}", chapter.time), "absolute+exact"]);
        osd.show(&chapter.title);
    }
}

pub fn build_page(player: Rc<Player>, popover: &gtk::Popover) -> gtk::ScrolledWindow {
    let reader = player.clone();
    build_list(
        popover,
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
