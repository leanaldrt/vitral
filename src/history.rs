// Playback history stored as JSON Lines.
// SPDX-License-Identifier: GPL-3.0-or-later

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub time: i64,
    pub filename: String,
    pub title: String,
    #[serde(default)]
    pub duration: Option<f64>,
}

pub fn path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("vitral").join("history.jsonl")
}

pub fn append(entry: &HistoryEntry) {
    let path = path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(line) = serde_json::to_string(entry) else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{line}");
    }
}

pub fn list() -> Vec<HistoryEntry> {
    let Ok(contents) = std::fs::read_to_string(path()) else {
        return Vec::new();
    };
    let mut entries: Vec<HistoryEntry> = contents
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    entries.sort_by(|left, right| right.time.cmp(&left.time));
    entries
}

pub fn remove(time: i64, filename: &str) {
    let entries: Vec<HistoryEntry> = list()
        .into_iter()
        .filter(|entry| !(entry.time == time && entry.filename == filename))
        .collect();
    let _ = rewrite(&entries);
}

pub fn clear() {
    let _ = rewrite(&[]);
}

fn rewrite(entries: &[HistoryEntry]) -> std::io::Result<()> {
    let path = path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut contents = String::new();
    for entry in entries.iter().rev() {
        if let Ok(line) = serde_json::to_string(entry) {
            contents.push_str(&line);
            contents.push('\n');
        }
    }
    std::fs::write(path, contents)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_and_parses_an_entry() {
        let entry = HistoryEntry {
            time: 1_700_000_000,
            filename: "/tmp/movie.mkv".into(),
            title: "movie".into(),
            duration: Some(120.5),
        };
        let line = serde_json::to_string(&entry).unwrap();
        let parsed: HistoryEntry = serde_json::from_str(&line).unwrap();
        assert_eq!(parsed.time, entry.time);
        assert_eq!(parsed.filename, entry.filename);
        assert_eq!(parsed.duration, Some(120.5));
    }
}
