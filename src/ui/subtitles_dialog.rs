#![allow(deprecated)]

// OpenSubtitles search dialog: language filter, auto-search and download.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::media::{MediaItem, MediaKind, PlaylistState};
use crate::mpv::Player;
use crate::opensubtitles::{self, SubtitleResult};
use crate::settings::{self, Settings};
use gtk::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

enum SearchEvent {
    Results(Vec<SubtitleResult>),
    Failed(String),
}

enum DownloadEvent {
    Done(PathBuf),
    Failed(String),
}

pub fn present(
    parent: &adw::ApplicationWindow,
    player: Rc<Player>,
    playlist: Rc<RefCell<PlaylistState>>,
    settings: Rc<RefCell<Settings>>,
    toast: adw::ToastOverlay,
) {
    let media = current_media(&playlist);
    let dialog = adw::Dialog::builder()
        .content_width(580)
        .content_height(620)
        .build();

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    let title = adw::WindowTitle::new("OpenSubtitles", "Search subtitles for this item");
    header.set_title_widget(Some(&title));
    toolbar.add_top_bar(&header);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);

    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let language = gtk::ComboBoxText::new();
    for (code, name) in opensubtitles::LANGUAGES {
        language.append(Some(code), &format!("{name} ({code})"));
    }
    let preferred = settings
        .borrow()
        .subtitle_language
        .clone()
        .unwrap_or_else(|| "es".into());
    language.set_active_id(Some(&preferred));
    controls.append(&language);

    let query = gtk::Entry::new();
    query.set_hexpand(true);
    query.set_placeholder_text(Some("Title or release name"));
    if let Some(media) = &media {
        query.set_text(&media.title);
    }
    controls.append(&query);

    let search = gtk::Button::with_label("Search");
    search.add_css_class("suggested-action");
    controls.append(&search);
    content.append(&controls);

    let status = gtk::Label::new(Some(""));
    status.add_css_class("dim-label");
    status.set_halign(gtk::Align::Start);
    status.set_wrap(true);
    content.append(&status);

    let spinner = gtk::Spinner::new();
    spinner.set_visible(false);
    spinner.set_halign(gtk::Align::Start);
    content.append(&spinner);

    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_vexpand(true);
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    scrolled.set_child(Some(&list));
    content.append(&scrolled);

    toolbar.set_content(Some(&content));
    dialog.set_child(Some(&toolbar));

    let api_key = settings
        .borrow()
        .opensubtitles_key
        .clone()
        .filter(|key| !key.trim().is_empty())
        .or_else(|| std::env::var("VITRAL_OPENSUBTITLES_API_KEY").ok());

    let has_media = media.is_some();
    let search_dialog = dialog.clone();
    let run_search: Rc<dyn Fn()> = {
        let list = list.clone();
        let status = status.clone();
        let spinner = spinner.clone();
        let language = language.clone();
        let query = query.clone();
        let api_key = api_key.clone();
        let settings = settings.clone();
        Rc::new(move || {
            let key = api_key
                .clone()
                .filter(|key| !key.trim().is_empty())
                .or_else(|| {
                    settings
                        .borrow()
                        .opensubtitles_key
                        .clone()
                        .filter(|key| !key.trim().is_empty())
                });
            let Some(key) = key else {
                status.set_text("Add your OpenSubtitles API key in Preferences → Subtitles.");
                return;
            };
            let text = query.text().to_string();
            if text.trim().is_empty() {
                status.set_text("Type a title or release name.");
                return;
            }
            let language_code = language.active_id().unwrap_or_else(|| "es".into());
            status.set_text("Searching…");
            spinner.set_visible(true);
            spinner.start();
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }

            let (sender, receiver) = mpsc::channel::<SearchEvent>();
            let search_language = language_code.clone();
            std::thread::spawn(move || {
                let event = match opensubtitles::search(&key, &text, &search_language) {
                    Ok(results) => SearchEvent::Results(results),
                    Err(err) => SearchEvent::Failed(err),
                };
                let _ = sender.send(event);
            });

            let list = list.clone();
            let status = status.clone();
            let spinner = spinner.clone();
            let player = player.clone();
            let settings = settings.clone();
            let toast = toast.clone();
            let dialog = search_dialog.clone();
            let media = media.clone();
            glib::timeout_add_local(Duration::from_millis(120), move || {
                match receiver.try_recv() {
                    Ok(SearchEvent::Results(results)) => {
                        spinner.stop();
                        spinner.set_visible(false);
                        if results.is_empty() {
                            status.set_text("No subtitles found for that language.");
                        } else {
                            status.set_text(&format!("{} results", results.len()));
                        }
                        for result in results {
                            append_result(
                                &list,
                                result,
                                &player,
                                &settings,
                                &toast,
                                &dialog,
                                &media,
                            );
                        }
                        glib::ControlFlow::Break
                    }
                    Ok(SearchEvent::Failed(err)) => {
                        spinner.stop();
                        spinner.set_visible(false);
                        status.set_text(&err);
                        glib::ControlFlow::Break
                    }
                    Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        spinner.stop();
                        spinner.set_visible(false);
                        glib::ControlFlow::Break
                    }
                }
            });
        })
    };

    {
        let run_search = run_search.clone();
        search.connect_clicked(move |_| run_search());
    }
    {
        let run_search = run_search.clone();
        query.connect_activate(move |_| run_search());
    }

    if settings.borrow().auto_search_subtitles.unwrap_or(true) && has_media {
        run_search();
    } else if !has_media {
        status.set_text("Open a local video first.");
    }

    crate::ui::dismiss::register(&dialog);
    dialog.present(Some(parent));
}

fn current_media(playlist: &Rc<RefCell<PlaylistState>>) -> Option<MediaItem> {
    let state = playlist.borrow();
    state
        .current
        .and_then(|index| state.items.get(index))
        .filter(|item| item.kind == MediaKind::Video && !item.path.starts_with("http"))
        .cloned()
}

#[allow(clippy::too_many_arguments)]
fn append_result(
    list: &gtk::ListBox,
    result: SubtitleResult,
    player: &Rc<Player>,
    settings: &Rc<RefCell<Settings>>,
    toast: &adw::ToastOverlay,
    dialog: &adw::Dialog,
    media: &Option<MediaItem>,
) {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    let row_box = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row_box.set_margin_top(8);
    row_box.set_margin_bottom(8);
    row_box.set_margin_start(10);
    row_box.set_margin_end(10);
    let labels = gtk::Box::new(gtk::Orientation::Vertical, 2);
    labels.set_hexpand(true);
    let title = gtk::Label::new(Some(if result.release.is_empty() {
        &result.file_name
    } else {
        &result.release
    }));
    title.set_halign(gtk::Align::Start);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    labels.append(&title);
    let subtitle = gtk::Label::new(Some(&format!(
        "{} · {} downloads · {}",
        result.language, result.downloads, result.file_name
    )));
    subtitle.add_css_class("dim-label");
    subtitle.add_css_class("caption");
    subtitle.set_halign(gtk::Align::Start);
    subtitle.set_ellipsize(gtk::pango::EllipsizeMode::End);
    labels.append(&subtitle);
    row_box.append(&labels);

    let download = gtk::Button::with_label("Download");
    download.add_css_class("flat");
    {
        let file_id = result.file_id;
        let language = result.language.clone();
        let player = player.clone();
        let settings = settings.clone();
        let toast = toast.clone();
        let dialog = dialog.clone();
        let media = media.clone();
        let download_button = download.clone();
        download.connect_clicked(move |_| {
            download_button.set_sensitive(false);
            download_button.set_label("…");
            let key = settings
                .borrow()
                .opensubtitles_key
                .clone()
                .filter(|key| !key.trim().is_empty())
                .or_else(|| std::env::var("VITRAL_OPENSUBTITLES_API_KEY").ok());
            let Some(key) = key else {
                toast.add_toast(adw::Toast::new("Missing OpenSubtitles API key"));
                return;
            };
            let Some(media) = &media else {
                return;
            };
            let destination = subtitle_path(media, &language);
            let (sender, receiver) = mpsc::channel::<DownloadEvent>();
            let destination_clone = destination.clone();
            std::thread::spawn(move || {
                let result = opensubtitles::download_link(&key, file_id)
                    .and_then(|link| {
                        opensubtitles::download_to(&link, &destination_clone)?;
                        Ok(destination_clone)
                    });
                let event = match result {
                    Ok(path) => DownloadEvent::Done(path),
                    Err(err) => DownloadEvent::Failed(err),
                };
                let _ = sender.send(event);
            });

            let player = player.clone();
            let toast = toast.clone();
            let dialog = dialog.clone();
            let download_button = download_button.clone();
            glib::timeout_add_local(Duration::from_millis(120), move || {
                match receiver.try_recv() {
                    Ok(DownloadEvent::Done(path)) => {
                        let _ = player.command(&["sub-add", &path.to_string_lossy(), "select"]);
                        toast.add_toast(adw::Toast::new("Subtitle downloaded"));
                        dialog.close();
                        glib::ControlFlow::Break
                    }
                    Ok(DownloadEvent::Failed(err)) => {
                        eprintln!("Vitral: OpenSubtitles download failed: {err}");
                        toast.add_toast(adw::Toast::new(&format!("Download failed: {err}")));
                        download_button.set_label("Download");
                        download_button.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                    Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
                }
            });
        });
    }
    row_box.append(&download);
    row.set_child(Some(&row_box));
    list.append(&row);
}

fn subtitle_path(media: &MediaItem, language: &str) -> PathBuf {
    let path = PathBuf::from(&media.path);
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("subtitle");
    let candidate_dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    let candidate = candidate_dir.join(format!("{stem}.{language}.opensubtitles.srt"));
    if candidate_dir.is_dir() {
        candidate
    } else {
        let cache = settings::path()
            .parent()
            .map(|config| config.join("subtitles"))
            .unwrap_or_else(|| PathBuf::from("."));
        let _ = std::fs::create_dir_all(&cache);
        cache.join(format!("{stem}.{language}.opensubtitles.srt"))
    }
}

