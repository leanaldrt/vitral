// Series found among the files of the user, by the names of their episodes, and which
// episodes were seen. Nothing is asked to the internet.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::media::{self, MediaKind};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Folders below the one of the user that are looked into.
const DEPTH: usize = 4;
/// Files looked at in each folder of the user, in case it is a whole disk.
const MAX_FILES: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Episode {
    pub path: String,
    pub season: u32,
    pub number: u32,
    /// What the name says after the number, often nothing.
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Series {
    pub name: String,
    pub episodes: Vec<Episode>,
}

impl Episode {
    /// As in "T1 E3", with `season` for its first letter.
    pub fn label(&self) -> String {
        crate::i18n::tr("S{} E{}")
            .replacen("{}", &self.season.to_string(), 1)
            .replacen("{}", &self.number.to_string(), 1)
    }
}

impl Series {
    /// The episode to go on with: the one left halfway, or the first one not seen after
    /// the last one seen. `None` once there is nothing left.
    pub fn next(&self, seen: &HashSet<String>, halfway: &HashMap<String, i64>) -> Option<usize> {
        let started = (0..self.episodes.len())
            .filter_map(|index| Some((*halfway.get(&self.episodes[index].path)?, index)))
            .max();
        if let Some((_, index)) = started {
            return Some(index);
        }
        let is_seen = |index: &usize| seen.contains(&self.episodes[*index].path);
        let after = (0..self.episodes.len()).rev().find(is_seen).map_or(0, |last| last + 1);
        (after..self.episodes.len()).chain(0..after).find(|index| !is_seen(index))
    }

    pub fn seen(&self, seen: &HashSet<String>) -> usize {
        self.episodes.iter().filter(|episode| seen.contains(&episode.path)).count()
    }

    pub fn seasons(&self) -> BTreeSet<u32> {
        self.episodes.iter().map(|episode| episode.season).collect()
    }
}

/// Number of characters that are digits at the start of `text`, and their value.
fn number(text: &[char]) -> Option<(u32, usize)> {
    let length = text.iter().take_while(|c| c.is_ascii_digit()).count();
    if !(1..=4).contains(&length) {
        return None;
    }
    let value: String = text[..length].iter().collect();
    Some((value.parse().ok()?, length))
}

/// The length of the first of `words` that `text` starts with, spaces after it included.
fn word(text: &[char], words: &[&str]) -> Option<usize> {
    let length = words.iter().find_map(|word| {
        let same = text.len() >= word.chars().count()
            && word.chars().zip(text).all(|(a, b)| a == *b);
        same.then(|| word.chars().count())
    })?;
    Some(length + text[length..].iter().take_while(|c| matches!(c, ' ' | '-')).count())
}

const SEASON: [&str; 6] = ["season", "temporada", "saison", "temp", "s", "t"];
const EPISODE: [&str; 9] =
    ["episode", "episodio", "capitulo", "capítulo", "cap", "ep", "e", "c", "x"];

/// Where an episode number is written: from, to, season and number.
type Mark = (usize, usize, Option<u32>, u32);

/// `text` is in lower case, with spaces for the dots and the underscores.
fn mark(text: &[char]) -> Option<Mark> {
    let starts = |at: usize| at == 0 || !text[at - 1].is_alphanumeric();
    let ends = |at: usize| text.get(at).is_none_or(|c| !c.is_alphanumeric());
    // "S01E02", "T1 C2", "Season 1 - Episode 2" and "1x02".
    for from in (0..text.len()).filter(|at| starts(*at)) {
        let named = word(&text[from..], &SEASON);
        let at = from + named.unwrap_or(0);
        let Some((season, digits)) = number(&text[at..]) else { continue };
        let mut at = at + digits;
        if named.is_some() {
            at += text[at..].iter().take_while(|c| matches!(c, ' ' | '-' | ',')).count();
        }
        let words: &[&str] = if named.is_some() { &EPISODE } else { &["x"] };
        let Some(length) = word(&text[at..], words) else { continue };
        at += length;
        let Some((episode, digits)) = number(&text[at..]) else { continue };
        at += digits;
        // "S01E01E02" and "S01E01-E02" hold two episodes, and go by the first.
        let end = ends(at) || word(&text[at..], &["e"]).is_some();
        // 1920x1080 is not an episode.
        if end && season < 100 && (named.is_some() || digits <= 3) {
            return Some((from, at, Some(season), episode));
        }
    }
    // "Episode 2", and "Cap 102", which is the second one of the first season.
    for from in (0..text.len()).filter(|at| starts(*at)) {
        let Some(length) = word(&text[from..], &EPISODE[..6]) else { continue };
        let Some((episode, digits)) = number(&text[from + length..]) else { continue };
        let at = from + length + digits;
        if !ends(at) {
            continue;
        }
        let joined = digits >= 3 && text[from..].starts_with(&['c', 'a', 'p', ' ']);
        return Some(if joined {
            (from, at, Some(episode / 100), episode % 100)
        } else {
            (from, at, None, episode)
        });
    }
    // "Name - 02", as in anime. Between dashes, or before a bracket or the end.
    for from in (1..text.len()).filter(|at| text[at - 1] == ' ') {
        let before = text[..from].iter().collect::<String>();
        let Some((episode, digits)) = number(&text[from..]) else { continue };
        let at = from + digits;
        let rest = text[at..].iter().collect::<String>();
        let rest = rest.trim_start();
        if before.trim_end().ends_with('-')
            && before.trim().len() > 1
            && digits <= 3
            && ends(at)
            && (rest.is_empty() || rest.starts_with(['[', '(', '-']))
        {
            return Some((from, at, None, episode));
        }
    }
    None
}

/// The number in the name of a folder such as "Season 2" or "S02".
fn season_folder(name: &str) -> Option<u32> {
    let name: Vec<char> = spaced(name).to_lowercase().chars().collect();
    let length = word(&name, &SEASON)?;
    let (season, digits) = number(&name[length..])?;
    // Something else may follow, as in "Season 2 (2019)", but not letters.
    let free = name.get(length + digits).is_none_or(|c| !c.is_alphanumeric());
    (free && season < 100).then_some(season)
}

fn spaced(text: &str) -> String {
    let text = if text.contains(' ') { text.to_string() } else { text.replace('.', " ") };
    text.replace('_', " ")
}

/// Without the brackets at the start, where groups sign, nor loose dashes.
fn clean(text: &str) -> String {
    let mut text = text.trim();
    while let Some(rest) = text.strip_prefix('[').and_then(|text| text.split_once(']')) {
        text = rest.1.trim();
    }
    let text = text.trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '(' | '[' | '.' | ','));
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What follows the number is a title only until the words about the copy.
fn title(rest: &str) -> String {
    const COPY: [&str; 18] = [
        "1080p", "720p", "2160p", "480p", "4k", "web", "webrip", "web-dl", "hdtv", "bluray",
        "bdrip", "brrip", "dvdrip", "x264", "x265", "h264", "hevc", "dual",
    ];
    let words = rest.split_whitespace().take_while(|word| {
        let word = word.to_lowercase();
        !word.starts_with(['[', '(']) && !COPY.contains(&word.as_str())
    });
    clean(&words.collect::<Vec<_>>().join(" "))
}

/// The series and the episode that a file holds, going by its name and its folders.
pub fn parse(path: &str) -> Option<(String, Episode)> {
    let file = Path::new(path);
    let folder = |file: &Path| Some(file.parent()?.file_name()?.to_string_lossy().into_owned());
    let stem = spaced(&file.file_stem()?.to_string_lossy());
    let characters: Vec<char> = stem.chars().collect();
    // Some letters become two in lower case, which would move the marks.
    let lower: Vec<char> =
        characters.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    let parent = folder(file);
    let season_here = parent.as_deref().and_then(season_folder);
    let found = mark(&lower).or_else(|| {
        // "01 - Pilot" inside "Season 1".
        season_here?;
        let (episode, digits) = number(&lower)?;
        let free = lower.get(digits).is_none_or(|c| !c.is_alphanumeric());
        (digits <= 3 && free).then_some((0, digits, None, episode))
    });
    let (from, to, season, number) = found?;
    let mut name = clean(&characters[..from].iter().collect::<String>());
    if name.is_empty() {
        name = match season_here {
            Some(_) => clean(&spaced(&folder(file.parent()?)?)),
            None => clean(&spaced(&parent?)),
        };
    }
    if name.is_empty() {
        return None;
    }
    let title = title(&characters[to..].iter().collect::<String>());
    let season = season.or(season_here).unwrap_or(1);
    Some((name, Episode { path: path.into(), season, number, title }))
}

/// The folder that holds the whole series of a file: above the one of its season.
pub fn folder_of(path: &str) -> Option<PathBuf> {
    let parent = Path::new(path).parent()?;
    let season = parent.file_name().is_some_and(|name| season_folder(&name.to_string_lossy()).is_some());
    let folder = if season { parent.parent()? } else { parent };
    Some(folder.to_path_buf())
}

fn walk(folder: &Path, depth: usize, left: &mut usize, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        if *left == 0 {
            return;
        }
        *left -= 1;
        let (Ok(kind), path) = (entry.file_type(), entry.path()) else { continue };
        if kind.is_dir() {
            let hidden = entry.file_name().to_string_lossy().starts_with(['.', '$']);
            if depth > 0 && !hidden {
                walk(&path, depth - 1, left, found);
            }
        } else if media::classify_path(&path) == MediaKind::Video {
            found.push(path.to_string_lossy().into_owned());
        }
    }
}

/// The series in `folders`, and those of the `played` files with what is around them.
/// Reads the disks, so not for the thread of the interface.
pub fn find(folders: &[String], played: &[String]) -> Vec<Series> {
    let mut files = Vec::new();
    for folder in folders {
        walk(Path::new(folder), DEPTH, &mut MAX_FILES.clone(), &mut files);
    }
    let around: BTreeSet<PathBuf> = played
        .iter()
        .filter(|path| !path.contains("://") && parse(path).is_some())
        .filter_map(|path| folder_of(path))
        .filter(|folder| !folders.iter().any(|known| folder.starts_with(known)))
        .collect();
    let played: HashSet<String> = played.iter().filter_map(|path| Some(key(&parse(path)?.0))).collect();
    let mut nearby = Vec::new();
    for folder in around {
        walk(&folder, 1, &mut MAX_FILES.clone(), &mut nearby);
    }
    // Other series of the same folder were never asked for.
    nearby.retain(|path| parse(path).is_some_and(|(name, _)| played.contains(&key(&name))));
    files.extend(nearby);
    group(files)
}

/// Two ways of writing the same name.
fn key(name: &str) -> String {
    name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn group(files: Vec<String>) -> Vec<Series> {
    let mut series: BTreeMap<String, Series> = BTreeMap::new();
    let files: BTreeSet<String> = files.into_iter().collect();
    for (name, episode) in files.iter().filter_map(|path| parse(path)) {
        series
            .entry(key(&name))
            .or_insert_with(|| Series { name, episodes: Vec::new() })
            .episodes
            .push(episode);
    }
    let mut series: Vec<Series> = series.into_values().collect();
    for series in &mut series {
        // Two copies of an episode stay, one after the other.
        series.episodes.sort_by(|a, b| (a.season, a.number, &a.path).cmp(&(b.season, b.number, &b.path)));
    }
    series
}

/// What `seen.json` holds.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Seen {
    /// With the time, in seconds since 1970.
    files: BTreeMap<String, i64>,
}

fn seen_file() -> PathBuf {
    crate::platform::config_dir().join("seen.json")
}

fn read_seen(file: &Path) -> std::io::Result<Seen> {
    match std::fs::read_to_string(file) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Seen::default()),
        contents => Ok(serde_json::from_str(&contents?)?),
    }
}

/// Reads the file again before each change, as another window may have written there.
fn change_seen(file: &Path, paths: &[String], seen: bool, time: i64) -> std::io::Result<Seen> {
    let mut all = match read_seen(file) {
        Err(err) if err.kind() == std::io::ErrorKind::InvalidData
            || err.kind() == std::io::ErrorKind::UnexpectedEof =>
        {
            std::fs::rename(file, file.with_extension("damaged.json"))?;
            Seen::default()
        }
        all => all?,
    };
    for path in paths {
        if seen {
            all.files.entry(path.clone()).or_insert(time);
        } else {
            all.files.remove(path);
        }
    }
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let partial = file.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&partial, serde_json::to_string(&all)?)?;
    std::fs::rename(&partial, file)?;
    Ok(all)
}

thread_local! {
    /// The file noted last, which reports its end many times.
    static NOTED: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Every file seen to the end, with the time.
pub fn seen() -> HashMap<String, i64> {
    read_seen(&seen_file()).unwrap_or_default().files.into_iter().collect()
}

pub fn mark_seen(paths: &[String], seen: bool) {
    NOTED.take();
    if let Err(err) = change_seen(&seen_file(), paths, seen, glib::real_time() / 1_000_000) {
        eprintln!("Vitral: cannot save the episodes seen: {err}");
    }
}

/// Call it when a file plays its last part.
pub fn note_end(path: &str) {
    let new = NOTED.with_borrow(|noted| noted.as_deref() != Some(path));
    if new && media::classify_path(Path::new(path)) == MediaKind::Video {
        NOTED.set(Some(path.into()));
        // A slow disk must not hold the picture.
        let (path, time) = (path.to_string(), glib::real_time() / 1_000_000);
        std::thread::spawn(move || {
            if let Err(err) = change_seen(&seen_file(), &[path], true, time) {
                eprintln!("Vitral: cannot save the episodes seen: {err}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(path: &str) -> Option<(String, u32, u32, String)> {
        let (name, episode) = parse(path)?;
        Some((name, episode.season, episode.number, episode.title))
    }

    #[test]
    fn names_of_episodes_are_understood() {
        for (path, name, season, number, title) in [
            ("v/The.Wire.S02E05.Undertow.1080p.BluRay.x264.mkv", "The Wire", 2, 5, "Undertow"),
            ("v/the wire s2e6.mkv", "the wire", 2, 6, ""),
            ("v/Dark - 1x03 - Gestern und Heute.mp4", "Dark", 1, 3, "Gestern und Heute"),
            ("v/El Marginal T3 E04.mkv", "El Marginal", 3, 4, ""),
            ("v/Los Simuladores - Temporada 1 Capítulo 7.avi", "Los Simuladores", 1, 7, ""),
            ("v/Gambito.Cap.103.HDTV.mkv", "Gambito", 1, 3, ""),
            ("v/[Group] Frieren - 12 [1080p].mkv", "Frieren", 1, 12, ""),
            ("Okupas/Temporada 1/04 - El beso.mkv", "Okupas", 1, 4, "El beso"),
            ("Okupas/Episodio 4.mkv", "Okupas", 1, 4, ""),
            ("The Office/Season 02/S02E03.mkv", "The Office", 2, 3, ""),
            ("v/Friends S01E01E02.mkv", "Friends", 1, 1, "E02"),
            ("v/One_Piece_Episode_1015.mkv", "One Piece", 1, 1015, ""),
        ] {
            assert_eq!(read(path), Some((name.into(), season, number, title.into())), "{path}");
        }
    }

    #[test]
    fn films_and_songs_are_not_episodes() {
        for path in [
            "v/Blade Runner 2049 (2017).mkv",
            "v/Apollo 13.mkv",
            "v/video 1920x1080.mp4",
            "v/Se7en.1995.1080p.mkv",
            "v/2001 A Space Odyssey.mkv",
            "v/IMG_2041.mov",
            "v/12 Angry Men.mkv",
            "v/Mission Impossible - Fallout (2018).mkv",
            "v/Toy Story 3.mkv",
        ] {
            assert_eq!(read(path), None, "{path}");
        }
    }

    fn files(paths: &[&str]) -> Vec<Series> {
        group(paths.iter().map(|path| path.to_string()).collect())
    }

    #[test]
    fn episodes_go_by_series_and_in_order() {
        let series = files(&[
            "a/The.Wire.S02E01.mkv",
            "b/the wire S01E10.mkv",
            "b/The Wire S01E02.mkv",
            "a/Dark 1x01.mkv",
            "a/film.mkv",
        ]);
        assert_eq!(series.len(), 2);
        assert_eq!(series[0].name, "Dark");
        let order: Vec<_> = series[1].episodes.iter().map(|it| (it.season, it.number)).collect();
        assert_eq!(order, [(1, 2), (1, 10), (2, 1)]);
        assert_eq!(series[1].seasons().len(), 2);
    }

    #[test]
    fn it_goes_on_after_the_last_one_seen() {
        let series = &files(&["S S01E01.mkv", "S S01E02.mkv", "S S01E03.mkv", "S S01E04.mkv"]
            .map(|name| Box::leak(format!("d/{name}").into_boxed_str()) as &str))[0];
        let seen = |numbers: &[usize]| {
            numbers.iter().map(|it| series.episodes[it - 1].path.clone()).collect::<HashSet<_>>()
        };
        let none = HashMap::new();
        assert_eq!(series.next(&seen(&[]), &none), Some(0));
        assert_eq!(series.next(&seen(&[1, 2]), &none), Some(2));
        // One that was skipped does not call back until the rest is over.
        assert_eq!(series.next(&seen(&[1, 3]), &none), Some(3));
        assert_eq!(series.next(&seen(&[1, 3, 4]), &none), Some(1));
        assert_eq!(series.next(&seen(&[1, 2, 3, 4]), &none), None);
        let halfway = HashMap::from([(series.episodes[1].path.clone(), 5)]);
        assert_eq!(series.next(&seen(&[3]), &halfway), Some(1));
    }

    #[test]
    fn folders_and_played_files_bring_their_series() {
        let dir = std::env::temp_dir().join(format!("vitral-series-{}", std::process::id()));
        let file = |path: &str| {
            let path = path.split('/').fold(dir.clone(), |path, part| path.join(part));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            path.to_string_lossy().into_owned()
        };
        file("tv/Dark/Season 1/01.mkv");
        file("tv/Dark/Season 2/01.mkv");
        let played = file("downloads/Lost S01E01.mkv");
        file("downloads/Lost S01E02.mkv");
        file("downloads/Other S01E01.mkv");
        let tv = dir.join("tv").to_string_lossy().into_owned();
        let names = |found: Vec<Series>| {
            found.iter().map(|it| (it.name.clone(), it.episodes.len())).collect::<Vec<_>>()
        };
        assert_eq!(
            names(find(&[tv], std::slice::from_ref(&played))),
            [("Dark".to_string(), 2), ("Lost".to_string(), 2)]
        );
        assert_eq!(names(find(&[], &[played, "https://x.test/A S01E01.mkv".into()])), [("Lost".to_string(), 2)]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_was_seen_is_kept_and_can_be_undone() {
        let file = std::env::temp_dir().join(format!("vitral-seen-{}.json", std::process::id()));
        let (a, b) = ("a".to_string(), "b".to_string());
        change_seen(&file, &[a.clone(), b.clone()], true, 1).unwrap();
        change_seen(&file, std::slice::from_ref(&a), true, 9).unwrap();
        change_seen(&file, &[b], false, 9).unwrap();
        assert_eq!(read_seen(&file).unwrap().files, BTreeMap::from([(a.clone(), 1)]));
        std::fs::write(&file, "{ broken").unwrap();
        change_seen(&file, &[a], true, 2).unwrap();
        assert_eq!(read_seen(&file).unwrap().files.len(), 1);
        assert!(file.with_extension("damaged.json").exists());
        let _ = std::fs::remove_file(file.with_extension("damaged.json"));
        std::fs::remove_file(file).unwrap();
    }
}
