use libadwaita as adw;
// The one panel for how the current file plays: speed, tracks, subtitles,
// picture and chapters.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::{tr, tr_with};
use crate::media::{MediaKind, PlaylistState, Repeat};
use crate::mpv::Player;
use crate::settings::{self, Settings};
use crate::voices::Voices;
use crate::ui::chapters;
use crate::ui::popups::{name, Popup, Popups};
use crate::ui::subtitles_dialog;
use crate::ui::window::{
    add_subtitle_dialog, adjust_sub_delay, auto_subtitle, start_subtitle_job, Osd,
};
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Playback,
    Audio,
    Subtitles,
    Picture,
    Chapters,
}

impl Page {
    fn name(self) -> &'static str {
        match self {
            Page::Playback => "playback",
            Page::Audio => "audio",
            Page::Subtitles => "subtitles",
            Page::Picture => "picture",
            Page::Chapters => "chapters",
        }
    }
}

pub struct Options {
    /// The speed, the subtitles and the rest, side by side.
    pub widget: gtk::Box,
    popup: Popup,
    button: gtk::ToggleButton,
    speed: gtk::Button,
    subtitles: gtk::Button,
    pages: gtk::Stack,
    player: Rc<Player>,
}

impl Options {
    pub fn new(
        window: &adw::ApplicationWindow,
        popups: &Popups,
        player: Rc<Player>,
        playlist: Rc<RefCell<PlaylistState>>,
        toast: adw::ToastOverlay,
        settings: Rc<RefCell<Settings>>,
    ) -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let button = gtk::ToggleButton::new();
        button.set_icon_name("emblem-system-symbolic");
        button.add_css_class("flat");
        name(&button, tr("Playback options"));
        let popup = popups.add(&button, &widget);
        let pages = gtk::Stack::new();
        pages.set_vhomogeneous(false);
        let add = |page: Page, title, child: gtk::Widget| {
            pages.add_titled(&child, Some(page.name()), title);
        };
        add(
            Page::Playback,
            tr("Playback"),
            playback_page(player.clone(), playlist.clone(), settings.clone()).upcast(),
        );
        let (audio, more) = track_page(player.clone(), "audio", "aid");
        more.append(&voices(settings.clone()));
        add(Page::Audio, tr("Audio"), audio.upcast());
        let subtitles =
            subtitle_page(window, &popup, &player, &playlist, &settings, &toast);
        add(Page::Subtitles, tr("Subtitles"), subtitles.upcast());
        add(
            Page::Picture,
            tr("Picture"),
            picture_page(player.clone(), settings, toast).upcast(),
        );
        add(
            Page::Chapters,
            tr("Chapters"),
            chapters::build_page(player.clone(), &popup).upcast(),
        );

        let switcher = gtk::StackSwitcher::new();
        switcher.set_stack(Some(&pages));
        switcher.set_halign(gtk::Align::Center);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
        content.add_css_class("options");
        content.append(&switcher);
        content.append(&pages);
        popup.set_child(&content);

        let speed = gtk::Button::with_label(&speed_label(1.0));
        name(&speed, tr("Speed"));
        let subtitles = gtk::Button::from_icon_name("media-view-subtitles-symbolic");
        name(&subtitles, tr("Subtitles"));
        for shortcut in [&speed, &subtitles] {
            shortcut.add_css_class("flat");
            widget.append(shortcut);
        }
        widget.append(&button);
        let this = Rc::new(Self { widget, popup, button, speed, subtitles, pages, player });
        for (shortcut, page) in
            [(&this.speed, Page::Playback), (&this.subtitles, Page::Subtitles)]
        {
            let options = Rc::downgrade(&this);
            shortcut.connect_clicked(move |_| {
                if let Some(options) = options.upgrade() {
                    options.toggle(page);
                }
            });
        }
        this
    }

    pub fn open(&self, page: Page) {
        // Neither the home page nor an image has these options.
        if !self.button.is_visible() {
            return;
        }
        self.pages.set_visible_child_name(page.name());
        self.popup.open();
    }

    /// A second press on the button of the page on screen closes it.
    fn toggle(&self, page: Page) {
        let shown = self.pages.visible_child_name().as_deref() == Some(page.name());
        if self.popup.is_open() && shown {
            self.popup.close();
        } else {
            self.open(page);
        }
    }

    /// Leaves only the pages that the current file has a use for.
    pub fn sync(&self, kind: MediaKind, chapters: bool) {
        let show = |page: Page, shown| {
            if let Some(child) = self.pages.child_by_name(page.name()) {
                let stack_page = self.pages.page(&child);
                if stack_page.is_visible() != shown {
                    stack_page.set_visible(shown);
                    child.set_visible(shown);
                }
            }
        };
        show(Page::Picture, kind == MediaKind::Video);
        show(Page::Chapters, chapters);
        self.subtitles.set_visible(kind == MediaKind::Video);
        let speed = speed_of(&self.player);
        self.speed.set_label(&speed_label(speed));
        accent(&self.speed, (speed - 1.0).abs() > 0.01);
        let shown = self.player.get_string("sid").is_some_and(|track| track != "no");
        accent(&self.subtitles, shown);
    }
}

fn accent(button: &gtk::Button, on: bool) {
    if on {
        button.add_css_class("accent");
    } else {
        button.remove_css_class("accent");
    }
}

fn heading(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("heading");
    label.set_halign(gtk::Align::Start);
    label
}

/// Buttons in rows of `columns` where one is chosen. `chosen` is asked each time
/// they show up.
fn choices(
    labels: &[String],
    columns: i32,
    chosen: impl Fn() -> Option<usize> + 'static,
    pick: impl Fn(usize) + 'static,
) -> gtk::Grid {
    let grid = gtk::Grid::new();
    grid.set_row_spacing(6);
    grid.set_column_spacing(6);
    grid.set_column_homogeneous(true);
    let buttons: Vec<gtk::ToggleButton> =
        labels.iter().map(|label| gtk::ToggleButton::with_label(label)).collect();
    let pick = Rc::new(pick);
    for (index, button) in buttons.iter().enumerate() {
        button.set_group(buttons.first().filter(|_| index > 0));
        button.set_hexpand(true);
        let pick = pick.clone();
        button.connect_clicked(move |button| {
            if button.is_active() {
                pick(index);
            }
        });
        grid.attach(button, index as i32 % columns, index as i32 / columns, 1, 1);
    }
    grid.connect_map(move |_| {
        let chosen = chosen();
        for (index, button) in buttons.iter().enumerate() {
            button.set_active(chosen == Some(index));
        }
    });
    grid
}

/// How loud the voices are, compared with everything else.
fn voices(settings: Rc<RefCell<Settings>>) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.append(&heading(tr("Voices in videos (V)")));
    let labels = Voices::ALL.map(|voices| voices_label(voices).to_string());
    let reader = settings.clone();
    root.append(&choices(
        &labels,
        3,
        move || Voices::ALL.iter().position(|voices| *voices == reader.borrow().voices()),
        move |index| set_voices(&settings, Voices::ALL[index]),
    ));
    let about = gtk::Label::new(Some(tr("Clearer raises the dialogue. Night also keeps the explosions low.")));
    about.set_xalign(0.0);
    about.set_wrap(true);
    about.set_max_width_chars(40);
    about.add_css_class("caption");
    about.add_css_class("dim-label");
    root.append(&about);
    root
}

pub fn voices_label(voices: Voices) -> &'static str {
    match voices {
        Voices::Off => tr("Normal"),
        Voices::Clear => tr("Clearer"),
        Voices::Night => tr("Night"),
    }
}

/// The player follows the settings.
pub fn set_voices(settings: &Rc<RefCell<Settings>>, voices: Voices) {
    settings.borrow_mut().voices = Some(voices.as_str().into());
    settings::save(&settings.borrow());
}

fn playback_page(
    player: Rc<Player>,
    playlist: Rc<RefCell<PlaylistState>>,
    settings: Rc<RefCell<Settings>>,
) -> gtk::Box {
    const REPEATS: [Repeat; 3] = [Repeat::Off, Repeat::Playlist, Repeat::File];
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.append(&heading(tr("Speed")));
    let speeds: Vec<String> = SPEEDS.iter().map(|speed| speed_label(*speed)).collect();
    let reader = player.clone();
    root.append(&choices(
        &speeds,
        4,
        move || {
            let current = speed_of(&reader);
            SPEEDS.iter().position(|speed| (speed - current).abs() < 0.01)
        },
        move |index| {
            let _ = player.set_property_string("speed", &SPEEDS[index].to_string());
        },
    ));
    root.append(&heading(tr("Repeat")));
    let labels = [tr("Off"), tr("Playlist"), tr("This file")].map(String::from);
    let reader = playlist.clone();
    root.append(&choices(
        &labels,
        3,
        move || REPEATS.iter().position(|repeat| *repeat == reader.borrow().repeat),
        move |index| {
            playlist.borrow_mut().repeat = REPEATS[index];
            settings.borrow_mut().repeat = Some(REPEATS[index].as_str().into());
            settings::save(&settings.borrow());
        },
    ));
    let part = gtk::Button::with_label(tr("Repeat a part: start and end (B)"));
    part.add_css_class("flat");
    part.set_action_name(Some("win.repeat-part"));
    root.append(&part);
    let shuffle = gtk::ToggleButton::with_label(tr("Shuffle the playlist"));
    shuffle.add_css_class("flat");
    shuffle.set_action_name(Some("win.shuffle"));
    root.append(&shuffle);
    root
}

fn subtitle_page(
    window: &adw::ApplicationWindow,
    popup: &Popup,
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    settings: &Rc<RefCell<Settings>>,
    toast: &adw::ToastOverlay,
) -> gtk::Box {
    let (root, actions) = track_page(player.clone(), "sub", "sid");
    let language = gtk::ToggleButton::with_label(tr("Language mode: two subtitles (L)"));
    language.add_css_class("flat");
    language.set_action_name(Some("win.language-mode"));
    {
        let popup = popup.clone();
        language.connect_clicked(move |_| popup.close());
    }
    actions.append(&language);
    let add = gtk::Button::with_label(tr("Add Subtitle File…"));
    add.add_css_class("flat");
    add.set_halign(gtk::Align::Fill);
    {
        let window = window.clone();
        let player = player.clone();
        let popup = popup.clone();
        add.connect_clicked(move |_| {
            popup.close();
            add_subtitle_dialog(&window, &player);
        });
    }
    actions.append(&add);

    let generate = gtk::Button::with_label(tr("Generate Subtitles (Parakeet v3)"));
    generate.add_css_class("flat");
    generate.set_halign(gtk::Align::Fill);
    {
        let window = window.clone();
        let player = player.clone();
        let playlist = playlist.clone();
        let toast = toast.clone();
        let popup = popup.clone();
        generate.connect_clicked(move |_| {
            popup.close();
            start_subtitle_job(&window, &player, &playlist, &toast, None);
        });
    }
    actions.append(&generate);

    let translate = gtk::Button::new();
    translate.add_css_class("flat");
    translate.set_halign(gtk::Align::Fill);
    {
        // The language can change in the preferences.
        let settings = settings.clone();
        translate.connect_map(move |button| {
            button.set_label(&translate_label(&settings.borrow().subtitle_language()));
        });
    }
    {
        let window = window.clone();
        let player = player.clone();
        let playlist = playlist.clone();
        let settings = settings.clone();
        let toast = toast.clone();
        let popup = popup.clone();
        translate.connect_clicked(move |_| {
            popup.close();
            let target = settings.borrow().subtitle_language();
            start_subtitle_job(&window, &player, &playlist, &toast, Some(target));
        });
    }
    actions.append(&translate);

    let search_online = gtk::Button::with_label(tr("Search OpenSubtitles…"));
    search_online.add_css_class("flat");
    search_online.set_halign(gtk::Align::Fill);
    {
        let window = window.clone();
        let player = player.clone();
        let playlist = playlist.clone();
        let settings = settings.clone();
        let toast = toast.clone();
        let popup = popup.clone();
        search_online.connect_clicked(move |_| {
            popup.close();
            subtitles_dialog::present(
                &window,
                player.clone(),
                playlist.clone(),
                settings.clone(),
                toast.clone(),
            );
        });
    }
    actions.append(&search_online);

    let auto_online = gtk::Button::with_label(tr("Download Best Match"));
    auto_online.add_css_class("flat");
    auto_online.set_halign(gtk::Align::Fill);
    {
        let player = player.clone();
        let playlist = playlist.clone();
        let settings = settings.clone();
        let toast = toast.clone();
        let popup = popup.clone();
        auto_online.connect_clicked(move |_| {
            popup.close();
            auto_subtitle(&player, &playlist, &settings, &toast);
        });
    }
    actions.append(&auto_online);

    let delay_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let minus = gtk::Button::with_label("−0.1s");
    minus.add_css_class("flat");
    let delay_label = gtk::Label::new(Some("0.0s"));
    delay_label.add_css_class("caption");
    delay_label.add_css_class("dim-label");
    let plus = gtk::Button::with_label("+0.1s");
    plus.add_css_class("flat");
    {
        let player = player.clone();
        let delay_label = delay_label.clone();
        minus.connect_clicked(move |_| {
            adjust_sub_delay(&player, -0.1);
            delay_label.set_text(&format!("{:.1}s", player.get_f64("sub-delay").unwrap_or(0.0)));
        });
    }
    {
        let player = player.clone();
        let delay_label = delay_label.clone();
        plus.connect_clicked(move |_| {
            adjust_sub_delay(&player, 0.1);
            delay_label.set_text(&format!("{:.1}s", player.get_f64("sub-delay").unwrap_or(0.0)));
        });
    }
    delay_row.append(&minus);
    delay_row.append(&delay_label);
    delay_row.append(&plus);
    actions.append(&delay_row);
    root
}

#[allow(deprecated)]
fn picture_page(
    player: Rc<Player>,
    settings: Rc<RefCell<Settings>>,
    toast: adw::ToastOverlay,
) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);

    let fields: [(&str, &str, f64); 5] = [
        (tr("Brightness"), "brightness", settings.borrow().video_brightness.unwrap_or(0.0)),
        (tr("Contrast"), "contrast", settings.borrow().video_contrast.unwrap_or(0.0)),
        (tr("Gamma"), "gamma", settings.borrow().video_gamma.unwrap_or(0.0)),
        (tr("Saturation"), "saturation", settings.borrow().video_saturation.unwrap_or(0.0)),
        (tr("Zoom"), "video-zoom", settings.borrow().video_zoom.unwrap_or(0.0)),
    ];
    for (label, property, value) in fields {
        let row = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let name = gtk::Label::new(Some(label));
        name.set_halign(gtk::Align::Start);
        name.add_css_class("caption");
        name.add_css_class("dim-label");
        let (min, max) = if property == "video-zoom" {
            (-1.0, 2.0)
        } else {
            (-100.0, 100.0)
        };
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, 0.5);
        scale.set_value(value);
        scale.set_draw_value(true);
        scale.set_value_pos(gtk::PositionType::Right);
        scale.set_hexpand(true);
        {
            let settings = settings.clone();
            let player = player.clone();
            scale.connect_value_changed(move |scale| {
                let value = scale.value();
                {
                    let mut settings = settings.borrow_mut();
                    match property {
                        "brightness" => settings.video_brightness = Some(value),
                        "contrast" => settings.video_contrast = Some(value),
                        "gamma" => settings.video_gamma = Some(value),
                        "saturation" => settings.video_saturation = Some(value),
                        _ => settings.video_zoom = Some(value),
                    }
                    settings::save(&settings);
                }
                let _ = player.set_property_string(property, &value.to_string());
            });
        }
        row.append(&name);
        row.append(&scale);
        content.append(&row);
    }

    let separator = gtk::Separator::new(gtk::Orientation::Horizontal);
    content.append(&separator);

    let geometry = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let rotate = gtk::Button::with_label(tr("Rotate 90°"));
    rotate.add_css_class("flat");
    {
        let settings = settings.clone();
        let player = player.clone();
        rotate.connect_clicked(move |button| {
            let next = (settings.borrow().video_rotate.unwrap_or(0) + 90) % 360;
            settings.borrow_mut().video_rotate = Some(next);
            settings::save(&settings.borrow());
            let _ = player.set_property_string("video-rotate", &next.to_string());
            button.set_label(&tr_with("Rotate {}°", next));
        });
    }
    geometry.append(&rotate);

    let flip_h = gtk::ToggleButton::with_label("H");
    name(&flip_h, tr("Flip horizontally"));
    flip_h.set_active(settings.borrow().flip_h.unwrap_or(false));
    {
        let settings = settings.clone();
        let player = player.clone();
        flip_h.connect_toggled(move |button| {
            settings.borrow_mut().flip_h = Some(button.is_active());
            settings::save(&settings.borrow());
            apply_video_filters(&player, &settings.borrow());
        });
    }
    geometry.append(&flip_h);

    let flip_v = gtk::ToggleButton::with_label("V");
    name(&flip_v, tr("Flip vertically"));
    flip_v.set_active(settings.borrow().flip_v.unwrap_or(false));
    {
        let settings = settings.clone();
        let player = player.clone();
        flip_v.connect_toggled(move |button| {
            settings.borrow_mut().flip_v = Some(button.is_active());
            settings::save(&settings.borrow());
            apply_video_filters(&player, &settings.borrow());
        });
    }
    geometry.append(&flip_v);
    content.append(&geometry);

    let aspect = gtk::ComboBoxText::new();
    for (value, label) in [
        ("auto", tr("Auto aspect")),
        ("16:9", "16:9"),
        ("4:3", "4:3"),
        ("21:9", "21:9"),
        ("1:1", "1:1"),
    ] {
        aspect.append(Some(value), label);
    }
    aspect.set_active_id(Some(
        &settings.borrow().video_aspect.clone().unwrap_or_else(|| "auto".into()),
    ));
    {
        let settings = settings.clone();
        let player = player.clone();
        aspect.connect_changed(move |combo| {
            let value = combo.active_id().unwrap_or_else(|| "auto".into());
            settings.borrow_mut().video_aspect = Some(value.to_string());
            settings::save(&settings.borrow());
            let _ = player.set_property_string(
                "video-aspect-override",
                if value == "auto" { "no" } else { &value },
            );
        });
    }
    content.append(&aspect);

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let screenshot = gtk::Button::with_label(tr("Screenshot"));
    screenshot.add_css_class("flat");
    {
        let player = player.clone();
        let toast = toast.clone();
        screenshot.connect_clicked(move |_| {
            let _ = player.command(&["screenshot"]);
            toast.add_toast(adw::Toast::new(tr("Screenshot saved to Pictures/Vitral")));
        });
    }
    actions.append(&screenshot);
    content.append(&actions);

    content
}

fn apply_video_filters(player: &Player, settings: &Settings) {
    let mut filters: Vec<&str> = Vec::new();
    if settings.flip_h.unwrap_or(false) {
        filters.push("hflip");
    }
    if settings.flip_v.unwrap_or(false) {
        filters.push("vflip");
    }
    let _ = player.set_property_string("vf", &filters.join(","));
}

/// The tracks of one kind, read each time the page shows up, and room for more
/// below them.
/// "Translate to Spanish", or "Traducir al español".
fn translate_label(language: &str) -> String {
    let language = crate::opensubtitles::LANGUAGES
        .iter()
        .find(|(code, _)| *code == language)
        .map_or(language, |(_, name)| tr(name));
    let mut letters = language.chars();
    let small = letters.next().map(|first| first.to_lowercase().chain(letters).collect::<String>());
    // Spanish writes languages with a small letter, English does not.
    let small = small.filter(|_| tr("Spanish") != "Spanish");
    tr_with("Translate to {}", small.as_deref().unwrap_or(language))
}

fn track_page(
    player: Rc<Player>,
    kind: &'static str,
    property: &'static str,
) -> (gtk::Box, gtk::Box) {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 2);
    root.add_css_class("track-list");
    let tracks = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let actions = gtk::Box::new(gtk::Orientation::Vertical, 2);
    root.append(&tracks);
    root.append(&actions);

    {
        let tracks = tracks.clone();
        let player = player.clone();
        root.connect_map(move |_| {
            fill_tracks(&tracks, &player, kind, property);
        });
    }

    (root, actions)
}

fn fill_tracks(content: &gtk::Box, player: &Rc<Player>, kind: &'static str, property: &'static str) {
    while let Some(child) = content.first_child() {
        content.remove(&child);
    }

    let entries = track_entries(player, kind);
    let group: Rc<std::cell::RefCell<Option<gtk::CheckButton>>> =
        Rc::new(std::cell::RefCell::new(None));

    let none_label = if kind == "audio" {
        tr("No audio")
    } else {
        tr("No subtitles")
    };
    let none = gtk::CheckButton::with_label(none_label);
    none.set_halign(gtk::Align::Start);
    none.set_active(!entries.iter().any(|entry| entry.2));
    {
        let player = player.clone();
        none.connect_toggled(move |button| {
            if button.is_active() {
                let _ = player.set_property_string(property, "no");
            }
        });
    }
    *group.borrow_mut() = Some(none.clone());
    content.append(&none);

    for (id, title, selected) in entries {
        let button = gtk::CheckButton::with_label(&title);
        button.set_halign(gtk::Align::Start);
        if let Some(first) = group.borrow().as_ref() {
            button.set_group(Some(first));
        }
        button.set_active(selected);
        {
            let player = player.clone();
            button.connect_toggled(move |button| {
                if button.is_active() {
                    let _ = player.set_property_string(property, &id.to_string());
                }
            });
        }
        content.append(&button);
    }
}

fn track_entries(player: &Player, kind: &str) -> Vec<(i64, String, bool)> {
    let Some(json) = player.get_string("track-list") else {
        return Vec::new();
    };
    let value: serde_json::Value = serde_json::from_str(&json).unwrap_or(serde_json::Value::Null);
    let Some(list) = value.as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter(|track| track["type"].as_str() == Some(kind))
        .map(|track| {
            let id = track["id"].as_i64().unwrap_or(-1);
            let title = track["title"]
                .as_str()
                .or_else(|| track["lang"].as_str())
                .unwrap_or(tr("Track"))
                .to_string();
            let selected = track["selected"].as_bool().unwrap_or(false);
            (id, title, selected)
        })
        .collect()
}

const SPEEDS: [f64; 8] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

pub fn speed_of(player: &Player) -> f64 {
    player.get_f64("speed").unwrap_or(1.0)
}

fn speed_label(speed: f64) -> String {
    format!("{speed}×")
}

/// The next speed of the list in `direction`, or the same one at its ends.
pub fn next_speed(current: f64, direction: i32) -> f64 {
    let next = if direction > 0 {
        SPEEDS.iter().find(|speed| **speed > current + 0.01)
    } else {
        SPEEDS.iter().rev().find(|speed| **speed < current - 0.01)
    };
    next.copied().unwrap_or(current)
}

pub fn set_speed(player: &Player, osd: &Rc<Osd>, speed: f64) {
    let _ = player.set_property_string("speed", &speed.to_string());
    osd.show(&speed_label(speed));
}

/// A list that is built each time it shows up, and closes `popup`. `entries` gives the label
/// of each row and whether it is the active one, `pick` gets the row number.
pub fn build_list(
    popup: &Popup,
    entries: impl Fn() -> Vec<(String, bool)> + 'static,
    pick: impl Fn(usize) + 'static,
) -> gtk::ScrolledWindow {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    list.add_css_class("track-list");
    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scrolled.set_propagate_natural_height(true);
    scrolled.set_max_content_height(320);
    scrolled.set_child(Some(&list));
    let popup = popup.clone();
    let pick = Rc::new(pick);
    scrolled.connect_map(move |_| {
        while let Some(child) = list.first_child() {
            list.remove(&child);
        }
        for (index, (text, active)) in entries().into_iter().enumerate() {
            let label = gtk::Label::new(Some(&text));
            label.set_halign(gtk::Align::Start);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label.set_max_width_chars(44);
            let button = gtk::Button::new();
            button.set_child(Some(&label));
            button.add_css_class("flat");
            if active {
                button.add_css_class("accent");
            }
            let pick = pick.clone();
            let popup = popup.clone();
            button.connect_clicked(move |_| {
                popup.close();
                pick(index);
            });
            list.append(&button);
        }
    });
    scrolled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_moves_along_the_list_and_stops_at_its_ends() {
        assert_eq!(next_speed(1.0, 1), 1.25);
        assert_eq!(next_speed(1.0, -1), 0.75);
        assert_eq!(next_speed(2.0, 1), 2.0);
        assert_eq!(next_speed(0.25, -1), 0.25);
        assert_eq!(speed_label(1.0), "1×");
        assert_eq!(speed_label(1.25), "1.25×");
    }
}
