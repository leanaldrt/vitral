// Tells about new versions, and installs them when the user says so.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::{tr, tr_with};
use crate::settings::{self, Settings};
use crate::updates::{self, Update};
use gtk::prelude::*;
use libadwaita as adw;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc::unbounded_channel;

/// Opening the application comes first.
const WAIT: Duration = Duration::from_secs(8);

enum News {
    Progress(f64),
    Done(Result<PathBuf, String>),
}

pub struct Updater {
    window: adw::ApplicationWindow,
    toast: adw::ToastOverlay,
    settings: Rc<RefCell<Settings>>,
    busy: Cell<bool>,
    cancel: Arc<AtomicBool>,
}

thread_local! {
    // Shared by all the windows.
    static STARTED: Cell<bool> = const { Cell::new(false) };
    /// The installer that runs when the last window closes.
    static READY: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static OPEN_AGAIN: Cell<bool> = const { Cell::new(false) };
}

impl Updater {
    pub fn new(
        window: &adw::ApplicationWindow,
        toast: &adw::ToastOverlay,
        settings: Rc<RefCell<Settings>>,
    ) -> Rc<Self> {
        Rc::new(Self {
            window: window.clone(),
            toast: toast.clone(),
            settings,
            busy: Cell::default(),
            cancel: Arc::default(),
        })
    }

    /// Looks once a day, unless the user prefers not to.
    pub fn start(self: &Rc<Self>) {
        if STARTED.replace(true) {
            return;
        }
        std::thread::spawn(updates::clean);
        let updater = Rc::downgrade(self);
        glib::timeout_add_local_once(WAIT, move || {
            let Some(updater) = updater.upgrade() else { return };
            let due = {
                let settings = updater.settings.borrow();
                settings.updates.unwrap_or(true) && due(settings.updates_checked, now())
            };
            if due && updates::installed() {
                updater.check(false);
            }
        });
    }

    /// `asked` tells the result even when there is nothing new.
    pub fn check(self: &Rc<Self>, asked: bool) {
        if READY.with_borrow(Option::is_some) {
            self.offer_restart();
            return;
        }
        if self.busy.replace(true) {
            return;
        }
        if asked {
            self.say(tr("Looking for a new version…"));
        }
        let updater = self.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(updates::check).await;
            updater.busy.set(false);
            match result.unwrap_or_else(|_| Err("the check failed".into())) {
                Ok(update) => {
                    updater.settings.borrow_mut().updates_checked = Some(now());
                    settings::save(&updater.settings.borrow());
                    match update {
                        Some(update) => updater.offer(update),
                        None if asked => updater.say(tr("You have the latest version")),
                        None => {}
                    }
                }
                Err(err) => {
                    eprintln!("Vitral: cannot check for updates: {err}");
                    if asked {
                        updater.say(tr("Could not check for new versions"));
                    }
                }
            }
        });
    }

    fn say(&self, text: &str) {
        self.toast.add_toast(adw::Toast::new(text));
    }

    fn offer(self: &Rc<Self>, update: Update) {
        let toast = adw::Toast::new(&tr_with("Vitral {} is available", &update.version));
        toast.set_timeout(20);
        toast.set_button_label(Some(tr("Update")));
        let updater = Rc::downgrade(self);
        toast.connect_button_clicked(move |toast| {
            // Whatever comes next waits for this one to go away.
            toast.dismiss();
            let Some(updater) = updater.upgrade() else { return };
            if updates::installed() {
                updater.download(update.clone());
            } else {
                gtk::UriLauncher::new(updates::PAGE).launch(
                    Some(&updater.window),
                    None::<&gio::Cancellable>,
                    |_| (),
                );
            }
        });
        self.toast.add_toast(toast);
    }

    fn download(self: &Rc<Self>, update: Update) {
        if self.busy.replace(true) {
            return;
        }
        let (sender, mut news) = unbounded_channel();
        let cancel = self.cancel.clone();
        std::thread::spawn(move || {
            let result = updates::download(&update, &cancel, &|done| {
                let _ = sender.send(News::Progress(done));
            });
            let _ = sender.send(News::Done(result));
        });
        let toast = adw::Toast::new(tr("Downloading the update…"));
        toast.set_timeout(0);
        self.toast.add_toast(toast.clone());
        let updater = self.clone();
        glib::spawn_future_local(async move {
            while let Some(news) = news.recv().await {
                match news {
                    News::Progress(done) => {
                        let percent = (done * 100.0).round();
                        toast.set_title(&tr_with("Downloading the update… {}%", percent));
                    }
                    News::Done(result) => {
                        toast.dismiss();
                        updater.busy.set(false);
                        match result {
                            Ok(installer) => {
                                READY.set(Some(installer));
                                updater.offer_restart();
                            }
                            Err(err) => {
                                eprintln!("Vitral: cannot download the update: {err}");
                                updater.say(tr("Could not download the update"));
                            }
                        }
                    }
                }
            }
        });
    }

    fn offer_restart(self: &Rc<Self>) {
        let toast = adw::Toast::new(tr("The update will be installed when you close Vitral"));
        toast.set_timeout(20);
        toast.set_button_label(Some(tr("Restart now")));
        let updater = Rc::downgrade(self);
        toast.connect_button_clicked(move |_| {
            let app = updater.upgrade().and_then(|updater| updater.window.application());
            if let Some(app) = app {
                OPEN_AGAIN.set(true);
                app.windows().iter().for_each(|window| window.close());
            }
        });
        self.toast.add_toast(toast);
    }

    /// The window is closing for good.
    pub fn finish(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        // The installer closes whatever is still open.
        let others = self.window.application().is_some_and(|app| app.windows().len() > 1);
        if others {
            return;
        }
        if let Some(installer) = READY.take() {
            if let Err(err) = updates::install(&installer, OPEN_AGAIN.get()) {
                eprintln!("Vitral: {err}");
            }
        }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

/// A clock that was set back must not stop the checks.
fn due(checked: Option<u64>, now: u64) -> bool {
    checked.is_none_or(|checked| now < checked || now - checked >= updates::DAY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_looks_once_a_day() {
        assert!(due(None, 1_000_000));
        assert!(!due(Some(1_000_000), 1_000_000 + updates::DAY - 1));
        assert!(due(Some(1_000_000), 1_000_000 + updates::DAY));
        assert!(due(Some(2_000_000), 1_000_000));
    }
}
