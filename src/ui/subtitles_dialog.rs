#![allow(deprecated)]

// OpenSubtitles search dialog: language filter, auto-search and download.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::{tr, tr_message, tr_with};
use crate::media::{MediaItem, MediaKind, PlaylistState};
use crate::mpv::Player;
use crate::opensubtitles::{self, Client, Query, SubtitleResult};
use crate::settings::Settings;
use crate::subs;
use gtk::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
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
    let title = adw::WindowTitle::new("OpenSubtitles", tr("Search subtitles for this item"));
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
        language.append(Some(code), &format!("{} ({code})", tr(name)));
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
    query.set_placeholder_text(Some(tr("Title or release name")));
    let suggested = media
        .as_ref()
        .map(|media| Query::parse(&media.title))
        .unwrap_or_default();
    query.set_text(&suggested.to_string());
    controls.append(&query);

    let search = gtk::Button::with_label(tr("Search"));
    search.add_css_class("suggested-action");
    controls.append(&search);
    content.append(&controls);

    let key_row = adw::PasswordEntryRow::new();
    key_row.set_title(tr("API key (free at opensubtitles.com/consumers)"));
    key_row.set_show_apply_button(true);
    let key_list = gtk::ListBox::new();
    key_list.set_selection_mode(gtk::SelectionMode::None);
    key_list.add_css_class("boxed-list");
    key_list.append(&key_row);
    key_list.set_visible(api_key(&settings.borrow()).is_none());
    content.append(&key_list);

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
    // As high as its results, and nothing at all without any.
    list.set_valign(gtk::Align::Start);
    list.set_visible(false);
    scrolled.set_child(Some(&list));
    content.append(&scrolled);

    toolbar.set_content(Some(&content));
    dialog.set_child(Some(&toolbar));

    let has_media = media.is_some();
    let search_dialog = dialog.clone();
    let run_search: Rc<dyn Fn()> = {
        let list = list.clone();
        let status = status.clone();
        let spinner = spinner.clone();
        let language = language.clone();
        let query = query.clone();
        let key_list = key_list.clone();
        let settings = settings.clone();
        Rc::new(move || {
            let key = api_key(&settings.borrow());
            key_list.set_visible(key.is_none());
            let Some(key) = key else {
                status.set_text(tr("OpenSubtitles needs a free API key to search."));
                return;
            };
            let text = query.text().to_string();
            if text.trim().is_empty() {
                status.set_text(tr("Type a title or release name."));
                return;
            }
            let language_code = language.active_id().unwrap_or_else(|| "es".into());
            status.set_text(tr("Searching…"));
            spinner.set_visible(true);
            spinner.start();
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            list.set_visible(false);

            let (sender, receiver) = mpsc::channel::<SearchEvent>();
            let search_language = language_code.clone();
            let wanted = Query::typed(&text, &suggested);
            let path = media.as_ref().map(|media| PathBuf::from(&media.path));
            std::thread::spawn(move || {
                let hash = path.and_then(|path| opensubtitles::movie_hash(&path));
                let found = Client::new(&key).search(&wanted, hash.as_deref(), &search_language);
                let event = match found {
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
                            status.set_text(tr("No subtitles found for that language."));
                        } else {
                            status.set_text(&tr_with("{} results", results.len()));
                        }
                        list.set_visible(!results.is_empty());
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
                        status.set_text(&tr_message(&err));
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

    {
        let run_search = run_search.clone();
        let settings = settings.clone();
        key_row.connect_apply(move |row| {
            settings.borrow_mut().opensubtitles_key = Some(row.text().trim().to_string());
            crate::settings::save(&settings.borrow());
            run_search();
        });
    }

    if settings.borrow().auto_search_subtitles.unwrap_or(true) && has_media {
        run_search();
    } else if !has_media {
        status.set_text(tr("Open a local video first."));
    }

    crate::ui::dismiss::register(&dialog);
    dialog.present(Some(parent));
}

/// The key of the user, or the one in the environment.
pub fn api_key(settings: &Settings) -> Option<String> {
    pick_key(
        settings.opensubtitles_key.clone(),
        std::env::var("VITRAL_OPENSUBTITLES_API_KEY").ok(),
    )
}

fn pick_key(saved: Option<String>, environment: Option<String>) -> Option<String> {
    [saved, environment]
        .into_iter()
        .flatten()
        .find(|key| !key.trim().is_empty())
}

/// What happened to a subtitle file that was ready for its video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    On,
    /// Another file plays by now, so the subtitle was only saved.
    OtherFile,
    Failed,
}

impl Applied {
    /// The text for the user: `done` when the subtitle is on.
    pub fn message(self, done: &str, media: &Path) -> String {
        match self {
            Self::On => done.into(),
            Self::OtherFile => {
                let name = media.file_name().unwrap_or_default().to_string_lossy();
                tr_with("Subtitles saved for {}", name)
            }
            Self::Failed => tr("Subtitles saved, but they could not be turned on").into(),
        }
    }
}

/// Turns on a subtitle file for `media`, unless another file plays by now.
pub fn apply(player: &Player, media: &Path, subtitle: &Path) -> Applied {
    if player.get_string("path").as_deref() != Some(&*media.to_string_lossy()) {
        return Applied::OtherFile;
    }
    let _ = player.set_flag("sub-visibility", true);
    match player.command(&["sub-add", &subtitle.to_string_lossy(), "select"]) {
        Ok(()) => Applied::On,
        Err(_) => Applied::Failed,
    }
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
    let mut details = vec![
        result.language.clone(),
        tr_with("{} downloads", result.downloads),
        result.file_name.clone(),
    ];
    if result.exact {
        details.insert(0, tr("Matches this file").into());
    }
    let subtitle = gtk::Label::new(Some(&details.join(" · ")));
    subtitle.add_css_class("dim-label");
    subtitle.add_css_class("caption");
    subtitle.set_halign(gtk::Align::Start);
    subtitle.set_ellipsize(gtk::pango::EllipsizeMode::End);
    labels.append(&subtitle);
    row_box.append(&labels);

    let download = gtk::Button::with_label(tr("Download"));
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
            let Some(key) = api_key(&settings.borrow()) else {
                toast.add_toast(adw::Toast::new(tr("Missing OpenSubtitles API key")));
                return;
            };
            let Some(media) = &media else {
                toast.add_toast(adw::Toast::new(tr("Open a local video first")));
                return;
            };
            download_button.set_sensitive(false);
            download_button.set_label("…");
            let media = PathBuf::from(&media.path);
            let destination = subs::subtitle_path(&media, &format!("{language}.opensubtitles"));
            let (sender, receiver) = mpsc::channel::<DownloadEvent>();
            std::thread::spawn(move || {
                let result = Client::new(&key)
                    .download(file_id, &destination)
                    .map(|()| destination);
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
                        let applied = apply(&player, &media, &path);
                        let message = applied.message(tr("Subtitle downloaded"), &media);
                        toast.add_toast(adw::Toast::new(&message));
                        dialog.close();
                        glib::ControlFlow::Break
                    }
                    Ok(DownloadEvent::Failed(err)) => {
                        eprintln!("Vitral: OpenSubtitles download failed: {err}");
                        toast.add_toast(adw::Toast::new(&tr_with("Download failed: {}", tr_message(&err))));
                        download_button.set_label(tr("Download"));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> Option<String> {
        Some(text.into())
    }

    #[test]
    fn a_blank_saved_key_does_not_hide_the_one_in_the_environment() {
        assert_eq!(pick_key(key("  "), key("env")), key("env"));
        assert_eq!(pick_key(None, key("env")), key("env"));
        assert_eq!(pick_key(key("saved"), key("env")), key("saved"));
        assert_eq!(pick_key(key(""), key(" ")), None);
    }

    #[test]
    fn the_message_says_when_the_subtitle_was_only_saved() {
        let media = Path::new("videos/First Film.mkv");
        assert_eq!(Applied::On.message("Subtitles generated", media), "Subtitles generated");
        assert_eq!(
            Applied::OtherFile.message("Subtitles generated", media),
            "Subtitles saved for First Film.mkv"
        );
        assert_eq!(
            Applied::Failed.message("Subtitles generated", media),
            "Subtitles saved, but they could not be turned on"
        );
    }

    #[test]
    fn a_subtitle_is_turned_on_only_for_the_file_that_plays() {
        let dir = std::env::temp_dir().join(format!("vitral-apply-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let media = dir.join("playing.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&media, spec).unwrap();
        for _ in 0..16_000 {
            writer.write_sample(0i16).unwrap();
        }
        writer.finalize().unwrap();
        let subtitle = dir.join("words.srt");
        std::fs::write(&subtitle, "1\n00:00:00,000 --> 00:00:01,000\nHello\n").unwrap();

        let player = Player::new_probe().unwrap();
        player.load_file(&media.to_string_lossy(), "replace").unwrap();
        for _ in 0..200 {
            if player.get_f64("duration").is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let other = apply(&player, &dir.join("other.wav"), &subtitle);
        let selected_for_other = player.get_string("sid");
        let missing = apply(&player, &media, &dir.join("missing.srt"));
        let on = apply(&player, &media, &subtitle);
        let selected = player.get_string("sid");
        drop(player);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(other, Applied::OtherFile);
        assert_ne!(selected_for_other.as_deref(), Some("1"));
        assert_eq!(missing, Applied::Failed);
        assert_eq!(on, Applied::On);
        assert_eq!(selected.as_deref(), Some("1"));
    }
}
