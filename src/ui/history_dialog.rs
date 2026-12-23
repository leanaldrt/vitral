use libadwaita as adw;
// History dialog: recent playback, grouped by day.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::ui::popups::{hint, name, Popups};
use crate::i18n::tr;
use crate::history::{self, HistoryEntry};
use crate::media::PlaylistState;
use crate::mpv::Player;
use gtk::prelude::*;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub fn present(
    parent: &adw::ApplicationWindow,
    player: Rc<Player>,
    playlist: Rc<RefCell<PlaylistState>>,
) {
    let dialog = adw::Dialog::builder()
        .content_width(520)
        .content_height(620)
        .build();
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    let title = adw::WindowTitle::new(tr("History"), tr("Recently played"));
    header.set_title_widget(Some(&title));

    let clear = gtk::Button::with_label(tr("Clear"));
    hint(&clear, || tr("Clear the history").to_string());
    header.pack_end(&clear);
    toolbar.add_top_bar(&header);

    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_vexpand(true);
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    list.set_margin_top(12);
    list.set_margin_bottom(12);
    list.set_margin_start(12);
    list.set_margin_end(12);
    scrolled.set_child(Some(&list));
    toolbar.set_content(Some(&scrolled));
    let popups = Popups::new();
    popups.widget.set_child(Some(&toolbar));
    dialog.set_child(Some(&popups.widget));

    let paths: Rc<RefCell<Vec<Option<String>>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let list = list.clone();
        let paths = paths.clone();
        let player = player.clone();
        let playlist = playlist.clone();
        let dialog = dialog.clone();
        list.connect_row_activated(move |_, row| {
            let path = paths.borrow().get(row.index() as usize).cloned().flatten();
            if let Some(path) = path {
                crate::ui::window::play_file(&player, &playlist, &path);
                dialog.close();
            }
        });
    }
    let rebuild: Rc<dyn Fn()> = {
        let list = list.clone();
        let paths = paths.clone();
        let player = player.clone();
        let playlist = playlist.clone();
        Rc::new(move || {
            fill(&list, &paths, &player, &playlist);
        })
    };
    rebuild();

    {
        let rebuild = rebuild.clone();
        clear.connect_clicked(move |_| {
            history::clear();
            crate::positions::clear();
            rebuild();
        });
    }

    crate::ui::dismiss::register(&dialog);
    dialog.present(Some(parent));
}

fn fill(
    list: &gtk::ListBox,
    paths: &Rc<RefCell<Vec<Option<String>>>>,
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    paths.borrow_mut().clear();
    let entries = history::list();
    if entries.is_empty() {
        let empty = gtk::Label::new(Some(tr("Nothing played yet")));
        empty.add_css_class("dim-label");
        empty.set_margin_top(24);
        empty.set_margin_bottom(24);
        list.append(&empty);
        return;
    }

    let mut current_day = String::new();
    for entry in entries {
        let day = day_label(entry.time);
        if day != current_day {
            paths.borrow_mut().push(None);
            let heading = gtk::Label::new(Some(&day));
            heading.add_css_class("heading");
            heading.set_halign(gtk::Align::Start);
            heading.set_margin_top(8);
            heading.set_margin_start(6);
            let row = gtk::ListBoxRow::new();
            row.set_selectable(false);
            row.set_activatable(false);
            row.set_child(Some(&heading));
            list.append(&row);
            current_day = day;
        }

        paths.borrow_mut().push(Some(entry.filename.clone()));
        let row = gtk::ListBoxRow::new();
        row.set_activatable(true);
        let row_box = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row_box.set_margin_top(8);
        row_box.set_margin_bottom(8);
        row_box.set_margin_start(10);
        row_box.set_margin_end(10);
        let icon = gtk::Image::from_icon_name("document-open-recent-symbolic");
        icon.add_css_class("dim-label");
        row_box.append(&icon);
        let labels = gtk::Box::new(gtk::Orientation::Vertical, 2);
        labels.set_hexpand(true);
        let title = gtk::Label::new(Some(&entry.title));
        title.set_halign(gtk::Align::Start);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        labels.append(&title);
        let subtitle = gtk::Label::new(Some(&time_label(entry.time)));
        subtitle.add_css_class("dim-label");
        subtitle.add_css_class("caption");
        subtitle.set_halign(gtk::Align::Start);
        labels.append(&subtitle);
        row_box.append(&labels);
        let remove = gtk::Button::from_icon_name("user-trash-symbolic");
        remove.add_css_class("flat");
        name(&remove, tr("Remove from history"));
        {
            let entry: HistoryEntry = entry.clone();
            let list = list.clone();
            let paths = paths.clone();
            let player = player.clone();
            let playlist = playlist.clone();
            remove.connect_clicked(move |_| {
                history::remove(entry.time, &entry.filename);
                crate::positions::forget(&entry.filename);
                fill(&list, &paths, &player, &playlist);
            });
        }
        row_box.append(&remove);
        row.set_child(Some(&row_box));
        list.append(&row);
    }
}

fn day_label(time: i64) -> String {
    glib::DateTime::from_unix_local(time)
        .ok()
        .and_then(|date| date.format("%x").ok())
        .map(|text| text.to_string())
        .unwrap_or_default()
}

fn time_label(time: i64) -> String {
    glib::DateTime::from_unix_local(time)
        .ok()
        .and_then(|date| date.format("%H:%M").ok())
        .map(|text| text.to_string())
        .unwrap_or_default()
}
