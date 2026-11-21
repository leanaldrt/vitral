// Session persistence: playlist paths plus the current index.
// SPDX-License-Identifier: GPL-3.0-or-later

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub items: Vec<String>,
    pub current: usize,
}

pub fn path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("vitral").join("session.json")
}

pub fn save(items: &[String], current: usize) {
    let path = path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let session = Session {
        items: items.to_vec(),
        current,
    };
    if let Ok(contents) = serde_json::to_string_pretty(&session) {
        let _ = std::fs::write(path, contents);
    }
}

pub fn load() -> Option<Session> {
    let contents = std::fs::read_to_string(path()).ok()?;
    serde_json::from_str(&contents).ok()
}
