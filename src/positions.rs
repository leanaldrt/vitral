// Where each long file was left, so it can continue from there.
// SPDX-License-Identifier: GPL-3.0-or-later

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Shorter files, songs above all, always start at the beginning.
const MIN_DURATION: f64 = 300.0;
/// Closer to the start than this there is nothing to go back to.
const MIN_POSITION: f64 = 15.0;
/// The last part of a file, credits included, counts as watched.
const END_SHARE: f64 = 0.05;
/// Most recent files kept.
const LIMIT: usize = 500;
/// Time between writes while a file plays.
const SAVE_EVERY: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub position: f64,
    pub duration: f64,
    /// When it was last played, in seconds since 1970.
    pub time: i64,
}

type Entries = HashMap<String, Entry>;

struct Positions {
    file: PathBuf,
    entries: Entries,
    /// Paths that differ from what the file on disk says.
    changed: HashSet<String>,
    /// The file noted last, once it went past `MIN_POSITION`.
    playing: Option<String>,
    saved: Instant,
}

impl Positions {
    fn open(file: PathBuf) -> Self {
        Self {
            entries: read(&file),
            file,
            changed: HashSet::new(),
            playing: None,
            saved: Instant::now(),
        }
    }

    fn start_of(&self, path: &str) -> Option<f64> {
        self.entries.get(path).map(|entry| entry.position)
    }

    fn note(&mut self, path: &str, position: f64, duration: f64, time: i64) {
        if duration < MIN_DURATION {
            return;
        }
        if position < MIN_POSITION {
            // A file that just opened still reports its beginning. Only going
            // back there after playing means that the user wants it.
            if self.playing.as_deref() == Some(path) {
                self.forget(path);
            }
            return;
        }
        if duration - position <= duration * END_SHARE {
            self.forget(path);
            return;
        }
        if self.playing.as_deref() != Some(path) {
            self.playing = Some(path.into());
        }
        let known = self.entries.get(path);
        if known.is_some_and(|entry| (entry.position - position).abs() < 0.5) {
            return;
        }
        self.entries.insert(path.into(), Entry { position, duration, time });
        self.changed.insert(path.into());
    }

    fn forget(&mut self, path: &str) {
        if self.entries.remove(path).is_some() {
            self.changed.insert(path.into());
        }
    }

    /// What to write, if anything: the changes over what is on disk, because
    /// another Vitral window may have written there in the meantime.
    fn take_changes(&mut self) -> Option<impl FnOnce() + Send + 'static> {
        self.saved = Instant::now();
        if self.changed.is_empty() {
            return None;
        }
        let changes: Vec<(String, Option<Entry>)> = self
            .changed
            .drain()
            .map(|path| {
                let entry = self.entries.get(&path).cloned();
                (path, entry)
            })
            .collect();
        let file = self.file.clone();
        Some(move || write(&file, changes))
    }
}

fn read(file: &Path) -> Entries {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|contents| serde_json::from_str(&contents).ok())
        .unwrap_or_default()
}

fn write(file: &Path, changes: Vec<(String, Option<Entry>)>) {
    static WRITING: Mutex<()> = Mutex::new(());
    let _guard = WRITING.lock().unwrap_or_else(|err| err.into_inner());
    let mut entries = read(file);
    for (path, entry) in changes {
        match entry {
            Some(entry) => entries.insert(path, entry),
            None => entries.remove(&path),
        };
    }
    if entries.len() > LIMIT {
        let mut newest: Vec<(String, Entry)> = entries.into_iter().collect();
        newest.sort_by_key(|(_, entry)| std::cmp::Reverse(entry.time));
        newest.truncate(LIMIT);
        entries = newest.into_iter().collect();
    }
    if let Err(err) = replace(file, &entries) {
        eprintln!("Vitral: cannot save the playback positions: {err}");
    }
}

/// Writes a whole new file first, so a crash never leaves half of one.
fn replace(file: &Path, entries: &Entries) -> std::io::Result<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp = file.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temp, serde_json::to_string(entries)?)?;
    std::fs::rename(&temp, file)
}

thread_local! {
    static POSITIONS: RefCell<Positions> =
        RefCell::new(Positions::open(crate::platform::config_dir().join("positions.json")));
}

/// Where `path` was left, if it should continue from there.
pub fn start_of(path: &str) -> Option<f64> {
    POSITIONS.with_borrow(|positions| positions.start_of(path))
}

/// Records where `path` is. The file on disk follows every few seconds, from
/// another thread: a slow disk must not hold the picture.
pub fn note(path: &str, position: f64, duration: f64) {
    let time = glib::real_time() / 1_000_000;
    POSITIONS.with_borrow_mut(|positions| {
        positions.note(path, position, duration, time);
        if positions.saved.elapsed() >= SAVE_EVERY {
            if let Some(save) = positions.take_changes() {
                std::thread::spawn(save);
            }
        }
    });
}

pub fn forget(path: &str) {
    POSITIONS.with_borrow_mut(|positions| positions.forget(path));
    flush();
}

pub fn clear() {
    POSITIONS.with_borrow_mut(|positions| {
        // Also those that another window wrote.
        let known = read(&positions.file).into_keys();
        let paths: Vec<String> = known.chain(positions.entries.keys().cloned()).collect();
        positions.entries.clear();
        positions.changed.extend(paths);
    });
    flush();
}

/// Writes what is pending before returning.
pub fn flush() {
    if let Some(save) = POSITIONS.with_borrow_mut(Positions::take_changes) {
        save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPISODE: f64 = 1440.0;

    fn empty(name: &str) -> Positions {
        let name = format!("vitral-positions-{name}-{}.json", std::process::id());
        let file = std::env::temp_dir().join(name);
        let _ = std::fs::remove_file(&file);
        Positions::open(file)
    }

    #[test]
    fn a_long_file_continues_where_it_was_left() {
        let mut positions = empty("left");
        positions.note("a.mkv", 600.0, EPISODE, 1);
        positions.take_changes().unwrap()();
        let mut again = Positions::open(positions.file.clone());
        assert_eq!(again.start_of("a.mkv"), Some(600.0));

        // Opening it reports the beginning for a moment: that changes nothing.
        again.note("a.mkv", 0.0, EPISODE, 2);
        assert_eq!(again.start_of("a.mkv"), Some(600.0));
        // Playing on and then going back to the beginning does.
        again.note("a.mkv", 610.0, EPISODE, 3);
        again.note("a.mkv", 2.0, EPISODE, 4);
        assert_eq!(again.start_of("a.mkv"), None);
        again.take_changes().unwrap()();
        assert!(read(&again.file).is_empty());
        let _ = std::fs::remove_file(&again.file);
    }

    #[test]
    fn songs_and_finished_files_start_at_the_beginning() {
        let mut positions = empty("finished");
        positions.note("song.mp3", 100.0, 200.0, 1);
        assert_eq!(positions.start_of("song.mp3"), None);
        positions.note("a.mkv", 600.0, EPISODE, 1);
        positions.note("a.mkv", EPISODE - 70.0, EPISODE, 2);
        assert_eq!(positions.start_of("a.mkv"), None);
    }

    #[test]
    fn two_windows_keep_each_others_positions() {
        let mut first = empty("windows");
        let mut second = Positions::open(first.file.clone());
        first.note("a.mkv", 600.0, EPISODE, 1);
        second.note("b.mkv", 700.0, EPISODE, 1);
        first.take_changes().unwrap()();
        second.take_changes().unwrap()();
        assert!(second.take_changes().is_none());
        let saved = read(&first.file);
        assert_eq!(saved["a.mkv"].position, 600.0);
        assert_eq!(saved["b.mkv"].position, 700.0);
        let _ = std::fs::remove_file(&first.file);
    }
}
