use libadwaita as adw;
// Finds the moment when something is said, in this video or in its whole folder.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::dialogue::{self, Hit, Searchable};
use crate::i18n::{tr, tr_message, tr_with};
use crate::media::{MediaItem, MediaKind, PlaylistState};
use crate::mpv::Player;
use crate::subs;
use crate::ui::window::{format_time, play_from, with_pack};
use gtk::prelude::*;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

/// More results than this help nobody.
const LIMIT: usize = 200;
/// A little before the words, so their beginning is heard.
const LEAD: f64 = 0.4;

/// What a thread found out.
enum News {
    Text(String, Vec<Searchable>),
    Progress(String),
    /// How many videos were written down, or why it stopped.
    Listened(Result<usize, String>),
}

/// The text of the videos seen so far. It outlives the dialog, and so does the
/// transcription of a folder.
pub struct Library {
    texts: RefCell<HashMap<String, Vec<Searchable>>>,
    /// Stops the transcription that is running.
    listening: RefCell<Option<Arc<AtomicBool>>>,
    progress: RefCell<String>,
    sender: UnboundedSender<News>,
    toast: adw::ToastOverlay,
    /// Brings the open dialog up to date.
    changed: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Library {
    pub fn new(toast: adw::ToastOverlay) -> Rc<Self> {
        let (sender, mut news) = unbounded_channel();
        let this = Rc::new(Self {
            texts: RefCell::default(),
            listening: RefCell::default(),
            progress: RefCell::default(),
            sender,
            toast,
            changed: RefCell::default(),
        });
        let library = Rc::downgrade(&this);
        glib::spawn_future_local(async move {
            while let Some(news) = news.recv().await {
                let Some(library) = library.upgrade() else { return };
                library.take(news);
            }
        });
        this
    }

    fn take(&self, news: News) {
        match news {
            News::Text(path, text) => drop(self.texts.borrow_mut().insert(path, text)),
            News::Progress(text) => drop(self.progress.replace(text)),
            News::Listened(result) => {
                self.listening.take();
                let note = match result {
                    Ok(count) => tr_with("Videos ready to search: {}", count),
                    Err(err) if err == "cancelled" => String::new(),
                    Err(err) => tr_with("Subtitles failed: {}", tr_message(&err)),
                };
                if !note.is_empty() {
                    self.toast.add_toast(adw::Toast::new(&note));
                }
            }
        }
        let changed = self.changed.borrow().clone();
        if let Some(changed) = changed {
            changed();
        }
    }

    /// Reads the subtitles that `items` already have, until `cancel` is set.
    fn read(&self, items: Vec<MediaItem>, cancel: Arc<AtomicBool>) {
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            for item in items {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let tracks = dialogue::read(Path::new(&item.path), &cancel);
                // Half read is not the same as without text.
                if !cancel.load(Ordering::Relaxed) {
                    let _ = sender.send(News::Text(item.path, searchable(tracks)));
                }
            }
        });
    }

    /// Transcribes `items` one after the other.
    fn listen(&self, items: Vec<MediaItem>, download: bool) {
        if self.listening.borrow().is_some() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.listening.replace(Some(cancel.clone()));
        self.progress.replace(tr("Preparing…").into());
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            let result = listen_all(items, download, &cancel, &sender);
            let _ = sender.send(News::Listened(result));
        });
    }

    fn has_text(&self, path: &str) -> Option<bool> {
        self.texts.borrow().get(path).map(|tracks| !tracks.is_empty())
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        if let Some(cancel) = self.listening.take() {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

fn searchable(tracks: Vec<dialogue::Track>) -> Vec<Searchable> {
    tracks.into_iter().map(Searchable::new).collect()
}

fn listen_all(
    items: Vec<MediaItem>,
    download: bool,
    cancel: &Arc<AtomicBool>,
    sender: &UnboundedSender<News>,
) -> Result<usize, String> {
    let pack = if download {
        subs::download_pack(cancel.clone(), &|done, status| {
            let text = format!("{} · {:.0}%", tr_message(status), done * 100.0);
            let _ = sender.send(News::Progress(text));
        })?
    } else {
        subs::pack()
    };
    let total = items.len();
    let mut written = 0;
    let mut failure = None;
    for (index, item) in items.into_iter().enumerate() {
        let text = format!("{} ({}/{total})", item.title, index + 1);
        let _ = sender.send(News::Progress(tr_with("Listening to {}", text)));
        match dialogue::listen(&pack, Path::new(&item.path), cancel, &|_, _| {}) {
            Ok(tracks) => {
                written += 1;
                let _ = sender.send(News::Text(item.path, searchable(tracks)));
            }
            Err(err) if cancel.load(Ordering::Relaxed) => return Err(err),
            // One silent video must not stop the rest.
            Err(err) => {
                eprintln!("Vitral: cannot transcribe {}: {err}", item.path);
                failure = Some(err);
            }
        }
    }
    match failure {
        Some(err) if written == 0 => Err(err),
        _ => Ok(written),
    }
}

/// A moment of one of the videos.
#[derive(Clone, Debug, PartialEq)]
struct Found {
    path: String,
    title: String,
    hit: Hit,
}

/// Looks in every language that each video has. The same moment in two of them is
/// one result.
fn find(items: &[MediaItem], texts: &HashMap<String, Vec<Searchable>>, query: &str) -> Vec<Found> {
    let mut found = Vec::new();
    for item in items {
        let tracks = texts.get(&item.path).map_or(&[][..], Vec::as_slice);
        let mut hits: Vec<Hit> = tracks.iter().flat_map(|track| track.find(query)).collect();
        hits.sort_by(|a, b| a.start.total_cmp(&b.start));
        hits.dedup_by(|next, kept| next.start - kept.start < 1.0);
        found.extend(hits.into_iter().map(|hit| Found {
            path: item.path.clone(),
            title: item.title.clone(),
            hit,
        }));
        if found.len() >= LIMIT {
            found.truncate(LIMIT);
            break;
        }
    }
    found
}

fn is_local(item: &MediaItem) -> bool {
    matches!(item.kind, MediaKind::Video | MediaKind::Audio) && !item.path.contains("://")
}

pub fn present(
    window: &adw::ApplicationWindow,
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    library: &Rc<Library>,
) {
    let (current, folder) = {
        let state = playlist.borrow();
        let current = state.current.and_then(|index| state.items.get(index));
        let current: Vec<MediaItem> = current.filter(|item| is_local(item)).cloned().into_iter().collect();
        let folder: Vec<MediaItem> = state
            .items
            .iter()
            .filter(|item| is_local(item) && item.kind == MediaKind::Video)
            .cloned()
            .collect();
        (Rc::new(current), Rc::new(folder))
    };
    if current.is_empty() && folder.is_empty() {
        library.toast.add_toast(adw::Toast::new(tr("Open a local video first")));
        return;
    }

    let dialog = adw::Dialog::builder().content_width(560).content_height(620).build();
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(tr("Search what is said"), "")));
    let entry = gtk::SearchEntry::new();
    entry.set_placeholder_text(Some(tr("Words of a dialogue")));
    entry.set_hexpand(true);
    let here = gtk::ToggleButton::with_label(tr("This video"));
    let everywhere = gtk::ToggleButton::with_label(tr("Whole playlist"));
    everywhere.set_group(Some(&here));
    let scope = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    scope.add_css_class("linked");
    scope.set_halign(gtk::Align::Center);
    scope.append(&here);
    scope.append(&everywhere);
    scope.set_visible(folder.len() > 1);
    if current.is_empty() {
        everywhere.set_active(true);
        here.set_sensitive(false);
    } else {
        here.set_active(true);
    }

    let status = gtk::Label::new(None);
    status.add_css_class("dim-label");
    status.set_hexpand(true);
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    let listen = gtk::Button::new();
    listen.set_valign(gtk::Align::Center);
    let below = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    below.append(&status);
    below.append(&listen);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    list.set_valign(gtk::Align::Start);
    list.set_margin_bottom(12);
    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_vexpand(true);
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scrolled.set_child(Some(&list));

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(6);
    content.set_margin_start(16);
    content.set_margin_end(16);
    for child in [entry.upcast_ref::<gtk::Widget>(), scope.upcast_ref(), below.upcast_ref(), scrolled.upcast_ref()] {
        content.append(child);
    }
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&content));
    dialog.set_child(Some(&toolbar));

    let found: Rc<RefCell<Vec<Found>>> = Rc::default();
    let items = {
        let everywhere = everywhere.clone();
        move || if everywhere.is_active() { folder.clone() } else { current.clone() }
    };

    let go = {
        let (player, playlist) = (player.clone(), playlist.clone());
        let (dialog, found) = (dialog.downgrade(), found.clone());
        Rc::new(move |index: usize| {
            let Some(chosen) = found.borrow().get(index).cloned() else { return };
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
            play_from(&player, &playlist, &chosen.path, (chosen.hit.start - LEAD).max(0.0));
        })
    };
    {
        let go = go.clone();
        list.connect_row_activated(move |_, row| go(row.index() as usize));
    }
    entry.connect_activate(move |_| go(0));

    let refresh: Rc<dyn Fn()> = {
        let library = Rc::downgrade(library);
        let (entry, everywhere, items) = (entry.clone(), everywhere.clone(), items.clone());
        let (status, listen) = (status.clone(), listen.clone());
        Rc::new(move || {
            let Some(library) = library.upgrade() else { return };
            let items = items();
            let results = find(&items, &library.texts.borrow(), &entry.text());
            if *found.borrow() != results {
                list.remove_all();
                for result in &results {
                    list.append(&row(result, everywhere.is_active()));
                }
                found.replace(results);
            }
            list.set_visible(!found.borrow().is_empty());

            let unread = items.iter().filter(|item| library.has_text(&item.path).is_none()).count();
            let silent = items.iter().filter(|item| library.has_text(&item.path) == Some(false)).count();
            let running = library.listening.borrow().is_some();
            listen.set_visible(running || silent > 0);
            listen.set_label(&if running {
                tr("Cancel").to_string()
            } else {
                tr_with("Transcribe ({})", silent)
            });
            let asked = !entry.text().trim().is_empty();
            status.set_text(&if running {
                library.progress.borrow().clone()
            } else if unread > 0 {
                tr("Reading the subtitles").to_string()
            } else if silent > 0 {
                tr_with("Videos without subtitles: {}. Transcribe them to search in them.", silent)
            } else if asked && found.borrow().is_empty() {
                tr("Nobody says that").to_string()
            } else if asked {
                tr_with("Results: {}", found.borrow().len())
            } else {
                tr("Write something that you remember being said").to_string()
            });
        })
    };
    {
        let refresh = refresh.clone();
        entry.connect_search_changed(move |_| refresh());
    }
    {
        let (dialog, entry) = (dialog.downgrade(), entry.clone());
        entry.connect_stop_search(move |_| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
        });
    }

    let reading: Rc<Cell<Option<Arc<AtomicBool>>>> = Rc::default();
    let stop_reading = {
        let reading = reading.clone();
        move || {
            if let Some(cancel) = reading.take() {
                cancel.store(true, Ordering::Relaxed);
            }
        }
    };
    let read: Rc<dyn Fn()> = {
        let (library, items, refresh) = (library.clone(), items.clone(), refresh.clone());
        let stop = stop_reading.clone();
        Rc::new(move || {
            stop();
            let cancel = Arc::new(AtomicBool::new(false));
            library.read(items().to_vec(), cancel.clone());
            reading.set(Some(cancel));
            refresh();
        })
    };
    read();
    everywhere.connect_toggled(move |_| read());

    {
        let (library, window) = (library.clone(), window.clone());
        let refresh = refresh.clone();
        listen.connect_clicked(move |_| {
            let running = library.listening.borrow().clone();
            if let Some(cancel) = running {
                cancel.store(true, Ordering::Relaxed);
                return;
            }
            let silent: Vec<MediaItem> = items()
                .iter()
                .filter(|item| library.has_text(&item.path) == Some(false))
                .cloned()
                .collect();
            let (this, refresh) = (library.clone(), refresh.clone());
            with_pack(&window, &library.toast, move |download| {
                this.listen(silent.clone(), download);
                refresh();
            });
        });
    }
    library.changed.replace(Some(refresh));
    {
        let library = Rc::downgrade(library);
        dialog.connect_closed(move |_| {
            stop_reading();
            if let Some(library) = library.upgrade() {
                library.changed.take();
            }
        });
    }
    crate::ui::dismiss::register(&dialog);
    dialog.present(Some(window));
    entry.grab_focus();
}

fn row(found: &Found, titled: bool) -> gtk::ListBoxRow {
    let time = gtk::Label::new(Some(&format_time(found.hit.start)));
    time.add_css_class("time-label");
    time.add_css_class("accent");
    time.set_width_chars(7);
    time.set_xalign(1.0);
    time.set_valign(gtk::Align::Start);
    let text = gtk::Label::new(Some(&found.hit.text));
    text.set_xalign(0.0);
    text.set_wrap(true);
    text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
    words.set_hexpand(true);
    words.append(&text);
    if titled {
        let title = gtk::Label::new(Some(&found.title));
        title.set_xalign(0.0);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.add_css_class("caption");
        title.add_css_class("dim-label");
        words.append(&title);
    }
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    content.add_css_class("speech-row");
    content.append(&time);
    content.append(&words);
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&content));
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::Line;

    #[test]
    fn one_moment_in_two_languages_is_one_result() {
        let item = |name: &str| crate::ui::window::media_item(name);
        let line = |start, text: &str| Line { text: text.into(), start, end: None };
        let texts = HashMap::from([
            (
                "1.mkv".to_string(),
                searchable(vec![
                    vec![line(5.0, "No, Ana"), line(9.0, "No")],
                    vec![line(5.2, "No, Ann")],
                ]),
            ),
            ("2.mkv".to_string(), searchable(vec![vec![line(1.0, "No way")]])),
        ]);
        let places = |items: &[MediaItem]| -> Vec<(String, f64)> {
            find(items, &texts, "no").into_iter().map(|it| (it.path, it.hit.start)).collect()
        };
        let one = ("1.mkv".to_string(), 5.0);
        assert_eq!(places(&[item("1.mkv")]), [one.clone(), ("1.mkv".into(), 9.0)]);
        assert_eq!(
            places(&[item("1.mkv"), item("2.mkv"), item("3.mkv")]),
            [one, ("1.mkv".into(), 9.0), ("2.mkv".into(), 1.0)]
        );
    }
}
