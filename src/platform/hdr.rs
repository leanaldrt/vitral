// A place inside the window where libmpv draws by itself. GTK only hands Windows
// pictures of a common screen, while libmpv, with a window of its own, can use the
// whole brightness of an HDR one.
// SPDX-License-Identifier: GPL-3.0-or-later

use super::media_controls::{Guid, Object};
use std::ffi::c_void;
use std::sync::Once;

/// Left, top, width and height, in pixels of the window.
pub type Area = (i32, i32, i32, i32);

/// Two windows, one inside the other. The outer one cuts the picture where the
/// interface has to be seen, and the inner one, where libmpv puts its own, has the
/// size of the whole picture, so that it does not move when it is cut.
///
/// They live in a thread of their own: libmpv talks to its parent window while the
/// thread of the interface may be waiting for libmpv.
#[derive(Clone, Copy, Debug)]
pub struct Canvas {
    cut: isize,
    whole: isize,
}

#[repr(C)]
struct Class {
    size: u32,
    style: u32,
    procedure: unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize,
    class_extra: i32,
    window_extra: i32,
    instance: *mut c_void,
    icon: *mut c_void,
    cursor: *mut c_void,
    background: *mut c_void,
    menu: *const u16,
    name: *const u16,
    small_icon: *mut c_void,
}

#[repr(C)]
struct Message {
    window: *mut c_void,
    message: u32,
    wide: usize,
    long: isize,
    time: u32,
    point: [i32; 2],
    private: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(class: *const Class) -> u16;
    fn CreateWindowExW(
        extended: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: *mut c_void,
        menu: *mut c_void,
        instance: *mut c_void,
        data: *mut c_void,
    ) -> *mut c_void;
    fn DefWindowProcW(window: *mut c_void, message: u32, wide: usize, long: isize) -> isize;
    fn GetMessageW(message: *mut Message, window: *mut c_void, first: u32, last: u32) -> i32;
    fn DispatchMessageW(message: *const Message) -> isize;
    fn PostQuitMessage(code: i32);
    fn PostMessageW(window: *mut c_void, message: u32, wide: usize, long: isize) -> i32;
    fn SetTimer(window: *mut c_void, id: usize, wait: u32, call: *const c_void) -> usize;
    fn KillTimer(window: *mut c_void, id: usize) -> i32;
    fn RedrawWindow(
        window: *mut c_void,
        area: *const c_void,
        region: *mut c_void,
        flags: u32,
    ) -> i32;
    fn SetWindowPos(
        window: *mut c_void,
        after: *mut c_void,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
    fn MonitorFromWindow(window: *mut c_void, flags: u32) -> *mut c_void;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn GetStockObject(which: i32) -> *mut c_void;
}

#[link(name = "dxgi")]
unsafe extern "system" {
    fn CreateDXGIFactory1(iid: *const Guid, out: *mut *mut c_void) -> i32;
}

const WM_DESTROY: u32 = 0x2;
/// Sent by `place`, and read after the windows have moved.
const WM_PLACED: u32 = 0x8000;
const WM_TIMER: u32 = 0x113;
const SWP_NOACTIVATE: u32 = 0x10;
const SWP_SHOWWINDOW: u32 = 0x40;
const SWP_HIDEWINDOW: u32 = 0x80;
/// Does not wait for the thread of the window.
const SWP_ASYNCWINDOWPOS: u32 = 0x4000;

unsafe extern "system" fn procedure(
    window: *mut c_void,
    message: u32,
    wide: usize,
    long: isize,
) -> isize {
    if message == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    if message == WM_PLACED {
        // The bars that were there first have to finish fading out.
        SetTimer(window, 1, 500, std::ptr::null());
        return 0;
    }
    if message == WM_TIMER {
        KillTimer(window, 1);
        const RDW_INVALIDATE: u32 = 0x1;
        const RDW_ALLCHILDREN: u32 = 0x80;
        // A paused picture is not drawn again where it was covered unless it is asked.
        let flags = RDW_INVALIDATE | RDW_ALLCHILDREN;
        RedrawWindow(window, std::ptr::null(), std::ptr::null_mut(), flags);
        return 0;
    }
    DefWindowProcW(window, message, wide, long)
}

fn class() -> Vec<u16> {
    const BLACK_BRUSH: i32 = 4;
    static REGISTERED: Once = Once::new();
    let name: Vec<u16> = "VitralCanvas\0".encode_utf16().collect();
    REGISTERED.call_once(|| {
        // SAFETY: plain calls. The name only has to live during the call.
        unsafe {
            let class = Class {
                size: size_of::<Class>() as u32,
                style: 0,
                procedure,
                class_extra: 0,
                window_extra: 0,
                instance: GetModuleHandleW(std::ptr::null()),
                icon: std::ptr::null_mut(),
                cursor: std::ptr::null_mut(),
                background: GetStockObject(BLACK_BRUSH),
                menu: std::ptr::null(),
                name: name.as_ptr(),
                small_icon: std::ptr::null_mut(),
            };
            RegisterClassExW(&class);
        }
    });
    name
}

impl Canvas {
    /// Makes one inside `parent`, hidden. `done` runs in another thread.
    pub fn create(parent: *mut c_void, done: impl FnOnce(Option<Self>) + Send + 'static) {
        const WS_CHILD: u32 = 0x4000_0000;
        const WS_VISIBLE: u32 = 0x1000_0000;
        /// Whatever is done with the mouse goes to the window of GTK.
        const WS_DISABLED: u32 = 0x0800_0000;
        const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
        const WS_CLIPCHILDREN: u32 = 0x0200_0000;
        const WS_EX_NOPARENTNOTIFY: u32 = 0x4;
        let parent = parent as isize;
        std::thread::spawn(move || {
            let class = class();
            let style = WS_CHILD | WS_DISABLED | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;
            let make = |parent: isize, style: u32| {
                // SAFETY: a class that exists and a parent that Windows checks.
                unsafe {
                    CreateWindowExW(
                        WS_EX_NOPARENTNOTIFY,
                        class.as_ptr(),
                        std::ptr::null(),
                        style,
                        0,
                        0,
                        16,
                        16,
                        parent as *mut c_void,
                        std::ptr::null_mut(),
                        GetModuleHandleW(std::ptr::null()),
                        std::ptr::null_mut(),
                    ) as isize
                }
            };
            let cut = make(parent, style);
            let whole = if cut == 0 { 0 } else { make(cut, style | WS_VISIBLE) };
            if whole == 0 {
                eprintln!("Vitral: no window for HDR: {}", std::io::Error::last_os_error());
                return done(None);
            }
            done(Some(Self { cut, whole }));
            // SAFETY: the structure is only read after Windows fills it.
            unsafe {
                let mut message: Message = std::mem::zeroed();
                while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&message);
                }
            }
        });
    }

    /// What libmpv calls "wid".
    pub fn id(self) -> isize {
        self.whole
    }

    /// Puts the picture in `whole` and lets only its part `seen` show, or none.
    pub fn place(self, whole: Area, seen: Option<Area>) {
        let set = |window: isize, area: Area, flags: u32| {
            let (x, y, width, height) = area;
            let flags = flags | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            // SAFETY: a plain call; Windows checks the window.
            unsafe {
                SetWindowPos(window as *mut c_void, std::ptr::null_mut(), x, y, width, height, flags);
            }
        };
        let Some(seen) = seen else {
            // Out of sight, and with its size, so that nothing is made again.
            return set(self.cut, (0, 0, 0, 0), SWP_HIDEWINDOW);
        };
        set(self.whole, (whole.0 - seen.0, whole.1 - seen.1, whole.2, whole.3), 0);
        set(self.cut, seen, SWP_SHOWWINDOW);
        // SAFETY: a plain call; Windows checks the window.
        unsafe { PostMessageW(self.cut as *mut c_void, WM_PLACED, 0, 0) };
    }
}

/// The start of `DXGI_OUTPUT_DESC1`, and room for the rest.
#[repr(C)]
struct Output {
    name: [u16; 32],
    place: [i32; 4],
    attached: i32,
    rotation: i32,
    monitor: *mut c_void,
    bits: u32,
    color_space: u32,
    colors: [f32; 8],
    luminance: [f32; 3],
}

/// Whether the screen where `window` is has HDR turned on in the settings of Windows.
pub fn screen_is_hdr(window: isize) -> bool {
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    // SAFETY: a plain call; Windows checks the window.
    let monitor = unsafe { MonitorFromWindow(window as *mut c_void, MONITOR_DEFAULTTONEAREST) };
    outputs().iter().any(|output| output.monitor == monitor && output.is_hdr())
}

impl Output {
    fn is_hdr(&self) -> bool {
        /// `DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020`.
        const PQ: u32 = 12;
        self.color_space == PQ
    }
}

/// Every screen of every graphics card.
fn outputs() -> Vec<Output> {
    const IID_FACTORY: Guid =
        Guid(0x770aae78, 0xf26f, 0x4dba, [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87]);
    const IID_OUTPUT_6: Guid =
        Guid(0x068346e8, 0xaaec, 0x4b84, [0xad, 0xd7, 0x13, 0x7f, 0x51, 0x3f, 0x77, 0xa1]);
    /// Positions in the function tables, from dxgi.h and dxgi1_6.h.
    const ENUM_ADAPTERS_1: usize = 12;
    const ENUM_OUTPUTS: usize = 7;
    const GET_DESC_1: usize = 27;
    type Enumerate = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
    type Describe = unsafe extern "system" fn(*mut c_void, *mut Output) -> i32;

    let mut found = Vec::new();
    // SAFETY: the tables and the types are those of the headers of Windows, and each
    // object is released when it goes out of scope.
    unsafe {
        let Ok(factory) = Object::from_call(|out| CreateDXGIFactory1(&IID_FACTORY, out)) else {
            return found;
        };
        let every = |from: &Object, index: usize| {
            let next: Enumerate = from.method(index);
            let next = |at| Object::from_call(|out| next(from.0, at, out)).ok();
            (0..32).map_while(next).collect::<Vec<Object>>()
        };
        for adapter in every(&factory, ENUM_ADAPTERS_1) {
            for output in every(&adapter, ENUM_OUTPUTS) {
                // Windows 10 before 2018 does not have it, nor HDR to speak of.
                let Ok(output) = output.query(&IID_OUTPUT_6) else { continue };
                let describe: Describe = output.method(GET_DESC_1);
                let mut about: Output = std::mem::zeroed();
                if describe(output.0, &mut about) >= 0 {
                    found.push(about);
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screens_are_described() {
        assert_eq!(size_of::<Output>(), 152);
        for output in outputs() {
            assert!(!output.monitor.is_null());
            assert!(output.place[2] > output.place[0] && output.place[3] > output.place[1]);
            assert!(output.color_space < 32);
        }
        // Without a window it is the main screen, and the answer depends on it.
        let _ = screen_is_hdr(0);
    }
}
