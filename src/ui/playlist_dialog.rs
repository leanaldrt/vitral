use libadwaita as adw;
// Playlist dialog: filtered view over the current folder.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::media::{MediaKind, PlaylistState};
use crate::mpv::Player;
use gtk::prelude::*;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub fn present(
    parent: &adw::ApplicationWindow,
    player: Rc<Player>,
    state: Rc<RefCell<PlaylistState>>,
) {
    let dialog = adw::Dialog::builder()
        .content_width(520)
        .content_height(640)
        .build();

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    let title = adw::WindowTitle::new("Playlist", "Filtered by media type");
    header.set_title_widget(Some(&title));
    toolbar.add_top_bar(&header);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);

    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Search the playlist"));
    search.set_margin_top(8);
    search.set_margin_bottom(8);
    search.set_margin_start(12);
    search.set_margin_end(12);
    content.append(&search);

    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_vexpand(true);
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.add_css_class("boxed-list");
    list.set_margin_start(12);
    list.set_margin_end(12);
    list.set_margin_bottom(12);
    scrolled.set_child(Some(&list));
    content.append(&scrolled);
    toolbar.set_content(Some(&content));
    dialog.set_child(Some(&toolbar));

    let visible: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));

    {
        let list = list.clone();
        let visible = visible.clone();
        let player = player.clone();
        let state = state.clone();
        let dialog = dialog.clone();
        list.connect_row_activated(move |_, row| {
            let position = row.index() as usize;
            let Some(item_index) = visible.borrow().get(position).copied() else {
                return;
            };
            {
                let mut state = state.borrow_mut();
                state.current = Some(item_index);
                state.eof_handled = false;
            }
            let _ = player.command(&["playlist-play-index", &item_index.to_string()]);
            let _ = player.set_flag("pause", false);
            dialog.close();
        });
    }

    let rebuild = {
        let list = list.clone();
        let visible = visible.clone();
        let state = state.clone();
        Rc::new(move |query: &str| {
            fill_list(&list, &visible, &state, query);
        })
    };
    rebuild("");
    {
        let rebuild = rebuild.clone();
        search.connect_search_changed(move |entry| {
            rebuild(&entry.text());
        });
    }

    {
        let remove = gtk::Button::from_icon_name("user-trash-symbolic");
        remove.set_tooltip_text(Some("Remove the selected item"));
        remove.add_css_class("flat");
        header.pack_end(&remove);
        let clear = gtk::Button::with_label("Clear");
        clear.set_tooltip_text(Some("Clear the playlist"));
        header.pack_end(&clear);

        {
            let list = list.clone();
            let visible = visible.clone();
            let state = state.clone();
            let player = player.clone();
            let rebuild = rebuild.clone();
            remove.connect_clicked(move |_| {
                let Some(row) = list.selected_row() else {
                    return;
                };
                let Some(index) = visible.borrow().get(row.index() as usize).copied() else {
                    return;
                };
                let was_current = state.borrow().current == Some(index);
                remove_item(&player, &state, index);
                if was_current {
                    let next = state.borrow().current;
                    if let Some(next) = next {
                        let _ = player.command(&["playlist-play-index", &next.to_string()]);
                    }
                }
                rebuild("");
            });
        }
        {
            let state = state.clone();
            let player = player.clone();
            let dialog = dialog.clone();
            clear.connect_clicked(move |_| {
                let _ = player.command(&["stop"]);
                let mut state = state.borrow_mut();
                state.items.clear();
                state.current = None;
                state.folder = None;
                state.eof_handled = false;
                dialog.close();
            });
        }
    }

    crate::ui::dismiss::register(&dialog);
    dialog.present(Some(parent));
}

/// Small preview: the real thumbnail when it can be decoded, the type icon
/// while it loads or when the file has no preview.
fn thumb(kind: MediaKind, path: &str) -> gtk::Widget {
    let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
    frame.set_size_request(56, 32);
    frame.set_valign(gtk::Align::Center);
    frame.set_overflow(gtk::Overflow::Hidden);
    frame.add_css_class("playlist-thumb");

    let stack = gtk::Stack::new();
    let icon = gtk::Image::from_icon_name(kind_icon(kind));
    icon.set_pixel_size(16);
    icon.add_css_class("dim-label");
    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::Cover);
    stack.add_named(&icon, Some("icon"));
    stack.add_named(&picture, Some("thumb"));
    stack.set_visible_child_name("icon");
    frame.append(&stack);

    let stack_weak = stack.downgrade();
    let picture_weak = picture.downgrade();
    crate::ui::thumbs::load(path, kind, move |texture| {
        let Some(texture) = texture else {
            return;
        };
        let (Some(stack), Some(picture)) = (stack_weak.upgrade(), picture_weak.upgrade()) else {
            return;
        };
        picture.set_paintable(Some(texture));
        stack.set_visible_child_name("thumb");
    });
    frame.upcast()
}

fn remove_item(player: &Player, state: &Rc<RefCell<PlaylistState>>, index: usize) {
    let removed_current = state.borrow_mut().remove(index);
    let _ = player.command(&["playlist-remove", &index.to_string()]);
    if removed_current {
        if let Some(current) = state.borrow().current {
            let _ = player.command(&["playlist-play-index", &current.to_string()]);
        }
    }
}

fn fill_list(
    list: &gtk::ListBox,
    visible: &Rc<RefCell<Vec<usize>>>,
    state: &Rc<RefCell<PlaylistState>>,
    query: &str,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    let query = query.to_lowercase();
    let state = state.borrow();
    let mut indices = Vec::new();
    for index in state.visible() {
        let item = &state.items[index];
        if !query.is_empty() && !item.title.to_lowercase().contains(&query) {
            continue;
        }
        indices.push(index);
        let row = gtk::ListBoxRow::new();
        row.set_activatable(true);
        row.set_selectable(false);
        let row_box = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row_box.set_margin_top(8);
        row_box.set_margin_bottom(8);
        row_box.set_margin_start(10);
        row_box.set_margin_end(10);
        row_box.append(&thumb(item.kind, &item.path));
        let labels = gtk::Box::new(gtk::Orientation::Vertical, 2);
        labels.set_hexpand(true);
        let name = gtk::Label::new(Some(&item.title));
        name.set_halign(gtk::Align::Start);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        labels.append(&name);
        let kind = gtk::Label::new(Some(kind_label(item.kind)));
        kind.add_css_class("dim-label");
        kind.add_css_class("caption");
        kind.set_halign(gtk::Align::Start);
        labels.append(&kind);
        row_box.append(&labels);
        if state.current == Some(index) {
            let check = gtk::Image::from_icon_name("emblem-ok-symbolic");
            check.add_css_class("accent");
            row_box.append(&check);
        }
        row.set_child(Some(&row_box));
        list.append(&row);
    }
    *visible.borrow_mut() = indices;
}

fn kind_icon(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Video => "video-x-generic-symbolic",
        MediaKind::Audio => "audio-x-generic-symbolic",
        MediaKind::Image => "image-x-generic-symbolic",
        MediaKind::Other => "text-x-generic-symbolic",
    }
}

fn kind_label(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Video => "Video",
        MediaKind::Audio => "Audio",
        MediaKind::Image => "Image",
        MediaKind::Other => "Other",
    }
}
