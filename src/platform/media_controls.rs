// The media panel of Windows: what plays, with its picture, and the buttons of
// that panel, of the keyboard and of headphones. The system interfaces are
// called through their function tables; the numbers are positions in those
// tables, from windows.media.h.
// SPDX-License-Identifier: GPL-3.0-or-later

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Play,
    Pause,
    Stop,
    Next,
    Previous,
}

/// `MediaPlaybackStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Closed = 0,
    Playing = 3,
    Paused = 4,
}

/// What the panel says about the current file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub music: bool,
    pub title: String,
    pub artist: String,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);

const IID_UNKNOWN: Guid = Guid(0, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
/// Tells that an object may be called from any thread.
const IID_AGILE: Guid =
    Guid(0x94ea2b94, 0xe9cc, 0x49e0, [0xc0, 0xff, 0xee, 0x64, 0xca, 0x8f, 0x5b, 0x90]);
const IID_CONTROLS: Guid =
    Guid(0x99fa3ff4, 0x1742, 0x42a6, [0x90, 0x2e, 0x08, 0x7d, 0x41, 0xf9, 0x65, 0xec]);
const IID_INTEROP: Guid =
    Guid(0xddb0472d, 0xc911, 0x4a1f, [0x86, 0xd9, 0xdc, 0x3d, 0x71, 0xa9, 0x5f, 0x5a]);
const IID_BUTTON_HANDLER: Guid =
    Guid(0x0557e996, 0x7b23, 0x5bae, [0xaa, 0x81, 0xea, 0x0d, 0x67, 0x11, 0x43, 0xa4]);
const IID_STREAM: Guid =
    Guid(0x905a0fe1, 0xbc53, 0x11df, [0x8c, 0x49, 0x00, 0x1e, 0x4f, 0xc6, 0x86, 0xda]);
const IID_STREAM_REFERENCES: Guid =
    Guid(0x857309dc, 0x3fbf, 0x4e7d, [0x98, 0x6f, 0xef, 0x3b, 0x1a, 0x07, 0xa9, 0x64]);

const CONTROLS_CLASS: &str = "Windows.Media.SystemMediaTransportControls";
const STREAM_REFERENCE_CLASS: &str = "Windows.Storage.Streams.RandomAccessStreamReference";

/// ISystemMediaTransportControlsInterop.
const GET_FOR_WINDOW: usize = 6;
/// ISystemMediaTransportControls.
const PUT_PLAYBACK_STATUS: usize = 7;
const GET_DISPLAY_UPDATER: usize = 8;
const PUT_IS_ENABLED: usize = 11;
const PUT_IS_PLAY_ENABLED: usize = 13;
const PUT_IS_STOP_ENABLED: usize = 15;
const PUT_IS_PAUSE_ENABLED: usize = 17;
const PUT_IS_PREVIOUS_ENABLED: usize = 25;
const PUT_IS_NEXT_ENABLED: usize = 27;
const ADD_BUTTON_PRESSED: usize = 32;
/// ISystemMediaTransportControlsDisplayUpdater.
const PUT_TYPE: usize = 7;
const PUT_THUMBNAIL: usize = 11;
const GET_MUSIC_PROPERTIES: usize = 12;
const GET_VIDEO_PROPERTIES: usize = 13;
const CLEAR_ALL: usize = 16;
const UPDATE: usize = 17;
/// IMusicDisplayProperties and IVideoDisplayProperties.
const PUT_TITLE: usize = 7;
const PUT_ARTIST: usize = 11;
const PUT_SUBTITLE: usize = 9;
/// IRandomAccessStreamReferenceStatics.
const CREATE_FROM_STREAM: usize = 8;
/// ISystemMediaTransportControlsButtonPressedEventArgs.
const GET_BUTTON: usize = 6;

#[link(name = "runtimeobject")]
unsafe extern "system" {
    fn RoInitialize(kind: i32) -> i32;
    fn RoGetActivationFactory(class: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> i32;
    fn WindowsCreateString(text: *const u16, length: u32, out: *mut *mut c_void) -> i32;
    fn WindowsDeleteString(text: *mut c_void) -> i32;
}

#[link(name = "shlwapi")]
unsafe extern "system" {
    fn SHCreateMemStream(data: *const u8, size: u32) -> *mut c_void;
}

#[link(name = "shcore")]
unsafe extern "system" {
    fn CreateRandomAccessStreamOverStream(
        stream: *mut c_void,
        options: i32,
        iid: *const Guid,
        out: *mut *mut c_void,
    ) -> i32;
}

/// The error code of a failed call.
pub(super) type Failure = i32;

fn check(result: i32) -> Result<(), Failure> {
    if result < 0 {
        Err(result)
    } else {
        Ok(())
    }
}

/// An owned reference to a system object.
pub(super) struct Object(pub *mut c_void);

impl Object {
    /// Runs a call that hands back an object.
    pub fn from_call(call: impl FnOnce(*mut *mut c_void) -> i32) -> Result<Self, Failure> {
        let mut object = std::ptr::null_mut();
        check(call(&mut object))?;
        if object.is_null() {
            return Err(-1);
        }
        Ok(Self(object))
    }

    /// The function at `index` of the object's table.
    ///
    /// # Safety
    /// `F` has to be the type of that function.
    pub unsafe fn method<F: Copy>(&self, index: usize) -> F {
        const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
        let table = *self.0.cast::<*const *const c_void>();
        std::mem::transmute_copy(&*table.add(index))
    }

    /// The same object through another of its interfaces.
    pub fn query(&self, iid: &Guid) -> Result<Self, Failure> {
        type Query =
            unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32;
        // SAFETY: the first function of every object.
        unsafe {
            let query: Query = self.method(0);
            Self::from_call(|out| query(self.0, iid, out))
        }
    }

    /// Calls a function that hands back an object and takes nothing.
    ///
    /// # Safety
    /// The function at `index` has to be one of those.
    unsafe fn get(&self, index: usize) -> Result<Self, Failure> {
        let get: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            self.method(index);
        Self::from_call(|out| get(self.0, out))
    }

    /// Calls a function that takes an enumeration value.
    ///
    /// # Safety
    /// The function at `index` has to be one of those.
    unsafe fn put_number(&self, index: usize, value: i32) -> Result<(), Failure> {
        let put: unsafe extern "system" fn(*mut c_void, i32) -> i32 = self.method(index);
        check(put(self.0, value))
    }

    /// # Safety
    /// The function at `index` has to take one boolean.
    unsafe fn put_flag(&self, index: usize, value: bool) -> Result<(), Failure> {
        let put: unsafe extern "system" fn(*mut c_void, u8) -> i32 = self.method(index);
        check(put(self.0, value.into()))
    }

    /// # Safety
    /// The function at `index` has to take one string.
    unsafe fn put_text(&self, index: usize, value: &str) -> Result<(), Failure> {
        let put: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32 = self.method(index);
        let text = Text::new(value)?;
        check(put(self.0, text.0))
    }

    /// # Safety
    /// The function at `index` has to take no arguments.
    unsafe fn call(&self, index: usize) -> Result<(), Failure> {
        let call: unsafe extern "system" fn(*mut c_void) -> i32 = self.method(index);
        check(call(self.0))
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: every object has `Release` at 2, and this reference is ours.
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = self.method(2);
            release(self.0);
        }
    }
}

/// A string of the Windows Runtime. The empty one is a null pointer.
struct Text(*mut c_void);

impl Text {
    fn new(value: &str) -> Result<Self, Failure> {
        let wide: Vec<u16> = value.encode_utf16().collect();
        let mut text = std::ptr::null_mut();
        // SAFETY: the call copies the characters.
        check(unsafe { WindowsCreateString(wide.as_ptr(), wide.len() as u32, &mut text) })?;
        Ok(Self(text))
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: created by `new` and not used after this.
        unsafe { WindowsDeleteString(self.0) };
    }
}

fn factory(class: &str, iid: &Guid) -> Result<Object, Failure> {
    let class = Text::new(class)?;
    // SAFETY: valid pointers for the length of the call.
    Object::from_call(|out| unsafe { RoGetActivationFactory(class.0, iid, out) })
}

pub struct MediaControls {
    controls: Object,
    display: Object,
}

impl MediaControls {
    /// Joins `window`, a top-level window of this process, to the panel.
    /// `on_button` runs on a thread of the system.
    pub fn new(
        window: *mut c_void,
        on_button: impl Fn(Button) + Send + Sync + 'static,
    ) -> Result<Self, i32> {
        // SAFETY: each table position is used with the type it has in
        // windows.media.h, and every object outlives the calls on it.
        unsafe {
            // Already done by GTK on its thread, which is fine.
            RoInitialize(0);
            let interop = factory(CONTROLS_CLASS, &IID_INTEROP)?;
            let get_for_window: unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *const Guid,
                *mut *mut c_void,
            ) -> i32 = interop.method(GET_FOR_WINDOW);
            let controls = Object::from_call(|out| {
                get_for_window(interop.0, window, &IID_CONTROLS, out)
            })?;
            let display = controls.get(GET_DISPLAY_UPDATER)?;

            let handler = Object(Handler::create(Box::new(on_button)));
            let add: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut i64) -> i32 =
                controls.method(ADD_BUTTON_PRESSED);
            let mut token = 0;
            check(add(controls.0, handler.0, &mut token))?;

            controls.put_flag(PUT_IS_PLAY_ENABLED, true)?;
            controls.put_flag(PUT_IS_PAUSE_ENABLED, true)?;
            controls.put_flag(PUT_IS_STOP_ENABLED, true)?;
            Ok(Self { controls, display })
        }
    }

    /// `Closed` takes the app out of the panel.
    pub fn set_status(&self, status: Status) -> Result<(), i32> {
        // SAFETY: see `new`.
        unsafe {
            self.controls.put_flag(PUT_IS_ENABLED, status != Status::Closed)?;
            self.controls.put_number(PUT_PLAYBACK_STATUS, status as i32)
        }
    }

    pub fn set_neighbours(&self, previous: bool, next: bool) -> Result<(), i32> {
        // SAFETY: see `new`.
        unsafe {
            self.controls.put_flag(PUT_IS_PREVIOUS_ENABLED, previous)?;
            self.controls.put_flag(PUT_IS_NEXT_ENABLED, next)
        }
    }

    /// Shows another file, without a picture until `set_picture`.
    pub fn show(&self, info: &Info) -> Result<(), i32> {
        const MUSIC: i32 = 1;
        const VIDEO: i32 = 2;
        // SAFETY: see `new`.
        unsafe {
            self.display.call(CLEAR_ALL)?;
            if info.music {
                self.display.put_number(PUT_TYPE, MUSIC)?;
                let music = self.display.get(GET_MUSIC_PROPERTIES)?;
                music.put_text(PUT_TITLE, &info.title)?;
                music.put_text(PUT_ARTIST, &info.artist)?;
            } else {
                self.display.put_number(PUT_TYPE, VIDEO)?;
                let video = self.display.get(GET_VIDEO_PROPERTIES)?;
                video.put_text(PUT_TITLE, &info.title)?;
                video.put_text(PUT_SUBTITLE, &info.artist)?;
            }
            self.display.call(UPDATE)
        }
    }

    /// Adds a picture, as the bytes of a PNG or JPEG file.
    pub fn set_picture(&self, file: &[u8]) -> Result<(), i32> {
        // SAFETY: see `new`; the stream copies the bytes.
        unsafe {
            let memory = SHCreateMemStream(file.as_ptr(), file.len() as u32);
            if memory.is_null() {
                return Err(-1);
            }
            let memory = Object(memory);
            let stream = Object::from_call(|out| {
                CreateRandomAccessStreamOverStream(memory.0, 0, &IID_STREAM, out)
            })?;
            let references = factory(STREAM_REFERENCE_CLASS, &IID_STREAM_REFERENCES)?;
            let create: unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *mut *mut c_void,
            ) -> i32 = references.method(CREATE_FROM_STREAM);
            let picture = Object::from_call(|out| create(references.0, stream.0, out))?;
            let put: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32 =
                self.display.method(PUT_THUMBNAIL);
            check(put(self.display.0, picture.0))?;
            self.display.call(UPDATE)
        }
    }
}

type OnButton = Box<dyn Fn(Button) + Send + Sync>;

/// The object that the system calls when a button is pressed.
#[repr(C)]
struct Handler {
    table: &'static HandlerTable,
    references: AtomicU32,
    on_button: OnButton,
}

#[repr(C)]
struct HandlerTable {
    query: unsafe extern "system" fn(*mut Handler, *const Guid, *mut *mut c_void) -> i32,
    add: unsafe extern "system" fn(*mut Handler) -> u32,
    release: unsafe extern "system" fn(*mut Handler) -> u32,
    invoke: unsafe extern "system" fn(*mut Handler, *mut c_void, *mut c_void) -> i32,
}

static HANDLER_TABLE: HandlerTable = HandlerTable {
    query: Handler::query,
    add: Handler::add,
    release: Handler::release,
    invoke: Handler::invoke,
};

impl Handler {
    fn create(on_button: OnButton) -> *mut c_void {
        Box::into_raw(Box::new(Self {
            table: &HANDLER_TABLE,
            references: AtomicU32::new(1),
            on_button,
        }))
        .cast()
    }

    unsafe extern "system" fn query(
        this: *mut Self,
        iid: *const Guid,
        out: *mut *mut c_void,
    ) -> i32 {
        const E_NOINTERFACE: i32 = 0x8000_4002_u32 as i32;
        if [IID_UNKNOWN, IID_AGILE, IID_BUTTON_HANDLER].contains(&*iid) {
            Self::add(this);
            *out = this.cast();
            0
        } else {
            *out = std::ptr::null_mut();
            E_NOINTERFACE
        }
    }

    unsafe extern "system" fn add(this: *mut Self) -> u32 {
        (*this).references.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn release(this: *mut Self) -> u32 {
        let left = (*this).references.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            drop(Box::from_raw(this));
        }
        left
    }

    unsafe extern "system" fn invoke(
        this: *mut Self,
        _sender: *mut c_void,
        event: *mut c_void,
    ) -> i32 {
        if event.is_null() {
            return 0;
        }
        // Borrowed for the call, so it must not be released here.
        let event = std::mem::ManuallyDrop::new(Object(event));
        let get: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
            event.method(GET_BUTTON);
        let mut number = -1;
        if get(event.0, &mut number) >= 0 {
            if let Some(button) = button_of(number) {
                ((*this).on_button)(button);
            }
        }
        0
    }
}

/// `SystemMediaTransportControlsButton`.
fn button_of(number: i32) -> Option<Button> {
    match number {
        0 => Some(Button::Play),
        1 => Some(Button::Pause),
        2 => Some(Button::Stop),
        6 => Some(Button::Next),
        7 => Some(Button::Previous),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PNG file of one pixel.
    const PIXEL: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x01\
        \x00\x00\x00\x01\x08\x00\x00\x00\x00\x3a\x7e\x9b\x55\x00\x00\x00\x0a\x49\x44\x41\
        \x54\x78\x9c\x63\xf8\x0f\x00\x01\x01\x01\x00\xb1\x38\xf6\x14\x00\x00\x00\x00\x49\
        \x45\x4e\x44\xae\x42\x60\x82";

    #[test]
    fn the_system_takes_what_plays_and_its_picture() {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn CreateWindowExW(
                extended: u32,
                class: *const u16,
                name: *const u16,
                style: u32,
                x: i32,
                y: i32,
                width: i32,
                height: i32,
                parent: *mut c_void,
                menu: *mut c_void,
                instance: *mut c_void,
                param: *mut c_void,
            ) -> *mut c_void;
            fn DestroyWindow(window: *mut c_void) -> i32;
        }
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let null = std::ptr::null_mut();
        // SAFETY: a plain hidden window of a system class.
        let window = unsafe {
            CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 1, 1, null, null, null, null)
        };
        assert!(!window.is_null());

        let controls = MediaControls::new(window, |_| {}).unwrap();
        for music in [true, false] {
            let info = Info {
                music,
                title: "Canción".into(),
                artist: String::new(),
            };
            controls.show(&info).unwrap();
            controls.set_picture(PIXEL).unwrap();
        }
        controls.set_neighbours(true, false).unwrap();
        controls.set_status(Status::Playing).unwrap();
        let status: i32 = unsafe {
            let get: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
                controls.controls.method(6);
            let mut status = -1;
            check(get(controls.controls.0, &mut status)).unwrap();
            status
        };
        assert_eq!(status, Status::Playing as i32);
        controls.set_status(Status::Closed).unwrap();
        drop(controls);
        unsafe { DestroyWindow(window) };
    }

    #[test]
    fn the_handler_answers_only_for_what_it_is() {
        let handler = Object(Handler::create(Box::new(|_| {})));
        let query: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
            unsafe { handler.method(0) };
        let same = Object::from_call(|out| unsafe { query(handler.0, &IID_BUTTON_HANDLER, out) });
        assert_eq!(same.unwrap().0, handler.0);
        assert!(Object::from_call(|out| unsafe { query(handler.0, &IID_STREAM, out) }).is_err());
        assert_eq!(button_of(6), Some(Button::Next));
        assert_eq!(button_of(3), None);
    }
}
