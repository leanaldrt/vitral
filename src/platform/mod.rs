// Platform layer: the only place where Linux, Windows and macOS differ.
// Everything else in the application is shared code.
// SPDX-License-Identifier: GPL-3.0-or-later

pub mod gl;

use std::ffi::{c_char, c_int};
use std::path::PathBuf;

/// Per-user configuration folder for Vitral (settings, session, history).
/// The base directory comes from GLib, which follows each platform's convention
/// (XDG on Linux, the local application data folder on Windows).
pub fn config_dir() -> PathBuf {
    glib::user_config_dir().join("vitral")
}

/// Per-user data folder (Parakeet pack, temporary subtitle files).
pub fn data_dir() -> PathBuf {
    glib::user_data_dir().join("vitral")
}

/// Folder for screenshots: <Pictures>/Vitral on every platform.
pub fn pictures_dir() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Pictures)
        .unwrap_or_else(|| glib::home_dir().join("Pictures"))
        .join("Vitral")
}

/// Adds the executable suffix that the platform expects for a program name.
pub fn exe_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// libmpv refuses to start unless LC_NUMERIC is "C", while GTK wants the user
/// locale for every other category. Set the user locale first, then pin
/// LC_NUMERIC. The category numbers differ per C library, so they are chosen
/// per platform: glibc (Linux) numbers LC_NUMERIC=1 and LC_ALL=6, while the
/// BSD libc (macOS) and the Microsoft CRT (Windows) use LC_ALL=0, LC_NUMERIC=4.
pub fn init_locale() {
    unsafe extern "C" {
        fn setlocale(category: c_int, locale: *const c_char) -> *mut c_char;
    }
    #[cfg(target_os = "linux")]
    const CATEGORIES: (c_int, c_int) = (6, 1);
    #[cfg(not(target_os = "linux"))]
    const CATEGORIES: (c_int, c_int) = (0, 4);
    let (lc_all, lc_numeric) = CATEGORIES;
    unsafe {
        setlocale(lc_all, c"".as_ptr());
        setlocale(lc_numeric, c"C".as_ptr());
    }
}
