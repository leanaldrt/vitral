// Lets libmpv read from Rust code instead of from a file or a URL.
// SPDX-License-Identifier: GPL-3.0-or-later

use super::{sys, Player};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::io::{Read, Seek, SeekFrom};

pub trait Source: Read + Seek + Send {}
impl<T: Read + Seek + Send> Source for T {}

/// Opens the address that follows `<protocol>://`. It runs on a libmpv thread.
pub type Opener = Box<dyn Fn(&str) -> Option<Box<dyn Source>> + Send + Sync>;

const FAILED: i64 = -1;

impl Player {
    /// Makes `<protocol>://<address>` play what `opener` returns for the address.
    pub fn serve(&self, protocol: &str, opener: Opener) -> Result<(), String> {
        let name = CString::new(protocol).map_err(|err| err.to_string())?;
        // The second box gives libmpv a thin pointer that stays valid when the list grows.
        let opener = Box::new(opener);
        // SAFETY: `openers` keeps the box until the handle is destroyed.
        self.check(unsafe {
            sys::mpv_stream_cb_add_ro(
                self.handle(),
                name.as_ptr(),
                &*opener as *const Opener as *mut c_void,
                open,
            )
        })?;
        self.openers.borrow_mut().push(opener);
        Ok(())
    }
}

unsafe extern "C" fn open(
    opener: *mut c_void,
    uri: *mut c_char,
    info: *mut sys::MpvStreamCbInfo,
) -> c_int {
    let opener = &*(opener as *const Opener);
    let uri = CStr::from_ptr(uri).to_string_lossy();
    let address = uri.split_once("://").map_or("", |(_, address)| address);
    let Some(source) = opener(address) else {
        return sys::MPV_ERROR_LOADING_FAILED;
    };
    let info = &mut *info;
    info.cookie = Box::into_raw(Box::new(source)).cast();
    info.read = Some(read);
    info.seek = Some(seek);
    info.size = Some(size);
    info.close = Some(close);
    0
}

unsafe fn source<'a>(cookie: *mut c_void) -> &'a mut dyn Source {
    &mut **(cookie as *mut Box<dyn Source>)
}

unsafe extern "C" fn read(cookie: *mut c_void, buffer: *mut c_char, size: u64) -> i64 {
    let buffer = std::slice::from_raw_parts_mut(buffer.cast::<u8>(), size as usize);
    source(cookie).read(buffer).map_or(FAILED, |read| read as i64)
}

unsafe extern "C" fn seek(cookie: *mut c_void, offset: i64) -> i64 {
    let offset = SeekFrom::Start(offset.max(0) as u64);
    source(cookie).seek(offset).map_or(FAILED, |position| position as i64)
}

unsafe extern "C" fn size(cookie: *mut c_void) -> i64 {
    let source = source(cookie);
    let size = source.stream_position().and_then(|position| {
        let size = source.seek(SeekFrom::End(0))?;
        source.seek(SeekFrom::Start(position))?;
        Ok(size)
    });
    size.map_or(FAILED, |size| size as i64)
}

unsafe extern "C" fn close(cookie: *mut c_void) {
    drop(Box::from_raw(cookie as *mut Box<dyn Source>));
}
