// Media classification, folder scanning and playlist navigation.
// SPDX-License-Identifier: GPL-3.0-or-later

use gio::prelude::FileExt;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum MediaKind {
    Video,
    Audio,
    Image,
    Other,
}

impl MediaKind {
    pub fn is_media(self) -> bool {
        !matches!(self, MediaKind::Other)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaItem {
    pub path: String,
    pub kind: MediaKind,
    pub title: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Off,
    Playlist,
    File,
}

impl Repeat {
    pub fn as_str(self) -> &'static str {
        match self {
            Repeat::Off => "off",
            Repeat::Playlist => "playlist",
            Repeat::File => "file",
        }
    }

    pub fn from_str(value: &str) -> Self {
        match value {
            "playlist" => Repeat::Playlist,
            "file" => Repeat::File,
            _ => Repeat::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeFilter {
    pub video: bool,
    pub audio: bool,
    pub image: bool,
}

impl Default for TypeFilter {
    fn default() -> Self {
        Self {
            video: true,
            audio: true,
            image: true,
        }
    }
}

impl TypeFilter {
    /// Default filter when opening a single item: only its own kind.
    pub fn only(kind: MediaKind) -> Self {
        Self {
            video: kind == MediaKind::Video,
            audio: kind == MediaKind::Audio,
            image: kind == MediaKind::Image,
        }
    }

    pub fn accepts(&self, kind: MediaKind) -> bool {
        match kind {
            MediaKind::Video => self.video,
            MediaKind::Audio => self.audio,
            MediaKind::Image => self.image,
            MediaKind::Other => false,
        }
    }
}

/// A random order that stays put while files come and go, so the previous button
/// goes back to what played.
pub struct Shuffle {
    seed: RandomState,
    /// What played when the order was made; everything else comes after it.
    first: Option<String>,
    order: RefCell<Option<(u64, TypeFilter, Vec<usize>)>>,
}

pub struct PlaylistState {
    pub folder: Option<PathBuf>,
    pub items: Vec<MediaItem>,
    pub filter: TypeFilter,
    pub current: Option<usize>,
    pub eof_handled: bool,
    pub repeat: Repeat,
    pub shuffle: Option<Shuffle>,
    /// Changes whenever `items` does, so a view can tell when to update.
    pub revision: u64,
}

impl Default for PlaylistState {
    fn default() -> Self {
        Self {
            folder: None,
            items: Vec::new(),
            filter: TypeFilter::default(),
            current: None,
            eof_handled: false,
            repeat: Repeat::Off,
            shuffle: None,
            revision: 0,
        }
    }
}

impl PlaylistState {
    pub fn replace_items(
        &mut self,
        folder: Option<PathBuf>,
        items: Vec<MediaItem>,
        current: Option<usize>,
    ) {
        self.folder = folder;
        self.items = items;
        self.current = current;
        self.eof_handled = false;
        self.revision += 1;
        self.set_shuffle(self.shuffle.is_some());
    }

    /// Turning it on makes a new order that starts with what plays now.
    pub fn set_shuffle(&mut self, on: bool) {
        self.shuffle = on.then(|| Shuffle {
            seed: RandomState::new(),
            first: self.current.and_then(|index| Some(self.items.get(index)?.path.clone())),
            order: RefCell::default(),
        });
    }

    /// The visible items in the order they play.
    fn order(&self) -> Vec<usize> {
        let Some(shuffle) = &self.shuffle else {
            return self.visible();
        };
        let mut known = shuffle.order.borrow_mut();
        if let Some((revision, filter, order)) = &*known {
            if (*revision, *filter) == (self.revision, self.filter) {
                return order.clone();
            }
        }
        let mut order = self.visible();
        order.sort_by_cached_key(|index| {
            let path = &self.items[*index].path;
            (shuffle.first.as_ref() != Some(path), shuffle.seed.hash_one(path))
        });
        *known = Some((self.revision, self.filter, order.clone()));
        order
    }

    /// Moves an item to another place in the list.
    pub fn move_item(&mut self, from: usize, to: usize) {
        if from == to || from.max(to) >= self.items.len() {
            return;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.revision += 1;
        self.current = self.current.map(|current| match current {
            current if current == from => to,
            current if from < current && current <= to => current - 1,
            current if to <= current && current < from => current + 1,
            current => current,
        });
    }

    /// Indices into `items` that pass the current type filter.
    pub fn visible(&self) -> Vec<usize> {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| self.filter.accepts(item.kind))
            .map(|(index, _)| index)
            .collect()
    }

    pub fn index_of(&self, path: &str) -> Option<usize> {
        self.items.iter().position(|item| item.path == path)
    }

    /// Next visible index in `direction` (+1/-1), clamped at the ends.
    pub fn step(&self, direction: i32) -> Option<usize> {
        let mut visible = self.order();
        if visible.is_empty() {
            return None;
        }
        let current = self.current?;
        let position = visible.iter().position(|index| *index == current);
        let next = match position {
            Some(position) => {
                let candidate = position as i32 + direction.signum();
                if candidate < 0 || candidate >= visible.len() as i32 {
                    return None;
                }
                Some(visible[candidate as usize])
            }
            None => {
                // Hidden by the filter, so its neighbours in the list serve.
                visible.sort_unstable();
                if direction > 0 {
                    visible.iter().copied().find(|index| *index > current)
                } else {
                    visible.iter().rev().copied().find(|index| *index < current)
                }
            }
        };
        next
    }

    /// Where the next and previous buttons go: like `step`, but going around at
    /// the ends. `None` when there is nothing else to play.
    pub fn step_around(&self, direction: i32) -> Option<usize> {
        self.step(direction).or_else(|| {
            let visible = self.order();
            let end = if direction > 0 { visible.first() } else { visible.last() };
            end.copied().filter(|index| Some(*index) != self.current)
        })
    }

    /// Removes an item and keeps `current` pointing at the same media when
    /// possible. Returns true when the removed item was the current one.
    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.items.len() {
            return false;
        }
        self.items.remove(index);
        self.revision += 1;
        self.eof_handled = false;
        let was_current = self.current == Some(index);
        match self.current {
            Some(current) if current == index => {
                self.current = if self.items.is_empty() {
                    None
                } else {
                    Some(index.min(self.items.len() - 1))
                };
            }
            Some(current) if current > index => self.current = Some(current - 1),
            _ => {}
        }
        was_current
    }

    /// Index to play when the current file ends, honouring the repeat mode.
    pub fn advance_eof(&self) -> Option<usize> {
        if self.repeat == Repeat::File {
            return self.current;
        }
        match self.step(1) {
            Some(next) => Some(next),
            None if self.repeat == Repeat::Playlist => self.order().first().copied(),
            None => None,
        }
    }
}

const VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "webm", "avi", "mov", "m4v", "ts", "m2ts", "mpg", "mpeg", "ogv", "flv",
    "wmv", "3gp", "divx", "vob", "rm", "rmvb", "asf", "mxf", "mts", "f4v", "ogm", "dv",
    "h264", "hevc", "av1", "ivf",
];
const AUDIO_EXTS: &[&str] = &[
    "mp3", "flac", "opus", "ogg", "oga", "m4a", "aac", "wav", "wma", "ape", "dsf", "dff",
    "alac", "aiff", "aif", "mka", "ac3", "dts", "amr", "au", "wv", "mpc", "tta", "m4b",
    "spx",
];
const IMAGE_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "avif", "jxl", "tiff", "tif", "bmp", "gif", "svg", "svgz",
    "qoi", "exr", "dpx", "hdr", "heic", "heif", "ico", "jfif", "jp2", "j2k", "pnm", "ppm",
    "pgm", "pbm", "tga", "xpm", "xbm",
];

/// Whether the extension is that of a video or of music.
pub fn is_playable_extension(extension: &str) -> bool {
    let extension = extension.to_ascii_lowercase();
    VIDEO_EXTS.contains(&extension.as_str()) || AUDIO_EXTS.contains(&extension.as_str())
}

pub fn classify_path(path: &Path) -> MediaKind {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if VIDEO_EXTS.contains(&extension.as_str()) {
        return MediaKind::Video;
    }
    if AUDIO_EXTS.contains(&extension.as_str()) {
        return MediaKind::Audio;
    }
    if IMAGE_EXTS.contains(&extension.as_str()) {
        return MediaKind::Image;
    }
    classify_by_mime(path)
}

fn classify_by_mime(path: &Path) -> MediaKind {
    // Without an extension only the contents tell the type. Reading them for
    // every unknown file would make a big folder slow to open.
    let attribute = if path.extension().is_none() {
        "standard::content-type"
    } else {
        "standard::fast-content-type"
    };
    let file = gio::File::for_path(path);
    let Ok(info) = file.query_info(
        attribute,
        gio::FileQueryInfoFlags::NONE,
        None::<&gio::Cancellable>,
    ) else {
        return MediaKind::Other;
    };
    // Windows names content types by extension, so ask for the MIME type.
    let Some(content_type) = info
        .attribute_as_string(attribute)
        .and_then(|content_type| gio::content_type_get_mime_type(&content_type))
    else {
        return MediaKind::Other;
    };
    let content_type = content_type.as_str();
    if content_type.starts_with("video/") {
        MediaKind::Video
    } else if content_type.starts_with("audio/") {
        MediaKind::Audio
    } else if content_type.starts_with("image/") {
        MediaKind::Image
    } else {
        MediaKind::Other
    }
}

pub fn scan_folder(folder: &Path) -> Vec<MediaItem> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut items: Vec<MediaItem> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_type()
                .map(|kind| kind.is_file() || kind.is_symlink())
                .unwrap_or(false)
        })
        .filter_map(|entry| {
            let path = entry.path();
            let kind = classify_path(&path);
            if !kind.is_media() {
                return None;
            }
            let title = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_string();
            Some(MediaItem {
                path: path.to_string_lossy().into_owned(),
                kind,
                title,
            })
        })
        .collect();
    items.sort_by(|left, right| natural_cmp(&left.title, &right.title));
    items
}

/// Case-insensitive natural order: "Ep 2" sorts before "Ep 10".
pub fn natural_cmp(left: &str, right: &str) -> Ordering {
    let left = left.to_lowercase();
    let right = right.to_lowercase();
    let left = left.as_bytes();
    let right = right.as_bytes();
    let mut left_index = 0;
    let mut right_index = 0;
    while left_index < left.len() && right_index < right.len() {
        let left_byte = left[left_index];
        let right_byte = right[right_index];
        if left_byte.is_ascii_digit() && right_byte.is_ascii_digit() {
            let left_end = run_end(left, left_index);
            let right_end = run_end(right, right_index);
            let left_number = &left[left_index..left_end];
            let right_number = &right[right_index..right_end];
            let left_trimmed = trim_zeros(left_number);
            let right_trimmed = trim_zeros(right_number);
            let ordering = left_trimmed
                .len()
                .cmp(&right_trimmed.len())
                .then_with(|| left_trimmed.cmp(right_trimmed));
            if ordering != Ordering::Equal {
                return ordering;
            }
            left_index = left_end;
            right_index = right_end;
        } else {
            if left_byte != right_byte {
                return left_byte.cmp(&right_byte);
            }
            left_index += 1;
            right_index += 1;
        }
    }
    left[left_index..].cmp(&right[right_index..])
}

fn run_end(bytes: &[u8], start: usize) -> usize {
    let mut end = start;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    end
}

fn trim_zeros(number: &[u8]) -> &[u8] {
    let trimmed = number.iter().position(|byte| *byte != b'0');
    match trimmed {
        Some(position) => &number[position..],
        None => b"0",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_by_extension() {
        assert_eq!(classify_path(Path::new("movie.mkv")), MediaKind::Video);
        assert_eq!(classify_path(Path::new("song.FLAC")), MediaKind::Audio);
        assert_eq!(classify_path(Path::new("shot.avif")), MediaKind::Image);
        assert_eq!(classify_path(Path::new("notes.txt")), MediaKind::Other);
    }

    #[test]
    fn sorts_naturally() {
        assert_eq!(natural_cmp("Ep 2", "Ep 10"), Ordering::Less);
        assert_eq!(natural_cmp("Ep 10", "Ep 2"), Ordering::Greater);
        assert_eq!(natural_cmp("a", "A"), Ordering::Equal);
        assert_eq!(natural_cmp("track01", "track1"), Ordering::Equal);
    }

    #[test]
    fn opening_a_kind_selects_only_that_kind() {
        assert_eq!(
            TypeFilter::only(MediaKind::Video),
            TypeFilter {
                video: true,
                audio: false,
                image: false
            }
        );
        assert!(TypeFilter::only(MediaKind::Audio).accepts(MediaKind::Audio));
        assert!(!TypeFilter::only(MediaKind::Audio).accepts(MediaKind::Video));
        assert!(TypeFilter::only(MediaKind::Image).accepts(MediaKind::Image));
    }

    #[test]
    fn filter_and_step_skip_hidden_types() {
        let state = PlaylistState {
            folder: None,
            items: vec![
                item("a.mp4", MediaKind::Video),
                item("b.mp3", MediaKind::Audio),
                item("c.png", MediaKind::Image),
                item("d.mkv", MediaKind::Video),
            ],
            filter: TypeFilter {
                video: true,
                audio: false,
                image: false,
            },
            current: Some(0),
            eof_handled: false,
            repeat: Repeat::Off,
            shuffle: None,
            revision: 0,
        };
        assert_eq!(state.visible(), vec![0, 3]);
        assert_eq!(state.step(1), Some(3));
        assert_eq!(state.step(-1), None);
    }

    #[test]
    fn step_from_hidden_item_finds_nearest_visible() {
        let state = PlaylistState {
            folder: None,
            items: vec![
                item("a.mp4", MediaKind::Video),
                item("b.mp3", MediaKind::Audio),
                item("c.mkv", MediaKind::Video),
            ],
            filter: TypeFilter {
                video: true,
                audio: false,
                image: false,
            },
            current: Some(1),
            eof_handled: false,
            repeat: Repeat::Off,
            shuffle: None,
            revision: 0,
        };
        assert_eq!(state.step(1), Some(2));
        assert_eq!(state.step(-1), Some(0));
    }

    #[test]
    fn removing_items_keeps_the_current_media() {
        let mut state = PlaylistState {
            folder: None,
            items: vec![
                item("a.mp4", MediaKind::Video),
                item("b.mp4", MediaKind::Video),
                item("c.mp4", MediaKind::Video),
            ],
            filter: TypeFilter::default(),
            current: Some(1),
            eof_handled: false,
            repeat: Repeat::Off,
            shuffle: None,
            revision: 0,
        };
        assert!(!state.remove(0));
        assert_eq!(state.current, Some(0));
        assert_eq!(state.items[0].title, "b.mp4");
        assert!(state.remove(0));
        assert_eq!(state.current, Some(0));
        assert_eq!(state.items[0].title, "c.mp4");
        assert!(state.remove(0));
        assert_eq!(state.current, None);
        assert!(state.items.is_empty());
    }

    #[test]
    fn the_buttons_go_around_the_list() {
        let mut state = PlaylistState {
            items: vec![
                item("a.mp4", MediaKind::Video),
                item("b.png", MediaKind::Image),
                item("c.mp4", MediaKind::Video),
            ],
            filter: TypeFilter::only(MediaKind::Video),
            current: Some(2),
            ..PlaylistState::default()
        };
        assert_eq!(state.step_around(1), Some(0));
        assert_eq!(state.step_around(-1), Some(0));
        state.current = Some(0);
        assert_eq!(state.step_around(1), Some(2));
        assert_eq!(state.step_around(-1), Some(2));
        // The end of a file still stops at the end of the list.
        state.current = Some(2);
        assert_eq!(state.advance_eof(), None);
        state.items.truncate(1);
        state.current = Some(0);
        assert_eq!(state.step_around(1), None);
    }

    #[test]
    fn repeat_advances_and_wraps() {
        let mut state = PlaylistState {
            folder: None,
            items: vec![
                item("a.mp4", MediaKind::Video),
                item("b.mp4", MediaKind::Video),
            ],
            filter: TypeFilter::default(),
            current: Some(1),
            eof_handled: false,
            repeat: Repeat::Off,
            shuffle: None,
            revision: 0,
        };
        assert_eq!(state.advance_eof(), None);
        state.repeat = Repeat::Playlist;
        assert_eq!(state.advance_eof(), Some(0));
        state.repeat = Repeat::File;
        assert_eq!(state.advance_eof(), Some(1));
    }

    fn item(path: &str, kind: MediaKind) -> MediaItem {
        MediaItem {
            path: path.into(),
            kind,
            title: path.into(),
        }
    }

    fn list(count: usize) -> PlaylistState {
        let mut state = PlaylistState::default();
        let items = (0..count).map(|n| item(&format!("{n}.mkv"), MediaKind::Video)).collect();
        state.replace_items(None, items, Some(3));
        state
    }

    #[test]
    fn shuffle_plays_everything_once() {
        let mut state = list(50);
        state.set_shuffle(true);
        let mut played = vec![3];
        while let Some(next) = state.advance_eof() {
            assert_eq!({ state.current = Some(next); state.step(-1) }, played.last().copied());
            played.push(next);
            assert!(played.len() <= 50);
        }
        assert_ne!(played, (0..50).collect::<Vec<_>>());
        let mut sorted = played.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..50).collect::<Vec<_>>());

        // Another file gone does not change what comes next.
        let mut state = list(50);
        state.set_shuffle(true);
        let next = state.items[state.step(1).unwrap()].path.clone();
        let other = (0..50).find(|n| *n != 3 && state.items[*n].path != next).unwrap();
        state.remove(other);
        assert_eq!(state.items[state.step(1).unwrap()].path, next);
        state.set_shuffle(false);
        assert_eq!(state.step(1), state.current.map(|current| current + 1));
    }

    #[test]
    fn moving_an_item_keeps_the_current_one() {
        for from in 0..6 {
            for to in 0..6 {
                let mut state = list(6);
                state.move_item(from, to);
                assert_eq!(state.items[to].path, format!("{from}.mkv"));
                assert_eq!(state.items[state.current.unwrap()].path, "3.mkv", "{from} to {to}");
            }
        }
    }
}
