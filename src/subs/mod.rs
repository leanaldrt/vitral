// Automatic subtitles with Parakeet Ultra (local, in-process via transcribe.cpp,
// the engine Hex uses).
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::mpv::Player;
use sha2::{Digest, Sha256};
use std::any::Any;
use std::fs;
use std::io::Read;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use transcribe_cpp::{Backend, CancelToken, Model, ModelOptions, RunOptions, TimestampKind};

/// Hex's Parakeet Ultra: Moondream's post-trained Parakeet TDT 0.6B v3
/// (CC-BY-4.0), converted to GGUF and quantized to Q8_0 by handy-computer.
/// Pinned to the same revision and checksum that Hex uses.
pub const MODEL_URL: &str = "https://huggingface.co/handy-computer/parakeet-ultra-gguf/resolve/a1539be1b849ea7463b88343e5277b373d0c4ea9/parakeet-ultra-Q8_0.gguf";
pub const MODEL_FILE: &str = "parakeet-ultra-Q8_0.gguf";
pub const MODEL_SHA256: &str = "007a59761e9258779f189df396b50d12b83bb5b79e66df4b955c230d2f2a0a59";

#[derive(Clone, Debug)]
pub struct Pack {
    pub model: PathBuf,
    /// True for the copy the app downloads and pins to MODEL_SHA256. A path from
    /// VITRAL_PARAKEET_MODEL is used as given: it is never downloaded over,
    /// checked, or deleted.
    managed: bool,
}

pub fn data_dir() -> PathBuf {
    crate::platform::data_dir().join("parakeet")
}

pub fn pack() -> Pack {
    match std::env::var_os("VITRAL_PARAKEET_MODEL") {
        Some(path) => Pack {
            model: PathBuf::from(path),
            managed: false,
        },
        None => Pack {
            model: data_dir().join(MODEL_FILE),
            managed: true,
        },
    }
}

pub fn pack_ready(pack: &Pack) -> bool {
    pack.model.is_file()
}

/// Downloads the Parakeet Ultra model. The bytes go to a partial file, are checked
/// against MODEL_SHA256, and only then take the model's name, so the model path
/// never holds an unverified download. Progress is an approximate fraction plus
/// a status line.
pub fn download_pack(
    cancel: Arc<AtomicBool>,
    progress: &dyn Fn(f64, &str),
) -> Result<Pack, String> {
    let dir = data_dir();
    fs::create_dir_all(&dir).map_err(|err| format!("cannot create {}: {err}", dir.display()))?;
    let pack = pack();

    if !pack_ready(&pack) {
        if !pack.managed {
            return Err(format!(
                "the model set in VITRAL_PARAKEET_MODEL does not exist: {}",
                pack.model.display()
            ));
        }
        let partial = pack.model.with_extension("part");
        progress(0.02, "Downloading the Parakeet Ultra model (about 740 MB)");
        download(MODEL_URL, &partial, &cancel, 0.02, 0.97, progress)?;
        progress(0.98, "Checking the model");
        check_sha256(&partial, MODEL_SHA256)?;
        fs::rename(&partial, &pack.model)
            .map_err(|err| format!("cannot move the download into place: {err}"))?;
    }

    progress(1.0, "Parakeet model ready");
    Ok(pack)
}

/// Hashes `path` and compares it with `expected`. A file that does not match is
/// removed, so the next run downloads a fresh copy instead of retrying the bad one.
fn check_sha256(path: &Path, expected: &str) -> Result<(), String> {
    if file_sha256(path)? == expected {
        return Ok(());
    }
    let _ = fs::remove_file(path);
    Err("the model failed its SHA-256 check and was removed; run the subtitles again".into())
}

fn file_sha256(path: &Path) -> Result<String, String> {
    let mut file =
        fs::File::open(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Streams `url` into `partial` with curl and reports progress from the bytes
/// written so far. Cancelling or failing removes the partial file.
fn download(
    url: &str,
    partial: &Path,
    cancel: &Arc<AtomicBool>,
    from: f64,
    to: f64,
    progress: &dyn Fn(f64, &str),
) -> Result<(), String> {
    let mut child = crate::platform::command("curl")
        .args(["-L", "--fail", "--silent", "--show-error", "-o"])
        .arg(partial)
        .arg(url)
        .spawn()
        .map_err(|err| format!("cannot run curl: {err}"))?;
    let total = content_length(url);
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(partial);
            return Err("cancelled".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let _ = fs::remove_file(partial);
                    return Err(format!("download failed: {url}"));
                }
                return Ok(());
            }
            Ok(None) => {
                if let Some(total) = total {
                    if let Ok(metadata) = fs::metadata(partial) {
                        let fraction = (metadata.len() as f64 / total as f64).clamp(0.0, 1.0);
                        progress(from + (to - from) * fraction, "Downloading");
                    }
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(partial);
                return Err(format!("download failed: {err}"));
            }
        }
    }
}

fn content_length(url: &str) -> Option<u64> {
    let output = crate::platform::command("curl")
        .args(["-sIL", "--fail"])
        .arg(url)
        .output()
        .ok()?;
    let headers = String::from_utf8_lossy(&output.stdout);
    headers
        .lines()
        .filter_map(|line| line.strip_prefix("content-length:"))
        .filter_map(|value| value.trim().parse::<u64>().ok())
        .next_back()
}

/// Extracts a 16 kHz mono WAV from any media file using a headless libmpv
/// instance, so no external ffmpeg binary is required.
pub fn extract_wav(
    media: &Path,
    wav: &Path,
    cancel: &AtomicBool,
    progress: &dyn Fn(f64),
) -> Result<(), String> {
    let player = Player::new_extractor(&wav.to_string_lossy())?;
    player.load_file(&media.to_string_lossy(), "replace")?;
    let _ = player.set_flag("pause", false);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let eof = player.get_flag("eof-reached").unwrap_or(false);
        let duration = player.get_f64("duration").unwrap_or(0.0);
        let position = player.get_f64("time-pos").unwrap_or(0.0);
        if duration > 0.0 {
            progress((position / duration).clamp(0.0, 1.0));
        }
        if eof {
            break;
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Word {
    pub w: String,
    pub start: f64,
    pub end: f64,
}

/// Transcribes a 16 kHz mono WAV in-process and returns its words with their
/// timings. The engine runs on its own thread, so this one keeps the progress
/// pulse going and honors the cancel flag even while the model is still loading.
pub fn transcribe(
    pack: &Pack,
    wav: &Path,
    cancel: &AtomicBool,
    progress: &dyn Fn(f64),
) -> Result<Vec<Word>, String> {
    let samples = read_samples(wav)?;
    let token = CancelToken::new();
    let (sender, receiver) = mpsc::channel::<Result<Vec<Word>, String>>();
    let model_path = pack.model.clone();
    let managed = pack.managed;
    let worker_token = token.clone();
    std::thread::spawn(move || {
        let _engine = ENGINE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
            run_model(&model_path, managed, &samples, &worker_token)
        }));
        let result = outcome.unwrap_or_else(|payload| {
            Err(format!(
                "the transcription engine stopped: {}",
                panic_message(&*payload)
            ))
        });
        // After a cancel nobody receives the result, and that is fine.
        let _ = sender.send(result);
    });

    let mut pulse = 0.0;
    let words = loop {
        match receiver.recv_timeout(Duration::from_millis(200)) {
            Ok(result) => break result?,
            Err(RecvTimeoutError::Timeout) => {
                if cancel.load(Ordering::Relaxed) {
                    token.cancel();
                    return Err("cancelled".into());
                }
                // The engine has no progress channel; report an indeterminate pulse.
                pulse = if pulse >= 1.0 { 0.0 } else { pulse + 0.02 };
                progress(pulse);
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err("the transcription thread stopped unexpectedly".into());
            }
        }
    };
    if words.is_empty() {
        return Err("no words recognized".into());
    }
    Ok(words)
}

/// Serializes engine runs. A cancelled run can still be loading its model in the
/// background; a new run waits for it instead of holding two models at once.
static ENGINE_LOCK: Mutex<()> = Mutex::new(());

fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        return (*text).to_string();
    }
    if let Some(text) = payload.downcast_ref::<String>() {
        return text.clone();
    }
    "unknown panic".to_string()
}

/// Checks the managed model against MODEL_SHA256 right before it is parsed, then
/// loads it and runs it over `samples`. `Backend::Auto` is what Hex uses by
/// default: Metal on macOS, Vulkan when a GPU is present, CPU otherwise.
fn run_model(
    model_path: &Path,
    managed: bool,
    samples: &[f32],
    token: &CancelToken,
) -> Result<Vec<Word>, String> {
    if token.is_cancelled() {
        return Err("cancelled".into());
    }
    if managed {
        check_sha256(model_path, MODEL_SHA256)?;
    }
    if token.is_cancelled() {
        return Err("cancelled".into());
    }
    let model = Model::load_with(
        model_path,
        &ModelOptions {
            backend: Backend::Auto,
            ..Default::default()
        },
    )
    .map_err(|err| format!("cannot load the Parakeet model: {err}"))?;
    let capabilities = model
        .capabilities()
        .map_err(|err| format!("cannot read the model capabilities: {err}"))?;
    let timestamps = match capabilities.max_timestamp_kind {
        TimestampKind::Word | TimestampKind::Token => TimestampKind::Word,
        _ => return Err("this model does not return word timings".into()),
    };
    if token.is_cancelled() {
        return Err("cancelled".into());
    }
    let mut session = model
        .session()
        .map_err(|err| format!("cannot start the transcription session: {err}"))?;
    session.set_cancel_token(token);
    let transcript = session
        .run(
            samples,
            &RunOptions {
                timestamps,
                ..Default::default()
            },
        )
        .map_err(|err| {
            if token.is_cancelled() {
                "cancelled".to_string()
            } else {
                format!("transcription failed: {err}")
            }
        })?;
    Ok(transcript
        .words
        .iter()
        .map(|word| Word {
            w: word.text.trim().to_string(),
            start: word.t0_ms as f64 / 1000.0,
            end: word.t1_ms as f64 / 1000.0,
        })
        .filter(|word| !word.w.is_empty())
        .collect())
}

/// Reads the extracted WAV as mono f32 samples in [-1, 1]. `extract_wav` writes
/// 16 kHz audio; other layouts are mixed down or rejected.
fn read_samples(wav: &Path) -> Result<Vec<f32>, String> {
    let mut reader = hound::WavReader::open(wav)
        .map_err(|err| format!("cannot read {}: {err}", wav.display()))?;
    let spec = reader.spec();
    if spec.sample_rate != 16_000 {
        return Err(format!(
            "expected 16 kHz audio, found {} Hz",
            spec.sample_rate
        ));
    }
    let interleaved = match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Float, 32) => reader
            .samples::<f32>()
            .collect::<Result<Vec<f32>, hound::Error>>(),
        (hound::SampleFormat::Int, 16) => reader
            .samples::<i16>()
            .map(|sample| sample.map(|value| f32::from(value) / 32_768.0))
            .collect::<Result<Vec<f32>, hound::Error>>(),
        (hound::SampleFormat::Int, 32) => reader
            .samples::<i32>()
            .map(|sample| sample.map(|value| value as f32 / 2_147_483_648.0))
            .collect::<Result<Vec<f32>, hound::Error>>(),
        _ => return Err("unsupported WAV sample format".into()),
    }
    .map_err(|err| err.to_string())?;
    let channels = usize::from(spec.channels.max(1));
    if channels == 1 {
        return Ok(interleaved);
    }
    Ok(interleaved
        .chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect())
}

pub fn words_to_srt(words: &[Word]) -> String {
    struct Cue {
        start: f64,
        end: f64,
        text: String,
    }
    let mut cues: Vec<Cue> = Vec::new();
    let mut index = 0;
    while index < words.len() {
        let start = words[index].start;
        let mut end = words[index].end;
        let mut text = words[index].w.clone();
        let mut count = 1;
        index += 1;
        while index < words.len() {
            let word = &words[index];
            let gap = word.start - end;
            let candidate = format!("{text} {}", word.w);
            let sentence_end = text.ends_with('.') || text.ends_with('!') || text.ends_with('?');
            if sentence_end || gap > 0.9 || candidate.len() > 84 || word.end - start > 6.5 {
                break;
            }
            text = candidate;
            end = word.end;
            count += 1;
            index += 1;
            if count >= 18 {
                break;
            }
        }
        cues.push(Cue { start, end, text });
    }
    // Never let a cue run into the next one.
    for position in 0..cues.len().saturating_sub(1) {
        let next_start = cues[position + 1].start;
        if cues[position].end + 0.12 >= next_start {
            cues[position].end = (next_start - 0.01).max(cues[position].start);
        } else {
            cues[position].end += 0.12;
        }
    }
    if let Some(last) = cues.last_mut() {
        last.end += 0.12;
    }

    let mut output = String::new();
    for (position, cue) in cues.iter().enumerate() {
        output.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            position + 1,
            srt_timestamp(cue.start),
            srt_timestamp(cue.end),
            wrap_cue(&cue.text)
        ));
    }
    output
}

fn wrap_cue(text: &str) -> String {
    if text.len() <= 42 {
        return text.to_string();
    }
    let mut line = String::new();
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > 42 && lines.len() < 1 {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines.join("\n")
}

fn srt_timestamp(seconds: f64) -> String {
    let milliseconds = (seconds.max(0.0) * 1000.0).round() as i64;
    let hours = milliseconds / 3_600_000;
    let minutes = (milliseconds % 3_600_000) / 60_000;
    let seconds = (milliseconds % 60_000) / 1000;
    let millis = milliseconds % 1000;
    format!("{hours:02}:{minutes:02}:{seconds:02},{millis:03}")
}

/// Chooses a writable path next to the media file, falling back to the app's
/// cache so an unwritable folder never blocks subtitle generation.
pub fn subtitle_path(media: &Path) -> PathBuf {
    let stem = media
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("subtitles");
    if let Some(parent) = media.parent() {
        let candidate = parent.join(format!("{stem}.auto.srt"));
        if is_writable(parent) {
            return candidate;
        }
    }
    let cache = data_dir().join("subtitles");
    let _ = fs::create_dir_all(&cache);
    cache.join(format!("{stem}.auto.srt"))
}

fn is_writable(dir: &Path) -> bool {
    let probe = dir.join(".vitral-write-test");
    match fs::File::create(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

pub fn write_srt(path: &Path, words: &[Word]) -> Result<(), String> {
    let contents = words_to_srt(words);
    fs::write(path, contents).map_err(|err| format!("cannot write {}: {err}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, start: f64, end: f64) -> Word {
        Word {
            w: text.into(),
            start,
            end,
        }
    }

    #[test]
    fn srt_timestamps_match_the_format() {
        assert_eq!(srt_timestamp(0.0), "00:00:00,000");
        assert_eq!(srt_timestamp(3661.5), "01:01:01,500");
    }

    #[test]
    fn groups_words_into_cues_and_respects_sentences() {
        let words = vec![
            word("Hello", 0.0, 0.3),
            word("world.", 0.35, 0.8),
            word("Next", 2.0, 2.3),
            word("cue.", 2.4, 2.8),
        ];
        let srt = words_to_srt(&words);
        let cues: Vec<&str> = srt.split("\n\n").filter(|part| !part.is_empty()).collect();
        assert_eq!(cues.len(), 2);
        assert!(cues[0].contains("Hello world."));
        assert!(cues[0].contains("00:00:00,000 --> 00:00:00,920"));
        assert!(cues[1].contains("Next cue."));
    }

    #[test]
    fn cues_never_overlap() {
        let words = vec![
            word("one", 0.0, 0.5),
            word("two", 0.8, 1.2),
            word("three", 1.3, 1.6),
        ];
        let srt = words_to_srt(&words);
        let mut ends: Vec<f64> = Vec::new();
        let mut starts: Vec<f64> = Vec::new();
        for line in srt.lines() {
            if let Some((start, end)) = line.split_once(" --> ") {
                starts.push(timestamp_to_seconds(start));
                ends.push(timestamp_to_seconds(end));
            }
        }
        for pair in ends.windows(2).zip(starts.iter().skip(1)) {
            assert!(pair.0[0] <= *pair.1 + 0.001);
        }
    }

    fn timestamp_to_seconds(value: &str) -> f64 {
        let (clock, millis) = value.split_once(',').unwrap();
        let parts: Vec<f64> = clock.split(':').map(|part| part.parse().unwrap()).collect();
        parts[0] * 3600.0 + parts[1] * 60.0 + parts[2] + millis.parse::<f64>().unwrap() / 1000.0
    }

    #[test]
    fn wraps_long_cues() {
        let text = "This is a fairly long subtitle line that should wrap into two lines";
        let wrapped = wrap_cue(text);
        assert!(wrapped.contains('\n'));
        assert!(wrapped.lines().all(|line| line.len() <= 43));
    }

    #[test]
    fn sha256_check_keeps_a_match_and_removes_a_mismatch() {
        let dir = std::env::temp_dir().join(format!("vitral-sha-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // SHA-256 of "abc", the standard test vector.
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

        let good = dir.join("good.bin");
        fs::write(&good, b"abc").unwrap();
        assert!(check_sha256(&good, abc).is_ok());
        assert!(good.exists());

        let altered = dir.join("altered.bin");
        fs::write(&altered, b"abd").unwrap();
        assert!(check_sha256(&altered, abc).is_err());
        assert!(!altered.exists(), "a file that fails the check is removed");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn panic_message_keeps_the_payload_text() {
        let text: Box<dyn Any + Send> = Box::new("engine aborted");
        assert_eq!(panic_message(&*text), "engine aborted");
        let owned: Box<dyn Any + Send> = Box::new(String::from("out of memory"));
        assert_eq!(panic_message(&*owned), "out of memory");
    }
}
