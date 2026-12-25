#![allow(deprecated)]

// Preferences dialog: playback, video adjustments and subtitles.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::tr;
use crate::mpv::Player;
use crate::settings::{self, Settings};
use crate::ui::popups::name;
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

    // Each language under its own name, whatever the current one is.
    let languages = [(None, tr("Same as Windows")), (Some("en"), "English"), (Some("es"), "Español")];
    let chosen = settings.borrow().language.clone();
    let language = {
        let settings = settings.clone();
        choice_row(
            tr("Language"),
            &languages.map(|(_, name)| name),
            languages.iter().position(|(code, _)| *code == chosen.as_deref()).unwrap_or(0),
            move |index| {
                settings.borrow_mut().language = languages[index].0.map(Into::into);
                settings::save(&settings.borrow());
            },
        )
    };
    language.set_subtitle(tr("Applies the next time Vitral starts"));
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
    session.set_active(settings.borrow().restores_session());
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

    let skip = adw::SwitchRow::new();
    skip.set_title(tr("Skip intros and credits"));
    skip.set_subtitle(tr("Finds the music that the episodes of a folder share, and offers to skip it"));
    skip.set_active(settings.borrow().skip_intros.unwrap_or(true));
    let alone = adw::SwitchRow::new();
    alone.set_title(tr("Skip them without asking"));
    alone.set_active(settings.borrow().skip_by_itself.unwrap_or(false));
    alone.set_sensitive(skip.is_active());
    {
        let (settings, alone) = (settings.clone(), alone.clone());
        skip.connect_active_notify(move |row| {
            alone.set_sensitive(row.is_active());
            settings.borrow_mut().skip_intros = Some(row.is_active());
            settings::save(&settings.borrow());
        });
    }
    {
        let settings = settings.clone();
        alone.connect_active_notify(move |row| {
            settings.borrow_mut().skip_by_itself = Some(row.is_active());
            settings::save(&settings.borrow());
        });
    }
    group.add(&skip);
    group.add(&alone);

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

    let updates = adw::SwitchRow::new();
    updates.set_title(tr("Look for new versions"));
    updates.set_subtitle(tr("Asks GitHub once a day. Nothing is downloaded without asking you"));
    updates.set_active(settings.borrow().updates.unwrap_or(true));
    {
        let settings = settings.clone();
        updates.connect_active_notify(move |row| {
            settings.borrow_mut().updates = Some(row.is_active());
            settings::save(&settings.borrow());
        });
    }
    group.add(&updates);

    page.add(&group);
    page.add(&series_group(settings));
    page
}

/// The folders where the series are, to take them away or add others.
fn series_group(settings: &Rc<RefCell<Settings>>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    group.set_title(tr("Folders with series"));
    group.set_description(Some(tr("Series that you already played show up by themselves")));
    let add = gtk::Button::from_icon_name("folder-new-symbolic");
    add.add_css_class("flat");
    name(&add, tr("Add a folder with series"));
    group.set_header_suffix(Some(&add));
    let show = {
        let (group, settings) = (group.downgrade(), settings.clone());
        move |folder: &str| {
            let Some(group) = group.upgrade() else { return };
            let row = adw::ActionRow::new();
            row.set_use_markup(false);
            row.set_title(folder);
            let remove = gtk::Button::from_icon_name("user-trash-symbolic");
            remove.add_css_class("flat");
            remove.set_valign(gtk::Align::Center);
            name(&remove, tr("Remove the folder"));
            row.add_suffix(&remove);
            group.add(&row);
            let (group, row) = (group.downgrade(), row.downgrade());
            let (settings, folder) = (settings.clone(), folder.to_string());
            remove.connect_clicked(move |button| {
                settings.borrow_mut().series_folders.retain(|known| *known != folder);
                settings::save(&settings.borrow());
                let _ = button.activate_action("win.reload-home", None);
                if let (Some(group), Some(row)) = (group.upgrade(), row.upgrade()) {
                    group.remove(&row);
                }
            });
        }
    };
    for folder in &settings.borrow().series_folders {
        show(folder);
    }
    let settings = settings.clone();
    add.connect_clicked(move |button| {
        let window = button.root().and_downcast::<adw::ApplicationWindow>();
        let (show, settings) = (show.clone(), settings.clone());
        let button = button.clone();
        let known = settings.borrow().series_folders.len();
        crate::ui::series_shelf::add_folder(&window, &settings.clone(), move || {
            for folder in settings.borrow().series_folders.iter().skip(known) {
                show(folder);
            }
            let _ = button.activate_action("win.reload-home", None);
        });
    });
    group
}

fn video_page(player: &Rc<Player>, settings: &Rc<RefCell<Settings>>) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    page.set_title(tr("Video"));
    page.set_icon_name(Some("video-display-symbolic"));

    let screen = adw::PreferencesGroup::new();
    let hdr = adw::SwitchRow::new();
    hdr.set_title(tr("Use the HDR of the screen"));
    hdr.set_subtitle(tr("For HDR videos, when HDR is on in the settings of Windows"));
    hdr.set_active(settings.borrow().hdr.unwrap_or(false));
    {
        let settings = settings.clone();
        hdr.connect_active_notify(move |row| {
            settings.borrow_mut().hdr = Some(row.is_active());
            settings::save(&settings.borrow());
        });
    }
    screen.add(&hdr);
    page.add(&screen);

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

    const ASPECTS: [&str; 5] = ["auto", "16:9", "4:3", "21:9", "1:1"];
    let current_aspect = settings.borrow().video_aspect.clone();
    let aspect = {
        let settings = settings.clone();
        let player = player.clone();
        choice_row(
            tr("Aspect ratio"),
            &ASPECTS.map(|value| if value == "auto" { tr("Auto") } else { value }),
            ASPECTS.iter().position(|value| Some(*value) == current_aspect.as_deref()).unwrap_or(0),
            move |index| {
                let value = ASPECTS[index];
                settings.borrow_mut().video_aspect = Some(value.into());
                settings::save(&settings.borrow());
                let _ = player.set_property_string(
                    "video-aspect-override",
                    if value == "auto" { "no" } else { value },
                );
            },
        )
    };
    geometry.add(&aspect);

    let current_rotation = settings.borrow().video_rotate.unwrap_or(0);
    let rotation = {
        let settings = settings.clone();
        let player = player.clone();
        choice_row(
            tr("Rotation"),
            &["0°", "90°", "180°", "270°"],
            (current_rotation / 90).clamp(0, 3) as usize,
            move |index| {
                let value = index as i64 * 90;
                settings.borrow_mut().video_rotate = Some(value);
                settings::save(&settings.borrow());
                let _ = player.set_property_string("video-rotate", &value.to_string());
            },
        )
    };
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

    let names: Vec<String> = SUBTITLE_LANGUAGES
        .iter()
        .map(|(code, name)| format!("{} ({code})", tr(name)))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let current_language = settings.borrow().subtitle_language();
    let language = {
        let settings = settings.clone();
        choice_row(
            tr("Preferred language"),
            &names,
            SUBTITLE_LANGUAGES.iter().position(|(code, _)| *code == current_language).unwrap_or(0),
            move |index| {
                settings.borrow_mut().subtitle_language = Some(SUBTITLE_LANGUAGES[index].0.into());
                settings::save(&settings.borrow());
            },
        )
    };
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

/// A row that opens in place to choose one of `names`. The list of a combo row
/// is a window of its own, which may end up outside the player.
fn choice_row(
    title: &str,
    names: &[&str],
    selected: usize,
    pick: impl Fn(usize) + 'static,
) -> adw::ExpanderRow {
    let row = adw::ExpanderRow::new();
    row.set_title(title);
    let current = gtk::Label::new(names.get(selected).copied());
    current.add_css_class("dim-label");
    row.add_suffix(&current);
    let pick = Rc::new(pick);
    let mut first: Option<gtk::CheckButton> = None;
    for (index, name) in names.iter().enumerate() {
        let check = gtk::CheckButton::new();
        check.set_group(first.as_ref());
        check.set_active(index == selected);
        first.get_or_insert_with(|| check.clone());
        let choice = adw::ActionRow::new();
        choice.set_title(name);
        choice.add_prefix(&check);
        choice.set_activatable_widget(Some(&check));
        let name = name.to_string();
        let current = current.clone();
        let expander = row.downgrade();
        let pick = pick.clone();
        check.connect_toggled(move |check| {
            if !check.is_active() {
                return;
            }
            current.set_text(&name);
            pick(index);
            if let Some(expander) = expander.upgrade() {
                expander.set_expanded(false);
            }
        });
        row.add_row(&choice);
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gtk::test]
    fn a_choice_is_picked_once_and_only_by_the_user() {
        let picked = Rc::new(RefCell::new(Vec::new()));
        let row = choice_row("Title", &["a", "b", "c"], 1, {
            let picked = picked.clone();
            move |index| picked.borrow_mut().push(index)
        });
        assert!(picked.borrow().is_empty(), "showing the row changes nothing");

        fn checks(widget: &gtk::Widget, found: &mut Vec<gtk::CheckButton>) {
            if let Some(check) = widget.downcast_ref::<gtk::CheckButton>() {
                found.push(check.clone());
            }
            let mut child = widget.first_child();
            while let Some(it) = child {
                checks(&it, found);
                child = it.next_sibling();
            }
        }
        let mut found = Vec::new();
        checks(row.upcast_ref(), &mut found);
        assert_eq!(found.iter().map(|it| it.is_active()).collect::<Vec<_>>(), [false, true, false]);
        row.set_expanded(true);
        found[2].set_active(true);
        assert_eq!(*picked.borrow(), [2]);
        assert!(!row.is_expanded(), "it closes once chosen");
    }
}
