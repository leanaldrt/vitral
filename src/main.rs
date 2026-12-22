// Vitral — video, audio and image player with a folder playlist.
// Copyright (C) 2026 Vitral contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// A desktop app, not a console program: Windows must not open a terminal.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod history;
mod media;
mod mpv;
mod opensubtitles;
mod mpris;
mod platform;
mod session;
mod settings;
mod subs;
mod ui;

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
    platform::init_bundled_resources();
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
        let mut loaded = false;
        for _ in 0..75 {
            if player.get_string("file-format").is_some() {
                loaded = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        if !loaded {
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
    let status = std::cell::RefCell::new(String::new());
    let progress = |_: f64, now: &str| {
        if *status.borrow() != now {
            eprintln!("{now}…");
            status.replace(now.into());
        }
    };
    let srt = match subs::generate(&pack, std::path::Path::new(media), &cancel, &progress) {
        Ok(srt) => srt,
        Err(err) => {
            eprintln!("{err}");
            return glib::ExitCode::FAILURE;
        }
    };
    println!("{}", srt.display());
    glib::ExitCode::SUCCESS
}
