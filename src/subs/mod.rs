// Automatic subtitles with Moondream Parakeet Ultra (local, via parakeet.cpp).
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::mpv::Player;
use serde::Deserialize;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Release asset of parakeet.cpp v0.6.1 for this platform (names checked
/// against the GitHub release). Windows ships a zip; the others a tar.gz.
pub fn cli_url() -> String {
    // Only the CPU builds are wired up; CUDA and Vulkan need extra runtime libraries.
    let asset = if cfg!(windows) {
        "parakeet-v0.6.1-bin-win-cpu-x64.zip"
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "parakeet-v0.6.1-bin-macos-metal-arm64.tar.gz"
        } else {
            "parakeet-v0.6.1-bin-macos-cpu-x64.tar.gz"
        }
    } else if cfg!(target_arch = "aarch64") {
        "parakeet-v0.6.1-bin-linux-cpu-arm64.tar.gz"
    } else {
        "parakeet-v0.6.1-bin-linux-cpu-x64.tar.gz"
    };
    format!("https://github.com/mudler/parakeet.cpp/releases/download/v0.6.1/{asset}")
}

pub const MODEL_URL: &str =
    "https://huggingface.co/mudler/parakeet-cpp-gguf/resolve/main/ultra-q8_0.gguf";
pub const MODEL_FILE: &str = "ultra-q8_0.gguf";

#[derive(Clone, Debug)]
pub struct Pack {
    pub cli: PathBuf,
    pub model: PathBuf,
}

pub fn data_dir() -> PathBuf {
    crate::platform::data_dir().join("parakeet")
}

pub fn pack() -> Pack {
    let dir = data_dir();
    Pack {
        cli: std::env::var_os("VITRAL_PARAKEET_CLI")
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.join(crate::platform::exe_name("parakeet-cli"))),
        model: std::env::var_os("VITRAL_PARAKEET_MODEL")
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.join(MODEL_FILE)),
    }
}

pub fn pack_ready(pack: &Pack) -> bool {
    pack.cli.is_file() && pack.model.is_file()
}

/// Downloads and unpacks the Parakeet CLI plus the Ultra model.
/// Progress is reported as an approximate fraction plus a status line.
pub fn download_pack(
    cancel: Arc<AtomicBool>,
    progress: &dyn Fn(f64, &str),
) -> Result<Pack, String> {
    let dir = data_dir();
    fs::create_dir_all(&dir).map_err(|err| format!("cannot create {}: {err}", dir.display()))?;
    let pack = pack();

    if !pack.cli.is_file() {
        progress(0.02, "Downloading parakeet-cli");
        let archive = dir.join("parakeet-cli.download");
        download(&cli_url(), &archive, &cancel, 0.02, 0.10, progress)?;
        progress(0.11, "Extracting parakeet-cli");
        // `tar -xf` detects gzip and zip itself (bsdtar on Windows and macOS).
        let status = crate::platform::command(system_tar())
            .arg("-xf")
            .arg(&archive)
            .arg("-C")
            .arg(&dir)
            .status()
            .map_err(|err| format!("cannot run tar: {err}"))?;
        if !status.success() {
            return Err("tar failed to extract parakeet-cli".into());
        }
        let found = find_file(&dir, &crate::platform::exe_name("parakeet-cli"))
            .ok_or_else(|| "parakeet-cli not found in the archive".to_string())?;
        if found != pack.cli {
            fs::rename(&found, &pack.cli)
                .map_err(|err| format!("cannot install parakeet-cli: {err}"))?;
        }
        let _ = fs::remove_file(&archive);
    }

    if !pack.model.is_file() {
        progress(0.12, "Downloading the Parakeet Ultra model (about 900 MB)");
        download(MODEL_URL, &pack.model, &cancel, 0.12, 1.0, progress)?;
    }

    progress(1.0, "Parakeet pack ready");
    Ok(pack)
}

fn download(
    url: &str,
    destination: &Path,
    cancel: &Arc<AtomicBool>,
    from: f64,
    to: f64,
    progress: &dyn Fn(f64, &str),
) -> Result<(), String> {
    let partial = destination.with_extension("part");
    let mut child = crate::platform::command("curl")
        .args(["-L", "--fail", "--silent", "--show-error", "-o"])
        .arg(&partial)
        .arg(url)
        .spawn()
        .map_err(|err| format!("cannot run curl: {err}"))?;
    let total = content_length(url);
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = fs::remove_file(&partial);
            return Err("cancelled".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let _ = fs::remove_file(&partial);
                    return Err(format!("download failed: {url}"));
                }
                break;
            }
            Ok(None) => {
                if let Some(total) = total {
                    if let Ok(metadata) = fs::metadata(&partial) {
                        let fraction = (metadata.len() as f64 / total as f64).clamp(0.0, 1.0);
                        progress(from + (to - from) * fraction, "Downloading");
                    }
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(err) => return Err(format!("download failed: {err}")),
        }
    }
    fs::rename(&partial, destination)
        .map_err(|err| format!("cannot move the download into place: {err}"))?;
    Ok(())
}

/// On Windows, Git for Windows can put GNU tar first on PATH, and GNU tar
/// cannot read zip. Use the bsdtar that ships with Windows 10 and later.
fn system_tar() -> PathBuf {
    if cfg!(windows) {
        if let Some(root) = std::env::var_os("SystemRoot") {
            let bsdtar = PathBuf::from(root).join("System32").join("tar.exe");
            if bsdtar.is_file() {
                return bsdtar;
            }
        }
    }
    PathBuf::from("tar")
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

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && path.file_name()?.to_str()? == name {
            return Some(path);
        }
        if path.is_dir() {
            if let Some(found) = find_file(&path, name) {
                return Some(found);
            }
        }
    }
    None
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

#[derive(Deserialize, Debug, Clone)]
pub struct Word {
    pub w: String,
    pub start: f64,
    pub end: f64,
}

#[derive(Deserialize, Debug)]
struct Transcription {
    words: Vec<Word>,
    text: String,
}

pub fn transcribe(
    pack: &Pack,
    wav: &Path,
    cancel: &AtomicBool,
    progress: &dyn Fn(f64),
) -> Result<Vec<Word>, String> {
    let mut child = crate::platform::command(&pack.cli)
        .arg("transcribe")
        .arg("--model")
        .arg(&pack.model)
        .arg("--input")
        .arg(wav)
        .arg("--json")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("cannot run parakeet-cli: {err}"))?;
    // The CLI has no progress channel; report an indeterminate pulse.
    let mut pulse = 0.0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            return Err("cancelled".into());
        }
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                pulse = if pulse >= 1.0 { 0.0 } else { pulse + 0.02 };
                progress(pulse);
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(err) => return Err(format!("parakeet-cli failed: {err}")),
        }
    }
    let mut stdout = String::new();
    if let Some(mut pipe) = child.stdout.take() {
        pipe.read_to_string(&mut stdout).map_err(|err| err.to_string())?;
    }
    let mut stderr = String::new();
    if let Some(mut pipe) = child.stderr.take() {
        pipe.read_to_string(&mut stderr).map_err(|err| err.to_string())?;
    }
    let transcription: Transcription = serde_json::from_str(stdout.trim())
        .map_err(|err| format!("cannot read the transcription JSON: {err}. {stderr}"))?;
    if transcription.words.is_empty() {
        return Err(format!(
            "no words recognized. {}",
            if stderr.is_empty() { transcription.text } else { stderr }
        ));
    }
    Ok(transcription.words)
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
}
