// Repeats a part of the file, and saves it as a clip or a GIF.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::clips::{self, Clip, Format, Tracks};
use crate::i18n::{tr, tr_with};
use crate::media::{MediaItem, MediaKind, PlaylistState};
use crate::mpv::Player;
use crate::ui::chapters::Marks;
use crate::ui::popups::name;
use crate::ui::window::{format_time, Osd};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc::unbounded_channel;

/// Shorter than this is two presses in a row, not a part.
const SHORTEST: f64 = 0.3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Part {
    start: Option<f64>,
    end: Option<f64>,
}

impl Part {
    /// What the next press does: the start, the end, and then nothing marked.
    fn press(self, position: f64) -> Self {
        match (self.start, self.end) {
            (Some(start), None) if position >= start + SHORTEST => {
                Self { end: Some(position), ..self }
            }
            (Some(_), Some(_)) => Self::default(),
            _ => Self { start: Some(position), end: None },
        }
    }

    fn whole(self) -> Option<(f64, f64)> {
        Some((self.start?, self.end?))
    }
}

enum News {
    Progress(f64),
    Done(Result<PathBuf, String>),
}

pub struct PartLoop {
    pub widget: gtk::Revealer,
    label: gtk::Label,
    buttons: gtk::Box,
    clip: gtk::Button,
    gif: gtk::Button,
    cancel: gtk::Button,
    player: Rc<Player>,
    playlist: Rc<RefCell<PlaylistState>>,
    osd: Rc<Osd>,
    marks: Rc<Marks>,
    window: adw::ApplicationWindow,
    toast: adw::ToastOverlay,
    path: RefCell<Option<String>>,
    part: Cell<Part>,
    /// Whether the window has room for the bar.
    allowed: Cell<bool>,
    /// Stops the clip that is being saved.
    saving: RefCell<Option<Arc<AtomicBool>>>,
}

impl PartLoop {
    pub fn new(
        window: &adw::ApplicationWindow,
        player: Rc<Player>,
        playlist: Rc<RefCell<PlaylistState>>,
        osd: Rc<Osd>,
        marks: Rc<Marks>,
        toast: adw::ToastOverlay,
    ) -> Rc<Self> {
        let label = gtk::Label::new(None);
        label.add_css_class("numeric");
        let clip = gtk::Button::with_label(tr("Save clip"));
        let gif = gtk::Button::with_label(tr("Save GIF"));
        let stop = gtk::Button::from_icon_name("window-close-symbolic");
        name(&stop, tr("Stop repeating"));
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        for button in [&clip, &gif, &stop] {
            button.add_css_class("flat");
            buttons.append(button);
        }
        let cancel = gtk::Button::with_label(tr("Cancel"));
        cancel.add_css_class("flat");
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        content.add_css_class("part-bar");
        content.append(&label);
        content.append(&buttons);
        content.append(&cancel);
        let widget = gtk::Revealer::new();
        widget.set_transition_type(gtk::RevealerTransitionType::Crossfade);
        widget.set_transition_duration(140);
        widget.set_halign(gtk::Align::Start);
        widget.set_valign(gtk::Align::Start);
        widget.set_can_target(false);
        widget.set_child(Some(&content));
        let this = Rc::new(Self {
            widget,
            label,
            buttons,
            clip,
            gif,
            cancel,
            player,
            playlist,
            osd,
            marks,
            window: window.clone(),
            toast,
            path: RefCell::default(),
            part: Cell::default(),
            allowed: Cell::new(true),
            saving: RefCell::default(),
        });
        let on = |button: &gtk::Button, act: fn(&Rc<Self>)| {
            let part = Rc::downgrade(&this);
            button.connect_clicked(move |_| {
                if let Some(part) = part.upgrade() {
                    act(&part);
                }
            });
        };
        on(&this.clip, |part| part.save(false));
        on(&this.gif, |part| part.save(true));
        on(&stop, |part| part.set(Part::default()));
        on(&this.cancel, |part| {
            if let Some(cancel) = &*part.saving.borrow() {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        this.show(None);
        this
    }

    /// Marks the start, then the end, and then lets the file go on.
    pub fn press(&self) {
        let known = self.current().is_some_and(|item| item.kind != MediaKind::Image);
        let Some(position) = self.player.get_f64("time-pos").filter(|_| known) else { return };
        let part = self.part.get().press(position);
        self.set(part);
        // libmpv does not go back from a position that is already past the end.
        if let Some((start, _)) = part.whole() {
            let _ = self.player.command(&["seek", &format!("{start:.3}"), "absolute+exact"]);
        }
        self.osd.show(&match (part.start, part.end) {
            (None, _) => tr("Repeat off").into(),
            (Some(start), None) => tr_with("Repeat from {}. Press B again at the end", format_time(start)),
            (Some(start), Some(end)) => {
                tr_with("Repeating {}", format!("{} – {}", format_time(start), format_time(end)))
            }
        });
    }

    /// The marks belong to one file. The bar comes and goes with the other
    /// controls, and like them it stays in place to take the click that wakes it.
    pub fn update(&self, controls: bool, allowed: bool) {
        self.allowed.set(allowed);
        self.reveal();
        if let Some(bar) = self.widget.child() {
            if controls || self.saving.borrow().is_some() {
                bar.remove_css_class("faded");
            } else {
                bar.add_css_class("faded");
            }
        }
        let path = self.player.get_string("path");
        if *self.path.borrow() != path {
            self.path.replace(path);
            if self.part.get() != Part::default() {
                self.set(Part::default());
            }
        }
    }

    fn current(&self) -> Option<MediaItem> {
        let state = self.playlist.borrow();
        state.items.get(state.current?).cloned()
    }

    fn set(&self, part: Part) {
        self.part.set(part);
        for (property, second) in [("ab-loop-a", part.start), ("ab-loop-b", part.end)] {
            let value = second.map_or("no".into(), |second| format!("{second:.3}"));
            let _ = self.player.set_property_string(property, &value);
        }
        self.marks.set_part(part.start.map(|start| (start, part.end.unwrap_or(start))));
        self.show(None);
    }

    /// `progress` while something is being saved.
    fn show(&self, progress: Option<f64>) {
        let part = self.part.get();
        let saving = self.saving.borrow().is_some();
        self.buttons.set_visible(!saving);
        self.cancel.set_visible(saving);
        let whole = part.whole();
        self.clip.set_visible(whole.is_some());
        let video = self.current().is_some_and(|item| item.kind == MediaKind::Video);
        self.gif.set_visible(whole.is_some() && video);
        let times = |(start, end)| format!("{} – {}", format_time(start), format_time(end));
        self.label.set_text(&match (saving, whole, part.start) {
            // A GIF is written all at once, at the end.
            (true, ..) => match progress.filter(|done| *done > 0.0) {
                Some(done) => tr_with("Saving… {}%", (done * 100.0).round()),
                None => tr("Saving…").into(),
            },
            (false, Some(whole), _) => times(whole),
            (false, None, Some(start)) => format!("{} – …", format_time(start)),
            _ => self.label.text().into(),
        });
        self.reveal();
    }

    fn reveal(&self) {
        let marked = self.part.get().start.is_some();
        let open = self.saving.borrow().is_some() || marked && self.allowed.get();
        self.widget.set_reveal_child(open);
        self.widget.set_can_target(open);
    }

    fn save(self: &Rc<Self>, gif: bool) {
        let (Some((start, end)), Some(item)) = (self.part.get().whole(), self.current()) else {
            return;
        };
        if item.path.contains("://") {
            self.toast.add_toast(adw::Toast::new(tr("Only files on this computer can be saved as a clip")));
            return;
        }
        if gif && end - start > clips::LONGEST_GIF {
            let note = tr_with("A GIF can be up to {} seconds long. Save a clip instead", clips::LONGEST_GIF);
            self.toast.add_toast(adw::Toast::new(&note));
            return;
        }
        let clip = Clip {
            media: item.path,
            title: item.title,
            start,
            end,
            format: match item.kind {
                MediaKind::Audio => Format::Sound,
                _ if gif => Format::Gif,
                _ => Format::Video,
            },
            tracks: Tracks::of(&self.player),
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.saving.replace(Some(cancel.clone()));
        self.show(None);
        let (sender, mut news) = unbounded_channel();
        std::thread::spawn(move || {
            let result = clips::save(&clip, &cancel, |done| drop(sender.send(News::Progress(done))));
            let result = if cancel.load(Ordering::Relaxed) { Err(String::new()) } else { result };
            let _ = sender.send(News::Done(result));
        });
        let part = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Some(news) = news.recv().await {
                let Some(part) = part.upgrade() else { return };
                match news {
                    News::Progress(done) => part.show(Some(done)),
                    News::Done(result) => {
                        part.saving.take();
                        part.show(None);
                        part.tell(result);
                    }
                }
            }
        });
    }

    fn tell(&self, result: Result<PathBuf, String>) {
        let toast = match result {
            Ok(path) => {
                let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                // A title may hold signs that mean something in markup.
                let toast = adw::Toast::builder().use_markup(false).timeout(8);
                let toast = toast.title(tr_with("Saved: {}", file)).button_label(tr("Show")).build();
                let window = self.window.clone();
                toast.connect_button_clicked(move |_| {
                    let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(&path)));
                    launcher.open_containing_folder(Some(&window), None::<&gio::Cancellable>, |_| ());
                });
                toast
            }
            Err(err) if err.is_empty() => return,
            Err(err) => {
                eprintln!("Vitral: cannot save the clip: {err}");
                adw::Toast::new(tr("Could not save the clip"))
            }
        };
        self.toast.add_toast(toast);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_presses_mark_and_forget_a_part() {
        let part = Part::default().press(10.0);
        assert_eq!(part, Part { start: Some(10.0), end: None });
        assert_eq!(part.press(10.1).whole(), None, "too short");
        assert_eq!(part.press(4.0), Part { start: Some(4.0), end: None }, "it went back");
        let part = part.press(15.0);
        assert_eq!(part.whole(), Some((10.0, 15.0)));
        assert_eq!(part.press(12.0), Part::default());
    }
}
