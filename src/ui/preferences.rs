#![allow(deprecated)]

// Preferences dialog: playback, video adjustments and subtitles.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::tr;
use crate::mpv::Player;
use crate::settings::{self, Settings};
use gtk::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

const SUBTITLE_LANGUAGES: &[(&str, &str)] = &[
    ("es", "Spanish"),
    ("en", "English"),
    ("pt-BR", "Portuguese (Brazil)"),
    ("pt-PT", "Portuguese"),
    ("fr", "French"),
    ("de", "German"),
    ("it", "Italian"),
    ("ru", "Russian"),
    ("ja", "Japanese"),
    ("zh-CN", "Chinese (Simplified)"),
    ("ar", "Arabic"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("tr", "Turkish"),
];

#[derive(Clone, Copy)]
pub enum Page {
    Playback,
    Video,
    Subtitles,
}

pub fn present(
    parent: &adw::ApplicationWindow,
    player: Rc<Player>,
    settings: Rc<RefCell<Settings>>,
) {
    present_at(parent, player, settings, Page::Playback);
}

pub fn present_at(
    parent: &adw::ApplicationWindow,
    player: Rc<Player>,
    settings: Rc<RefCell<Settings>>,
    page: Page,
) {
    let dialog = adw::PreferencesDialog::new();
    dialog.set_title(tr("Preferences"));

    let playback = playback_page(&player, &settings);
    let video = video_page(&player, &settings);
    let subtitles = subtitles_page(parent, &player, &settings);
    dialog.add(&playback);
    dialog.add(&video);
    dialog.add(&subtitles);
    dialog.set_visible_page(match page {
        Page::Playback => &playback,
        Page::Video => &video,
        Page::Subtitles => &subtitles,
    });

    crate::ui::dismiss::register(&dialog);
    dialog.present(Some(parent));
}

fn playback_page(player: &Rc<Player>, settings: &Rc<RefCell<Settings>>) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    page.set_title(tr("Playback"));
    page.set_icon_name(Some("media-playback-start-symbolic"));

    let group = adw::PreferencesGroup::new();
    group.set_title(tr("Playback"));

    let language = adw::ComboRow::new();
    language.set_title(tr("Language"));
    language.set_subtitle(tr("Applies the next time Vitral starts"));
    // Each language under its own name, whatever the current one is.
    let languages = [(None, tr("Same as Windows")), (Some("en"), "English"), (Some("es"), "Español")];
    language.set_model(Some(&gtk::StringList::new(&languages.map(|(_, name)| name))));
    let chosen = settings.borrow().language.clone();
    language.set_selected(
        languages.iter().position(|(code, _)| *code == chosen.as_deref()).unwrap_or(0) as u32,
    );
    {
        let settings = settings.clone();
        language.connect_selected_notify(move |row| {
            let code = languages.get(row.selected() as usize).and_then(|(code, _)| *code);
            settings.borrow_mut().language = code.map(Into::into);
            settings::save(&settings.borrow());
        });
    }
    group.add(&language);

    let hwdec = adw::SwitchRow::new();
    hwdec.set_title(tr("Hardware decoding"));
    hwdec.set_subtitle(tr("Decode video on the graphics card when possible"));
    hwdec.set_active(settings.borrow().hwdec.unwrap_or(true));
    {
        let settings = settings.clone();
        let player = player.clone();
        hwdec.connect_active_notify(move |row| {
            let active = row.is_active();
            settings.borrow_mut().hwdec = Some(active);
            settings::save(&settings.borrow());
            let _ = player.set_property_string("hwdec", if active { "auto-safe" } else { "no" });
        });
    }
    group.add(&hwdec);

    let session = adw::SwitchRow::new();
    session.set_title(tr("Restore the last session"));
    session.set_subtitle(tr("Reopen the last playlist on startup"));
    session.set_active(settings.borrow().save_session.unwrap_or(false));
    {
        let settings = settings.clone();
        session.connect_active_notify(move |row| {
            settings.borrow_mut().save_session = Some(row.is_active());
            settings::save(&settings.borrow());
        });
    }
    group.add(&session);

    let resume = adw::SwitchRow::new();
    resume.set_title(tr("Continue where you left off"));
    resume.set_subtitle(tr("Long videos and audio open at the last position"));
    resume.set_active(settings.borrow().resume.unwrap_or(true));
    {
        let settings = settings.clone();
        resume.connect_active_notify(move |row| {
            settings.borrow_mut().resume = Some(row.is_active());
            settings::save(&settings.borrow());
        });
    }
    group.add(&resume);

    let auto_search = adw::SwitchRow::new();
    auto_search.set_title(tr("Search subtitles automatically"));
    auto_search.set_subtitle(tr("Pre-fill the OpenSubtitles search for the current video"));
    auto_search.set_active(settings.borrow().auto_search_subtitles.unwrap_or(true));
    {
        let settings = settings.clone();
        auto_search.connect_active_notify(move |row| {
            settings.borrow_mut().auto_search_subtitles = Some(row.is_active());
            settings::save(&settings.borrow());
        });
    }
    group.add(&auto_search);

    page.add(&group);
    page
}

fn video_page(player: &Rc<Player>, settings: &Rc<RefCell<Settings>>) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    page.set_title(tr("Video"));
    page.set_icon_name(Some("video-display-symbolic"));

    let color = adw::PreferencesGroup::new();
    color.set_title(tr("Picture"));

    let brightness = scale_row(&color, tr("Brightness"), -100.0, 100.0, settings.borrow().video_brightness.unwrap_or(0.0));
    {
        let settings = settings.clone();
        let player = player.clone();
        brightness.connect_value_changed(move |scale| {
            settings.borrow_mut().video_brightness = Some(scale.value());
            settings::save(&settings.borrow());
            let _ = player.set_property_string("brightness", &scale.value().to_string());
        });
    }
    let contrast = scale_row(&color, tr("Contrast"), -100.0, 100.0, settings.borrow().video_contrast.unwrap_or(0.0));
    {
        let settings = settings.clone();
        let player = player.clone();
        contrast.connect_value_changed(move |scale| {
            settings.borrow_mut().video_contrast = Some(scale.value());
            settings::save(&settings.borrow());
            let _ = player.set_property_string("contrast", &scale.value().to_string());
        });
    }
    let gamma = scale_row(&color, tr("Gamma"), -100.0, 100.0, settings.borrow().video_gamma.unwrap_or(0.0));
    {
        let settings = settings.clone();
        let player = player.clone();
        gamma.connect_value_changed(move |scale| {
            settings.borrow_mut().video_gamma = Some(scale.value());
            settings::save(&settings.borrow());
            let _ = player.set_property_string("gamma", &scale.value().to_string());
        });
    }
    let saturation = scale_row(&color, tr("Saturation"), -100.0, 100.0, settings.borrow().video_saturation.unwrap_or(0.0));
    {
        let settings = settings.clone();
        let player = player.clone();
        saturation.connect_value_changed(move |scale| {
            settings.borrow_mut().video_saturation = Some(scale.value());
            settings::save(&settings.borrow());
            let _ = player.set_property_string("saturation", &scale.value().to_string());
        });
    }
    let zoom = scale_row(&color, tr("Zoom"), -1.0, 2.0, settings.borrow().video_zoom.unwrap_or(0.0));
    zoom.set_digits(2);
    {
        let settings = settings.clone();
        let player = player.clone();
        zoom.connect_value_changed(move |scale| {
            settings.borrow_mut().video_zoom = Some(scale.value());
            settings::save(&settings.borrow());
            let _ = player.set_property_string("video-zoom", &scale.value().to_string());
        });
    }
    page.add(&color);

    let geometry = adw::PreferencesGroup::new();
    geometry.set_title(tr("Geometry"));

    let aspect = adw::ComboRow::new();
    aspect.set_title(tr("Aspect ratio"));
    let aspects = gtk::StringList::new(&[tr("Auto"), "16:9", "4:3", "21:9", "1:1"]);
    aspect.set_model(Some(&aspects));
    let aspect_values = ["auto", "16:9", "4:3", "21:9", "1:1"];
    let current_aspect = settings
        .borrow()
        .video_aspect
        .clone()
        .unwrap_or_else(|| "auto".into());
    aspect.set_selected(
        aspect_values
            .iter()
            .position(|value| *value == current_aspect)
            .unwrap_or(0) as u32,
    );
    {
        let settings = settings.clone();
        let player = player.clone();
        aspect.connect_selected_notify(move |row| {
            let value = aspect_values[row.selected().min(4) as usize];
            settings.borrow_mut().video_aspect = Some(value.into());
            settings::save(&settings.borrow());
            let _ = player.set_property_string(
                "video-aspect-override",
                if value == "auto" { "no" } else { value },
            );
        });
    }
    geometry.add(&aspect);

    let rotation = adw::ComboRow::new();
    rotation.set_title(tr("Rotation"));
    let rotations = gtk::StringList::new(&["0°", "90°", "180°", "270°"]);
    rotation.set_model(Some(&rotations));
    let current_rotation = settings.borrow().video_rotate.unwrap_or(0);
    rotation.set_selected((current_rotation / 90).clamp(0, 3) as u32);
    {
        let settings = settings.clone();
        let player = player.clone();
        rotation.connect_selected_notify(move |row| {
            let value = row.selected() as i64 * 90;
            settings.borrow_mut().video_rotate = Some(value);
            settings::save(&settings.borrow());
            let _ = player.set_property_string("video-rotate", &value.to_string());
        });
    }
    geometry.add(&rotation);

    let flip_h = adw::SwitchRow::new();
    flip_h.set_title(tr("Flip horizontally"));
    flip_h.set_active(settings.borrow().flip_h.unwrap_or(false));
    {
        let settings = settings.clone();
        let player = player.clone();
        flip_h.connect_active_notify(move |row| {
            settings.borrow_mut().flip_h = Some(row.is_active());
            settings::save(&settings.borrow());
            apply_filters(&player, &settings.borrow());
        });
    }
    geometry.add(&flip_h);

    let flip_v = adw::SwitchRow::new();
    flip_v.set_title(tr("Flip vertically"));
    flip_v.set_active(settings.borrow().flip_v.unwrap_or(false));
    {
        let settings = settings.clone();
        let player = player.clone();
        flip_v.connect_active_notify(move |row| {
            settings.borrow_mut().flip_v = Some(row.is_active());
            settings::save(&settings.borrow());
            apply_filters(&player, &settings.borrow());
        });
    }
    geometry.add(&flip_v);
    page.add(&geometry);

    page
}

fn apply_filters(player: &Player, settings: &Settings) {
    let mut filters: Vec<&str> = Vec::new();
    if settings.flip_h.unwrap_or(false) {
        filters.push("hflip");
    }
    if settings.flip_v.unwrap_or(false) {
        filters.push("vflip");
    }
    let _ = player.set_property_string("vf", &filters.join(","));
}

fn subtitles_page(
    parent: &adw::ApplicationWindow,
    player: &Rc<Player>,
    settings: &Rc<RefCell<Settings>>,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    page.set_title(tr("Subtitles"));
    page.set_icon_name(Some("format-justify-left-symbolic"));

    let style = adw::PreferencesGroup::new();
    style.set_title(tr("Style"));

    let font = adw::EntryRow::new();
    font.set_title(tr("Font"));
    font.set_text(&settings.borrow().sub_font.clone().unwrap_or_else(|| "sans-serif".into()));
    {
        let settings = settings.clone();
        let player = player.clone();
        font.connect_changed(move |row| {
            let text = row.text().to_string();
            settings.borrow_mut().sub_font = Some(text.clone());
            settings::save(&settings.borrow());
            let _ = player.set_property_string("sub-font", &text);
        });
    }
    style.add(&font);

    let scale = spin_row(
        &style,
        tr("Scale"),
        0.5,
        3.0,
        0.05,
        settings.borrow().sub_scale.unwrap_or(1.0),
        2,
    );
    {
        let settings = settings.clone();
        let player = player.clone();
        scale.adjustment().connect_value_changed(move |adjustment| {
            settings.borrow_mut().sub_scale = Some(adjustment.value());
            settings::save(&settings.borrow());
            let _ = player.set_property_string("sub-scale", &adjustment.value().to_string());
        });
    }

    let text_color_hex = settings
        .borrow()
        .sub_color
        .clone()
        .unwrap_or_else(|| "#FFFFFF".into());
    let text_color = color_row(&style, tr("Text color"), &text_color_hex);
    {
        let settings = settings.clone();
        let player = player.clone();
        text_color.connect_color_set(move |button| {
            let rgba = button.rgba();
            let hex = format!(
                "#{:02X}{:02X}{:02X}",
                (rgba.red() * 255.0) as u8,
                (rgba.green() * 255.0) as u8,
                (rgba.blue() * 255.0) as u8
            );
            settings.borrow_mut().sub_color = Some(hex.clone());
            settings::save(&settings.borrow());
            let _ = player.set_property_string("sub-color", &hex);
        });
    }

    let background_hex = settings
        .borrow()
        .sub_background
        .clone()
        .unwrap_or_else(|| "#80000000".into());
    let background = color_row(&style, tr("Background"), &background_hex);
    {
        let settings = settings.clone();
        let player = player.clone();
        background.connect_color_set(move |button| {
            let rgba = button.rgba();
            let hex = format!(
                "#80{:02X}{:02X}{:02X}",
                (rgba.red() * 255.0) as u8,
                (rgba.green() * 255.0) as u8,
                (rgba.blue() * 255.0) as u8
            );
            settings.borrow_mut().sub_background = Some(hex.clone());
            settings::save(&settings.borrow());
            let _ = player.set_property_string("sub-back-color", &hex);
        });
    }

    let border = spin_row(
        &style,
        tr("Outline size"),
        0.0,
        8.0,
        0.5,
        settings.borrow().sub_border_size.unwrap_or(2.0),
        1,
    );
    {
        let settings = settings.clone();
        let player = player.clone();
        border.adjustment().connect_value_changed(move |adjustment| {
            settings.borrow_mut().sub_border_size = Some(adjustment.value());
            settings::save(&settings.borrow());
            let _ = player.set_property_string("sub-border-size", &adjustment.value().to_string());
        });
    }

    let margin = spin_row(
        &style,
        tr("Bottom margin"),
        0.0,
        150.0,
        1.0,
        settings.borrow().sub_margin.unwrap_or(34.0),
        0,
    );
    {
        let settings = settings.clone();
        let player = player.clone();
        margin.adjustment().connect_value_changed(move |adjustment| {
            settings.borrow_mut().sub_margin = Some(adjustment.value());
            settings::save(&settings.borrow());
            let _ = player.set_property_string(
                "sub-margin-y",
                &(adjustment.value() as i64).to_string(),
            );
        });
    }
    page.add(&style);

    let online = adw::PreferencesGroup::new();
    online.set_title("OpenSubtitles");

    let language = adw::ComboRow::new();
    language.set_title(tr("Preferred language"));
    let names: Vec<String> = SUBTITLE_LANGUAGES
        .iter()
        .map(|(code, name)| format!("{} ({code})", tr(name)))
        .collect();
    let name_refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let language_model = gtk::StringList::new(&name_refs);
    language.set_model(Some(&language_model));
    let current_language = settings
        .borrow()
        .subtitle_language
        .clone()
        .unwrap_or_else(|| "es".into());
    language.set_selected(
        SUBTITLE_LANGUAGES
            .iter()
            .position(|(code, _)| *code == current_language)
            .unwrap_or(0) as u32,
    );
    {
        let settings = settings.clone();
        language.connect_selected_notify(move |row| {
            let code = SUBTITLE_LANGUAGES
                .get(row.selected() as usize)
                .map(|(code, _)| *code)
                .unwrap_or("es");
            settings.borrow_mut().subtitle_language = Some(code.into());
            settings::save(&settings.borrow());
        });
    }
    online.add(&language);

    let key = adw::PasswordEntryRow::new();
    key.set_title(tr("API key"));
    key.set_text(&settings.borrow().opensubtitles_key.clone().unwrap_or_default());
    {
        let settings = settings.clone();
        key.connect_changed(move |row| {
            settings.borrow_mut().opensubtitles_key = Some(row.text().to_string());
            settings::save(&settings.borrow());
        });
    }
    online.add(&key);

    let help = adw::ActionRow::new();
    help.set_title(tr("Get an API key"));
    help.set_subtitle("opensubtitles.com → Consumers → API");
    let link = gtk::Button::with_label(tr("Open"));
    link.add_css_class("flat");
    {
        let parent = parent.clone();
        link.connect_clicked(move |_| {
            let _ = gio::AppInfo::launch_default_for_uri(
                "https://www.opensubtitles.com/en/consumers",
                None::<&gio::AppLaunchContext>,
            );
            let _ = &parent;
        });
    }
    help.add_suffix(&link);
    online.add(&help);
    page.add(&online);

    page
}

fn scale_row(
    group: &adw::PreferencesGroup,
    title: &str,
    min: f64,
    max: f64,
    value: f64,
) -> gtk::Scale {
    let row = adw::ActionRow::new();
    row.set_title(title);
    row.set_activatable(false);
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, 1.0);
    scale.set_value(value);
    scale.set_size_request(210, -1);
    scale.set_draw_value(true);
    row.add_suffix(&scale);
    group.add(&row);
    scale
}

fn spin_row(
    group: &adw::PreferencesGroup,
    title: &str,
    min: f64,
    max: f64,
    step: f64,
    value: f64,
    digits: u32,
) -> adw::SpinRow {
    let adjustment = gtk::Adjustment::new(value, min, max, step, step * 10.0, 0.0);
    let row = adw::SpinRow::new(Some(&adjustment), step, digits);
    row.set_title(title);
    group.add(&row);
    row
}

fn color_row(group: &adw::PreferencesGroup, title: &str, hex: &str) -> gtk::ColorButton {
    let row = adw::ActionRow::new();
    row.set_title(title);
    row.set_activatable(false);
    let button = gtk::ColorButton::new();
    button.set_use_alpha(false);
    button.set_rgba(&rgba_from_hex(hex));
    button.set_valign(gtk::Align::Center);
    row.add_suffix(&button);
    group.add(&row);
    button
}

fn rgba_from_hex(value: &str) -> gdk::RGBA {
    let digits: String = value
        .trim_start_matches('#')
        .chars()
        .filter(|character| character.is_ascii_hexdigit())
        .collect();
    let rgb = if digits.len() >= 8 {
        &digits[2..8]
    } else {
        &digits[0..digits.len().min(6)]
    };
    let component = |index: usize| {
        u8::from_str_radix(&rgb[index..index + 2], 16).unwrap_or(255) as f32 / 255.0
    };
    gdk::RGBA::new(component(0), component(2), component(4), 1.0)
}
