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

pub fn save(settings: &Settings) {
    let path = path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(contents) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(path, contents);
    }
}
