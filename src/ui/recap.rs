// "What did I miss?": the last scenes and lines before the current position, offered
// when a film goes on from where it was left.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::dialogue;
use crate::i18n::{tr, tr_with};
use crate::media::MediaKind;
use crate::mpv::Player;
use crate::positions;
use crate::translate::Line;
use crate::ui::thumbs;
use crate::ui::window::format_time;
use gtk::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How much of the film the recap covers.
const SPAN: f64 = 300.0;
const SCENES: usize = 5;
/// Lines shown of each scene, the last ones.
const LINES: usize = 4;
/// Scenes that begin closer than this are the same one.
const APART: f64 = 15.0;
const PICTURE_WIDTH: i32 = 176;
const PICTURE_HEIGHT: i32 = 99;
/// How long the card offers it.
const OFFER: Duration = Duration::from_secs(12);

/// The card that shows up when a film goes on from where it was left.
pub struct ResumeCard {
    pub widget: gtk::Revealer,
    title: gtk::Label,
    recap: gtk::Button,
    /// The file it is about, and until when it stays.
    shown: RefCell<Option<(String, Instant)>>,
}

impl ResumeCard {
    pub fn new(player: Rc<Player>) -> Rc<Self> {
        let title = gtk::Label::new(None);
        title.set_xalign(0.0);
        title.add_css_class("heading");
        let recap = gtk::Button::with_label(tr("What Did I Miss?"));
        recap.add_css_class("suggested-action");
        recap.set_action_name(Some("win.recap"));
        let restart = gtk::Button::with_label(tr("Start Over"));
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        buttons.append(&recap);
        buttons.append(&restart);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
        content.add_css_class("resume-card");
        content.append(&title);
        content.append(&buttons);
        let widget = gtk::Revealer::new();
        widget.set_transition_type(gtk::RevealerTransitionType::SlideRight);
        widget.set_transition_duration(180);
        widget.set_halign(gtk::Align::Start);
        widget.set_valign(gtk::Align::End);
        widget.set_can_target(false);
        widget.set_child(Some(&content));

        let this = Rc::new(Self { widget, title, recap, shown: RefCell::default() });
        let card = Rc::downgrade(&this);
        restart.connect_clicked(move |_| {
            let Some(card) = card.upgrade() else { return };
            let path = card.shown.borrow().as_ref().map(|(path, _)| path.clone());
            card.hide();
            if let Some(path) = path.filter(|path| player.get_string("path").as_ref() == Some(path)) {
                positions::forget(&path);
                let _ = player.command(&["seek", "0", "absolute+exact"]);
            }
        });
        this
    }

    pub fn show(&self, path: String, position: f64, video: bool) {
        self.title.set_text(&tr_with("Continuing at {}", format_time(position)));
        self.recap.set_visible(video);
        self.shown.replace(Some((path, Instant::now() + OFFER)));
        self.widget.set_reveal_child(true);
        self.widget.set_can_target(true);
    }

    /// Hides the card after a while, or when another file plays.
    pub fn update(&self, path: Option<&str>) {
        let over = self
            .shown
            .borrow()
            .as_ref()
            .is_some_and(|(shown, until)| Instant::now() > *until || path != Some(shown));
        if over {
            self.hide();
        }
    }

    pub fn hide(&self) {
        self.shown.take();
        self.widget.set_reveal_child(false);
        self.widget.set_can_target(false);
    }
}

/// Part of the film: where it starts, and what is said in it.
#[derive(Clone, Debug, PartialEq)]
struct Scene {
    start: f64,
    /// Where its picture is taken.
    picture: f64,
    lines: Vec<String>,
}

/// The last scenes before `position`. The longest silences tell one from the next.
/// Without words, they are parts of the same length.
fn scenes(lines: &[Line], position: f64) -> Vec<Scene> {
    let from = (position - SPAN).max(0.0);
    let said: Vec<&Line> =
        lines.iter().filter(|line| line.start >= from && line.start < position).collect();
    if said.is_empty() {
        let part = (position - from) / SCENES as f64;
        return (0..SCENES)
            .map(|index| from + part * index as f64)
            .map(|start| Scene { start, picture: start + part / 2.0, lines: Vec::new() })
            .collect();
    }
    let mut cuts: Vec<usize> = (1..said.len()).collect();
    let silence = |index: usize| said[index].start - said[index - 1].start;
    cuts.sort_by(|a, b| silence(*b).total_cmp(&silence(*a)));
    let mut chosen = vec![0];
    for cut in cuts {
        let far = |other: &usize| (said[*other].start - said[cut].start).abs() >= APART;
        if chosen.len() < SCENES && chosen.iter().all(far) {
            chosen.push(cut);
        }
    }
    let mut cuts = chosen;
    cuts.sort_unstable();
    cuts.push(said.len());
    cuts.windows(2)
        .map(|cut| {
            let scene = &said[cut[0]..cut[1]];
            let shown = &scene[scene.len().saturating_sub(LINES)..];
            Scene {
                start: scene[0].start,
                picture: scene[scene.len() / 2].start,
                lines: shown.iter().map(|line| line.text.replace('\n', " ")).collect(),
            }
        })
        .collect()
}

/// Shows the last scenes of the video. It waits meanwhile.
pub fn present(
    window: &adw::ApplicationWindow,
    player: &Rc<Player>,
    path: &str,
    language: String,
) {
    let position = player.get_f64("time-pos").unwrap_or(0.0);
    let playing = !player.get_flag("pause").unwrap_or(false);
    let _ = player.set_flag("pause", true);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    list.set_valign(gtk::Align::Start);
    list.set_margin_start(16);
    list.set_margin_end(16);
    list.set_margin_bottom(12);
    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scrolled.set_vexpand(true);
    scrolled.set_child(Some(&list));
    let resume = gtk::Button::with_label(&tr_with("Continue at {}", format_time(position)));
    resume.add_css_class("suggested-action");
    resume.set_margin_top(12);
    resume.set_margin_bottom(16);
    resume.set_halign(gtk::Align::Center);

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(tr("What did I miss?"), "")));
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scrolled));
    toolbar.add_bottom_bar(&resume);
    let dialog = adw::Dialog::builder()
        .content_width(620)
        .content_height(700)
        .child(&toolbar)
        .build();
    let cancel = Arc::new(AtomicBool::new(false));
    // Going back to a scene plays it, whatever it was doing before.
    let play = Rc::new(Cell::new(playing));
    {
        let (player, play) = (player.clone(), play.clone());
        let cancel = cancel.clone();
        dialog.connect_closed(move |_| {
            cancel.store(true, Ordering::Relaxed);
            if play.get() {
                let _ = player.set_flag("pause", false);
            }
        });
    }
    let close = {
        let dialog = dialog.downgrade();
        move || {
            play.set(true);
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
        }
    };
    {
        let close = close.clone();
        resume.connect_clicked(move |_| close());
    }

    let shown: Rc<RefCell<Vec<Scene>>> = Rc::default();
    {
        let (player, shown) = (player.clone(), shown.clone());
        list.connect_row_activated(move |_, row| {
            let start = shown.borrow().get(row.index() as usize).map(|scene| scene.start);
            if let Some(start) = start {
                let start = (start - 0.5).max(0.0);
                let _ = player.command(&["seek", &format!("{start:.3}"), "absolute+exact"]);
                close();
            }
        });
    }

    // Reading the subtitles inside a video takes a moment the first time.
    let (sender, text) = tokio::sync::oneshot::channel();
    let media = PathBuf::from(path);
    std::thread::spawn(move || {
        let tracks = dialogue::read(&media, &cancel);
        let _ = sender.send(dialogue::in_language(tracks, &language));
    });
    let path = path.to_string();
    let weak = list.downgrade();
    glib::spawn_future_local(async move {
        let lines = text.await.unwrap_or_default();
        let Some(list) = weak.upgrade() else { return };
        let scenes = scenes(&lines, position);
        for scene in &scenes {
            list.append(&row(&path, scene));
        }
        shown.replace(scenes);
    });
    crate::ui::dismiss::register(&dialog);
    dialog.present(Some(window));
    resume.grab_focus();
}

fn row(path: &str, scene: &Scene) -> gtk::ListBoxRow {
    let space = gtk::Box::new(gtk::Orientation::Vertical, 0);
    space.set_size_request(PICTURE_WIDTH, PICTURE_HEIGHT);
    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::Cover);
    let frame = gtk::Overlay::new();
    frame.add_css_class("card-frame");
    frame.set_overflow(gtk::Overflow::Hidden);
    frame.set_valign(gtk::Align::Center);
    frame.set_child(Some(&space));
    frame.add_overlay(&picture);
    let weak = picture.downgrade();
    thumbs::load_at(path, MediaKind::Video, PICTURE_WIDTH * 2, Some(scene.picture), move |texture| {
        if let Some(picture) = weak.upgrade() {
            picture.set_paintable(texture);
        }
    });

    let words = gtk::Box::new(gtk::Orientation::Vertical, 4);
    words.set_valign(gtk::Align::Center);
    words.set_hexpand(true);
    let time = gtk::Label::new(Some(&format_time(scene.start)));
    time.set_xalign(0.0);
    time.add_css_class("time-label");
    time.add_css_class("accent");
    words.append(&time);
    for line in &scene.lines {
        let label = gtk::Label::new(Some(line));
        label.set_xalign(0.0);
        label.set_wrap(true);
        label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        words.append(&label);
    }
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    content.add_css_class("speech-row");
    content.append(&frame);
    content.append(&words);
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&content));
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: f64) -> Line {
        Line { text: format!("at\n{start}"), start, end: None }
    }

    #[test]
    fn silences_tell_the_scenes_apart() {
        let times =
            [5.0, 710.0, 712.0, 714.0, 760.0, 762.0, 820.0, 880.0, 881.0, 882.0, 883.0, 884.0, 950.0, 1001.0];
        let lines: Vec<Line> = times.map(line).to_vec();
        let scenes = scenes(&lines, 1000.0);
        let starts: Vec<f64> = scenes.iter().map(|scene| scene.start).collect();
        assert_eq!(starts, [710.0, 760.0, 820.0, 880.0, 950.0]);
        // Only the last lines of a long talk.
        assert_eq!(scenes[3].lines, ["at 881", "at 882", "at 883", "at 884"]);
        assert_eq!(scenes[3].picture, 882.0);
    }

    #[test]
    fn a_film_without_words_still_has_pictures() {
        let scenes = scenes(&[], 100.0);
        let starts: Vec<f64> = scenes.iter().map(|scene| scene.start).collect();
        assert_eq!(starts, [0.0, 20.0, 40.0, 60.0, 80.0]);
        assert!(scenes.iter().all(|scene| scene.lines.is_empty() && scene.picture < 100.0));
    }

    #[test]
    fn few_lines_make_few_scenes() {
        assert_eq!(scenes(&[line(70.0), line(90.0)], 100.0).len(), 2);
        assert_eq!(scenes(&[line(90.0), line(95.0)], 100.0).len(), 1);
    }
}
