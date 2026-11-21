// Vitral — video, audio and image player with a folder playlist.
// Copyright (C) 2026 Vitral contributors
// SPDX-License-Identifier: GPL-3.0-or-later

mod app;
mod media;
mod mpv;
mod ui;

use std::ffi::{c_char, c_int};

fn main() -> glib::ExitCode {
    // libmpv refuses to start unless LC_NUMERIC is "C"; GTK may call
    // setlocale(LC_ALL, "") during init, so pin it in the environment too.
    std::env::set_var("LC_NUMERIC", "C");
    init_locale();
    app::run()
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
