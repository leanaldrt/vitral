// What is on screen while the video of a site opens, and when it does not.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::{tr, tr_message, tr_with};
use crate::mpv::Player;
use crate::settings::{self, Settings};
use crate::sites;
use gtk::prelude::*;
use gtk::{gio, glib};
use libadwaita as adw;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Some sites let a list in but refuse its video, and libmpv keeps trying without an end.
const PATIENCE: Duration = Duration::from_secs(20);

pub struct Opening {
    pub widget: gtk::Box,
    label: gtk::Label,
    player: Rc<Player>,
    settings: Rc<RefCell<Settings>>,
    toast: adw::ToastOverlay,
    /// The address that waits for a newer yt-dlp.
    waiting: RefCell<Option<String>>,
    /// The last address that was already tried again.
    retried: RefCell<Option<String>>,
    busy: Cell<bool>,
    /// The address that is opening, and since when.
    since: RefCell<Option<(String, Instant)>>,
    /// The notice of the last address that did not open.
    notice: RefCell<Option<adw::Toast>>,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

impl Opening {
    pub fn new(player: Rc<Player>, settings: Rc<RefCell<Settings>>, toast: adw::ToastOverlay) -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 14);
        widget.set_halign(gtk::Align::Center);
        widget.set_valign(gtk::Align::Center);
        widget.set_can_target(false);
        widget.set_visible(false);
        widget.add_css_class("opening");
        let spinner = adw::Spinner::new();
        spinner.set_size_request(40, 40);
        widget.append(&spinner);
        let label = gtk::Label::new(None);
        label.set_wrap(true);
        label.set_max_width_chars(44);
        label.set_justify(gtk::Justification::Center);
        widget.append(&label);
        if settings.borrow().sites_checked.is_some() {
            // Someone who opens addresses. Not before the window is there.
            glib::timeout_add_local_once(Duration::from_secs(1), sites::warm_up);
        }
        Rc::new(Self {
            widget,
            label,
            player,
            settings,
            toast,
            waiting: RefCell::default(),
            retried: RefCell::default(),
            busy: Cell::default(),
            since: RefCell::default(),
            notice: RefCell::default(),
        })
    }

    /// `path` is what the playlist has as current.
    pub fn update(self: &Rc<Self>, path: Option<&str>) {
        let path = path.filter(|path| sites::is_address(path));
        // Something else was opened meanwhile.
        if self.waiting.borrow().as_deref() != path {
            self.waiting.take();
        }
        let shown = self.player.get_f64("time-pos").is_some()
            || self.player.get_f64("video-params/w").is_some();
        let waiting = self.waiting.borrow().is_some();
        let opening = path.is_some() && !shown && (waiting || self.player.get_string("path").is_some());
        if opening {
            if let Some(notice) = self.notice.take() {
                notice.dismiss();
            }
            let slow = {
                let mut since = self.since.borrow_mut();
                let path = path.unwrap_or_default();
                if waiting || since.as_ref().is_none_or(|(opening, _)| opening != path) {
                    since.replace((path.into(), Instant::now()));
                }
                since.as_ref().is_some_and(|(_, since)| since.elapsed() > PATIENCE)
            };
            self.label.set_text(if waiting {
                tr("Updating what opens this site…")
            } else if slow {
                tr("The site does not send the video. The link may have expired, or work only on its own page.")
            } else {
                tr("Opening the address…")
            });
        }
        if !opening {
            self.since.take();
        }
        self.widget.set_visible(opening);
        if path.is_some() && shown {
            self.keep_up_to_date();
        }
    }

    /// Once a day, and only for those who open addresses.
    fn keep_up_to_date(self: &Rc<Self>) {
        let due = {
            let settings = self.settings.borrow();
            // A date in the future comes from a clock that was wrong.
            let age = settings.sites_checked.and_then(|last| now().checked_sub(last));
            settings.updates.unwrap_or(true) && age.is_none_or(|age| age >= sites::DAY)
        };
        if !due || sites::program().is_none() || self.busy.replace(true) {
            return;
        }
        let this = self.clone();
        glib::spawn_future_local(async move {
            if let Err(err) = this.renew().await {
                eprintln!("Vitral: cannot update yt-dlp: {err}");
            }
        });
    }

    /// Needs `busy` to be set already, and clears it. A failed try also waits a day,
    /// so that a site that does not answer is not asked all the time.
    async fn renew(&self) -> Result<bool, String> {
        let result = gio::spawn_blocking(sites::update).await;
        self.busy.set(false);
        self.settings.borrow_mut().sites_checked = Some(now());
        settings::save(&self.settings.borrow());
        result.unwrap_or_else(|_| Err("the update failed".into()))
    }

    /// Libmpv could not open `path`. Tries once more with a newer yt-dlp if that may
    /// help. `answer` is what yt-dlp said, and `alone` whether there is nothing else to play.
    pub fn failed(self: &Rc<Self>, path: &str, answer: &str, alone: bool) {
        if alone && sites::try_carefully(path) {
            match self.player.load_file(path, "replace") {
                Ok(()) => return,
                Err(err) => eprintln!("Vitral: cannot open {path}: {err}"),
            }
        }
        let failure = sites::explain(answer);
        let again = failure.outdated
            && alone
            && sites::program().is_some()
            && self.retried.borrow().as_deref() != Some(path)
            && !self.busy.replace(true);
        if !again {
            self.give_up(failure.reason, alone);
            return;
        }
        self.retried.replace(Some(path.into()));
        self.waiting.replace(Some(path.into()));
        let (this, path) = (self.clone(), path.to_string());
        glib::spawn_future_local(async move {
            let renewed = this.renew().await;
            if this.waiting.borrow().as_deref() != Some(path.as_str()) {
                return;
            }
            this.waiting.take();
            match renewed {
                Ok(true) => {
                    if let Err(err) = this.player.load_file(&path, "replace") {
                        eprintln!("Vitral: cannot open {path}: {err}");
                    }
                    return;
                }
                Ok(false) => {}
                Err(err) => eprintln!("Vitral: cannot update yt-dlp: {err}"),
            }
            this.give_up(failure.reason, alone);
        });
    }

    fn give_up(&self, reason: &str, alone: bool) {
        let toast = adw::Toast::new(&tr_with("Cannot open the address: {}", tr_message(reason)));
        toast.set_timeout(10);
        self.notice.replace(Some(toast.clone()));
        self.toast.add_toast(toast);
        if alone {
            let _ = self.widget.activate_action("win.home", None);
        }
    }
}
