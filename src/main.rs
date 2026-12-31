// Vitral — video, audio and image player with a folder playlist.
// Copyright (C) 2026 Vitral contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// A desktop app, not a console program: Windows must not open a terminal.
#![windows_subsystem = "windows"]

mod cast;
mod clips;
mod app;
mod dialogue;
mod history;
mod i18n;
mod media;
mod mpv;
mod opensubtitles;
mod platform;
mod playlist_file;
mod positions;
mod repeated;
mod series;
mod session;
mod settings;
mod sites;
mod subs;
mod translate;
mod ui;
mod updates;
mod voices;

fn main() -> glib::ExitCode {
    // The subtitle engine runs as its own process, so a cancel can kill it (see
    // subs::transcribe). It answers before any window or console setup.
    let raw: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if raw.get(1).and_then(|arg| arg.to_str()) == Some(subs::ENGINE_FLAG) {
        if let [_, _, model, wav, out] = raw.as_slice() {
            std::process::exit(subs::run_engine(
                std::path::Path::new(model),
                std::path::Path::new(wav),
                std::path::Path::new(out),
            ));
        }
        std::process::exit(2);
    }

    platform::attach_parent_console();

    // libmpv refuses to start unless LC_NUMERIC is "C"; GTK may call
    // setlocale(LC_ALL, "") during init, so pin it in the environment too.
    std::env::set_var("LC_NUMERIC", "C");
    platform::init_locale();
    platform::enable_gpu_composition();

    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(position) = args.iter().position(|arg| arg == "--check-media") {
        let files = &args[position + 1..];
        if files.is_empty() {
            eprintln!("usage: vitral --check-media <file>...");
            return glib::ExitCode::FAILURE;
        }
        return check_media(files);
    }
    if let Some(position) = args.iter().position(|arg| arg == "--generate-subtitles") {
        let Some(media) = args.get(position + 1) else {
            eprintln!("usage: vitral --generate-subtitles <media file>");
            return glib::ExitCode::FAILURE;
        };
        return generate_subtitles(media);
    }
    if let Some(position) = args.iter().position(|arg| arg == "--translate-subtitles") {
        let Some(media) = args.get(position + 1) else {
            eprintln!("usage: vitral --translate-subtitles <media file> [language]");
            return glib::ExitCode::FAILURE;
        };
        return translate_subtitles(media, args.get(position + 2).map(String::as_str));
    }

    app::run()
}

fn check_media(files: &[String]) -> glib::ExitCode {
    let mut failures = 0;
    for file in files {
        let player = match mpv::Player::new_probe() {
            Ok(player) => player,
            Err(err) => {
                eprintln!("FAIL {file}: {err}");
                failures += 1;
                continue;
            }
        };
        if let Err(err) = player.load_file(file, "replace") {
            eprintln!("FAIL {file}: {err}");
            failures += 1;
            continue;
        }
        if !wait_for_file(&player) {
            eprintln!("FAIL {file}: the engine did not open the file");
            failures += 1;
            continue;
        }
        let format = player.get_string("file-format").unwrap_or_default();
        let video = player.get_string("video-codec").unwrap_or_default();
        let audio = player.get_string("audio-codec").unwrap_or_default();
        let duration = player.get_f64("duration").unwrap_or(0.0);
        println!(
            "OK   {file} | format={format} | video={video} | audio={audio} | duration={duration:.2}"
        );
    }
    if failures > 0 {
        glib::ExitCode::FAILURE
    } else {
        glib::ExitCode::SUCCESS
    }
}

fn generate_subtitles(media: &str) -> glib::ExitCode {
    use std::sync::atomic::AtomicBool;
    let pack = subs::pack();
    if !subs::pack_ready(&pack) {
        if let Some(err) = subs::missing_unmanaged_error(&pack) {
            eprintln!("{err}");
            return glib::ExitCode::FAILURE;
        }
        eprintln!(
            "Parakeet model not found.
  model: {}
Run the app and download it, or set VITRAL_PARAKEET_MODEL.",
            pack.model.display()
        );
        return glib::ExitCode::FAILURE;
    }
    let cancel = AtomicBool::new(false);
    let shown = std::cell::RefCell::new(ProgressText::default());
    let progress = |fraction: f64, status: &str| {
        eprint!("{}", shown.borrow_mut().update(fraction, status));
    };
    let srt = match subs::generate(&pack, std::path::Path::new(media), &cancel, &progress) {
        Ok(srt) => srt,
        Err(err) => {
            eprintln!("{}{err}", shown.borrow_mut().end_line());
            return glib::ExitCode::FAILURE;
        }
    };
    println!("{}", srt.display());
    glib::ExitCode::SUCCESS
}

/// Translates the first subtitle with text of a video, or the one beside it, to
/// `language` or else to the one of the preferences.
fn translate_subtitles(media: &str, language: Option<&str>) -> glib::ExitCode {
    let shown = std::cell::RefCell::new(ProgressText::default());
    let progress = |fraction: f64, status: &str| {
        eprint!("{}", shown.borrow_mut().update(fraction, status));
    };
    let target = match language {
        Some(language) => language.to_string(),
        None => settings::load().subtitle_language(),
    };
    let media = std::path::Path::new(media);
    let translated = mpv::Player::new_probe()
        .and_then(|player| {
            player.load_file(&media.to_string_lossy(), "replace")?;
            if !wait_for_file(&player) {
                return Err("the engine did not open the file".into());
            }
            let tracks = player.get_string("track-list").unwrap_or_default();
            translate::source(&tracks).ok_or_else(|| "this file has no subtitles with text".into())
        })
        .and_then(|source| {
            translate::translate(media, &source, &target, &Default::default(), &progress)
        });
    match translated {
        Ok(file) => {
            println!("{}", file.display());
            glib::ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("{}{err}", shown.borrow_mut().end_line());
            glib::ExitCode::FAILURE
        }
    }
}

/// Waits until the engine opened its file, or gives up.
fn wait_for_file(player: &mpv::Player) -> bool {
    for _ in 0..150 {
        if player.get_string("file-format").is_some() {
            return true;
        }
        if let Some(Err(_)) = player.file_ended() {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// The progress of `--generate-subtitles` as terminal text: one line per step, and a
/// percentage under the extraction, the only step whose real progress is known.
#[derive(Default)]
struct ProgressText {
    status: String,
    percent: Option<u32>,
}

impl ProgressText {
    fn update(&mut self, fraction: f64, status: &str) -> String {
        let mut text = String::new();
        if self.status != status {
            text.push_str(self.end_line());
            text.push_str(&format!("{status}…\n"));
            self.status = status.into();
        }
        if status == subs::EXTRACTING {
            let percent = (fraction / subs::EXTRACTION_SHARE * 100.0).round() as u32;
            if self.percent != Some(percent) {
                text.push_str(&format!("\r  {percent}%"));
                self.percent = Some(percent);
            }
        }
        text
    }

    /// Ends the line of the percentage, if one is open.
    fn end_line(&mut self) -> &'static str {
        if self.percent.take().is_some() {
            "\n"
        } else {
            ""
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_shows_the_extraction_percentage() {
        let mut shown = ProgressText::default();
        let half = subs::EXTRACTION_SHARE / 2.0;
        assert_eq!(shown.update(0.0, subs::EXTRACTING), "Extracting audio…\n\r  0%");
        assert_eq!(shown.update(half, subs::EXTRACTING), "\r  50%");
        assert_eq!(shown.update(half, subs::EXTRACTING), "");
        assert_eq!(shown.update(0.25, "Transcribing"), "\nTranscribing…\n");
        assert_eq!(shown.update(0.7, "Transcribing"), "");
        assert_eq!(shown.end_line(), "");
    }
}
