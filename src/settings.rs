// Persistent preferences in ~/.config/vitral/settings.json.
// SPDX-License-Identifier: GPL-3.0-or-later

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub filter_video: Option<bool>,
    pub filter_audio: Option<bool>,
    pub filter_image: Option<bool>,
    pub volume: Option<f64>,
    pub repeat: Option<String>,
    pub save_session: Option<bool>,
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
}

pub fn path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("vitral").join("settings.json")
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

pub fn save(settings: &Settings) {
    let path = path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(contents) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(path, contents);
    }
}
