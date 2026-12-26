// Plays HDR videos with all their brightness on an HDR screen. The picture goes in a
// window of its own that covers the one of GTK, so it is cut wherever the interface
// has to be seen. Everywhere else, HDR videos are adapted to a common screen.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::tr;
use crate::mpv::Player;
use crate::platform::hdr::{self, Area, Canvas};
use crate::settings::{self, Settings};
use gtk::prelude::*;
use libadwaita as adw;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How often the picture follows the window and the panels, and the screen is checked.
const FOLLOW: Duration = Duration::from_millis(33);
const CHECK: Duration = Duration::from_secs(2);
/// libmpv had time enough to start drawing.
const START: Duration = Duration::from_secs(6);

/// By when the common way of drawing is ready again.
const SETTLED: Duration = Duration::from_millis(600);

/// Tests force it where there is no such screen: the brightness is not real there.
fn forced() -> bool {
    std::env::var_os("VITRAL_HDR_FORCE").is_some()
}

pub struct Hdr {
    window: adw::ApplicationWindow,
    player: Rc<Player>,
    picture: gtk::GLArea,
    /// What is drawn over the picture is inside of these.
    layers: Vec<gtk::Widget>,
    /// The text in the middle, which would cut the picture in two.
    note: gtk::Label,
    settings: Rc<RefCell<Settings>>,
    toast: adw::ToastOverlay,
    canvas: Cell<Option<Canvas>>,
    asked: Cell<bool>,
    /// Since when libmpv draws in the canvas.
    since: Cell<Option<Instant>>,
    failed: Cell<bool>,
    offered: Cell<bool>,
    /// Whether the screen is HDR, and when that was known.
    screen: Cell<(bool, Option<Instant>)>,
    checking: Cell<bool>,
    placed: Cell<Option<(Area, Option<Area>)>>,
}

impl Hdr {
    pub fn new(
        window: &adw::ApplicationWindow,
        player: Rc<Player>,
        picture: &gtk::GLArea,
        layers: Vec<gtk::Widget>,
        note: &gtk::Label,
        settings: Rc<RefCell<Settings>>,
        toast: adw::ToastOverlay,
    ) -> Rc<Self> {
        Rc::new(Self {
            window: window.clone(),
            player,
            picture: picture.clone(),
            layers,
            note: note.clone(),
            settings,
            toast,
            canvas: Cell::default(),
            asked: Cell::default(),
            since: Cell::default(),
            failed: Cell::default(),
            offered: Cell::default(),
            screen: Cell::default(),
            checking: Cell::default(),
            placed: Cell::default(),
        })
    }

    /// Call it often. `free` tells whether a video alone fills the window.
    pub fn update(self: &Rc<Self>, free: bool) {
        // While a file opens nothing is known, and it goes on as it was.
        let hdr = match self.player.get_string("video-params/gamma") {
            Some(gamma) => is_hdr(&gamma),
            None => self.since.get().is_some(),
        };
        if !(free && hdr) || self.failed.get() {
            self.leave();
            return;
        }
        self.check_screen();
        if !self.screen.get().0 && !forced() {
            self.leave();
            return;
        }
        let wanted = self.settings.borrow().hdr;
        match wanted {
            Some(true) => self.enter(),
            Some(false) => self.leave(),
            None => self.offer(),
        }
        let late = self.since.get().is_some_and(|since| since.elapsed() > START);
        if late && self.player.get_string("current-vo").as_deref() != Some("gpu-next") {
            eprintln!("Vitral: this PC cannot draw in HDR");
            self.failed.set(true);
            self.leave();
        }
    }

    /// Asks Windows in another thread, as a graphics card may be asleep.
    fn check_screen(self: &Rc<Self>) {
        let (_, known) = self.screen.get();
        if self.checking.get() || known.is_some_and(|known| known.elapsed() < CHECK) {
            return;
        }
        let Some(window) = crate::platform::window_handle(&self.window) else { return };
        let window = window as isize;
        self.checking.set(true);
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let hdr = gio::spawn_blocking(move || hdr::screen_is_hdr(window)).await;
            if let Some(this) = this.upgrade() {
                this.checking.set(false);
                this.screen.set((hdr.unwrap_or(false), Some(Instant::now())));
            }
        });
    }

    fn offer(self: &Rc<Self>) {
        if self.offered.replace(true) {
            return;
        }
        let toast = adw::Toast::new(tr("This video and your screen are HDR"));
        toast.set_button_label(Some(tr("Turn On HDR")));
        toast.set_timeout(12);
        let settings = self.settings.clone();
        toast.connect_button_clicked(move |_| {
            settings.borrow_mut().hdr = Some(true);
            settings::save(&settings.borrow());
        });
        self.toast.add_toast(toast);
    }

    fn enter(self: &Rc<Self>) {
        if self.since.get().is_some() {
            return;
        }
        let Some(canvas) = self.canvas.get() else {
            self.make_canvas();
            return;
        };
        self.since.set(Some(Instant::now()));
        self.placed.set(None);
        self.note.set_valign(gtk::Align::Start);
        self.note.set_margin_top(64);
        self.follow(canvas);
        self.draw_with(&[
            ("wid", &canvas.id().to_string()),
            ("gpu-context", "d3d11"),
            // It draws in its own thread, and may take its time there.
            ("video-timing-offset", "0.050"),
            ("vo", "gpu-next"),
        ]);
        let this = Rc::downgrade(self);
        glib::timeout_add_local(FOLLOW, move || {
            let Some(this) = this.upgrade().filter(|this| this.since.get().is_some()) else {
                return glib::ControlFlow::Break;
            };
            this.follow(canvas);
            glib::ControlFlow::Continue
        });
    }

    fn make_canvas(self: &Rc<Self>) {
        if self.asked.replace(true) {
            return;
        }
        let Some(window) = crate::platform::window_handle(&self.window) else {
            self.asked.set(false);
            return;
        };
        let (sender, made) = tokio::sync::oneshot::channel();
        Canvas::create(window, move |canvas| {
            let _ = sender.send(canvas);
        });
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let canvas = made.await.ok().flatten();
            if let Some(this) = this.upgrade() {
                this.failed.set(canvas.is_none());
                this.canvas.set(canvas);
            }
        });
    }

    /// Goes back to drawing inside of GTK.
    pub fn leave(&self) {
        if self.since.take().is_none() {
            return;
        }
        self.note.set_valign(gtk::Align::Center);
        self.note.set_margin_top(0);
        self.draw_with(&[("vo", "libmpv"), ("wid", "-1"), ("video-timing-offset", "0")]);
        if let Some(canvas) = self.canvas.get() {
            canvas.place((0, 0, 0, 0), None);
        }
        // While paused there is only one picture to draw, and it may arrive before
        // GTK is ready for it. Ask for it once more.
        let (player, picture) = (self.player.clone(), self.picture.downgrade());
        glib::timeout_add_local_once(SETTLED, move || {
            let still = player.get_flag("pause") == Some(true)
                && player.get_flag("eof-reached") != Some(true)
                && player.get_string("current-vo").as_deref() == Some("libmpv");
            if still {
                let _ = player.command(&["seek", "0", "relative+exact"]);
            }
            if let Some(picture) = picture.upgrade() {
                picture.queue_render();
            }
        });
    }

    /// Changes how libmpv draws. The video is off meanwhile, so that it starts once.
    fn draw_with(&self, options: &[(&str, &str)]) {
        let track = self.player.get_string("vid").unwrap_or_else(|| "auto".into());
        let around = |value| std::iter::once(("vid", value));
        for (name, value) in around("no").chain(options.iter().copied()).chain(around(&track)) {
            if let Err(err) = self.player.set_property_string(name, value) {
                eprintln!("Vitral: cannot set {name}: {err}");
            }
        }
        // What was drawn before would stay behind.
        self.picture.queue_render();
    }

    fn follow(&self, canvas: Canvas) {
        let Some(surface) = self.window.surface() else { return };
        let scale = surface.scale();
        let (left, top) = self.window.surface_transform();
        let area = |widget: &gtk::Widget| {
            let bounds = widget.compute_bounds(&self.window)?;
            let pixels = |from: f64, length: f32| {
                let start = (from * scale).round();
                (start as i32, ((from + f64::from(length)) * scale - start).round() as i32)
            };
            let (x, width) = pixels(left + f64::from(bounds.x()), bounds.width());
            let (y, height) = pixels(top + f64::from(bounds.y()), bounds.height());
            Some((x, y, width, height)).filter(|_| width > 0 && height > 0)
        };
        let Some(whole) = area(self.picture.upcast_ref()) else { return };
        let mut above = Vec::new();
        for layer in &self.layers {
            above.extend(shown(layer).iter().filter_map(area));
        }
        let seen = if crate::ui::dismiss::any_open() { None } else { free(whole, &above) };
        if self.placed.replace(Some((whole, seen))) != Some((whole, seen)) {
            canvas.place(whole, seen);
        }
    }
}

fn is_hdr(gamma: &str) -> bool {
    matches!(gamma, "pq" | "hlg")
}

/// What is on screen in a layer, other than its main child, which is what it covers.
fn shown(layer: &gtk::Widget) -> Vec<gtk::Widget> {
    let main = if let Some(overlay) = layer.downcast_ref::<gtk::Overlay>() {
        overlay.child()
    } else if let Some(overlay) = layer.downcast_ref::<adw::ToastOverlay>() {
        overlay.child()
    } else {
        return Some(layer.clone()).filter(on_screen).into_iter().collect();
    };
    let children = std::iter::successors(layer.first_child(), |child| child.next_sibling());
    children.filter(|child| Some(child) != main.as_ref() && on_screen(child)).collect()
}

fn on_screen(widget: &gtk::Widget) -> bool {
    let closed = widget
        .downcast_ref::<gtk::Revealer>()
        .is_some_and(|revealer| !revealer.reveals_child() && !revealer.is_child_revealed());
    widget.is_mapped() && !widget.has_css_class("faded") && !closed
}

/// The largest part of `whole` that is left without covering what is in `above`.
/// `None` when it would be too small to be worth it.
fn free(whole: Area, above: &[Area]) -> Option<Area> {
    let size = |area: &Area| i64::from(area.2.max(0)) * i64::from(area.3.max(0));
    let mut left = whole;
    for item in above {
        let (x, y, width, height) = left;
        let (right, bottom) = (x + width, y + height);
        let (item_right, item_bottom) = (item.0 + item.2, item.1 + item.3);
        if item.0 >= right || item_right <= x || item.1 >= bottom || item_bottom <= y {
            continue;
        }
        left = [
            (x, y, width, item.1 - y),
            (x, item_bottom, width, bottom - item_bottom),
            (x, y, item.0 - x, height),
            (item_right, y, right - item_right, height),
        ]
        .into_iter()
        .max_by_key(size)?;
    }
    (size(&left) * 6 > size(&whole)).then_some(left)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_leaves_room_for_the_bars_and_the_panels() {
        let whole = (10, 10, 1000, 600);
        assert_eq!(free(whole, &[]), Some(whole));
        // The header and the playback bar.
        let bars = [(10, 10, 1000, 50), (10, 500, 1000, 110)];
        assert_eq!(free(whole, &bars), Some((10, 60, 1000, 440)));
        // And the playlist at one side.
        let panel = [bars[0], bars[1], (710, 60, 300, 440)];
        assert_eq!(free(whole, &panel), Some((10, 60, 700, 440)));
        // Something out of the picture.
        assert_eq!(free(whole, &[(0, 0, 10, 600)]), Some(whole));
        // Something over all of it.
        assert_eq!(free(whole, &[(0, 0, 2000, 2000)]), None);
        assert_eq!(free((0, 0, 0, 0), &[]), None);
    }

    #[test]
    fn only_the_curves_of_hdr_count() {
        assert!(is_hdr("pq") && is_hdr("hlg"));
        assert!(!is_hdr("bt.1886") && !is_hdr("srgb") && !is_hdr(""));
    }
}
