// Everything that talks to Windows itself. The rest of the application only
// uses GTK and libmpv.
// SPDX-License-Identifier: GPL-3.0-or-later

pub mod gl;
pub mod hdr;
pub mod media_controls;

use crate::media::MediaKind;
use std::ffi::{c_char, c_int, c_void, OsStr};
use std::path::PathBuf;
use std::process::Command;

/// Per-user configuration folder for Vitral (settings, session, history).
/// GLib gives the local application data folder.
pub fn config_dir() -> PathBuf {
    glib::user_config_dir().join("vitral")
}

/// Per-user data folder (Parakeet pack, temporary subtitle files).
pub fn data_dir() -> PathBuf {
    glib::user_data_dir().join("vitral")
}

/// Folder for screenshots: <Pictures>/Vitral.
pub fn pictures_dir() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Pictures)
        .unwrap_or_else(|| glib::home_dir().join("Pictures"))
        .join("Vitral")
}

/// Adds the executable suffix to a program name.
pub fn exe_name(name: &str) -> String {
    format!("{name}.exe")
}

/// Path of a helper program. A copy that ships next to the app wins over PATH.
pub fn helper_program(name: &str) -> PathBuf {
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(exe_name(name))))
        .filter(|bundled| bundled.is_file());
    if let Some(bundled) = bundled {
        return bundled;
    }
    PathBuf::from(exe_name(name))
}

/// Command for curl, preferring the bundled copy and pointing it at the
/// bundled CA file. MSYS2's curl computes its default CA path from the
/// installation prefix (parent of its bin/ dir), which does not match the
/// flat bundle layout, so without CURL_CA_BUNDLE it exits with
/// CURLE_SSL_CACERT (77) before any download. The env var is libcurl's
/// documented override.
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

/// A `Command` for a helper program. Windows opens a terminal for each console
/// program started by a windowed app unless told not to.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// Windows builds use the GUI subsystem, so no terminal opens with the app.
/// When it is started from one, join it so the command line modes and the
/// diagnostics are still printed there. Attaching replaces the standard
/// handles, so output already sent to a file or a pipe is put back.
pub fn attach_parent_console() {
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

unsafe extern "C" {
    fn setlocale(category: c_int, locale: *const c_char) -> *mut c_char;
}

/// Category numbers of the Microsoft C library.
const LC_ALL: c_int = 0;
const LC_NUMERIC: c_int = 4;

/// Sets the user locale for every category except LC_NUMERIC, which stays "C"
/// because libmpv requires it (see `pin_numeric_locale`).
pub fn init_locale() {
    unsafe {
        setlocale(LC_ALL, c"".as_ptr());
    }
    pin_numeric_locale();
}

/// Turns on GTK's Direct Composition support, which GTK 4.24 ships disabled.
/// Without it GTK cannot use any GPU renderer on Windows: each video frame is
/// copied to main memory and the window is blended on the CPU. Call this
/// before GTK starts. A GDK_DEBUG that is already set wins, so setting it
/// to an empty value turns this off.
pub fn enable_gpu_composition() {
    if std::env::var_os("GDK_DEBUG").is_none() {
        std::env::set_var("GDK_DEBUG", "dcomp");
    }
}

/// True when the window is drawn by the GPU. Those surfaces are
/// opaque: whatever GTK leaves transparent shows up black, shadows included.
pub fn gpu_composition() -> bool {
    std::env::var("GDK_DEBUG").is_ok_and(|value| value.contains("dcomp"))
}

/// The window that Windows knows `widget` by, once it is realized.
pub fn window_handle(widget: &impl gtk::glib::object::IsA<gtk::Native>) -> Option<*mut c_void> {
    use glib::translate::ToGlibPtr;
    use gtk::prelude::NativeExt;
    unsafe extern "C" {
        // Exported by GTK itself, which is already linked.
        fn gdk_win32_surface_get_handle(surface: *mut c_void) -> *mut c_void;
    }
    let surface = widget.surface()?;
    let surface: *mut gdk::ffi::GdkSurface = surface.to_glib_none().0;
    // SAFETY: the surface is alive for the call, and on Windows every
    // GdkSurface is a win32 surface with a window handle.
    let window = unsafe { gdk_win32_surface_get_handle(surface.cast()) };
    (!window.is_null()).then_some(window)
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct MonitorInfo {
    size: u32,
    monitor: Rect,
    /// Without the taskbar.
    work: Rect,
    flags: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetWindowRect(window: *mut c_void, rect: *mut Rect) -> i32;
    fn MonitorFromWindow(window: *mut c_void, flags: u32) -> *mut c_void;
    fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfo) -> i32;
    fn SetWindowPos(
        window: *mut c_void,
        after: *mut c_void,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
}

const SWP_NOSIZE: u32 = 0x1;
const SWP_NOMOVE: u32 = 0x2;
const SWP_NOZORDER: u32 = 0x4;
const SWP_NOACTIVATE: u32 = 0x10;

/// Keeps the window over those of other apps, or stops doing it.
pub fn keep_above(widget: &impl gtk::glib::object::IsA<gtk::Native>, above: bool) {
    const HWND_TOPMOST: isize = -1;
    const HWND_NOTOPMOST: isize = -2;
    let Some(window) = window_handle(widget) else { return };
    let after = if above { HWND_TOPMOST } else { HWND_NOTOPMOST } as *mut c_void;
    // SAFETY: a plain user32 call with a live window.
    unsafe {
        SetWindowPos(window, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// Where the top left corner of the window is, in pixels of the screen.
pub fn window_place(widget: &impl gtk::glib::object::IsA<gtk::Native>) -> Option<(i32, i32)> {
    let mut rect = Rect::default();
    // SAFETY: a live window and a valid pointer.
    let known = unsafe { GetWindowRect(window_handle(widget)?, &mut rect) } != 0;
    known.then_some((rect.left, rect.top))
}

/// Where the window has to be to sit at the bottom right of its screen.
pub fn corner_place(widget: &impl gtk::glib::object::IsA<gtk::Native>) -> Option<(i32, i32)> {
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const MARGIN: i32 = 24;
    let window = window_handle(widget)?;
    let mut rect = Rect::default();
    let mut info = MonitorInfo {
        size: size_of::<MonitorInfo>() as u32,
        monitor: Rect::default(),
        work: Rect::default(),
        flags: 0,
    };
    // SAFETY: a live window, valid pointers, and a structure that tells its size.
    let known = unsafe {
        GetWindowRect(window, &mut rect) != 0
            && GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut info) != 0
    };
    known.then(|| {
        let x = info.work.right - (rect.right - rect.left) - MARGIN;
        let y = info.work.bottom - (rect.bottom - rect.top) - MARGIN;
        (x.max(info.work.left), y.max(info.work.top))
    })
}

pub fn move_window(widget: &impl gtk::glib::object::IsA<gtk::Native>, (x, y): (i32, i32)) {
    let Some(window) = window_handle(widget) else { return };
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    // SAFETY: a plain user32 call with a live window.
    unsafe {
        SetWindowPos(window, std::ptr::null_mut(), x, y, 0, 0, flags);
    }
}

/// Gives the window a new size, in the units of GTK. On Windows, GTK itself takes
/// `set_default_size` only before the window is on screen.
pub fn resize_window(window: &impl gtk::glib::object::IsA<gtk::Window>, (width, height): (i32, i32)) {
    use gtk::prelude::WidgetExt;
    let window = window.as_ref();
    let mut rect = Rect::default();
    let Some(handle) = window_handle(window) else { return };
    let scale = window.scale_factor();
    // SAFETY: plain user32 calls with a live window and a valid pointer.
    unsafe {
        if GetWindowRect(handle, &mut rect) == 0 {
            return;
        }
        // What surrounds the content stays as it is.
        let width = rect.right - rect.left + (width - window.width()) * scale;
        let height = rect.bottom - rect.top + (height - window.height()) * scale;
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(handle, std::ptr::null_mut(), 0, 0, width, height, flags);
    }
}

/// Asks Windows 11 to round the corners of `widget`'s own window, in place of
/// the corners GTK can only draw on a transparent surface. Earlier versions of
/// Windows ignore it and keep square corners.
pub fn round_corners(widget: &impl gtk::glib::object::IsA<gtk::Native>) {
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            window: *mut c_void,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    static DWMWCP_ROUND: u32 = 2;

    let Some(window) = window_handle(widget) else {
        return;
    };
    // SAFETY: a plain call with a live window and a value of the given size.
    unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const DWMWCP_ROUND).cast(),
            size_of::<u32>() as u32,
        );
    }
}

/// Makes what `socket` sends to everybody leave by the network of `address`. A PC can
/// be in several, and Windows would choose a single one of them.
pub fn multicast_from(socket: &std::net::UdpSocket, address: std::net::Ipv4Addr) {
    use std::os::windows::io::AsRawSocket;
    #[link(name = "ws2_32")]
    unsafe extern "system" {
        fn setsockopt(socket: usize, level: i32, name: i32, value: *const u8, size: i32) -> i32;
    }
    const IPPROTO_IP: i32 = 0;
    const IP_MULTICAST_IF: i32 = 9;
    let address = address.octets();
    // SAFETY: a live socket and a value of the given size.
    let result = unsafe {
        setsockopt(socket.as_raw_socket() as usize, IPPROTO_IP, IP_MULTICAST_IF, address.as_ptr(), 4)
    };
    if result != 0 {
        eprintln!("Vitral: cannot choose the network: {}", std::io::Error::last_os_error());
    }
}

/// The first language in the list of the Windows settings, such as "es-AR". The
/// language of Windows itself can be another one.
pub fn preferred_language() -> Option<String> {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            key: *mut c_void,
            path: *const u16,
            name: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut c_void,
            size: *mut u32,
        ) -> i32;
    }
    const HKEY_CURRENT_USER: *mut c_void = 0x8000_0001_u32 as i32 as isize as *mut c_void;
    const RRF_RT_REG_MULTI_SZ: u32 = 0x20;
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let path = wide(r"Control Panel\International\User Profile");
    let name = wide("Languages");
    let mut list = [0_u16; 256];
    let mut size = size_of_val(&list) as u32;
    // SAFETY: valid pointers, and `size` is the size of the buffer.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            path.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_MULTI_SZ,
            std::ptr::null_mut(),
            list.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let listed = (result == 0)
        .then(|| list.split(|unit| *unit == 0).next().map(String::from_utf16_lossy))
        .flatten()
        .filter(|language| !language.is_empty());
    listed.or_else(|| glib::language_names().first().map(ToString::to_string))
}

/// What playback needs Windows to keep on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Awake {
    No,
    /// The PC, while the screen may turn off.
    System,
    Screen,
}

impl Awake {
    pub fn during(kind: Option<MediaKind>, playing: bool) -> Self {
        match kind {
            Some(MediaKind::Image) | None => Self::No,
            Some(_) if !playing => Self::No,
            Some(MediaKind::Audio) => Self::System,
            Some(_) => Self::Screen,
        }
    }
}

/// Holds off sleep and the screen saver until the next call. Windows ties the
/// request to the calling thread, so call it from the main thread only.
/// Returns the flags that were in force before.
pub fn keep_awake(awake: Awake) -> u32 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }
    const ES_SYSTEM_REQUIRED: u32 = 0x1;
    const ES_DISPLAY_REQUIRED: u32 = 0x2;
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    let needed = match awake {
        Awake::No => 0,
        Awake::System => ES_SYSTEM_REQUIRED,
        Awake::Screen => ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
    };
    // SAFETY: a plain kernel32 call.
    unsafe { SetThreadExecutionState(ES_CONTINUOUS | needed) }
}

/// libmpv refuses to create an instance unless LC_NUMERIC is "C". Startup pins
/// it once, but library initialization that runs later (GTK, most likely) can
/// reset the locale, and the LC_NUMERIC environment variable does not prevent
/// that. Call this right before creating a libmpv handle.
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
    fn only_playing_media_keeps_the_pc_awake() {
        assert_eq!(Awake::during(Some(MediaKind::Video), true), Awake::Screen);
        assert_eq!(Awake::during(Some(MediaKind::Audio), true), Awake::System);
        assert_eq!(Awake::during(Some(MediaKind::Video), false), Awake::No);
        assert_eq!(Awake::during(Some(MediaKind::Image), true), Awake::No);
        assert_eq!(Awake::during(None, true), Awake::No);

        // Each call answers with what Windows held until then.
        keep_awake(Awake::Screen);
        assert_eq!(keep_awake(Awake::System) & 0x3, 0x3);
        assert_eq!(keep_awake(Awake::No) & 0x3, 0x1);
        assert_eq!(keep_awake(Awake::No) & 0x3, 0x0);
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
