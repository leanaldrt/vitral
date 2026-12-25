// Watching on a television: the list to choose one, and the remote control that
// covers the picture meanwhile. The file stays open here, paused and silent, so
// opening another one, from wherever it is, sends that one to the television.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::cast::{self, Event, Media, Phase, Session, Tv};
use crate::dialogue;
use crate::i18n::{tr, tr_message, tr_with};
use crate::media::{MediaItem, MediaKind};
use crate::mpv::Player;
use crate::positions;
use crate::series;
use crate::ui::popups::name;
use crate::ui::window::format_time;
use gtk::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const STEP: f64 = 10.0;
/// The slider keeps the place the user gave it until the television gets there.
const HOLD: Duration = Duration::from_millis(2500);

/// A television in use, and what it does.
struct Active {
    session: Session,
    /// The file it was told to play.
    sent: Option<String>,
    /// What it says is still about the file before this one.
    late: bool,
    phase: Phase,
    position: f64,
    duration: f64,
    moved: Option<Instant>,
}

pub struct TvPage {
    pub widget: gtk::Box,
    window: adw::ApplicationWindow,
    toast: adw::ToastOverlay,
    player: Rc<Player>,
    /// Opens the file that follows, and tells whether there is one.
    next: Box<dyn Fn() -> bool>,
    active: RefCell<Option<Active>>,
    /// Counts the televisions used, to tell the messages of the last one.
    turn: Cell<u32>,
    place: gtk::Label,
    title: gtk::Label,
    status: gtk::Label,
    elapsed: gtk::Label,
    total: gtk::Label,
    seek: gtk::Scale,
    times: gtk::Box,
    play: gtk::Button,
    steps: [gtk::Button; 2],
    volume: gtk::Scale,
    volume_row: gtk::Box,
    /// The sliders are being moved by the television and not by the user.
    syncing: Cell<bool>,
}

fn slider(end: f64) -> gtk::Scale {
    let slider = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, end, 1.0);
    slider.set_draw_value(false);
    slider.set_hexpand(true);
    slider
}

impl TvPage {
    pub fn new(
        window: &adw::ApplicationWindow,
        toast: adw::ToastOverlay,
        player: Rc<Player>,
        step: impl Fn(i32) + 'static,
        next: impl Fn() -> bool + 'static,
    ) -> Rc<Self> {
        let label = |classes: &[&str]| {
            let label = gtk::Label::new(None);
            label.set_css_classes(classes);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label
        };
        let button = |icon: &str, text: &'static str| {
            let button = gtk::Button::from_icon_name(icon);
            button.add_css_class("flat");
            button.set_valign(gtk::Align::Center);
            name(&button, text);
            button
        };
        let icon = gtk::Image::from_icon_name("tv-symbolic");
        icon.set_pixel_size(72);
        let place = label(&["accent", "heading"]);
        let title = label(&["title-1"]);
        let status = label(&["dim-label"]);
        let (elapsed, total) = (label(&["time-label"]), label(&["time-label"]));
        let seek = slider(1.0);
        name(&seek, tr("Position"));
        let times = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        times.append(&elapsed);
        times.append(&seek);
        times.append(&total);

        let previous = button("media-skip-backward-symbolic", tr("Previous"));
        let back = button("media-seek-backward-symbolic", tr("Back 10 seconds"));
        let play = button("media-playback-start-symbolic", tr("Play / Pause"));
        play.add_css_class("cast-play");
        let forward = button("media-seek-forward-symbolic", tr("Forward 10 seconds"));
        let following = button("media-skip-forward-symbolic", tr("Next"));
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        buttons.set_halign(gtk::Align::Center);
        for button in [&previous, &back, &play, &forward, &following] {
            buttons.append(button);
        }

        let volume = slider(100.0);
        name(&volume, tr("Volume of the television"));
        let volume_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        volume_row.append(&gtk::Image::from_icon_name("audio-volume-high-symbolic"));
        volume_row.append(&volume);
        volume_row.set_visible(false);

        let stop = gtk::Button::with_label(tr("Go On Here"));
        stop.set_halign(gtk::Align::Center);
        stop.add_css_class("open-button");

        let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
        column.set_valign(gtk::Align::Center);
        column.set_vexpand(true);
        for part in [
            icon.upcast_ref::<gtk::Widget>(),
            place.upcast_ref(),
            title.upcast_ref(),
            status.upcast_ref(),
            times.upcast_ref(),
            buttons.upcast_ref(),
            volume_row.upcast_ref(),
            stop.upcast_ref(),
        ] {
            column.append(part);
        }
        let clamp = adw::Clamp::new();
        clamp.set_maximum_size(560);
        clamp.set_child(Some(&column));
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("cast-page");
        widget.append(&clamp);
        widget.set_visible(false);

        let this = Rc::new(Self {
            widget,
            window: window.clone(),
            toast,
            player,
            next: Box::new(next),
            active: RefCell::default(),
            turn: Cell::default(),
            place,
            title,
            status,
            elapsed,
            total,
            seek,
            times,
            play,
            steps: [back, forward],
            volume,
            volume_row,
            syncing: Cell::default(),
        });
        let step = Rc::new(step);
        for (button, direction) in [(&previous, -1), (&following, 1)] {
            let step = step.clone();
            button.connect_clicked(move |_| step(direction));
        }
        for (button, seconds) in this.steps.iter().zip([-STEP, STEP]) {
            let page = Rc::downgrade(&this);
            button.connect_clicked(move |_| {
                if let Some(page) = page.upgrade() {
                    page.move_by(seconds);
                }
            });
        }
        let page = Rc::downgrade(&this);
        this.play.connect_clicked(move |_| {
            if let Some(page) = page.upgrade() {
                page.toggle();
            }
        });
        let page = Rc::downgrade(&this);
        stop.connect_clicked(move |_| {
            if let Some(page) = page.upgrade() {
                page.leave();
                let _ = page.player.set_flag("pause", false);
            }
        });
        let page = Rc::downgrade(&this);
        this.seek.connect_value_changed(move |seek| {
            if let Some(page) = page.upgrade().filter(|page| !page.syncing.get()) {
                page.move_to(seek.value());
            }
        });
        let page = Rc::downgrade(&this);
        this.volume.connect_value_changed(move |volume| {
            let Some(page) = page.upgrade().filter(|page| !page.syncing.get()) else { return };
            if let Some(active) = page.active.borrow().as_ref() {
                active.session.volume(volume.value() as u32);
            };
        });
        this
    }

    pub fn is_on(&self) -> bool {
        self.active.borrow().is_some()
    }

    /// Shows the televisions of the network to choose one.
    pub fn choose(self: &Rc<Self>) {
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::None);
        list.add_css_class("boxed-list");
        list.set_visible(false);
        let spinner = adw::Spinner::new();
        spinner.set_size_request(24, 24);
        let status = gtk::Label::new(Some(tr("Looking for televisions…")));
        let searching = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        searching.set_halign(gtk::Align::Center);
        searching.append(&spinner);
        searching.append(&status);
        let help = gtk::Label::new(Some(tr(
            "It has to be on and in the same network as this PC. If Windows asks, let Vitral use the private network.",
        )));
        help.add_css_class("dim-label");
        help.add_css_class("caption");
        help.set_wrap(true);
        help.set_justify(gtk::Justification::Center);
        let again = gtk::Button::with_label(tr("Search Again"));
        again.set_halign(gtk::Align::Center);
        again.set_visible(false);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 16);
        content.set_margin_top(12);
        content.set_margin_bottom(20);
        content.set_margin_start(20);
        content.set_margin_end(20);
        content.append(&list);
        content.append(&searching);
        content.append(&again);
        content.append(&help);
        let scrolled = gtk::ScrolledWindow::new();
        scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scrolled.set_child(Some(&content));
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&adw::WindowTitle::new(tr("Watch on the TV"), "")));
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&scrolled));
        let dialog = adw::Dialog::builder().content_width(440).content_height(340).child(&toolbar).build();

        let cancel = Arc::new(AtomicBool::new(false));
        {
            let cancel = cancel.clone();
            dialog.connect_closed(move |_| cancel.store(true, Ordering::Relaxed));
        }
        let page = Rc::downgrade(self);
        let weak = dialog.downgrade();
        let search = Rc::new(move || {
            list.remove_all();
            list.set_visible(false);
            status.set_text(tr("Looking for televisions…"));
            spinner.set_visible(true);
            let (sender, mut found) = tokio::sync::mpsc::unbounded_channel();
            let cancel = cancel.clone();
            std::thread::spawn(move || cast::find(&cancel, |tv| drop(sender.send(tv))));
            let (list, status, spinner) = (list.clone(), status.clone(), spinner.clone());
            let (page, dialog) = (page.clone(), weak.clone());
            async move {
                while let Some(tv) = found.recv().await {
                    list.append(&row(&tv, &page, &dialog));
                    list.set_visible(true);
                }
                spinner.set_visible(false);
                let none = !list.is_visible();
                status.set_text(if none { tr("No television was found") } else { "" });
            }
        });
        let run = move |again: gtk::Button| {
            again.set_visible(false);
            let done = search();
            glib::spawn_future_local(async move {
                done.await;
                again.set_visible(true);
            });
        };
        run(again.clone());
        again.connect_clicked(move |again| run(again.clone()));
        crate::ui::dismiss::register(&dialog);
        dialog.present(Some(&self.window));
    }

    fn start(self: &Rc<Self>, tv: Tv) {
        self.leave();
        let turn = self.turn.get() + 1;
        self.turn.set(turn);
        self.place.set_text(&tr_with("Watching on {}", &tv.name));
        let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
        let session = Session::new(tv, move |event| drop(sender.send(event)));
        self.active.replace(Some(Active {
            session,
            sent: None,
            late: true,
            phase: Phase::Loading,
            position: 0.0,
            duration: 0.0,
            moved: None,
        }));
        let _ = self.player.set_flag("mute", true);
        let _ = self.player.set_flag("pause", true);
        self.volume_row.set_visible(false);
        self.widget.set_visible(true);
        self.show();
        let page = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Some(event) = events.recv().await {
                let Some(page) = page.upgrade().filter(|page| page.turn.get() == turn) else {
                    return;
                };
                page.hear(event);
            }
        });
    }

    /// Stops the television. The file stays here where it was there.
    pub fn leave(&self) {
        let Some(active) = self.active.take() else { return };
        self.turn.set(self.turn.get() + 1);
        self.widget.set_visible(false);
        let _ = self.player.set_flag("pause", true);
        let _ = self.player.set_flag("mute", false);
        if active.sent.is_some() && active.sent == self.player.get_string("path") && active.duration > 0.0 {
            let position = format!("{:.3}", active.position);
            let _ = self.player.command(&["seek", &position, "absolute+exact"]);
        }
    }

    /// The program is about to end.
    pub fn finish(&self) {
        if let Some(active) = self.active.take() {
            active.session.finish();
        }
    }

    /// Call it often, with the file that is open here. It goes to the television when
    /// it is another one.
    pub fn update(self: &Rc<Self>, item: Option<&MediaItem>, position: f64, length: f64) {
        let mut borrowed = self.active.borrow_mut();
        let Some(active) = borrowed.as_mut() else { return };
        let playing = !self.player.get_flag("pause").unwrap_or(true);
        if playing {
            let _ = self.player.set_flag("pause", true);
        }
        let Some(item) = item else { return };
        if active.sent.as_ref() == Some(&item.path) {
            drop(borrowed);
            // Space and the keys of the keyboard for media start it here.
            if playing {
                self.toggle();
            }
            return;
        }
        let ready = self.player.get_string("path").as_ref() == Some(&item.path)
            // Before that, neither the place to start from nor the subtitles are known.
            && self.player.get_f64("time-pos").is_some()
            && (item.kind == MediaKind::Image || length > 0.0);
        if !ready {
            return;
        }
        if item.path.contains("://") {
            drop(borrowed);
            self.leave();
            self.say(tr("Only files of this PC can go to the television"));
            return;
        }
        active.sent = Some(item.path.clone());
        active.late = true;
        active.phase = Phase::Loading;
        active.duration = if item.kind == MediaKind::Image { 0.0 } else { length };
        active.position = if item.kind == MediaKind::Image { 0.0 } else { position };
        let tracks = self.player.get_string("track-list").unwrap_or_default();
        active.session.play(
            Media {
                path: PathBuf::from(&item.path),
                title: item.title.clone(),
                kind: item.kind,
                duration: active.duration,
                subtitles: subtitle_file(&tracks).and_then(|file| dialogue::as_srt(Path::new(&file))),
            },
            active.position,
        );
        drop(borrowed);
        self.title.set_text(&item.title);
        self.show();
    }

    fn hear(&self, event: Event) {
        match event {
            Event::Volume(volume) => {
                self.syncing.set(true);
                self.volume.set_value(f64::from(volume));
                self.syncing.set(false);
                self.volume_row.set_visible(true);
            }
            Event::Failed(err) => {
                self.leave();
                self.say(&tr_message(&err));
            }
            Event::State { phase, position, duration } => {
                let mut borrowed = self.active.borrow_mut();
                let Some(active) = borrowed.as_mut() else { return };
                active.late &= phase != Phase::Loading;
                if active.late {
                    return;
                }
                let held = active.moved.is_some_and(|moved| moved.elapsed() < HOLD);
                active.phase = phase;
                if !held || phase == Phase::Ended {
                    active.position = position;
                }
                if duration > 0.0 {
                    active.duration = duration;
                }
                let path = active.sent.clone().unwrap_or_default();
                let (position, length) = (active.position, active.duration);
                drop(borrowed);
                match phase {
                    Phase::Playing | Phase::Paused if length > 0.0 => {
                        positions::note(&path, position, length);
                        if crate::ui::window::series_ends(position, length) {
                            series::note_end(&path);
                        }
                    }
                    Phase::Ended => {
                        positions::forget(&path);
                        series::note_end(&path);
                        self.go_on();
                        return;
                    }
                    Phase::Stopped => {
                        self.leave();
                        self.say(tr("The television stopped"));
                        return;
                    }
                    _ => {}
                }
                self.show();
            }
        }
    }

    fn go_on(&self) {
        if let Some(active) = self.active.borrow_mut().as_mut() {
            // The same file goes again when it repeats.
            active.sent = None;
            active.position = 0.0;
        }
        let _ = self.player.command(&["seek", "0", "absolute+exact"]);
        if !(self.next)() {
            self.leave();
        }
    }

    fn say(&self, text: &str) {
        let mut rest = text.chars();
        let first = rest.next().map(|first| first.to_uppercase().to_string());
        let toast = adw::Toast::new(&(first.unwrap_or_default() + rest.as_str()));
        toast.set_use_markup(false);
        self.toast.add_toast(toast);
    }

    fn show(&self) {
        let borrowed = self.active.borrow();
        let Some(active) = borrowed.as_ref() else { return };
        let paused = active.phase == Phase::Paused;
        self.status.set_text(match active.phase {
            Phase::Loading if active.sent.is_none() => tr("Open something to watch it there"),
            Phase::Loading => tr("Connecting…"),
            Phase::Paused => tr("Paused"),
            _ => "",
        });
        self.play.set_icon_name(if paused {
            "media-playback-start-symbolic"
        } else {
            "media-playback-pause-symbolic"
        });
        let moves = active.duration > 0.0;
        self.times.set_visible(moves);
        self.play.set_visible(moves);
        for step in &self.steps {
            step.set_visible(moves);
        }
        self.elapsed.set_text(&format_time(active.position));
        self.total.set_text(&format_time(active.duration));
        self.syncing.set(true);
        self.seek.set_range(0.0, active.duration.max(1.0));
        self.seek.set_value(active.position);
        self.syncing.set(false);
    }

    fn toggle(&self) {
        if let Some(active) = self.active.borrow_mut().as_mut() {
            let pause = active.phase != Phase::Paused;
            active.session.pause(pause);
            active.phase = if pause { Phase::Paused } else { Phase::Playing };
        }
        self.show();
    }

    fn move_to(&self, position: f64) {
        if let Some(active) = self.active.borrow_mut().as_mut().filter(|it| it.duration > 0.0) {
            // Going past the end would count as an error of the television.
            active.position = position.clamp(0.0, (active.duration - 2.0).max(0.0));
            active.moved = Some(Instant::now());
            active.session.seek(active.position);
        }
        self.show();
    }

    fn move_by(&self, seconds: f64) {
        let position = self.active.borrow().as_ref().map(|active| active.position);
        if let Some(position) = position {
            self.move_to(position + seconds);
        }
    }

    /// The keys that mean something for the television. Tells whether nobody else
    /// should get this one.
    pub fn key(&self, key: gdk::Key) -> bool {
        use gdk::Key;
        if !self.is_on() {
            return false;
        }
        match key {
            Key::Left => self.move_by(-STEP),
            Key::Right => self.move_by(STEP),
            Key::Up => self.volume.set_value(self.volume.value() + 5.0),
            Key::Down => self.volume.set_value(self.volume.value() - 5.0),
            Key::space => self.toggle(),
            // To move around the page, change of file, and leave fullscreen.
            Key::Tab | Key::ISO_Left_Tab | Key::Return | Key::KP_Enter => return false,
            Key::Page_Up | Key::Page_Down => return false,
            Key::Escape | Key::f | Key::F11 | Key::F1 => return false,
            // Everything else is about the picture here, which nobody sees.
            _ => {}
        }
        true
    }
}

fn row(tv: &Tv, page: &std::rc::Weak<TvPage>, dialog: &glib::WeakRef<adw::Dialog>) -> adw::ActionRow {
    let row = adw::ActionRow::new();
    row.set_use_markup(false);
    row.set_title(&tv.name);
    row.set_subtitle(&tv.model);
    row.add_prefix(&gtk::Image::from_icon_name("tv-symbolic"));
    row.set_activatable(true);
    let (tv, page, dialog) = (tv.clone(), page.clone(), dialog.clone());
    row.connect_activated(move |_| {
        if let Some(dialog) = dialog.upgrade() {
            dialog.close();
        }
        if let Some(page) = page.upgrade() {
            page.start(tv.clone());
        }
    });
    row
}

/// The file of the subtitles on screen. Those inside the video already go with it.
fn subtitle_file(tracks: &str) -> Option<String> {
    let tracks: serde_json::Value = serde_json::from_str(tracks).ok()?;
    let shown = tracks.as_array()?.iter().find(|track| {
        track["type"] == "sub"
            && track["selected"] == true
            && track["main-selection"].as_i64() != Some(1)
    })?;
    Some(shown["external-filename"].as_str()?.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_subtitles_on_screen_that_are_a_file_go_along() {
        let list = |selected: &str| {
            format!(
                r#"[{{"type":"video","selected":true}},
                {{"type":"sub","external-filename":"a.srt","selected":{selected}}},
                {{"type":"sub","selected":true}}]"#
            )
        };
        assert_eq!(subtitle_file(&list("true")).as_deref(), Some("a.srt"));
        assert_eq!(subtitle_file(&list("false")), None);
        assert_eq!(subtitle_file(""), None);
    }
}
