// Finds the intro and the credits of an episode: the music that also plays in the
// episodes next to it. Each file becomes a list of 32-bit codes, one for each moment,
// that say how its sound changes; the same music gives almost the same codes, however
// it was compressed (Haitsma and Kalker, "A Highly Robust Audio Fingerprinting System").
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::mpv::Player;
use crate::subs;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const RATE: usize = 8000;
const FRAME: usize = 4096;
const HOP: usize = 512;
/// Seconds between two codes.
const STEP: f64 = HOP as f64 / RATE as f64;
const BANDS: usize = 33;
const LOW: f64 = 200.0;
const HIGH: f64 = 2800.0;

/// The code of a moment without sound, which is like no other.
const SILENCE: u32 = 0;
/// Mean power under which there is only noise, about -60 dB.
const QUIET: f64 = 1e-6;
/// Codes compared together, about four seconds.
const WINDOW: usize = 64;
/// Different bits out of 32 up to which two moments sound the same. Any two sounds
/// differ in 16.
const ALIKE: u32 = 11;
const SHORTEST: f64 = 15.0;
/// More than this is not music that opens an episode, but the same episode.
const LONGEST: f64 = 240.0;

/// How much of an episode is listened to at each end.
const HEAD: f64 = 600.0;
const TAIL: f64 = 300.0;
/// A shorter video is a clip and not an episode.
pub const MIN_LENGTH: f64 = 300.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Repeated {
    pub intro: Option<Span>,
    pub credits: Option<Span>,
}

impl Repeated {
    fn is_whole(&self) -> bool {
        self.intro.is_some() && self.credits.is_some()
    }
}

/// Compares `media`, which lasts `length` seconds, with its `neighbours`.
pub fn find(
    media: &Path,
    length: f64,
    neighbours: &[impl AsRef<Path>],
    cancel: &AtomicBool,
) -> Result<Repeated, String> {
    let head = HEAD.min(length / 2.0);
    let tail = TAIL.min(length / 2.0);
    let mut found = Repeated::default();
    let mut own: Option<[Vec<u32>; 2]> = None;
    for neighbour in neighbours {
        let own = match &own {
            Some(own) => own,
            None => own.insert(codes(media, head, tail, cancel)?),
        };
        // One broken episode says nothing about the others.
        let other = match codes(neighbour.as_ref(), head, tail, cancel) {
            Ok(other) => other,
            Err(err) if cancel.load(Ordering::Relaxed) => return Err(err),
            Err(err) => {
                eprintln!("Vitral: cannot listen to {}: {err}", neighbour.as_ref().display());
                continue;
            }
        };
        found.intro = found.intro.or_else(|| common(&own[0], &other[0]));
        found.credits = found.credits.or_else(|| {
            let start = (length - tail).max(0.0);
            let span = common(&own[1], &other[1])?;
            Some(Span { start: start + span.start, end: (start + span.end).min(length) })
        });
        if found.is_whole() {
            break;
        }
    }
    Ok(found)
}

/// The codes of both ends of a file, listened to only once.
fn codes(media: &Path, head: f64, tail: f64, cancel: &AtomicBool) -> Result<[Vec<u32>; 2], String> {
    let keep = subs::cache_path(media, "sound", &format!("{head:.0}-{tail:.0}.bin"));
    if let Some(known) = keep.as_ref().and_then(|file| unpack(&fs::read(file).ok()?)) {
        return Ok(known);
    }
    let codes = [
        fingerprint(&listen(media, "0", head, cancel)?),
        fingerprint(&listen(media, &format!("-{tail:.0}"), tail, cancel)?),
    ];
    if let Some(file) = keep {
        let saved = file
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&file, pack(&codes)));
        if let Err(err) = saved {
            eprintln!("Vitral: cannot keep the sound codes: {err}");
        }
    }
    Ok(codes)
}

fn pack(codes: &[Vec<u32>; 2]) -> Vec<u8> {
    let count = codes[0].len() as u32;
    let numbers = std::iter::once(&count).chain(&codes[0]).chain(&codes[1]);
    numbers.flat_map(|number| number.to_le_bytes()).collect()
}

fn unpack(bytes: &[u8]) -> Option<[Vec<u32>; 2]> {
    let mut numbers =
        bytes.chunks_exact(4).map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
    let count = numbers.next()? as usize;
    let head: Vec<u32> = numbers.by_ref().take(count).collect();
    (head.len() == count).then(|| [head, numbers.collect()])
}

/// The sound of a part of a file, as samples from -1 to 1.
fn listen(media: &Path, start: &str, length: f64, cancel: &AtomicBool) -> Result<Vec<f32>, String> {
    let wav = subs::temporary_wav()?;
    let samples = extract(media, &wav, start, length, cancel).and_then(|()| {
        let failed = |err: hound::Error| format!("cannot read the sound: {err}");
        let mut reader = hound::WavReader::open(&wav).map_err(failed)?;
        let channels = usize::from(reader.spec().channels.max(1));
        let samples = reader.samples::<i16>().step_by(channels);
        Ok(samples.map_while(Result::ok).map(|sample| f32::from(sample) / 32768.0).collect())
    });
    let _ = fs::remove_file(&wav);
    samples
}

fn extract(
    media: &Path,
    wav: &Path,
    start: &str,
    length: f64,
    cancel: &AtomicBool,
) -> Result<(), String> {
    const STALLED: Duration = Duration::from_secs(60);
    let player = Player::new_listener(&wav.to_string_lossy(), start, length)?;
    player.load_file(&media.to_string_lossy(), "replace")?;
    let mut moved = (Instant::now(), None);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        match player.file_ended() {
            Some(Err(err)) => return Err(format!("cannot extract audio: {err}")),
            Some(Ok(())) => return Ok(()),
            None => {}
        }
        if player.get_flag("eof-reached").unwrap_or(false) {
            return Ok(());
        }
        let position = player.get_f64("time-pos");
        if position != moved.1 {
            moved = (Instant::now(), position);
        } else if moved.0.elapsed() > STALLED {
            return Err("the file stopped responding".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// One code for each step of the sound. Each bit says whether the difference between
/// two neighbouring notes grew or shrank since the step before.
fn fingerprint(samples: &[f32]) -> Vec<u32> {
    if samples.len() < FRAME {
        return Vec::new();
    }
    let fft = Fft::new(FRAME);
    let hann: Vec<f64> = (0..FRAME)
        .map(|n| 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / FRAME as f64).cos())
        .collect();
    let edge = |band: usize| {
        let frequency = LOW * (HIGH / LOW).powf(band as f64 / BANDS as f64);
        (frequency * FRAME as f64 / RATE as f64).round() as usize
    };
    let edges: Vec<usize> = (0..=BANDS).map(edge).collect();
    let mut before = [0.0; BANDS];
    let mut codes = Vec::with_capacity(samples.len() / HOP);
    let (mut real, mut imaginary) = (vec![0.0; FRAME], vec![0.0; FRAME]);
    for start in (0..=samples.len() - FRAME).step_by(HOP) {
        let frame = &samples[start..start + FRAME];
        for (n, sample) in frame.iter().enumerate() {
            real[n] = f64::from(*sample) * hann[n];
        }
        imaginary.fill(0.0);
        let power = real.iter().map(|sample| sample * sample).sum::<f64>() / FRAME as f64;
        fft.run(&mut real, &mut imaginary);
        let mut bands = [0.0; BANDS];
        for (band, energy) in bands.iter_mut().enumerate() {
            *energy = (edges[band]..edges[band + 1])
                .map(|n| real[n] * real[n] + imaginary[n] * imaginary[n])
                .sum();
        }
        let mut code = 0;
        for band in 0..BANDS - 1 {
            let change = (bands[band] - bands[band + 1]) - (before[band] - before[band + 1]);
            code |= u32::from(change > 0.0) << band;
        }
        before = bands;
        codes.push(if power < QUIET { SILENCE } else { code.max(1) });
    }
    codes
}

/// The longest part of `own` that also sounds in `other`, wherever it is there.
fn common(own: &[u32], other: &[u32]) -> Option<Span> {
    if own.len() < WINDOW || other.len() < WINDOW {
        return None;
    }
    let limit = ALIKE * WINDOW as u32;
    let mut best: Option<(usize, usize)> = None;
    // Each pass compares both with another delay between them.
    let delays = -(other.len() as isize - WINDOW as isize)..=(own.len() - WINDOW) as isize;
    for delay in delays {
        let (from, across) = (delay.max(0) as usize, (-delay).max(0) as usize);
        let count = (own.len() - from).min(other.len() - across);
        let (own, other) = (&own[from..from + count], &other[across..across + count]);
        let differ = |n: usize| match (own[n], other[n]) {
            (SILENCE, _) | (_, SILENCE) => 16,
            (own, other) => (own ^ other).count_ones(),
        };
        let mut sum: u32 = (0..WINDOW - 1).map(differ).sum();
        let mut run: Option<usize> = None;
        for start in 0..=count - WINDOW {
            sum += differ(start + WINDOW - 1);
            if sum <= limit {
                let first = *run.get_or_insert(start);
                if best.is_none_or(|(a, b)| start - first > b - a) {
                    best = Some((from + first, from + start));
                }
            } else {
                run = None;
            }
            sum -= differ(start);
        }
    }
    let (first, last) = best?;
    // A window at an edge is alike once about half of it is in the music.
    let half = (WINDOW / 2) as f64;
    let span = Span { start: (first as f64 + half) * STEP, end: (last as f64 + half) * STEP };
    // An episode can begin or end with it.
    let span = Span {
        start: if first == 0 { 0.0 } else { span.start },
        end: if last + WINDOW >= own.len() { own.len() as f64 * STEP } else { span.end },
    };
    (SHORTEST..=LONGEST).contains(&(span.end - span.start)).then_some(span)
}

/// A fast Fourier transform of a fixed size, which is a power of two.
struct Fft {
    size: usize,
    turns: Vec<(f64, f64)>,
}

impl Fft {
    fn new(size: usize) -> Self {
        let turn = |n: usize| {
            let angle = -std::f64::consts::TAU * n as f64 / size as f64;
            (angle.cos(), angle.sin())
        };
        Self { size, turns: (0..size / 2).map(turn).collect() }
    }

    fn run(&self, real: &mut [f64], imaginary: &mut [f64]) {
        let bits = self.size.trailing_zeros();
        for n in 0..self.size {
            let mirrored = n.reverse_bits() >> (usize::BITS - bits);
            if n < mirrored {
                real.swap(n, mirrored);
                imaginary.swap(n, mirrored);
            }
        }
        let mut length = 2;
        while length <= self.size {
            let (half, stride) = (length / 2, self.size / length);
            for start in (0..self.size).step_by(length) {
                for n in 0..half {
                    let (cos, sin) = self.turns[n * stride];
                    let (a, b) = (start + n, start + n + half);
                    let turned = (
                        real[b] * cos - imaginary[b] * sin,
                        real[b] * sin + imaginary[b] * cos,
                    );
                    (real[b], imaginary[b]) = (real[a] - turned.0, imaginary[a] - turned.1);
                    real[a] += turned.0;
                    imaginary[a] += turned.1;
                }
            }
            length *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Notes that jump around, different for each `seed`.
    fn music(seed: u64, seconds: f64) -> Vec<f32> {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut random = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut samples = Vec::new();
        let total = (seconds * RATE as f64) as usize;
        while samples.len() < total {
            let notes: Vec<(f64, f64)> =
                (0..4).map(|_| (200.0 * 14f64.powf(random()), 0.05 + 0.1 * random())).collect();
            let length = (RATE as f64 * (0.1 + 0.3 * random())) as usize;
            for n in 0..length.min(total - samples.len()) {
                let time = n as f64 / RATE as f64;
                let sound = |(tone, volume): &(f64, f64)| (std::f64::consts::TAU * tone * time).sin() * volume;
                samples.push(notes.iter().map(sound).sum::<f64>() as f32);
            }
        }
        samples
    }

    fn joined(parts: &[&[f32]]) -> Vec<f32> {
        parts.concat()
    }

    #[test]
    fn the_shared_music_is_found_at_a_different_time_and_volume() {
        let intro = music(1, 30.0);
        let first = joined(&[&music(2, 20.0), &intro, &music(3, 25.0)]);
        // Another cut, another volume and some noise, as after compressing it again.
        let noise = music(9, 30.0);
        let copy: Vec<f32> = intro.iter().zip(&noise).map(|(a, b)| a * 0.5 + b * 0.05).collect();
        let second = joined(&[&music(4, 7.013), &copy, &music(5, 40.0)]);
        let span = common(&fingerprint(&first), &fingerprint(&second)).unwrap();
        assert!((span.start - 20.0).abs() < 1.5 && (span.end - 50.0).abs() < 1.5, "{span:?}");
    }

    #[test]
    fn different_music_silence_and_whole_copies_are_not_an_intro() {
        let (one, other) = (fingerprint(&music(1, 60.0)), fingerprint(&music(2, 60.0)));
        assert_eq!(common(&one, &other), None);
        let quiet = fingerprint(&vec![0.0; RATE * 60]);
        assert_eq!(common(&quiet, &quiet), None);
        let long = fingerprint(&music(3, 260.0));
        assert_eq!(common(&long, &long), None);
        assert_eq!(common(&one, &one[..100]), None);
        assert!(fingerprint(&[0.0; 10]).is_empty());
    }

    #[test]
    fn the_codes_survive_being_kept() {
        let codes = [vec![1, 2, u32::MAX], vec![7]];
        assert_eq!(unpack(&pack(&codes)), Some(codes));
        assert_eq!(unpack(&[9, 0, 0, 0, 1, 0, 0, 0]), None);
        assert_eq!(unpack(&[]), None);
    }

    #[test]
    fn the_transform_finds_a_tone() {
        let fft = Fft::new(64);
        let mut real: Vec<f64> =
            (0..64).map(|n| (std::f64::consts::TAU * 5.0 * n as f64 / 64.0).cos()).collect();
        let mut imaginary = vec![0.0; 64];
        fft.run(&mut real, &mut imaginary);
        assert!((real[5] - 32.0).abs() < 1e-9 && real[6].abs() < 1e-9 && imaginary[5].abs() < 1e-9);
    }

    #[test]
    fn the_intro_and_the_credits_of_two_files_are_found() {
        let dir = std::env::temp_dir().join(format!("vitral-repeated-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (intro, credits) = (music(1, 20.0), music(2, 20.0));
        let write = |name: &str, samples: Vec<f32>| {
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: RATE as u32,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            };
            let file = dir.join(name);
            let mut wav = hound::WavWriter::create(&file, spec).unwrap();
            samples.iter().for_each(|sample| wav.write_sample((sample * 32767.0) as i16).unwrap());
            wav.finalize().unwrap();
            file
        };
        let one = write("1.wav", joined(&[&music(3, 10.0), &intro, &music(4, 60.0), &credits]));
        let two = write("2.wav", joined(&[&music(5, 14.0), &intro, &music(6, 50.0), &credits, &music(7, 3.0)]));
        let found = find(&one, 110.0, &[two], &AtomicBool::new(false));
        for file in [&one, &dir.join("2.wav")] {
            let _ = fs::remove_file(subs::cache_path(file, "sound", "55-55.bin").unwrap());
        }
        let _ = fs::remove_dir_all(&dir);
        let found = found.unwrap();
        let (intro, credits) = (found.intro.unwrap(), found.credits.unwrap());
        assert!((intro.start - 10.0).abs() < 1.5 && (intro.end - 30.0).abs() < 1.5, "{intro:?}");
        assert!((credits.start - 90.0).abs() < 1.5 && credits.end > 108.5, "{credits:?}");
    }
}
