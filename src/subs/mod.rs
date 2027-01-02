// Automatic subtitles with Parakeet v3 (local, in-process via transcribe.cpp,
// the engine Hex uses).
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::mpv::Player;
use sha2::{Digest, Sha256};
use std::any::Any;
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, Read, Write};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, SystemTime};
use transcribe_cpp::{Backend, Model, ModelOptions, RunOptions, TimestampKind};

/// NVIDIA's Parakeet TDT 0.6B v3 (CC-BY-4.0), converted to GGUF and
/// quantized to Q8_0 by handy-computer: the model Hex ships by default.
/// Pinned to the same revision and checksum Hex uses
/// (`PARAKEET_V3_ARTIFACT` in Hex's transcription catalog).
pub const MODEL_URL: &str = "https://huggingface.co/handy-computer/parakeet-tdt-0.6b-v3-gguf/resolve/85ac09ea12fc4b1112fa76810059364bc6adc9de/parakeet-tdt-0.6b-v3-Q8_0.gguf";
pub const MODEL_FILE: &str = "parakeet-tdt-0.6b-v3-Q8_0.gguf";
pub const MODEL_SHA256: &str = "5859f77944efcd8eafa23a6350731960b2b55b2203df51f319665c807d802cc7";
/// Byte size of that same pinned artifact in Hex's catalog. A managed copy
/// with a different size can never pass the hash, so it is replaced up front.
pub const MODEL_BYTES: u64 = 739_508_576;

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
    pack_from_env(std::env::var_os("VITRAL_PARAKEET_MODEL"))
}

/// An empty VITRAL_PARAKEET_MODEL counts as unset.
fn pack_from_env(path: Option<OsString>) -> Pack {
    match path.filter(|path| !path.is_empty()) {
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

/// A model path from VITRAL_PARAKEET_MODEL is never downloaded, so a missing one is
/// reported with this error instead of being offered for download.
pub fn missing_unmanaged_error(pack: &Pack) -> Option<String> {
    if pack.managed || pack_ready(pack) {
        return None;
    }
    Some(format!(
        "the model set in VITRAL_PARAKEET_MODEL does not exist: {}",
        pack.model.display()
    ))
}

pub fn pack_ready(pack: &Pack) -> bool {
    pack.model.is_file()
}

/// Downloads the Parakeet v3 model. The bytes go to a partial file, are checked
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

    // A managed copy with the wrong size can never pass the pinned hash; remove
    // it up front so this run downloads a fresh one instead of failing later.
    if pack.managed {
        if let Ok(meta) = fs::metadata(&pack.model) {
            if meta.len() != MODEL_BYTES {
                let _ = fs::remove_file(&pack.model);
            }
        }
    }
    if !pack_ready(&pack) {
        if let Some(err) = missing_unmanaged_error(&pack) {
            return Err(err);
        }
        let partial = pack.model.with_extension("part");
        progress(0.02, "Downloading the Parakeet v3 model (about 740 MB)");
        download(MODEL_URL, MODEL_BYTES, &partial, &cancel, 0.02, 0.97, progress)?;
        progress(0.98, "Checking the model");
        check_sha256_cancellable(&partial, MODEL_SHA256, Some(&cancel))?;
        fs::rename(&partial, &pack.model)
            .map_err(|err| format!("cannot move the download into place: {err}"))?;
        remember_verified(&pack.model);
    }

    progress(1.0, "Parakeet model ready");
    Ok(pack)
}

/// Hashes `path` and compares it with `expected`. A file that does not match is
/// removed, so the next run downloads a fresh copy instead of retrying the bad one.
#[cfg(test)]
fn check_sha256(path: &Path, expected: &str) -> Result<(), String> {
    check_sha256_cancellable(path, expected, None)
}

/// `check_sha256` that stops between chunks when `cancel` is set. A cancelled
/// check leaves the file in place: nothing was proven wrong with it.
pub(crate) fn check_sha256_cancellable(
    path: &Path,
    expected: &str,
    cancel: Option<&AtomicBool>,
) -> Result<(), String> {
    match file_sha256_cancellable(path, cancel) {
        Ok(hash) if hash == expected => Ok(()),
        Ok(_) => {
            let _ = fs::remove_file(path);
            Err("the model failed its SHA-256 check and was removed; run the subtitles again".into())
        }
        Err(err) => Err(err),
    }
}

/// What identifies a model file that passed SHA-256: its path, size and modification time.
type ModelStamp = (PathBuf, u64, Option<SystemTime>);

/// The last model that passed SHA-256. Hashing ~740 MB takes seconds, so a model whose
/// stamp still matches is not hashed again.
static VERIFIED_MODEL: Mutex<Option<ModelStamp>> = Mutex::new(None);

fn verified_model() -> MutexGuard<'static, Option<ModelStamp>> {
    VERIFIED_MODEL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn model_stamp(path: &Path) -> Result<ModelStamp, String> {
    let metadata =
        fs::metadata(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    Ok((path.to_path_buf(), metadata.len(), metadata.modified().ok()))
}

/// Checks the managed model before it is loaded. A copy that fails is removed by
/// `check_sha256`, so the next run downloads it again.
fn verify_model(path: &Path, cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    let stamp = model_stamp(path)?;
    if stamp.1 != MODEL_BYTES {
        let _ = fs::remove_file(path);
        return Err("the model failed its SHA-256 check and was removed; run the subtitles again".into());
    }
    let mut verified = verified_model();
    if verified.as_ref() == Some(&stamp) {
        return Ok(());
    }
    check_sha256_cancellable(path, MODEL_SHA256, Some(cancel))?;
    *verified = Some(stamp);
    Ok(())
}

/// Records a file that was just verified, so the first run after a download does not
/// hash it a second time.
fn remember_verified(path: &Path) {
    if let Ok(stamp) = model_stamp(path) {
        *verified_model() = Some(stamp);
    }
}

/// Streams the file through SHA-256 in 1 MiB chunks (never held whole in
/// memory), checking the cancel flag between chunks.
fn file_sha256_cancellable(path: &Path, cancel: Option<&AtomicBool>) -> Result<String, String> {
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err("cancelled".into());
    }
    let mut file =
        fs::File::open(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err("cancelled".into());
        }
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

/// Streams the `total` bytes of `url` into `partial` with curl and reports progress
/// from the bytes written so far. Cancelling or failing removes the partial file.
pub(crate) fn download(
    url: &str,
    total: u64,
    partial: &Path,
    cancel: &Arc<AtomicBool>,
    from: f64,
    to: f64,
    progress: &dyn Fn(f64, &str),
) -> Result<(), String> {
    let mut child = crate::platform::curl_command()
        .args(["-L", "--fail", "--silent", "--show-error", "-o"])
        .arg(partial)
        .arg(url)
        .spawn()
        .map_err(|err| format!("cannot run curl: {err}"))?;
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
                let written = fs::metadata(partial).map_or(0, |data| data.len());
                let fraction = (written as f64 / total as f64).clamp(0.0, 1.0);
                progress(from + (to - from) * fraction, "Downloading");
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

/// The status shown while the audio is extracted.
pub const EXTRACTING: &str = "Extracting audio";

/// The part of the progress of `generate` that the extraction takes.
pub const EXTRACTION_SHARE: f64 = 0.25;

/// How old a temporary WAV must be to belong to a run that was killed.
const STALE_AUDIO: Duration = Duration::from_secs(24 * 60 * 60);

/// Deletes the WAV files that killed runs left behind. A newer one may belong to
/// another run that is still working.
fn remove_stale_audio(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let stale = name.starts_with("audio")
            && name.ends_with(".wav")
            && entry
                .metadata()
                .and_then(|data| data.modified())
                .is_ok_and(|time| time.elapsed().is_ok_and(|age| age > STALE_AUDIO));
        if stale {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The file of `folder` that keeps what was learned about `media`. Another file under
/// the same name has another one.
pub fn cache_path(media: &Path, folder: &str, kind: &str) -> Option<PathBuf> {
    let data = fs::metadata(media).ok()?;
    let time = data.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let name = format!("{}\n{}\n{time}", media.display(), data.len());
    let hash: String =
        Sha256::digest(name).iter().take(16).map(|byte| format!("{byte:02x}")).collect();
    Some(data_dir().join(folder).join(format!("{hash}.{kind}")))
}

/// A new WAV file for the sound of a video.
pub fn temporary_wav() -> Result<PathBuf, String> {
    let temp = data_dir().join("tmp");
    fs::create_dir_all(&temp).map_err(|err| format!("cannot create {}: {err}", temp.display()))?;
    remove_stale_audio(&temp);
    Ok(temp.join(unique_name("audio", "wav")))
}

/// Writes the subtitles of `media` and returns their file.
pub fn generate(
    pack: &Pack,
    media: &Path,
    cancel: &AtomicBool,
    progress: &dyn Fn(f64, &str),
) -> Result<PathBuf, String> {
    let temp = data_dir().join("tmp");
    fs::create_dir_all(&temp).map_err(|err| format!("cannot create {}: {err}", temp.display()))?;
    remove_stale_audio(&temp);
    // One file per run: the command line and the window can run together. A kept file
    // has another name, so it is never taken for a stale one.
    let keep = std::env::var_os("VITRAL_KEEP_WAV").is_some();
    let wav = temp.join(unique_name(if keep { "kept-audio" } else { "audio" }, "wav"));
    let words = extract_wav(media, &wav, cancel, &|done| {
        progress(done * EXTRACTION_SHARE, EXTRACTING);
    })
    .and_then(|()| {
        transcribe(pack, &wav, cancel, &|done| {
            progress(
                EXTRACTION_SHARE + done * (1.0 - EXTRACTION_SHARE),
                "Transcribing with Parakeet v3",
            );
        })
    });
    if !keep {
        let _ = fs::remove_file(&wav);
    }
    let srt = subtitle_path(media, "auto");
    write_srt(&srt, &words?)?;
    Ok(srt)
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
        // A file that cannot be opened or has no audio track never reaches
        // "eof-reached": libmpv ends it with an error instead.
        let ended = match player.file_ended() {
            Some(Err(err)) => return Err(format!("cannot extract audio: {err}")),
            Some(Ok(())) => true,
            None => false,
        };
        let eof = ended || player.get_flag("eof-reached").unwrap_or(false);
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

/// Transcribes a 16 kHz mono WAV and returns its words with their timings. The engine
/// runs in a child process of this same executable (see `run_engine`), so a cancel
/// kills it and frees its model even when the load has hung. This call keeps the
/// progress pulse going and honors the cancel flag while it waits for the engine slot
/// and while the engine runs.
pub fn transcribe(
    pack: &Pack,
    wav: &Path,
    cancel: &AtomicBool,
    progress: &dyn Fn(f64),
) -> Result<Vec<Word>, String> {
    let _slot = lock_engine(cancel, progress)?;
    if pack.managed {
        verify_model(&pack.model, cancel)?;
    }
    let exe = std::env::current_exe()
        .map_err(|err| format!("cannot find the app to run the engine: {err}"))?;
    // The engine writes its answer to a unique temp path, never beside the
    // user's media: a fixed name there could be pre-created or substituted,
    // and writing it could clobber an unrelated file with the same name.
    let out = engine_output_path();
    let mut child = crate::platform::command(&exe)
        .arg(ENGINE_FLAG)
        .arg(&pack.model)
        .arg(wav)
        .arg(&out)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("cannot start the transcription engine: {err}"))?;
    // Drain the engine's stderr on a thread (bounded tail) so a full pipe can
    // never stall it and its last words reach the error message.
    let stderr_thread = child
        .stderr
        .take()
        .map(|mut pipe| std::thread::spawn(move || read_stderr_tail(&mut pipe)));
    let done = Arc::new(Mutex::new(0.0));
    if let Some(lines) = child.stdout.take() {
        let done = done.clone();
        // It ends with the engine.
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(lines).lines().map_while(Result::ok) {
                if let Ok(part) = line.parse() {
                    *done.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = part;
                }
            }
        });
    }
    // The engine exits when this end of its stdin closes, which happens when the app
    // exits for any reason, so the engine never outlives the app (see `exit_with_app`).
    let _app_end = child.stdin.take();
    let status = supervise(&mut child, cancel, &|| {
        progress(*done.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
    })?;
    let stderr_text = stderr_thread
        .map(|handle| handle.join().unwrap_or_default())
        .unwrap_or_default();
    let text = fs::read_to_string(&out).unwrap_or_default();
    let _ = fs::remove_file(&out);
    engine_result(status.success(), status.code(), &text, &stderr_text)
}

/// Unique temp path for one engine run's answer file (see `transcribe`).
fn engine_output_path() -> PathBuf {
    std::env::temp_dir().join(unique_name("vitral-engine", "txt"))
}

fn unique_name(name: &str, extension: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{name}-{}-{number}.{extension}", std::process::id())
}

/// Reads the engine's stderr to EOF, keeping only the last 64 KiB.
fn read_stderr_tail(pipe: &mut impl Read) -> String {
    const CAP: usize = 64 * 1024;
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match pipe.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                buf.extend_from_slice(&chunk[..read]);
                if buf.len() > CAP {
                    buf.drain(..buf.len() - CAP);
                }
            }
        }
    }
    String::from_utf8_lossy(&buf).trim().to_string()
}

/// Turns one finished engine run into words or an error. A failed engine's
/// partial output is never trusted, and whatever it said on stderr is kept.
fn engine_result(
    success: bool,
    code: Option<i32>,
    text: &str,
    stderr: &str,
) -> Result<Vec<Word>, String> {
    let detail = if stderr.trim().is_empty() {
        String::new()
    } else {
        format!("\nengine said: {}", stderr.trim())
    };
    let code_text = code.map_or_else(|| "none".to_string(), |value| value.to_string());
    if !success || text.is_empty() {
        return Err(format!(
            "the transcription engine stopped unexpectedly (exit code {code_text}){detail}"
        ));
    }
    let words = decode_engine_output(text)?;
    if words.is_empty() {
        return Err(format!("no words recognized{detail}"));
    }
    Ok(words)
}

/// One engine process at a time: a second run waits until the first has finished or
/// has been killed, so two models are never in memory together.
static ENGINE_LOCK: Mutex<()> = Mutex::new(());

/// The argument that makes `vitral` run the engine instead of the app (see `run_engine`).
pub const ENGINE_FLAG: &str = "--transcribe-engine";

/// How often a waiting caller checks the cancel flag and moves the progress bar.
const ENGINE_POLL: Duration = Duration::from_millis(200);

/// Waits for the engine slot, honoring the cancel flag while it waits.
fn lock_engine(
    cancel: &AtomicBool,
    progress: &dyn Fn(f64),
) -> Result<MutexGuard<'static, ()>, String> {
    let mut pulse = 0.0;
    loop {
        match ENGINE_LOCK.try_lock() {
            Ok(slot) => return Ok(slot),
            Err(TryLockError::Poisoned(poisoned)) => return Ok(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => {}
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        pulse = next_pulse(pulse);
        progress(pulse);
        std::thread::sleep(ENGINE_POLL);
    }
}

/// Watches the engine process until it exits. A cancel kills it and waits for it, so
/// when this returns nothing is left running, a hung model load included.
fn supervise(
    child: &mut Child,
    cancel: &AtomicBool,
    waiting: &dyn Fn(),
) -> Result<ExitStatus, String> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(err) => {
                stop(child);
                return Err(format!("cannot watch the transcription engine: {err}"));
            }
        }
        if cancel.load(Ordering::Relaxed) {
            stop(child);
            return Err("cancelled".into());
        }
        waiting();
        std::thread::sleep(ENGINE_POLL);
    }
}

fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Nobody knows how long the engine slot takes, so the bar pulses from 0 to 1 and starts over.
fn next_pulse(pulse: f64) -> f64 {
    if pulse >= 1.0 {
        0.0
    } else {
        pulse + 0.02
    }
}

/// The app keeps the write end of this engine's stdin open and never writes to it.
/// When the app goes away, for any reason, that end closes and this read returns, so
/// the engine exits too and no orphaned model stays in memory.
fn exit_with_app() {
    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        std::process::exit(1);
    });
}

/// Runs the engine for `vitral --transcribe-engine <model> <wav> <out>`: loads the
/// model, transcribes the WAV and writes the answer to `out`. Its output tells how much
/// is done, from 0 to 1, one number per line. The app kills this
/// process on cancel, and a crash here cannot take the window down with it.
pub fn run_engine(model: &Path, wav: &Path, out: &Path) -> i32 {
    exit_with_app();
    run_engine_inner(model, wav, out)
}

/// The engine body without the app-exit watcher. The watcher exits the whole
/// process when stdin reaches EOF, which is exactly right for the detached
/// engine process but would kill the test harness that calls the engine
/// in-process (CI stdin is at EOF right away). Unit tests use this entry
/// point; supervision on app exit is covered by the stand-in tests below.
fn run_engine_inner(model: &Path, wav: &Path, out: &Path) -> i32 {
    let result = panic::catch_unwind(AssertUnwindSafe(|| -> Result<Vec<Word>, String> {
        let recording = open_samples(wav)?;
        run_model(model, recording)
    }))
    .unwrap_or_else(|payload| {
        Err(format!(
            "the transcription engine stopped: {}",
            panic_message(&*payload)
        ))
    });
    match fs::write(out, encode_engine_output(&result)) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

const UNREADABLE_OUTPUT: &str = "the transcription engine returned unreadable output";

/// The engine's answer, one record per line: `ok`, then `start<TAB>end<TAB>word` for
/// each word; or `error<TAB>message`. Tabs and line breaks in text become spaces.
fn encode_engine_output(result: &Result<Vec<Word>, String>) -> String {
    match result {
        Ok(words) => {
            let mut output = String::from("ok\n");
            for word in words {
                output.push_str(&format!(
                    "{}\t{}\t{}\n",
                    word.start,
                    word.end,
                    one_line(&word.w)
                ));
            }
            output
        }
        Err(message) => format!("error\t{}\n", one_line(message)),
    }
}

fn decode_engine_output(text: &str) -> Result<Vec<Word>, String> {
    let mut lines = text.lines();
    match lines.next() {
        Some("ok") => {}
        Some(first) => {
            return Err(match first.strip_prefix("error\t") {
                Some(message) => message.to_string(),
                None => UNREADABLE_OUTPUT.to_string(),
            });
        }
        None => return Err(UNREADABLE_OUTPUT.to_string()),
    }
    let mut words = Vec::new();
    for line in lines {
        let mut fields = line.splitn(3, '\t');
        let (Some(start), Some(end), Some(label)) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(UNREADABLE_OUTPUT.to_string());
        };
        let (Ok(start), Ok(end)) = (start.parse::<f64>(), end.parse::<f64>()) else {
            return Err(UNREADABLE_OUTPUT.to_string());
        };
        words.push(Word {
            w: label.to_string(),
            start,
            end,
        });
    }
    Ok(words)
}

/// Keeps one record per line: tabs and line breaks become spaces.
fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| if matches!(c, '\t' | '\r' | '\n') { ' ' } else { c })
        .collect()
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        return (*text).to_string();
    }
    if let Some(text) = payload.downcast_ref::<String>() {
        return text.clone();
    }
    "unknown panic".to_string()
}

/// Loads the model and transcribes the recording, piece by piece. `Backend::Auto` is what Hex uses by
/// default: Vulkan when a GPU is present, CPU otherwise. The caller
/// has already checked the model, and a cancel kills this process instead.
fn run_model(model_path: &Path, recording: Recording) -> Result<Vec<Word>, String> {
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
    let mut session = model
        .session()
        .map_err(|err| format!("cannot start the transcription session: {err}"))?;
    let options = RunOptions {
        timestamps,
        ..Default::default()
    };
    let mut words = Vec::new();
    let length = recording.length.max(1) as f64;
    in_pieces(recording.samples, PIECE, &mut |piece, start| {
        let transcript = session
            .run(piece, &options)
            .map_err(|err| format!("transcription failed: {err}"))?;
        let offset = start as f64 / 16_000.0;
        words.extend(
            transcript
                .words
                .iter()
                .map(|word| Word {
                    w: word.text.trim().to_string(),
                    start: offset + word.t0_ms as f64 / 1000.0,
                    end: offset + word.t1_ms as f64 / 1000.0,
                })
                .filter(|word| !word.w.is_empty()),
        );
        let done = ((start + piece.len()) as f64 / length).min(1.0);
        // Nobody may be listening.
        let _ = writeln!(std::io::stdout(), "{done:.4}");
        Ok(())
    })?;
    Ok(words)
}

/// Opens the extracted WAV as mono f32 samples in [-1, 1]. `extract_wav` writes
/// 16 kHz audio; other layouts are mixed down or rejected. Samples are read as they are
/// asked for: a film does not fit well in memory.
fn open_samples(wav: &Path) -> Result<Recording, String> {
    let reader = hound::WavReader::open(wav)
        .map_err(|err| format!("cannot read {}: {err}", wav.display()))?;
    let spec = reader.spec();
    if spec.sample_rate != 16_000 {
        return Err(format!(
            "expected 16 kHz audio, found {} Hz",
            spec.sample_rate
        ));
    }
    let length = reader.duration() as usize;
    let mut samples: Samples = match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Float, 32) => Box::new(reader.into_samples::<f32>()),
        (hound::SampleFormat::Int, 16) => Box::new(
            reader.into_samples::<i16>().map(|sample| Ok(f32::from(sample?) / 32_768.0)),
        ),
        (hound::SampleFormat::Int, 32) => Box::new(
            reader.into_samples::<i32>().map(|sample| Ok(sample? as f32 / 2_147_483_648.0)),
        ),
        _ => return Err("unsupported WAV sample format".into()),
    };
    let channels = usize::from(spec.channels.max(1));
    if channels > 1 {
        let mut all = samples;
        samples = Box::new(std::iter::from_fn(move || {
            let frame: Result<Vec<f32>, hound::Error> = all.by_ref().take(channels).collect();
            match frame {
                Ok(frame) if frame.len() < channels => None,
                Ok(frame) => Some(Ok(frame.iter().sum::<f32>() / channels as f32)),
                Err(err) => Some(Err(err)),
            }
        }));
    }
    Ok(Recording { samples, length })
}

type Samples = Box<dyn Iterator<Item = Result<f32, hound::Error>>>;

struct Recording {
    samples: Samples,
    /// How many samples there are, as the file says.
    length: usize,
}

/// The most samples the engine gets at once: 30 seconds. It compares every moment with
/// every other one, so its work and its memory grow with the square of the length: a
/// minute took more than three times as long as half of it, and a film fails.
const PIECE: usize = 30 * 16_000;

/// Calls `each` with the pieces of the recording and the sample where each one starts.
fn in_pieces(
    samples: Samples,
    size: usize,
    each: &mut dyn FnMut(&[f32], usize) -> Result<(), String>,
) -> Result<(), String> {
    let mut samples = samples.fuse();
    let mut piece: Vec<f32> = Vec::with_capacity(size);
    let mut start = 0;
    loop {
        for sample in samples.by_ref().take(size - piece.len()) {
            piece.push(sample.map_err(|err| err.to_string())?);
        }
        if piece.len() < size {
            // What is left. The engine needs some sound to work on.
            piece.resize(piece.len().max(16_000), 0.0);
            return each(&piece, start);
        }
        let end = quietest(&piece);
        each(&piece[..end], start)?;
        piece.drain(..end);
        start += end;
    }
}

/// Where to cut a piece without breaking a word: the middle of the quietest 0.3 seconds
/// of its second half.
fn quietest(piece: &[f32]) -> usize {
    const STEP: usize = 160;
    const STEPS: usize = 30;
    let half = piece.len() / 2;
    let energy: Vec<f32> = piece[half..]
        .chunks(STEP)
        .map(|step| step.iter().map(|sample| sample * sample).sum())
        .collect();
    energy
        .windows(STEPS)
        .map(|window| window.iter().sum::<f32>())
        .enumerate()
        .min_by(|(_, left), (_, right)| left.total_cmp(right))
        .map_or(piece.len(), |(at, _)| half + (at + STEPS / 2) * STEP)
}

/// The usual limits for subtitles: two lines of 42 characters for a few seconds.
const LINE: usize = 42;
const CUE_SECONDS: f64 = 6.5;
/// A silence this long always starts a new cue.
const PAUSE: f64 = 0.9;
/// No word takes longer. The engine can find the full stop of a word many seconds after
/// it, when there is music or noise in between.
const WORD_SECONDS: f64 = 2.0;

fn length(text: &str) -> usize {
    text.chars().count()
}

fn join(words: &[Word]) -> String {
    let words: Vec<&str> = words.iter().map(|word| word.w.as_str()).collect();
    words.join(" ")
}

fn ends_with_any(word: &Word, marks: &[char]) -> bool {
    word.w.ends_with(marks)
}

/// Splits one sentence into cues that fit on screen. It halves the sentence
/// near its middle, at a comma or a breath when there is one, so no word is
/// left alone in a cue of its own.
fn split_sentence<'a>(words: &'a [Word], cues: &mut Vec<&'a [Word]>) {
    let (Some(first), Some(last)) = (words.first(), words.last()) else {
        return;
    };
    let text = join(words);
    let fits = last.end - first.start <= CUE_SECONDS
        && wrap_cue(&text).lines().count() <= 2
        && wrap_cue(&text).lines().all(|line| length(line) <= LINE);
    if fits || words.len() == 1 {
        cues.push(words);
        return;
    }
    let total = length(&text) as f64;
    let mut before = 0;
    let mut best = (f64::MAX, words.len() / 2);
    for index in 1..words.len() {
        before += length(&words[index - 1].w) + 1;
        let off_center = (before as f64 / total - 0.5).abs();
        let mut cost = off_center;
        if ends_with_any(&words[index - 1], &[',', ';', ':', '—']) {
            cost -= 0.2;
        }
        cost -= (words[index].start - words[index - 1].end).clamp(0.0, 0.5) * 0.4;
        // Neither piece may be shorter than a fifth.
        if off_center <= 0.3 && cost < best.0 {
            best = (cost, index);
        }
    }
    let (left, right) = words.split_at(best.1);
    split_sentence(left, cues);
    split_sentence(right, cues);
}

pub fn words_to_srt(words: &[Word]) -> String {
    struct Cue {
        start: f64,
        end: f64,
        text: String,
    }
    let words: Vec<Word> = words
        .iter()
        .map(|word| Word { end: word.end.min(word.start + WORD_SECONDS), ..word.clone() })
        .collect();
    let mut pieces = Vec::new();
    let sentences = words.chunk_by(|word, next| {
        !ends_with_any(word, &['.', '!', '?', '…']) && next.start - word.end <= PAUSE
    });
    for sentence in sentences {
        split_sentence(sentence, &mut pieces);
    }
    let mut cues: Vec<Cue> = pieces
        .iter()
        .map(|words| Cue {
            start: words[0].start,
            end: words[words.len() - 1].end,
            text: join(words),
        })
        .collect();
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

/// Breaks a cue into two lines of similar length when it does not fit in one.
pub(crate) fn wrap_cue(text: &str) -> String {
    let total = length(text);
    if total <= LINE {
        return text.to_string();
    }
    let middle = text
        .char_indices()
        .enumerate()
        .filter(|(_, (_, c))| *c == ' ')
        .min_by_key(|(position, _)| (2 * position + 1).abs_diff(total));
    match middle {
        Some((_, (space, _))) => format!("{}\n{}", &text[..space], &text[space + 1..]),
        None => text.to_string(),
    }
}

pub(crate) fn srt_timestamp(seconds: f64) -> String {
    let milliseconds = (seconds.max(0.0) * 1000.0).round() as i64;
    let hours = milliseconds / 3_600_000;
    let minutes = (milliseconds % 3_600_000) / 60_000;
    let seconds = (milliseconds % 60_000) / 1000;
    let millis = milliseconds % 1000;
    format!("{hours:02}:{minutes:02}:{seconds:02},{millis:03}")
}

/// Chooses a writable path next to the media file, falling back to the app's
/// cache so an unwritable folder never blocks subtitles. `kind` tells the files
/// of one video apart.
pub fn subtitle_path(media: &Path, kind: &str) -> PathBuf {
    let stem = media
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("subtitles");
    if let Some(parent) = media.parent() {
        let candidate = parent.join(format!("{stem}.{kind}.srt"));
        if is_writable(parent) {
            return candidate;
        }
    }
    let cache = data_dir().join("subtitles");
    let _ = fs::create_dir_all(&cache);
    cache.join(format!("{stem}.{kind}.srt"))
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

    /// Runs `extract_wav` with a deadline, so a hang fails instead of blocking.
    fn extract_with_deadline(media: &Path, wav: &Path) -> Result<(), String> {
        let cancel = Arc::new(AtomicBool::new(false));
        let deadline = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(10));
            deadline.store(true, Ordering::Relaxed);
        });
        extract_wav(media, wav, &cancel, &|_| {})
    }

    fn extraction_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vitral-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn extracting_from_media_without_audio_is_an_error() {
        let dir = extraction_dir("no-audio");
        let media = dir.join("picture.ppm");
        let mut picture = b"P6\n16 16\n255\n".to_vec();
        picture.extend([128u8; 16 * 16 * 3]);
        fs::write(&media, picture).unwrap();
        let result = extract_with_deadline(&media, &dir.join("audio.wav"));
        let _ = fs::remove_dir_all(&dir);
        let err = result.unwrap_err();
        assert!(err.contains("cannot extract audio"), "{err}");
    }

    #[test]
    fn extracting_from_a_missing_file_is_an_error() {
        let dir = extraction_dir("missing");
        let result = extract_with_deadline(&dir.join("missing.mkv"), &dir.join("audio.wav"));
        let _ = fs::remove_dir_all(&dir);
        let err = result.unwrap_err();
        assert!(err.contains("cannot extract audio"), "{err}");
    }

    #[test]
    fn audio_left_by_killed_runs_is_removed() {
        let dir = extraction_dir("stale");
        let day_old = std::time::SystemTime::now() - STALE_AUDIO - Duration::from_secs(60);
        let file = |name: &str, old: bool| {
            let path = dir.join(name);
            let file = fs::File::create(&path).unwrap();
            if old {
                file.set_modified(day_old).unwrap();
            }
            path
        };
        let stale = file("audio-1-0.wav", true);
        let running = file("audio-2-0.wav", false);
        let kept = file("kept-audio-3-0.wav", true);
        let foreign = file("audio-notes.txt", true);
        remove_stale_audio(&dir);
        let left = [&stale, &running, &kept, &foreign].map(|path| path.exists());
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(left, [false, true, true, true]);
    }

    #[test]
    fn extracts_audio_as_16khz_mono() {
        let dir = extraction_dir("audio");
        let media = dir.join("tone.wav");
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&media, spec).unwrap();
        for index in 0..48_000 {
            writer.write_sample((index % 100) as i16 * 100).unwrap();
        }
        writer.finalize().unwrap();
        let wav = dir.join("audio.wav");
        let result = extract_with_deadline(&media, &wav);
        let samples = read_samples(&wav);
        let _ = fs::remove_dir_all(&dir);
        result.unwrap();
        // Half a second of sound.
        assert!((7_000..=9_000).contains(&samples.unwrap().len()));
    }

    #[test]
    fn srt_timestamps_match_the_format() {
        assert_eq!(srt_timestamp(0.0), "00:00:00,000");
        assert_eq!(srt_timestamp(3661.5), "01:01:01,500");
    }

    /// One word every 0.3 seconds.
    fn speech(text: &str) -> Vec<Word> {
        text.split(' ')
            .enumerate()
            .map(|(index, text)| {
                let start = index as f64 * 0.3;
                word(text, start, start + 0.25)
            })
            .collect()
    }

    #[test]
    fn long_sentences_leave_no_lonely_word_and_no_long_line() {
        let text = "The old lighthouse keeper walked slowly down the narrow stairs, counting \
                    every single step until he finally reached the quiet and endless sea.";
        let srt = words_to_srt(&speech(text));
        let cues: Vec<Vec<&str>> =
            srt.trim().split("\n\n").map(|cue| cue.lines().skip(2).collect()).collect();
        for cue in &cues {
            assert!(cue.len() <= 2, "{cue:?}");
            assert!(cue.iter().all(|line| line.chars().count() <= 42), "{cue:?}");
            assert!(cue.join(" ").split(' ').count() > 3, "{cue:?}");
        }
        let words: Vec<String> = cues.iter().map(|cue| cue.join(" ")).collect();
        assert_eq!(words.join(" "), text, "nothing is lost");
    }

    #[test]
    fn accents_do_not_count_twice() {
        // 41 characters, 48 bytes.
        let text = "Él también pidió más café, ¿quién lo oyó?";
        assert!(text.chars().count() <= 42 && text.len() > 42);
        assert_eq!(wrap_cue(text), text);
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
    fn a_word_does_not_stay_on_screen_for_long() {
        // The next word comes long after the real end of the first one.
        let srt = words_to_srt(&[word("Run", 1.0, 24.0), word("now.", 24.2, 24.6)]);
        assert!(srt.contains("00:00:01,000 --> 00:00:03,120\nRun\n"), "{srt}");
        assert!(srt.contains("00:00:24,200 --> 00:00:24,720\nnow."), "{srt}");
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

    fn temp_wav(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("vitral-subs-{}-{name}.wav", std::process::id()))
    }

    fn write_pcm16(name: &str, channels: u16, sample_rate: u32, samples: &[i16]) -> PathBuf {
        let path = temp_wav(name);
        let spec = hound::WavSpec {
            channels,
            sample_rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        for sample in samples {
            writer.write_sample(*sample).unwrap();
        }
        writer.finalize().unwrap();
        path
    }

    fn read_samples(wav: &Path) -> Result<Vec<f32>, String> {
        open_samples(wav)?.samples.collect::<Result<_, _>>().map_err(|err| err.to_string())
    }

    fn pieces_of(sound: &[f32], size: usize) -> Vec<(usize, Vec<f32>)> {
        let mut pieces = Vec::new();
        let samples = sound.to_vec().into_iter().map(Ok);
        in_pieces(Box::new(samples), size, &mut |piece, start| {
            pieces.push((start, piece.to_vec()));
            Ok(())
        })
        .unwrap();
        pieces
    }

    #[test]
    fn a_long_recording_is_cut_where_nobody_talks() {
        // 150 seconds of noise with a silence of half a second every 20.
        let quiet = |at: usize| at % 320_000 >= 312_000;
        let sound: Vec<f32> = (0..150 * 16_000)
            .map(|at| if quiet(at) { 0.0 } else if at % 2 == 0 { 0.5 } else { -0.5 })
            .collect();
        let pieces = pieces_of(&sound, PIECE);
        assert!(pieces.len() >= 5);
        assert!(pieces.iter().all(|(_, piece)| piece.len() <= PIECE));
        assert!(pieces.iter().all(|(start, _)| *start == 0 || quiet(*start)));
        // Nothing is lost or repeated.
        let whole: Vec<f32> = pieces.into_iter().flat_map(|(_, piece)| piece).collect();
        assert!(whole == sound);
    }

    #[test]
    fn a_short_recording_is_one_piece() {
        let sound = vec![0.1; 40_000];
        assert!(pieces_of(&sound, PIECE) == [(0, sound)]);
        // Too little for the engine, so it gets a second.
        assert_eq!(pieces_of(&[0.1; 10], PIECE)[0].1.len(), 16_000);
    }

    #[test]
    fn reads_16khz_mono_pcm_scaled_to_unit_range() {
        let path = write_pcm16("mono", 1, 16_000, &[0, 16_384, -32_768]);
        let samples = read_samples(&path);
        let _ = fs::remove_file(&path);
        assert_eq!(samples.unwrap(), vec![0.0, 0.5, -1.0]);
    }

    #[test]
    fn mixes_stereo_down_to_mono() {
        let path = write_pcm16("stereo", 2, 16_000, &[16_384, 0, -16_384, 16_384]);
        let samples = read_samples(&path);
        let _ = fs::remove_file(&path);
        assert_eq!(samples.unwrap(), vec![0.25, 0.0]);
    }

    #[test]
    fn rejects_audio_that_is_not_16khz() {
        let path = write_pcm16("rate", 1, 8_000, &[0, 0]);
        let err = read_samples(&path).unwrap_err();
        let _ = fs::remove_file(&path);
        assert!(err.contains("expected 16 kHz"), "{err}");
    }

    #[test]
    fn reads_float_samples_unchanged() {
        let path = temp_wav("float");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        writer.write_sample(0.25f32).unwrap();
        writer.write_sample(-0.5f32).unwrap();
        writer.finalize().unwrap();
        let samples = read_samples(&path);
        let _ = fs::remove_file(&path);
        assert_eq!(samples.unwrap(), vec![0.25, -0.5]);
    }

    #[test]
    fn rejects_sample_formats_it_does_not_read() {
        let path = temp_wav("pcm24");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        writer.write_sample(1i32).unwrap();
        writer.finalize().unwrap();
        let err = read_samples(&path).unwrap_err();
        let _ = fs::remove_file(&path);
        assert_eq!(err, "unsupported WAV sample format");
    }

    #[test]
    fn an_unset_model_path_means_the_managed_copy() {
        assert!(pack_from_env(None).managed);
        assert!(pack_from_env(Some(OsString::new())).managed);
        let custom = pack_from_env(Some(OsString::from("custom/model.gguf")));
        assert!(!custom.managed);
        assert_eq!(custom.model, PathBuf::from("custom/model.gguf"));
    }

    #[test]
    fn a_missing_custom_model_is_an_error_not_a_download() {
        let absent = PathBuf::from("no-such-dir/absent.gguf");
        let custom = Pack {
            model: absent.clone(),
            managed: false,
        };
        let err = missing_unmanaged_error(&custom).expect("a missing custom model is an error");
        assert!(err.contains("absent.gguf"), "{err}");
        let managed = Pack {
            model: absent,
            managed: true,
        };
        assert!(missing_unmanaged_error(&managed).is_none());
    }

    #[test]
    fn engine_output_round_trips_words_and_errors() {
        let words: Result<Vec<Word>, String> =
            Ok(vec![word("tab\there", 0.25, 0.75), word("end.", 1.5, 2.0)]);
        let decoded = decode_engine_output(&encode_engine_output(&words)).unwrap();
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].w, "tab here");
        assert_eq!((decoded[0].start, decoded[0].end), (0.25, 0.75));
        assert_eq!(decoded[1].w, "end.");
        let failed: Result<Vec<Word>, String> = Err("boom\nagain".into());
        let message = decode_engine_output(&encode_engine_output(&failed)).unwrap_err();
        assert_eq!(message, "boom again");
        assert!(decode_engine_output("garbage").is_err());
    }

    #[test]
    fn engine_reports_a_missing_recording_in_its_output() {
        let out = std::env::temp_dir().join(format!("vitral-subs-{}-engine.txt", std::process::id()));
        let code = run_engine_inner(
            Path::new("no-such-model.gguf"),
            &temp_wav("absent"),
            &out,
        );
        let text = fs::read_to_string(&out).unwrap_or_default();
        let _ = fs::remove_file(&out);
        assert_eq!(code, 0);
        let message = decode_engine_output(&text).unwrap_err();
        assert!(message.contains("cannot read"), "{message}");
    }

    const HELPER_ENV: &str = "VITRAL_SUBS_TEST_ENGINE";

    /// Starts an engine process and cancels it: it must stop at once and leave nothing
    /// running. The test binary runs this same test again as the engine stand-in, and
    /// the stand-in sleeps where a real engine would be loading its model.
    #[test]
    fn cancel_stops_the_engine_process() {
        if std::env::var_os(HELPER_ENV).is_some() {
            std::thread::sleep(Duration::from_secs(60));
            return;
        }
        let exe = std::env::current_exe().unwrap();
        let mut child = crate::platform::command(exe)
            .args([
                "--exact",
                "subs::tests::cancel_stops_the_engine_process",
                "--nocapture",
            ])
            .env(HELPER_ENV, "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let trigger = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            trigger.store(true, Ordering::Relaxed);
        });
        let started = std::time::Instant::now();
        let outcome = supervise(&mut child, &cancel, &|| {});
        assert!(
            matches!(outcome, Err(ref err) if err == "cancelled"),
            "{outcome:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(10));
        assert!(child.try_wait().unwrap().is_some(), "the engine was reaped");
    }

    /// The engine must not outlive the app: it keeps running while the app holds the
    /// write end of its stdin, and exits at once when that end closes. The test binary
    /// runs this test again as the engine stand-in, which waits where a model would load.
    #[test]
    fn engine_result_rejects_partial_output_from_a_failed_engine() {
        let result: Result<Vec<Word>, String> = Ok(vec![Word {
            w: "hola".into(),
            start: 0.0,
            end: 0.5,
        }]);
        let text = encode_engine_output(&result);
        let err = engine_result(false, Some(3), &text, "model exploded\n").unwrap_err();
        assert!(err.contains("exit code 3"), "{err}");
        assert!(err.contains("model exploded"), "{err}");
    }

    #[test]
    fn engine_result_rejects_empty_output_even_on_success() {
        let err = engine_result(true, Some(0), "", "").unwrap_err();
        assert!(err.contains("stopped unexpectedly"), "{err}");
    }

    #[test]
    fn engine_result_surfaces_the_engine_error_record() {
        let failed: Result<Vec<Word>, String> = Err("cannot read /nope.wav".into());
        let text = encode_engine_output(&failed);
        let err = engine_result(true, Some(0), &text, "").unwrap_err();
        assert!(err.contains("cannot read"), "{err}");
    }

    #[test]
    fn engine_output_path_is_unique_and_not_beside_the_media() {
        let wav = temp_wav("outpath");
        let first = engine_output_path();
        let second = engine_output_path();
        assert_ne!(first, second);
        assert_ne!(first, wav.with_extension("words.txt"));
        let name = first.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("vitral-engine-"), "{name}");
    }

    #[test]
    fn cancelled_hash_check_keeps_the_file() {
        let path = temp_wav("hashcancel");
        fs::write(&path, b"model-bytes").unwrap();
        let cancel = AtomicBool::new(true);
        let err = check_sha256_cancellable(&path, "00", Some(&cancel)).unwrap_err();
        assert_eq!(err, "cancelled");
        assert!(path.is_file());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn engine_exits_when_the_app_goes_away() {
        if std::env::var_os(HELPER_ENV).is_some() {
            exit_with_app();
            std::thread::sleep(Duration::from_secs(60));
            return;
        }
        let exe = std::env::current_exe().unwrap();
        let mut child = crate::platform::command(exe)
            .args([
                "--exact",
                "subs::tests::engine_exits_when_the_app_goes_away",
                "--nocapture",
            ])
            .env(HELPER_ENV, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let app_end = child.stdin.take();
        std::thread::sleep(Duration::from_millis(500));
        assert!(child.try_wait().unwrap().is_none(), "the engine stopped early");
        drop(app_end);
        let started = std::time::Instant::now();
        while child.try_wait().unwrap().is_none() {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "the engine outlived the app"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
