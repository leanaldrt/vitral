// Playlists saved as M3U files, which other players open as well.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::media::{self, MediaItem, MediaKind};
use std::path::{Path, PathBuf};

pub fn is_playlist(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("m3u8") || extension.eq_ignore_ascii_case("m3u"))
}

/// Files next to the playlist, or in folders below it, go by their relative
/// path, so moving the whole folder does not break the list.
pub fn save(file: &Path, items: &[MediaItem]) -> std::io::Result<()> {
    let folder = file.parent().unwrap_or(Path::new(""));
    let mut text = String::from("#EXTM3U\n");
    for item in items {
        let path = Path::new(&item.path)
            .strip_prefix(folder)
            .map_or_else(|_| item.path.clone(), |inside| inside.to_string_lossy().into_owned());
        // A line that starts with # is a comment.
        let path = if path.starts_with('#') { format!("./{path}") } else { path };
        text += &format!("#EXTINF:-1,{}\n{path}\n", item.title.replace(['\r', '\n'], " "));
    }
    // Never leaves half a list in place of a good one.
    let partial = file.with_extension("m3u8.partial");
    std::fs::write(&partial, text)?;
    std::fs::rename(&partial, file).inspect_err(|_| drop(std::fs::remove_file(&partial)))
}

/// What a playlist holds, and how many of its files are gone. `None` when it is
/// not a list of files but the parts of a stream, which libmpv plays by itself.
pub fn load(file: &Path) -> std::io::Result<Option<(Vec<MediaItem>, usize)>> {
    let bytes = std::fs::read(file)?;
    // Old lists use the alphabet of the computer that made them.
    let text = String::from_utf8(bytes)
        .unwrap_or_else(|err| err.into_bytes().iter().map(|byte| char::from(*byte)).collect());
    if text.contains("#EXT-X-") {
        return Ok(None);
    }
    let folder = file.parent().unwrap_or(Path::new(""));
    let (mut items, mut missing, mut title) = (Vec::new(), 0, None);
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if let Some(info) = line.strip_prefix("#EXTINF:") {
            title = info.split_once(',').map(|(_, title)| title.trim().to_string());
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match item(line, folder, title.take().filter(|title| !title.is_empty())) {
            Some(item) => items.push(item),
            None => missing += 1,
        }
    }
    Ok(Some((items, missing)))
}

fn item(entry: &str, folder: &Path, title: Option<String>) -> Option<MediaItem> {
    let local = if entry.starts_with("file:") {
        gio::prelude::FileExt::path(&gio::File::for_uri(entry))?
    } else if entry.contains("://") {
        let kind = match media::classify_path(Path::new(entry)) {
            MediaKind::Other => MediaKind::Video,
            kind => kind,
        };
        let title = title.unwrap_or_else(|| entry.to_string());
        return Some(MediaItem { path: entry.to_string(), kind, title });
    } else {
        // An absolute path replaces the folder.
        folder.join(entry).components().collect::<PathBuf>()
    };
    let kind = media::classify_path(&local);
    if !local.is_file() || !kind.is_media() {
        return None;
    }
    let title = title
        .or_else(|| Some(local.file_stem()?.to_string_lossy().into_owned()))
        .unwrap_or_default();
    Some(MediaItem { path: local.to_string_lossy().into_owned(), kind, title })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_list_opens_the_same() {
        let dir = std::env::temp_dir().join(format!("vitral-m3u-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("lists/below")).unwrap();
        let paths = [
            dir.join("lists").join("#1 canción.mp3"),
            dir.join("lists").join("below").join("b.mkv"),
            dir.join("a.mkv"),
        ];
        let mut items: Vec<MediaItem> = paths
            .iter()
            .map(|path| {
                std::fs::write(path, "").unwrap();
                crate::ui::window::media_item(&path.to_string_lossy())
            })
            .collect();
        items.push(MediaItem {
            path: "https://invalid.test/watch?v=1".into(),
            kind: MediaKind::Video,
            title: "A page".into(),
        });
        let list = dir.join("lists/Mine.m3u8");
        save(&list, &items).unwrap();
        assert_eq!(load(&list).unwrap(), Some((items.clone(), 0)));
        assert!(!dir.join("lists/Mine.m3u8.partial").exists());

        // The folder of the list moves with what it holds.
        std::fs::rename(dir.join("lists"), dir.join("moved")).unwrap();
        std::fs::remove_file(dir.join("a.mkv")).unwrap();
        let (moved, missing) = load(&dir.join("moved/Mine.m3u8")).unwrap().unwrap();
        assert_eq!(missing, 1);
        let titles: Vec<&str> = moved.iter().map(|item| item.title.as_str()).collect();
        assert_eq!(titles, ["#1 canción", "b", "A page"]);

        std::fs::write(dir.join("old.m3u"), b"\xef\xbb\xbfmoved/below/b.mkv\r\nmoved/nothing.txt\r\n").unwrap();
        let (old, missing) = load(&dir.join("old.m3u")).unwrap().unwrap();
        assert_eq!((old.len(), missing), (1, 1));
        std::fs::write(dir.join("live.m3u8"), "#EXTM3U\n#EXT-X-TARGETDURATION:6\na.ts\n").unwrap();
        assert_eq!(load(&dir.join("live.m3u8")).unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
