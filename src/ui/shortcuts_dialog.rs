use libadwaita as adw;
// Shortcuts dialog: every key and mouse action, by topic.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::tr;
use gtk::prelude::*;
use libadwaita::prelude::*;

/// What a shortcut does and its keys. `/` separates two keys with opposite
/// effects and `|` another way to do the same.
type Shortcut = (&'static str, &'static str);

fn groups() -> [(&'static str, Vec<Shortcut>); 4] {
    [
        (
            tr("Playback"),
            vec![
                (tr("Play / Pause"), "Space"),
                (tr("Back / forward 5 seconds"), "← / →"),
                (tr("Volume up / down"), "↑ / ↓ | Mouse wheel"),
                (tr("Slower / faster"), "[ / ] | < / >"),
                (tr("Normal speed"), "Backspace"),
                (tr("Previous / next chapter"), "Page Up / Page Down"),
                (tr("Skip the intro or the credits"), "I"),
                (tr("What did I miss?"), "Ctrl+R"),
                (tr("Fullscreen"), "F | F11 | Double click"),
                (tr("Repeat a part, and save it as a clip or GIF"), "B"),
                (tr("Audio tracks"), "A"),
                (tr("Voices: normal, clear or night"), "V"),
            ],
        ),
        (
            tr("Subtitles"),
            vec![
                (tr("Subtitle tracks"), "S"),
                (tr("Subtitles earlier / later"), "Z / Shift+Z"),
                (tr("Language mode: two subtitles"), "L"),
                (tr("Repeat the last line, slower"), "R"),
                (tr("Generate subtitles"), "Ctrl+Shift+S"),
                (tr("Search OpenSubtitles"), "Ctrl+Shift+O"),
                (tr("Download the best match"), "Ctrl+Shift+A"),
            ],
        ),
        (
            tr("Images only"),
            vec![
                (tr("Previous / next image"), "← / →"),
                (tr("Zoom in / out"), "+ / - | Mouse wheel"),
                (tr("Original size"), "0"),
                (tr("Move the image"), "Ctrl+Arrows"),
            ],
        ),
        (
            tr("General"),
            vec![
                (tr("Open Files"), "Ctrl+O"),
                (tr("Open Folder"), "Ctrl+I"),
                (tr("Open URL"), "Ctrl+U"),
                (tr("Mini window, always visible"), "P"),
                (tr("Playlist"), "Ctrl+P"),
                (tr("Save the playlist"), "Ctrl+S"),
                (tr("Move the selected row of the playlist"), "Alt+↑/↓"),
                (tr("Search what is said"), "Ctrl+F"),
                (tr("History"), "Ctrl+H"),
                (tr("Video adjustments"), "Ctrl+Shift+V"),
                (tr("Screenshot"), "Ctrl+Shift+P"),
                (tr("Preferences"), "Ctrl+,"),
                (tr("Keyboard Shortcuts"), "F1"),
                (tr("Close a panel or leave fullscreen"), "Esc"),
                (tr("Quit"), "Ctrl+Q"),
            ],
        ),
    ]
}

pub fn present(parent: &adw::ApplicationWindow) {
    let page = adw::PreferencesPage::new();
    for (title, shortcuts) in groups() {
        let group = adw::PreferencesGroup::new();
        group.set_title(title);
        for (action, keys) in shortcuts {
            let row = adw::ActionRow::new();
            row.set_title(action);
            row.add_suffix(&key_caps(keys));
            group.add(&row);
        }
        page.add(&group);
    }

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(tr("Keyboard Shortcuts"), "")));
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&page));
    let dialog = adw::Dialog::builder()
        .content_width(560)
        .content_height(620)
        .child(&toolbar)
        .build();
    crate::ui::dismiss::register(&dialog);
    dialog.present(Some(parent));
}

fn key_caps(keys: &'static str) -> gtk::Box {
    let caps = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    caps.set_valign(gtk::Align::Center);
    for (way, keys) in keys.split(" | ").enumerate() {
        if way > 0 {
            let gap = gtk::Separator::new(gtk::Orientation::Vertical);
            gap.add_css_class("spacer");
            caps.append(&gap);
        }
        for key in keys.split(" / ") {
            let parts: Vec<&str> = key.split('+').collect();
            // "+" is a key too.
            let text = if key == "+" {
                key.to_string()
            } else {
                parts.into_iter().map(key_name).collect::<Vec<_>>().join("+")
            };
            let cap = gtk::Label::new(Some(&text));
            cap.add_css_class("key-cap");
            caps.append(&cap);
        }
    }
    caps
}

fn key_name(key: &'static str) -> &'static str {
    match key {
        "Space" | "Backspace" | "Page Up" | "Page Down" | "Arrows" | "Mouse wheel"
        | "Double click" => tr(key),
        _ => key,
    }
}
