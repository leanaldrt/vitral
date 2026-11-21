// Vitral — video, audio and image player with a folder playlist.
// Copyright (C) 2026 Vitral contributors
// SPDX-License-Identifier: GPL-3.0-or-later

mod app;
mod media;
mod mpv;
mod subs;
mod ui;

use std::ffi::{c_char, c_int};

fn main() -> glib::ExitCode {
    // libmpv refuses to start unless LC_NUMERIC is "C"; GTK may call
    // setlocale(LC_ALL, "") during init, so pin it in the environment too.
    std::env::set_var("LC_NUMERIC", "C");
    init_locale();

    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(position) = args.iter().position(|arg| arg == "--generate-subtitles") {
        let Some(media) = args.get(position + 1) else {
            eprintln!("usage: vitral --generate-subtitles <media file>");
            return glib::ExitCode::FAILURE;
        };
        return generate_subtitles(media);
    }

    app::run()
}

fn generate_subtitles(media: &str) -> glib::ExitCode {
    use std::sync::atomic::AtomicBool;
    let pack = subs::pack();
    if !subs::pack_ready(&pack) {
        eprintln!(
            "Parakeet pack not found.
  cli:   {}
  model: {}
Run the app and download it, or set VITRAL_PARAKEET_CLI and VITRAL_PARAKEET_MODEL.",
            pack.cli.display(),
            pack.model.display()
        );
        return glib::ExitCode::FAILURE;
    }
    let media_path = std::path::Path::new(media);
    let temp_dir = subs::data_dir().join("tmp");
    let _ = std::fs::create_dir_all(&temp_dir);
    let wav = temp_dir.join("audio.wav");
    let cancel = AtomicBool::new(false);
    eprintln!("Extracting audio…");
    if let Err(err) = subs::extract_wav(media_path, &wav, &cancel, &|progress| {
        eprint!("\r  {}%", (progress * 100.0).round());
    }) {
        eprintln!("
{err}");
        return glib::ExitCode::FAILURE;
    }
    eprintln!("
Transcribing with Parakeet Ultra…");
    let words = match subs::transcribe(&pack, &wav, &cancel, &|_| {}) {
        Ok(words) => words,
        Err(err) => {
            eprintln!("{err}");
            return glib::ExitCode::FAILURE;
        }
    };
    let srt = subs::subtitle_path(media_path);
    if let Err(err) = subs::write_srt(&srt, &words) {
        eprintln!("{err}");
        return glib::ExitCode::FAILURE;
    }
    if std::env::var_os("VITRAL_KEEP_WAV").is_none() {
        let _ = std::fs::remove_file(&wav);
    }
    println!("{}", srt.display());
    glib::ExitCode::SUCCESS
}

/// libmpv requires `LC_NUMERIC=C`, while GTK wants the user locale for the
/// rest of the categories. Set the user locale first and then pin LC_NUMERIC.
fn init_locale() {
    unsafe extern "C" {
        fn setlocale(category: c_int, locale: *const c_char) -> *mut c_char;
    }
    const LC_ALL: c_int = 6;
    const LC_NUMERIC: c_int = 1;
    unsafe {
        setlocale(LC_ALL, c"".as_ptr());
        setlocale(LC_NUMERIC, c"C".as_ptr());
    }
}
