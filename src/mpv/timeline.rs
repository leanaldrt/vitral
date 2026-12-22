// Corrects MP4 files whose sound and picture were joined with a wrong clock.
//
// Some download tools join separate audio and video streams and write a late
// start into one track and a gap of about the same length into the other. Both
// tracks are complete, but between those two points they play seconds apart.
// The fix changes only times in the index, as the file is read: the file on
// disk stays as it is.
// SPDX-License-Identifier: GPL-3.0-or-later

use super::source::Source;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::Path;

pub const PROTOCOL: &str = "vitral-timeline";

/// Tracks this far apart are out of sync beyond doubt.
const APART: f64 = 1.0;
/// How close the lengths and the ends of both tracks have to be.
const EQUAL: f64 = 0.5;
/// A larger index does not belong to a file that this can correct.
const LARGEST_INDEX: u64 = 64 << 20;

/// Whether `path` is of a kind that `corrected` has to read.
pub fn can_correct(path: &str) -> bool {
    let extension = Path::new(path).extension().and_then(|extension| extension.to_str());
    extension.is_some_and(|extension| {
        ["mp4", "m4v", "mov"].iter().any(|known| extension.eq_ignore_ascii_case(known))
    })
}

/// The address that plays `path` in sync, or `None` when it needs no change.
pub fn corrected(path: &str) -> Option<String> {
    if !can_correct(path) {
        return None;
    }
    let (_, index) = read_index(&mut File::open(path).ok()?)?;
    correct(&index)?;
    Some(format!("{PROTOCOL}://{path}"))
}

/// The file with the right times, or as it is when it changed since the check.
pub fn open(path: &str) -> Option<Box<dyn Source>> {
    let mut file = File::open(path).ok()?;
    let fixed = read_index(&mut file).and_then(|(start, index)| Some((start, correct(&index)?)));
    let (start, index) = fixed.unwrap_or_default();
    file.rewind().ok()?;
    Some(Box::new(Patched {
        file,
        position: 0,
        start,
        index,
    }))
}

/// A file with its index replaced by one of the same size.
struct Patched {
    file: File,
    position: u64,
    start: u64,
    index: Vec<u8>,
}

impl Read for Patched {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.file.read(buffer)?;
        let end = self.position + read as u64;
        let from = self.position.max(self.start);
        let to = end.min(self.start + self.index.len() as u64);
        if from < to {
            buffer[(from - self.position) as usize..(to - self.position) as usize]
                .copy_from_slice(&self.index[(from - self.start) as usize..(to - self.start) as usize]);
        }
        self.position = end;
        Ok(read)
    }
}

impl Seek for Patched {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.position = self.file.seek(to)?;
        Ok(self.position)
    }
}

/// The content of the `moov` box and where it starts in the file.
fn read_index(file: &mut File) -> Option<(u64, Vec<u8>)> {
    let end = file.seek(SeekFrom::End(0)).ok()?;
    let mut position = 0;
    while position + 8 <= end {
        file.seek(SeekFrom::Start(position)).ok()?;
        let mut header = [0; 16];
        file.read_exact(&mut header[..8]).ok()?;
        let (size, start) = match u32_at(&header, 0)? {
            0 => (end - position, 8),
            1 => {
                file.read_exact(&mut header[8..]).ok()?;
                (u64_at(&header, 8)?, 16)
            }
            size => (u64::from(size), 8),
        };
        let next = position.checked_add(size)?;
        if size < start || next > end {
            return None;
        }
        if &header[4..8] == b"moov" {
            if size > LARGEST_INDEX {
                return None;
            }
            let mut index = vec![0; (size - start) as usize];
            file.seek(SeekFrom::Start(position + start)).ok()?;
            file.read_exact(&mut index).ok()?;
            return Some((position + start, index));
        }
        position = next;
    }
    None
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn u64_at(data: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(data.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// The boxes inside `range`: their names and where their content is.
fn boxes(data: &[u8], range: Range<usize>) -> Vec<([u8; 4], Range<usize>)> {
    let mut found = Vec::new();
    let mut at = range.start;
    while at + 8 <= range.end {
        let size = u32_at(data, at).unwrap_or(0) as usize;
        if size < 8 || size > range.end - at {
            break;
        }
        found.push((data[at + 4..at + 8].try_into().unwrap(), at + 8..at + size));
        at += size;
    }
    found
}

fn find(data: &[u8], range: Range<usize>, path: &[&[u8; 4]]) -> Option<Range<usize>> {
    path.iter().try_fold(range, |range, name| {
        boxes(data, range).into_iter().find(|(found, _)| found == *name).map(|(_, range)| range)
    })
}

/// A number whose width depends on the version of its box.
#[derive(Clone, Copy)]
struct Field {
    at: usize,
    wide: bool,
}

impl Field {
    /// `narrow` and `wide` are its distances from the start of the box in
    /// version 0 and version 1.
    fn new(data: &[u8], start: usize, narrow: usize, wide: usize) -> Option<Self> {
        let is_wide = *data.get(start)? == 1;
        Some(Self {
            at: start + if is_wide { wide } else { narrow },
            wide: is_wide,
        })
    }

    fn get(self, data: &[u8]) -> Option<u64> {
        if self.wide {
            u64_at(data, self.at)
        } else {
            u32_at(data, self.at).map(u64::from)
        }
    }

    fn set(self, data: &mut [u8], value: u64) -> Option<()> {
        if self.wide {
            data.get_mut(self.at..self.at + 8)?.copy_from_slice(&value.to_be_bytes());
        } else {
            let value = u32::try_from(value).ok()?;
            data.get_mut(self.at..self.at + 4)?.copy_from_slice(&value.to_be_bytes());
        }
        Some(())
    }
}

struct Track {
    /// Ticks per second.
    rate: f64,
    media_length: Field,
    track_length: Field,
    /// Edits that only delay the start, then the one that plays the track.
    delays: Vec<Field>,
    edit: Option<Field>,
    /// Seconds skipped at the start of the track.
    skipped: f64,
    /// Where the durations of irregular samples are.
    irregular: Vec<usize>,
    usual: u32,
    /// Length without the irregular durations.
    ticks: u64,
    /// From each of these seconds of content on, how late it plays.
    shifts: Vec<(f64, f64)>,
}

impl Track {
    fn read(data: &[u8], range: Range<usize>, movie_rate: f64) -> Option<Self> {
        let header = find(data, range.clone(), &[b"tkhd"])?.start;
        let media = find(data, range.clone(), &[b"mdia", b"mdhd"])?.start;
        let rate_at = media + if *data.get(media)? == 1 { 20 } else { 12 };
        let rate = f64::from(u32_at(data, rate_at)?);
        if rate <= 0.0 {
            return None;
        }

        let mut delays = Vec::new();
        let mut delay = 0;
        let mut edit = None;
        let mut skipped = 0.0;
        if let Some(edits) = find(data, range.clone(), &[b"edts", b"elst"]) {
            let wide = *data.get(edits.start)? == 1;
            let row = if wide { 20 } else { 12 };
            for index in 0..u32_at(data, edits.start + 4)? as usize {
                let at = edits.start.checked_add(8 + index.checked_mul(row)?)?;
                let length = Field { at, wide };
                let start = if wide {
                    u64_at(data, at + 8)? as i64
                } else {
                    i64::from(u32_at(data, at + 4)? as i32)
                };
                if edit.is_some() {
                    // The track is cut into pieces on purpose.
                    return None;
                }
                if start < 0 {
                    delay += length.get(data)?;
                    delays.push(length);
                } else {
                    skipped = start as f64 / rate;
                    edit = Some(length);
                }
            }
        }

        let table = find(data, range, &[b"mdia", b"minf", b"stbl", b"stts"])?;
        let rows: Vec<(usize, u64, u32)> = (table.start + 8..table.end.saturating_sub(7))
            .step_by(8)
            .take(u32_at(data, table.start + 4)? as usize)
            .map(|at| Some((at + 4, u64::from(u32_at(data, at)?), u32_at(data, at + 4)?)))
            .collect::<Option<_>>()?;
        let (_, _, usual) = *rows.iter().max_by_key(|(_, count, _)| *count)?;
        if usual == 0 {
            return None;
        }
        let mut irregular = Vec::new();
        let mut ticks = 0u64;
        let mut late = delay as f64 / movie_rate - skipped;
        let mut shifts = vec![(0.0, late)];
        for (at, count, length) in rows {
            let normal = length >= usual.div_ceil(2) && length <= usual.saturating_mul(2);
            let counted = if normal { length } else { usual };
            ticks = ticks.checked_add(count.checked_mul(u64::from(counted))?)?;
            if !normal {
                irregular.push(at);
                late += count as f64 * (f64::from(length) - f64::from(usual)) / rate;
                shifts.push((ticks as f64 / rate, late));
            }
        }
        Some(Self {
            rate,
            media_length: Field::new(data, media, 16, 24)?,
            track_length: Field::new(data, header, 20, 28)?,
            delays,
            edit,
            skipped,
            irregular,
            usual,
            ticks,
            shifts,
        })
    }

    fn length(&self) -> f64 {
        self.ticks as f64 / self.rate
    }

    fn late_at(&self, seconds: f64) -> f64 {
        let passed = self.shifts.partition_point(|(from, _)| *from <= seconds);
        self.shifts[passed.max(1) - 1].1
    }

    fn end(&self) -> f64 {
        self.length() + self.late_at(f64::INFINITY)
    }

    /// Plays the whole track from the start and without gaps.
    fn straighten(&self, data: &mut [u8], movie_rate: f64) -> Option<u64> {
        for delay in &self.delays {
            delay.set(data, 0)?;
        }
        for at in &self.irregular {
            data.get_mut(*at..at + 4)?.copy_from_slice(&self.usual.to_be_bytes());
        }
        self.media_length.set(data, self.ticks)?;
        let length = ((self.length() - self.skipped).max(0.0) * movie_rate).round() as u64;
        if let Some(edit) = self.edit {
            edit.set(data, length)?;
        }
        self.track_length.set(data, length)?;
        Some(length)
    }
}

/// The index with both tracks in sync, or `None` when it has nothing to correct.
///
/// A late start or a gap alone can be intended. Here both tracks last the same,
/// end together and still drift apart in between, which no intended edit does.
fn correct(index: &[u8]) -> Option<Vec<u8>> {
    let whole = 0..index.len();
    let movie = find(index, whole.clone(), &[b"mvhd"])?.start;
    let rate_at = movie + if *index.get(movie)? == 1 { 20 } else { 12 };
    let movie_rate = f64::from(u32_at(index, rate_at)?);
    if movie_rate <= 0.0 || find(index, whole.clone(), &[b"mvex"]).is_some() {
        return None;
    }
    let mut video = None;
    let mut audio = None;
    for (name, range) in boxes(index, whole) {
        if &name != b"trak" {
            continue;
        }
        let handler = find(index, range.clone(), &[b"mdia", b"hdlr"])?.start;
        let slot = match index.get(handler + 8..handler + 12)? {
            b"vide" => &mut video,
            b"soun" => &mut audio,
            // Subtitles and chapters follow the old times.
            _ => return None,
        };
        if slot.replace(Track::read(index, range, movie_rate)?).is_some() {
            return None;
        }
    }
    let (video, audio): (Track, Track) = (video?, audio?);
    let apart = video
        .shifts
        .iter()
        .chain(&audio.shifts)
        .filter(|(from, _)| *from < video.length().min(audio.length()))
        .map(|(from, _)| (video.late_at(*from) - audio.late_at(*from)).abs())
        .fold(0.0, f64::max);
    if (video.length() - audio.length()).abs() > EQUAL
        || (video.end() - audio.end()).abs() > EQUAL
        || apart < APART
    {
        return None;
    }
    let mut fixed = index.to_vec();
    let length = video
        .straighten(&mut fixed, movie_rate)?
        .max(audio.straighten(&mut fixed, movie_rate)?);
    Field::new(index, movie, 16, 24)?.set(&mut fixed, length)?;
    Some(fixed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mpv::Player;
    use std::time::{Duration, Instant};

    fn atom(name: &[u8; 4], content: &[u8]) -> Vec<u8> {
        let mut data = (content.len() as u32 + 8).to_be_bytes().to_vec();
        data.extend(name);
        data.extend(content);
        data
    }

    fn numbers(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|value| value.to_be_bytes()).collect()
    }

    /// Seconds of delay before the track, then (samples, ticks each) rows.
    struct Clock<'a>(u32, &'a [(u32, u32)]);

    const FRAMES: u32 = 300;
    const FRAME_SIZE: u32 = 16 * 16 * 3;
    const SAMPLES: u32 = 240_000;

    fn track(video: bool, offset: u32, clock: &Clock) -> Vec<u8> {
        let (rate, count, size) = if video { (10, FRAMES, FRAME_SIZE) } else { (8000, SAMPLES, 2) };
        let ticks: u32 = clock.1.iter().map(|(count, length)| count * length).sum();
        let mut times = vec![0, clock.1.len() as u32];
        times.extend(clock.1.iter().flat_map(|(count, length)| [*count, *length]));
        let entry = if video {
            let mut entry = numbers(&[0, 1, 0, 0, 0, 0, 16 << 16 | 16, 72 << 16, 72 << 16, 0]);
            entry.extend([0, 1]);
            entry.extend([0; 32]);
            entry.extend([0, 24, 0xff, 0xff]);
            atom(b"raw ", &entry)
        } else {
            atom(b"sowt", &numbers(&[0, 1, 0, 0, 1 << 16 | 16, 0, rate << 16]))
        };
        let description = [numbers(&[0, 1]), entry].concat();
        let table = [
            atom(b"stsd", &description),
            atom(b"stts", &numbers(&times)),
            atom(b"stsc", &numbers(&[0, 1, 1, count, 1])),
            atom(b"stsz", &numbers(&[0, size, count])),
            atom(b"stco", &numbers(&[0, 1, offset])),
        ]
        .concat();
        let information = atom(b"minf", &atom(b"stbl", &table));
        let kind = if video { b"vide" } else { b"soun" };
        let handler = [&numbers(&[0, 0])[..], kind, &[0; 13]].concat();
        let media = [
            atom(b"mdhd", &numbers(&[0, 0, 0, rate, ticks, 0])),
            atom(b"hdlr", &handler),
            information,
        ]
        .concat();
        let played = ticks * 1000 / rate;
        let mut edits = vec![0, 1];
        if clock.0 > 0 {
            edits = vec![0, 2, clock.0 * 1000, u32::MAX, 1 << 16];
        }
        edits.extend([played, 0, 1 << 16]);
        let mut header = vec![3, 0, 0, 1 + u32::from(!video), 0, clock.0 * 1000 + played];
        header.extend([0; 15]);
        let track = [
            atom(b"tkhd", &numbers(&header)),
            atom(b"edts", &atom(b"elst", &numbers(&edits))),
            atom(b"mdia", &media),
        ]
        .concat();
        atom(b"trak", &track)
    }

    /// Half a minute of black picture and silence.
    fn movie(video: Clock, audio: Clock) -> Vec<u8> {
        let mut file = atom(b"ftyp", b"qt  \0\0\0\0qt  ");
        let start = file.len() as u32 + 8;
        file.extend(atom(b"mdat", &vec![0; (FRAMES * FRAME_SIZE + SAMPLES * 2) as usize]));
        let mut header = vec![0, 0, 0, 1000, 40_000];
        header.extend([0; 20]);
        let index = [
            atom(b"mvhd", &numbers(&header)),
            track(true, start, &video),
            track(false, start + FRAMES * FRAME_SIZE, &audio),
        ]
        .concat();
        file.extend(atom(b"moov", &index));
        file
    }

    fn shifted() -> Vec<u8> {
        // A gap of 10 s after 20 s of picture; the sound starts 10 s late.
        movie(Clock(0, &[(199, 1), (1, 101), (100, 1)]), Clock(10, &[(SAMPLES, 1)]))
    }

    fn correct_file(file: &[u8]) -> Option<Vec<u8>> {
        let at = file.windows(4).rposition(|name| name == b"moov").unwrap();
        correct(&file[at + 4..])
    }

    #[test]
    fn straightens_tracks_that_drift_apart_and_meet_again() {
        let fixed = correct_file(&shifted()).unwrap();
        let healthy = movie(Clock(0, &[(FRAMES, 1)]), Clock(0, &[(SAMPLES, 1)]));
        assert!(correct_file(&healthy).is_none());
        assert!(correct(&fixed).is_none(), "the result needs no more changes");
        for (name, range) in boxes(&fixed, 0..fixed.len()) {
            if &name == b"trak" {
                let track = Track::read(&fixed, range, 1000.0).unwrap();
                assert_eq!((track.length(), track.end()), (30.0, 30.0));
            }
        }
    }

    #[test]
    fn leaves_intended_delays_and_gaps_alone() {
        let plain = [(SAMPLES, 1)];
        // Only a late start, only a gap, and the same gap in both tracks.
        for (video, audio) in [
            (Clock(0, &[(FRAMES, 1)]), Clock(10, &plain)),
            (Clock(0, &[(199, 1), (1, 101), (100, 1)]), Clock(0, &plain)),
            (
                Clock(0, &[(199, 1), (1, 101), (100, 1)]),
                Clock(0, &[(159_999, 1), (1, 80_001), (80_000, 1)]),
            ),
        ] {
            assert!(correct_file(&movie(video, audio)).is_none());
        }
    }

    #[test]
    fn survives_damaged_indexes() {
        let file = shifted();
        let at = file.windows(4).rposition(|name| name == b"moov").unwrap() + 4;
        for cut in at..file.len() {
            let _ = correct(&file[at..cut]);
            let mut broken = file[at..].to_vec();
            broken[cut - at] = 0xff;
            let _ = correct(&broken);
        }
    }

    #[test]
    fn a_slow_disk_does_not_hold_the_interface() {
        let dir = std::env::temp_dir().join(format!("vitral-slow-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("slow.mp4").to_string_lossy().into_owned();
        std::fs::write(&path, shifted()).unwrap();
        let slow = |path: &str| {
            std::thread::sleep(Duration::from_millis(600));
            corrected(path)
        };
        let player = Player::new_probe().unwrap();
        player.watch_with(|| {}, slow).unwrap();
        player.load_file(&path, "replace").unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let duration = loop {
            let started = Instant::now();
            assert_eq!(player.poll().failure, None);
            let took = started.elapsed();
            assert!(took < Duration::from_millis(300), "poll took {took:?}");
            if let Some(duration) = player.get_f64("duration").filter(|value| *value > 0.0) {
                break duration;
            }
            assert!(Instant::now() < deadline, "the file did not open");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!((duration - 30.0).abs() < 0.2, "{duration}");

        // Closing the player does not wait for a check that is under way.
        player.load_file(&path, "replace").unwrap();
        std::thread::sleep(Duration::from_millis(100));
        player.poll();
        let started = Instant::now();
        drop(player);
        assert!(started.elapsed() < Duration::from_millis(450), "{:?}", started.elapsed());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_that_no_longer_needs_the_change_plays_as_it_is() {
        let healthy = movie(Clock(0, &[(FRAMES, 1)]), Clock(0, &[(SAMPLES, 1)]));
        let path = std::env::temp_dir().join(format!("vitral-asis-{}.mp4", std::process::id()));
        for content in [healthy, b"not a movie at all".to_vec()] {
            std::fs::write(&path, &content).unwrap();
            let mut read = Vec::new();
            let mut source = open(path.to_str().unwrap()).expect("the original has to open");
            source.read_to_end(&mut read).unwrap();
            assert!(read == content);
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn players_open_the_corrected_timeline_and_keep_the_path() {
        let dir = std::env::temp_dir().join(format!("vitral-timeline-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("con acento é.mp4").to_string_lossy().into_owned();
        std::fs::write(&path, shifted()).unwrap();
        for watched in [true, false] {
            let player = Player::new_probe().unwrap();
            if watched {
                player.watch(|| {}).unwrap();
            }
            player.load_file(&path, "replace").unwrap();
            let deadline = Instant::now() + Duration::from_secs(20);
            let duration = loop {
                let failure = player.poll().failure;
                assert_eq!(failure, None);
                if let Some(duration) = player.get_f64("duration").filter(|value| *value > 0.0) {
                    break duration;
                }
                assert!(Instant::now() < deadline, "the file did not open");
                std::thread::sleep(Duration::from_millis(20));
            };
            assert!((duration - 30.0).abs() < 0.2, "watched {watched}: {duration}");
            if watched {
                assert_eq!(player.get_string("path").as_deref(), Some(path.as_str()));
                assert_eq!(player.get_flag("demuxer-via-network"), Some(false));
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
