// Platform layer: the only place where Linux, Windows and macOS differ.
// Everything else in the application is shared code.
// SPDX-License-Identifier: GPL-3.0-or-later

pub mod gl;

use std::ffi::{c_char, c_int, OsStr};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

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

/// Path of a helper program. Bundled copies win over PATH: Windows ships
/// ffmpeg.exe next to vitral.exe and curl.exe under bin/ (MSYS2 curl finds
/// its CA bundle relative to the prefix above bin/, so it cannot sit flat
/// next to the exe); the AppImage/.app ship helpers next to the binary.
pub fn helper_program(name: &str) -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for bundled in [dir.join(exe_name(name)), dir.join("bin").join(exe_name(name))] {
                if bundled.is_file() {
                    return bundled;
                }
            }
        }
    }
    PathBuf::from(exe_name(name))
}

/// Command for curl, preferring the bundled copy and pointing it at the
/// bundled CA file. MSYS2's curl computes its default CA path from the
/// installation prefix (parent of its bin/ dir), which does not match the
/// flat bundle layout, so without CURL_CA_BUNDLE it exits with
/// CURLE_SSL_CACERT (77) before any download. The env var is libcurl's
/// documented override and is harmless where no bundle file exists
/// (system curl on Linux/macOS keeps its default CA store).
pub fn curl_command() -> Command {
    let mut command = command(helper_program("curl"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for bundled in [
                dir.join("etc/ssl/certs/ca-bundle.crt"),
                dir.join("cacert.pem"),
            ] {
                if bundled.is_file() {
                    command.env("CURL_CA_BUNDLE", bundled);
                    break;
                }
            }
        }
    }
    command
}

/// A `Command` for a helper program (ffmpeg, curl). Windows
/// opens a terminal for each console program started by a windowed app unless
/// told not to.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Runs a helper program and returns its standard output, or `None` when it
/// fails, prints nothing or `cancelled` turns true (the program is killed then).
pub fn output_cancellable(command: &mut Command, cancelled: impl Fn() -> bool) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // Read while the program runs: a pipe holds only a few kilobytes, and a
    // program blocked on a full pipe never exits.
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).map(|_| bytes)
    });
    let status = loop {
        if cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(_) => break None,
        }
    };
    if !status?.success() {
        return None;
    }
    let bytes = reader.join().ok()?.ok()?;
    (!bytes.is_empty()).then_some(bytes)
}

/// Windows builds use the GUI subsystem, so no terminal opens with the app.
/// When it is started from one, join it so the command line modes and the
/// diagnostics are still printed there. Attaching replaces the standard
/// handles, so output already sent to a file or a pipe is put back.
pub fn attach_parent_console() {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn AttachConsole(process_id: u32) -> i32;
            fn GetStdHandle(which: u32) -> *mut c_void;
            fn SetStdHandle(which: u32, handle: *mut c_void) -> i32;
            fn GetFileType(handle: *mut c_void) -> u32;
        }
        const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
        const STD_OUTPUT_HANDLE: u32 = -11_i32 as u32;
        const STD_ERROR_HANDLE: u32 = -12_i32 as u32;
        const FILE_TYPE_DISK: u32 = 1;
        const FILE_TYPE_PIPE: u32 = 3;

        // SAFETY: plain kernel32 calls; the handles are only handed back.
        unsafe {
            let redirected = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| {
                let handle = GetStdHandle(which);
                let kept = matches!(GetFileType(handle), FILE_TYPE_DISK | FILE_TYPE_PIPE);
                kept.then_some((which, handle))
            });
            // Fails when there is no parent terminal, which is the normal case.
            if AttachConsole(ATTACH_PARENT_PROCESS) != 0 {
                for (which, handle) in redirected.into_iter().flatten() {
                    SetStdHandle(which, handle);
                }
            }
        }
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
/// Points GSettings at the schemas bundled inside the macOS app bundle
/// (`Contents/Resources/share/glib-2.0/schemas`, exe in `Contents/MacOS`).
/// No-op on other systems, when the environment already sets the directory,
/// or when the bundled directory is absent (dev builds use system schemas).
pub fn init_bundled_resources() {
    #[cfg(target_os = "macos")]
    {
        if std::env::var_os("GSETTINGS_SCHEMA_DIR").is_none() {
            if let Ok(exe) = std::env::current_exe() {
                if let Some(mac_os_dir) = exe.parent() {
                    let schemas = mac_os_dir.join("../Resources/share/glib-2.0/schemas");
                    if schemas.is_dir() {
                        std::env::set_var("GSETTINGS_SCHEMA_DIR", schemas);
                    }
                }
            }
        }
    }
}

/// Turns on GTK's Direct Composition support, which GTK 4.24 ships disabled.
/// Without it GTK cannot use any GPU renderer on Windows: each video frame is
/// copied to main memory and the window is blended on the CPU. Call this
/// before GTK starts. A GDK_DEBUG that is already set wins, so setting it
/// to an empty value turns this off.
pub fn enable_gpu_composition() {
    #[cfg(windows)]
    {
        if std::env::var_os("GDK_DEBUG").is_none() {
            std::env::set_var("GDK_DEBUG", "dcomp");
        }
    }
}

/// True when the window is drawn by the GPU on Windows. Those surfaces are
/// opaque: whatever GTK leaves transparent shows up black, shadows included.
pub fn gpu_composition() -> bool {
    cfg!(windows) && std::env::var("GDK_DEBUG").is_ok_and(|value| value.contains("dcomp"))
}

/// Asks Windows 11 to round the corners of `widget`'s own window, in place of
/// the corners GTK can only draw on a transparent surface. Earlier versions of
/// Windows ignore it and keep square corners.
pub fn round_corners(widget: &impl gtk::glib::object::IsA<gtk::Native>) {
    #[cfg(windows)]
    {
        use glib::translate::ToGlibPtr;
        use gtk::prelude::NativeExt;
        use std::ffi::c_void;
        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmSetWindowAttribute(
                window: *mut c_void,
                attribute: u32,
                value: *const c_void,
                size: u32,
            ) -> i32;
        }
        unsafe extern "C" {
            // Exported by GTK itself, which is already linked.
            fn gdk_win32_surface_get_handle(surface: *mut c_void) -> *mut c_void;
        }
        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        static DWMWCP_ROUND: u32 = 2;

        let Some(surface) = widget.surface() else {
            return;
        };
        let surface: *mut gdk::ffi::GdkSurface = surface.to_glib_none().0;
        // SAFETY: the surface is alive for the call, and on Windows every
        // GdkSurface is a win32 surface with a window handle.
        unsafe {
            let window = gdk_win32_surface_get_handle(surface.cast());
            DwmSetWindowAttribute(
                window,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const DWMWCP_ROUND).cast(),
                size_of::<u32>() as u32,
            );
        }
    }
    #[cfg(not(windows))]
    let _ = widget;
}

pub fn pin_numeric_locale() {
    unsafe {
        setlocale(LC_NUMERIC, c"C".as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;
    use std::time::Instant;

    const HELPER_ENV: &str = "VITRAL_TEST_OUTPUT_HELPER";
    const BIG_OUTPUT: usize = 1 << 20;

    /// This test binary again, running only `test` as a stand-in helper program.
    fn stand_in(test: &str) -> Command {
        let mut helper = command(std::env::current_exe().unwrap());
        helper
            .args(["--exact", test, "--nocapture"])
            .env(HELPER_ENV, "1");
        helper
    }

    /// A pipe holds far less than this output, so the program only finishes
    /// when its output is read while it runs.
    #[test]
    fn output_larger_than_the_pipe_does_not_hang() {
        if std::env::var_os(HELPER_ENV).is_some() {
            use std::io::Write as _;
            std::io::stdout().write_all(&vec![b'x'; BIG_OUTPUT]).unwrap();
            return;
        }
        let started = Instant::now();
        let output = output_cancellable(
            &mut stand_in("platform::tests::output_larger_than_the_pipe_does_not_hang"),
            || started.elapsed() > Duration::from_secs(10),
        );
        assert!(output.is_some_and(|bytes| bytes.len() >= BIG_OUTPUT));
    }

    #[test]
    fn cancelling_stops_the_helper_program() {
        if std::env::var_os(HELPER_ENV).is_some() {
            std::thread::sleep(Duration::from_secs(60));
            return;
        }
        let started = Instant::now();
        let output = output_cancellable(
            &mut stand_in("platform::tests::cancelling_stops_the_helper_program"),
            || started.elapsed() > Duration::from_millis(300),
        );
        assert!(output.is_none());
        assert!(started.elapsed() < Duration::from_secs(10));
    }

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
