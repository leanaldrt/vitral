// Where each long file was left, so it can continue from there.
// SPDX-License-Identifier: GPL-3.0-or-later

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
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
/// The new entry of each path, or `None` for one to remove.
type Changes = HashMap<String, Option<Entry>>;

/// What the file on disk does not say yet.
#[derive(Default)]
struct Pending {
    changes: Mutex<Changes>,
    /// Held while a save reads and writes the file.
    writing: Mutex<()>,
}

/// A thread that panicked leaves nothing half done here.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Positions {
    file: PathBuf,
    entries: Entries,
    /// Paths that changed since they were last handed over to `pending`.
    changed: HashSet<String>,
    /// Shared by all the saves, so each one writes the newest state, whatever
    /// the order in which they run.
    pending: Arc<Pending>,
    /// The file noted last, once it went past `MIN_POSITION`.
    playing: Option<String>,
    saved: Instant,
}

impl Positions {
    fn open(file: PathBuf) -> Self {
        Self {
            entries: read(&file).unwrap_or_default(),
            file,
            changed: HashSet::new(),
            pending: Arc::default(),
            playing: None,
            saved: Instant::now(),
        }
    }

    fn start_of(&self, path: &str) -> Option<f64> {
        self.entries.get(path).map(|entry| entry.position)
    }

    /// Like `start_of`, when a file opens. Even the one that played last starts
    /// over: the beginning that it reports now is not a choice of the user.
    fn opened(&mut self, path: &str) -> Option<f64> {
        self.playing = None;
        self.start_of(path)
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

    /// Saves the changes, if there are any, over what is on disk, because
    /// another Vitral window may have written there in the meantime.
    fn take_changes(&mut self) -> Option<impl FnOnce() + Send + 'static> {
        self.saved = Instant::now();
        let mut changes = lock(&self.pending.changes);
        for path in self.changed.drain() {
            let entry = self.entries.get(&path).cloned();
            changes.insert(path, entry);
        }
        if changes.is_empty() {
            return None;
        }
        drop(changes);
        let file = self.file.clone();
        let pending = self.pending.clone();
        Some(move || write(&file, &pending))
    }
}

/// A missing file has no entries. Any other failure is reported, so that nobody
/// takes the file for an empty one and writes over it.
fn read(file: &Path) -> std::io::Result<Entries> {
    match std::fs::read_to_string(file) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Entries::new()),
        contents => serde_json::from_str(&contents?)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err)),
    }
}

fn write(file: &Path, pending: &Pending) {
    let _guard = lock(&pending.writing);
    let changes = std::mem::take(&mut *lock(&pending.changes));
    if changes.is_empty() {
        return;
    }
    if let Err(err) = merge(file, &changes) {
        eprintln!("Vitral: cannot save the playback positions: {err}");
        // For the next save, unless something newer came in the meantime.
        let mut newer = lock(&pending.changes);
        for (path, entry) in changes {
            newer.entry(path).or_insert(entry);
        }
    }
}

fn merge(file: &Path, changes: &Changes) -> std::io::Result<()> {
    let mut entries = match read(file) {
        // Damaged for good, so it would stop every save. Kept, not replaced.
        Err(err) if err.kind() == std::io::ErrorKind::InvalidData => {
            std::fs::rename(file, file.with_extension("damaged.json"))?;
            Entries::new()
        }
        entries => entries?,
    };
    for (path, entry) in changes {
        match entry {
            Some(entry) => entries.insert(path.clone(), entry.clone()),
            None => entries.remove(path),
        };
    }
    if entries.len() > LIMIT {
        let mut newest: Vec<(String, Entry)> = entries.into_iter().collect();
        newest.sort_by_key(|(_, entry)| std::cmp::Reverse(entry.time));
        newest.truncate(LIMIT);
        entries = newest.into_iter().collect();
    }
    replace(file, &entries)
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

/// Call it whenever a file opens. Tells where it was left, if it should
/// continue from there.
pub fn opened(path: &str) -> Option<f64> {
    POSITIONS.with_borrow_mut(|positions| positions.opened(path))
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

/// Every file that has something left to play.
pub fn all() -> Vec<(String, Entry)> {
    POSITIONS.with_borrow(|positions| {
        let entries = positions.entries.iter();
        entries.map(|(path, entry)| (path.clone(), entry.clone())).collect()
    })
}

pub fn forget(path: &str) {
    POSITIONS.with_borrow_mut(|positions| positions.forget(path));
    flush();
}

pub fn clear() {
    POSITIONS.with_borrow_mut(|positions| {
        // Also those that another window wrote.
        let known = read(&positions.file).unwrap_or_default().into_keys();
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
        assert!(read(&again.file).unwrap().is_empty());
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
        let saved = read(&first.file).unwrap();
        assert_eq!(saved["a.mkv"].position, 600.0);
        assert_eq!(saved["b.mkv"].position, 700.0);
        let _ = std::fs::remove_file(&first.file);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_replaced() {
        let mut positions = empty("unreadable");
        // Reading a folder fails with something else than "not found".
        std::fs::create_dir(&positions.file).unwrap();
        assert!(read(&positions.file).is_err());
        positions.note("a.mkv", 600.0, EPISODE, 1);
        positions.take_changes().unwrap()();
        // The change waits for the next save instead of being lost.
        std::fs::remove_dir(&positions.file).unwrap();
        positions.take_changes().unwrap()();
        assert_eq!(read(&positions.file).unwrap()["a.mkv"].position, 600.0);
        let _ = std::fs::remove_file(&positions.file);
    }

    #[test]
    fn a_damaged_file_is_kept_aside() {
        let mut positions = empty("damaged");
        let aside = positions.file.with_extension("damaged.json");
        std::fs::write(&positions.file, "{\"a.mkv\":").unwrap();
        positions.note("b.mkv", 600.0, EPISODE, 1);
        positions.take_changes().unwrap()();
        assert_eq!(read(&positions.file).unwrap().len(), 1);
        assert_eq!(std::fs::read_to_string(&aside).unwrap(), "{\"a.mkv\":");
        let _ = std::fs::remove_file(&positions.file);
        let _ = std::fs::remove_file(&aside);
    }

    #[test]
    fn a_late_save_does_not_bring_back_a_forgotten_position() {
        let mut positions = empty("late");
        positions.note("a.mkv", 600.0, EPISODE, 1);
        let late = positions.take_changes().unwrap();
        positions.forget("a.mkv");
        positions.take_changes().unwrap()();
        late();
        assert!(read(&positions.file).unwrap().is_empty());
        let _ = std::fs::remove_file(&positions.file);
    }

    #[test]
    fn opening_the_same_file_again_keeps_its_position() {
        let mut positions = empty("again");
        positions.note("a.mkv", 600.0, EPISODE, 1);
        assert_eq!(positions.opened("a.mkv"), Some(600.0));
        positions.note("a.mkv", 0.0, EPISODE, 2);
        assert_eq!(positions.start_of("a.mkv"), Some(600.0));
    }
}
