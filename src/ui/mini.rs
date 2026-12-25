// The mini window: the picture alone, small and above the other windows.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::tr;
use crate::mpv::Player;
use crate::platform;
use crate::ui::popups::name;
use gtk::prelude::*;
use libadwaita as adw;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const WIDTH: f64 = 420.0;
/// Tall videos, and covers, are measured by this side instead.
const HEIGHT: f64 = 300.0;
/// How far the pointer goes before the window follows it.
const DRAG: f64 = 4.0;
/// GTK needs a moment to lay the window out, and until then it does not let it be
/// smaller than what it showed before.
const RESIZED: Duration = Duration::from_millis(150);

/// What to go back to.
struct Before {
    size: (i32, i32),
    place: Option<(i32, i32)>,
    maximized: bool,
    fullscreen: bool,
}

pub struct Mini {
    /// Covers the picture while the window is small.
    pub widget: gtk::Box,
    window: adw::ApplicationWindow,
    header: adw::HeaderBar,
    /// The pages of the window. Together they need more room than the picture.
    pages: gtk::Stack,
    /// The texts next to the cover of the music.
    texts: Option<gtk::Widget>,
    player: Rc<Player>,
    play: gtk::Button,
    progress: gtk::ProgressBar,
    before: RefCell<Option<Before>>,
    playing: Cell<Option<bool>>,
}

impl Mini {
    pub fn new(
        window: &adw::ApplicationWindow,
        header: &adw::HeaderBar,
        pages: &gtk::Stack,
        texts: Option<gtk::Widget>,
        player: Rc<Player>,
        step: impl Fn(i32) + 'static,
    ) -> Rc<Self> {
        let button = |icon: &str, text: &'static str| {
            let button = gtk::Button::from_icon_name(icon);
            button.add_css_class("flat");
            name(&button, text);
            button
        };
        let back = button("view-restore-symbolic", tr("Back to the full window (P)"));
        back.set_action_name(Some("win.mini"));
        let close = button("window-close-symbolic", tr("Close"));
        let top = gtk::CenterBox::new();
        top.set_start_widget(Some(&back));
        top.set_end_widget(Some(&close));
        let previous = button("media-skip-backward-symbolic", tr("Previous"));
        let play = button("media-playback-pause-symbolic", tr("Play / Pause"));
        play.add_css_class("mini-play");
        let next = button("media-skip-forward-symbolic", tr("Next"));
        let middle = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        middle.set_halign(gtk::Align::Center);
        middle.set_vexpand(true);
        for button in [&previous, &play, &next] {
            button.set_valign(gtk::Align::Center);
            middle.append(button);
        }
        let progress = gtk::ProgressBar::new();
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("mini-bar");
        widget.set_visible(false);
        widget.append(&top);
        widget.append(&middle);
        widget.append(&progress);

        let this = Rc::new(Self {
            widget,
            window: window.clone(),
            header: header.clone(),
            pages: pages.clone(),
            texts,
            player,
            play,
            progress,
            before: RefCell::default(),
            playing: Cell::default(),
        });
        {
            let window = window.clone();
            close.connect_clicked(move |_| window.close());
        }
        {
            let player = this.player.clone();
            this.play.connect_clicked(move |_| {
                let paused = player.get_flag("pause").unwrap_or(false);
                let _ = player.set_flag("pause", !paused);
            });
        }
        let step = Rc::new(step);
        for (button, direction) in [(&previous, -1), (&next, 1)] {
            let step = step.clone();
            button.connect_clicked(move |_| step(direction));
        }
        this.connect_pointer();
        this
    }

    /// The whole picture takes the window along, and two clicks bring it back.
    fn connect_pointer(self: &Rc<Self>) {
        let drag = gtk::GestureDrag::new();
        let window = self.window.downgrade();
        drag.connect_drag_update(move |drag, x, y| {
            let (Some(window), Some((from_x, from_y))) = (window.upgrade(), drag.start_point())
            else {
                return;
            };
            if x.hypot(y) < DRAG {
                return;
            }
            let (Some(surface), Some(device)) =
                (window.surface().and_downcast::<gdk::Toplevel>(), drag.device())
            else {
                return;
            };
            drag.set_state(gtk::EventSequenceState::Claimed);
            let time = drag.current_event_time();
            surface.begin_move(&device, gdk::BUTTON_PRIMARY as i32, from_x + x, from_y + y, time);
            // The system has the pointer now and will not tell when it is let go.
            drag.reset();
        });
        self.widget.add_controller(drag);
        let click = gtk::GestureClick::new();
        click.connect_pressed(|click, presses, _, _| {
            if let (2, Some(widget)) = (presses, click.widget()) {
                let _ = widget.activate_action("win.mini", None);
            }
        });
        self.widget.add_controller(click);
    }

    pub fn is_on(&self) -> bool {
        self.before.borrow().is_some()
    }

    pub fn enter(self: &Rc<Self>) {
        if self.is_on() {
            return;
        }
        let before = Before {
            size: self.window.default_size(),
            place: platform::window_place(&self.window),
            maximized: self.window.is_maximized(),
            fullscreen: self.window.is_fullscreen(),
        };
        if before.fullscreen {
            self.window.unfullscreen();
        }
        if before.maximized {
            self.window.unmaximize();
        }
        self.before.replace(Some(before));
        self.header.set_visible(false);
        self.widget.set_visible(true);
        self.window.add_css_class("mini");
        self.spread(false);
        let (width, height) = size_for(
            self.player.get_f64("dwidth").unwrap_or(0.0),
            self.player.get_f64("dheight").unwrap_or(0.0),
        );
        let mini = self.clone();
        glib::spawn_future_local(async move {
            glib::timeout_future(RESIZED).await;
            if !mini.is_on() {
                return;
            }
            platform::resize_window(&mini.window, (width, height));
            glib::timeout_future(RESIZED).await;
            if !mini.is_on() {
                return;
            }
            platform::keep_above(&mini.window, true);
            if let Some(corner) = platform::corner_place(&mini.window) {
                platform::move_window(&mini.window, corner);
            }
        });
    }

    pub fn leave(self: &Rc<Self>) {
        let Some(before) = self.before.take() else { return };
        self.widget.set_visible(false);
        self.header.set_visible(true);
        self.window.remove_css_class("mini");
        self.spread(true);
        platform::resize_window(&self.window, before.size);
        let mini = self.clone();
        glib::spawn_future_local(async move {
            glib::timeout_future(RESIZED).await;
            if mini.is_on() {
                return;
            }
            platform::keep_above(&mini.window, false);
            if let Some(place) = before.place {
                platform::move_window(&mini.window, place);
            }
            // Fullscreen is not something to land in from a small window.
            if before.maximized {
                mini.window.maximize();
            }
        });
    }

    fn spread(&self, full: bool) {
        self.pages.set_hhomogeneous(full);
        self.pages.set_vhomogeneous(full);
        if let Some(texts) = &self.texts {
            texts.set_visible(full);
        }
    }

    /// Runs `then` once the window is back to its size, right away if it is already.
    pub fn leave_for(self: &Rc<Self>, then: impl FnOnce() + 'static) {
        if self.is_on() {
            self.leave();
            glib::timeout_add_local_once(RESIZED * 2, then);
        } else {
            then();
        }
    }

    /// `shown` follows the pointer, like the bars of the full window.
    pub fn update(&self, shown: bool, position: f64, length: f64, playing: bool) {
        if !self.is_on() {
            return;
        }
        if shown {
            self.widget.remove_css_class("faded");
        } else {
            self.widget.add_css_class("faded");
        }
        self.progress.set_fraction(if length > 0.0 { (position / length).clamp(0.0, 1.0) } else { 0.0 });
        if self.playing.replace(Some(playing)) != Some(playing) {
            let icon = if playing { "media-playback-pause-symbolic" } else { "media-playback-start-symbolic" };
            self.play.set_icon_name(icon);
        }
    }
}

/// The size of the window for a picture, with its proportions.
fn size_for(width: f64, height: f64) -> (i32, i32) {
    if width <= 0.0 || height <= 0.0 {
        return (HEIGHT as i32, HEIGHT as i32);
    }
    let scale = (WIDTH / width).min(HEIGHT / height);
    // The buttons need some room, however long or flat the picture is.
    ((width * scale).round().max(220.0) as i32, (height * scale).round().max(150.0) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_takes_the_shape_of_the_picture() {
        assert_eq!(size_for(1920.0, 1080.0), (420, 236));
        assert_eq!(size_for(1080.0, 1920.0), (220, 300));
        assert_eq!(size_for(2390.0, 1000.0), (420, 176));
        assert_eq!(size_for(0.0, 0.0), (300, 300));
    }
}
