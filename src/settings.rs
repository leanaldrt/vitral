// Persistent preferences in the per-user config folder (see platform::config_dir).
// SPDX-License-Identifier: GPL-3.0-or-later

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub filter_video: Option<bool>,
    pub filter_audio: Option<bool>,
    pub filter_image: Option<bool>,
    pub volume: Option<f64>,
    pub repeat: Option<String>,
    pub shuffle: Option<bool>,
    pub save_session: Option<bool>,
    pub resume: Option<bool>,
    pub language: Option<String>,
    pub hwdec: Option<bool>,
    pub gpu_next: Option<bool>,
    pub video_brightness: Option<f64>,
    pub video_contrast: Option<f64>,
    pub video_gamma: Option<f64>,
    pub video_saturation: Option<f64>,
    pub video_zoom: Option<f64>,
    pub video_aspect: Option<String>,
    pub video_rotate: Option<i64>,
    pub flip_h: Option<bool>,
    pub flip_v: Option<bool>,
    pub sub_font: Option<String>,
    pub sub_scale: Option<f64>,
    pub sub_color: Option<String>,
    pub sub_background: Option<String>,
    pub sub_border_size: Option<f64>,
    pub sub_margin: Option<f64>,
    pub subtitle_language: Option<String>,
    pub opensubtitles_key: Option<String>,
    pub auto_search_subtitles: Option<bool>,
    /// See `voices::Voices`.
    pub voices: Option<String>,
    /// Looks for the intro and the credits of each episode.
    pub skip_intros: Option<bool>,
    /// Looks for new versions, and when it last did, in seconds since 1970.
    pub updates: Option<bool>,
    pub updates_checked: Option<u64>,
    /// When yt-dlp was last brought up to date.
    pub sites_checked: Option<u64>,
    /// Skips them without asking.
    pub skip_by_itself: Option<bool>,
    /// `None` until the user says whether HDR videos use an HDR screen.
    pub hdr: Option<bool>,
    /// Folders where the series are.
    pub series_folders: Vec<String>,
}

pub fn path() -> PathBuf {
    crate::platform::config_dir().join("settings.json")
}

impl Settings {
    /// The language wanted for subtitles, as in `opensubtitles::LANGUAGES`.
    pub fn subtitle_language(&self) -> String {
        self.subtitle_language.clone().unwrap_or_else(|| "es".into())
    }

    pub fn voices(&self) -> crate::voices::Voices {
        crate::voices::Voices::from_str(self.voices.as_deref().unwrap_or_default())
    }

    /// Whether Vitral opens with the last playlist instead of the home page.
    pub fn restores_session(&self) -> bool {
        self.save_session.unwrap_or(false)
    }
}

pub fn load() -> Settings {
    let Ok(contents) = std::fs::read_to_string(path()) else {
        return Settings::default();
    };
    serde_json::from_str(&contents).unwrap_or_default()
}

/// Applies the settings that libmpv can change at runtime. Options that must
/// be set before initialize (`gpu-next`) are handled in `Player::new_with`.
pub fn apply_to_player(player: &crate::mpv::Player, settings: &Settings) {
    let hwdec = if settings.hwdec.unwrap_or(true) {
        "auto-safe"
    } else {
        "no"
    };
    let _ = player.set_property_string("hwdec", hwdec);

    for (property, value) in [
        ("brightness", settings.video_brightness),
        ("contrast", settings.video_contrast),
        ("gamma", settings.video_gamma),
        ("saturation", settings.video_saturation),
        ("video-zoom", settings.video_zoom),
    ] {
        if let Some(value) = value {
            let _ = player.set_property_string(property, &value.to_string());
        }
    }

    if let Some(rotate) = settings.video_rotate {
        let _ = player.set_property_string("video-rotate", &rotate.to_string());
    }
    if let Some(aspect) = &settings.video_aspect {
        let value = if aspect == "auto" { "no" } else { aspect.as_str() };
        let _ = player.set_property_string("video-aspect-override", value);
    }
    let mut filters: Vec<&str> = Vec::new();
    if settings.flip_h.unwrap_or(false) {
        filters.push("hflip");
    }
    if settings.flip_v.unwrap_or(false) {
        filters.push("vflip");
    }
    let _ = player.set_property_string("vf", &filters.join(","));

    if let Some(font) = &settings.sub_font {
        let _ = player.set_property_string("sub-font", font);
    }
    if let Some(scale) = settings.sub_scale {
        let _ = player.set_property_string("sub-scale", &scale.to_string());
    }
    if let Some(color) = &settings.sub_color {
        let _ = player.set_property_string("sub-color", color);
    }
    if let Some(background) = &settings.sub_background {
        let _ = player.set_property_string("sub-back-color", background);
    }
    if let Some(size) = settings.sub_border_size {
        let _ = player.set_property_string("sub-border-size", &size.to_string());
    }
    if let Some(margin) = settings.sub_margin {
        let _ = player.set_property_string("sub-margin-y", &(margin as i64).to_string());
    }
}

thread_local! {
    static UNSAVED: RefCell<Option<Settings>> = const { RefCell::new(None) };
}

/// Saves the settings shortly after the last change: a slider changes them many
/// times a second, and writing a file each time stalls the window.
pub fn save(settings: &Settings) {
    let waiting = UNSAVED.with(|unsaved| unsaved.replace(Some(settings.clone())).is_some());
    if !waiting {
        glib::timeout_add_local_once(Duration::from_millis(500), flush);
    }
}

/// Writes the changes that `save` still holds. Call it before the app ends.
pub fn flush() {
    if let Some(settings) = UNSAVED.with(RefCell::take) {
        write(&settings, &path());
    }
}

/// Goes through a second file, so an interrupted write cannot lose the old one.
fn write(settings: &Settings, path: &Path) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(contents) = serde_json::to_string_pretty(settings) else {
        return;
    };
    let partial = path.with_extension("json.part");
    let written = std::fs::write(&partial, contents).and_then(|()| std::fs::rename(&partial, path));
    if let Err(err) = written {
        eprintln!("Vitral: cannot save the settings: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_opens_on_the_home_page_unless_asked_to_restore() {
        let restores = |json: &str| {
            serde_json::from_str::<Settings>(json).unwrap().restores_session()
        };
        assert!(!restores("{}"));
        assert!(!restores(r#"{"save_session":null}"#));
        assert!(!restores(r#"{"save_session":false}"#));
        assert!(restores(r#"{"save_session":true}"#));
    }

    #[test]
    fn writing_replaces_the_previous_settings() {
        let dir = std::env::temp_dir().join(format!("vitral-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        for volume in [40.0, 80.0] {
            let settings = Settings {
                volume: Some(volume),
                ..Default::default()
            };
            write(&settings, &path);
            let saved = std::fs::read_to_string(&path).unwrap();
            let saved: Settings = serde_json::from_str(&saved).unwrap();
            assert_eq!(saved.volume, Some(volume));
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
