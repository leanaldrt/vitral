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

unsafe extern "C" {
    fn setlocale(category: c_int, locale: *const c_char) -> *mut c_char;
}

/// Category numbers of the C library this platform links against. glibc
/// (Linux) numbers LC_ALL=6 and LC_NUMERIC=1, while the BSD libc (macOS) and
/// the Microsoft CRT (Windows) use LC_ALL=0 and LC_NUMERIC=4.
#[cfg(target_os = "linux")]
const LC_ALL: c_int = 6;
#[cfg(target_os = "linux")]
const LC_NUMERIC: c_int = 1;
#[cfg(not(target_os = "linux"))]
const LC_ALL: c_int = 0;
#[cfg(not(target_os = "linux"))]
const LC_NUMERIC: c_int = 4;

/// Sets the user locale for every category except LC_NUMERIC, which stays "C"
/// because libmpv requires it (see `pin_numeric_locale`).
pub fn init_locale() {
    unsafe {
        setlocale(LC_ALL, c"".as_ptr());
    }
    pin_numeric_locale();
}

/// libmpv refuses to create an instance unless LC_NUMERIC is "C". Startup pins
/// it once, but library initialization that runs later (GTK, most likely) can
/// reset the locale, and on Windows the LC_NUMERIC environment variable does
/// not prevent that. Call this right before creating a libmpv handle.
pub fn pin_numeric_locale() {
    unsafe {
        setlocale(LC_NUMERIC, c"C".as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    #[test]
    fn numeric_locale_is_c_after_a_reset() {
        init_locale();
        // A library that resets the whole locale after startup.
        unsafe {
            setlocale(LC_ALL, c"".as_ptr());
        }
        pin_numeric_locale();
        let current = unsafe { setlocale(LC_NUMERIC, std::ptr::null()) };
        assert!(!current.is_null());
        let name = unsafe { CStr::from_ptr(current) };
        assert_eq!(name.to_bytes(), b"C");
    }
}
