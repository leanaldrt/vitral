// The COM objects that Windows talks to: a class factory and the thumbnail
// provider it creates. The class is registered by installer/vitral.iss.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::mpv::frames::Frame;
use std::cell::RefCell;
use std::ffi::c_void;
use std::io::{self, Read, Seek, SeekFrom};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};

type Hresult = i32;
const S_OK: Hresult = 0;
const S_FALSE: Hresult = 1;
const E_NOINTERFACE: Hresult = 0x8000_4002_u32 as i32;
const E_POINTER: Hresult = 0x8000_4003_u32 as i32;
const E_FAIL: Hresult = 0x8000_4005_u32 as i32;
const E_UNEXPECTED: Hresult = 0x8000_FFFF_u32 as i32;
const CLASS_E_NOAGGREGATION: Hresult = 0x8004_0110_u32 as i32;
const CLASS_E_CLASSNOTAVAILABLE: Hresult = 0x8004_0111_u32 as i32;
const ERROR_ALREADY_INITIALIZED: Hresult = 0x8007_04DF_u32 as i32;

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct Guid(u32, u16, u16, [u8; 8]);

/// {6D0A7C52-3E0B-4C1F-9C39-5B1E8F2A47D6}, the same as in installer/vitral.iss.
const CLSID_THUMBNAILS: Guid =
    Guid(0x6D0A7C52, 0x3E0B, 0x4C1F, [0x9C, 0x39, 0x5B, 0x1E, 0x8F, 0x2A, 0x47, 0xD6]);
const IID_UNKNOWN: Guid = Guid(0, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_CLASS_FACTORY: Guid = Guid(1, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_INITIALIZE_WITH_STREAM: Guid =
    Guid(0xB824B49D, 0x22AC, 0x4161, [0xAC, 0x8A, 0x99, 0x16, 0xE8, 0xFA, 0x3F, 0x7F]);
const IID_THUMBNAIL_PROVIDER: Guid =
    Guid(0xE357FCCD, 0xA995, 0x4576, [0xB0, 0x1F, 0x23, 0x46, 0x30, 0x15, 0x4E, 0x96]);

#[repr(C)]
struct Unknown {
    query: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Hresult,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct FactoryTable {
    unknown: Unknown,
    create:
        unsafe extern "system" fn(*mut c_void, *mut c_void, *const Guid, *mut *mut c_void) -> Hresult,
    lock: unsafe extern "system" fn(*mut c_void, i32) -> Hresult,
}

#[repr(C)]
struct InitializeTable {
    unknown: Unknown,
    initialize: unsafe extern "system" fn(*mut c_void, *mut StreamObject, u32) -> Hresult,
}

#[repr(C)]
struct ThumbnailTable {
    unknown: Unknown,
    thumbnail: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void, *mut u32) -> Hresult,
}

/// The methods of `IStream` up to the last one that is used.
#[repr(C)]
struct StreamTable {
    unknown: Unknown,
    read: unsafe extern "system" fn(*mut StreamObject, *mut c_void, u32, *mut u32) -> Hresult,
    write: *const c_void,
    seek: unsafe extern "system" fn(*mut StreamObject, i64, u32, *mut u64) -> Hresult,
    others: [*const c_void; 6],
    stat: unsafe extern "system" fn(*mut StreamObject, *mut StreamFacts, u32) -> Hresult,
}

/// `STATSTG`. Only the name is read.
#[repr(C)]
struct StreamFacts {
    name: *mut u16,
    others: [u64; 9],
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(memory: *mut c_void);
}

#[repr(C)]
struct StreamObject {
    table: *const StreamTable,
}

/// A counted reference to the stream of the video.
struct Stream(*mut StreamObject);

impl Stream {
    /// The extension of the file name: some formats, such as TGA, have no mark
    /// of their own in the content.
    fn extension(&self) -> Option<String> {
        let mut facts = StreamFacts {
            name: ptr::null_mut(),
            others: [0; 9],
        };
        // SAFETY: a name that is not null ends with a zero and is ours to free.
        let name = unsafe {
            if ((*(*self.0).table).stat)(self.0, &mut facts, 0) < 0 || facts.name.is_null() {
                return None;
            }
            let length = (0..).take_while(|at| *facts.name.add(*at) != 0).count();
            let name = String::from_utf16_lossy(std::slice::from_raw_parts(facts.name, length));
            CoTaskMemFree(facts.name.cast());
            name
        };
        let (_, extension) = name.rsplit_once('.')?;
        let plain = extension.chars().all(|letter| letter.is_ascii_alphanumeric());
        plain.then(|| extension.to_ascii_lowercase())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: this is the reference taken in `initialize`.
        unsafe { ((*(*self.0).table).unknown.release)(self.0.cast()) };
    }
}

impl Read for Stream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let size = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let mut read = 0;
        let result =
            unsafe { ((*(*self.0).table).read)(self.0, buffer.as_mut_ptr().cast(), size, &mut read) };
        if result < 0 {
            return Err(io::Error::from_raw_os_error(result));
        }
        Ok(read as usize)
    }
}

impl Seek for Stream {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let (offset, origin) = match to {
            SeekFrom::Start(offset) => (offset as i64, 0),
            SeekFrom::Current(offset) => (offset, 1),
            SeekFrom::End(offset) => (offset, 2),
        };
        let mut position = 0;
        let result = unsafe { ((*(*self.0).table).seek)(self.0, offset, origin, &mut position) };
        if result < 0 {
            return Err(io::Error::from_raw_os_error(result));
        }
        Ok(position)
    }
}

/// One object with two interfaces: a pointer to either field stands for it.
#[repr(C)]
struct Provider {
    initialize: *const InitializeTable,
    thumbnail: *const ThumbnailTable,
    references: AtomicU32,
    stream: RefCell<Option<Stream>>,
}

static INITIALIZE: InitializeTable = InitializeTable {
    unknown: Unknown {
        query: provider_query,
        add_ref: provider_add_ref,
        release: provider_release,
    },
    initialize,
};

static THUMBNAIL: ThumbnailTable = ThumbnailTable {
    unknown: Unknown {
        query: second_query,
        add_ref: second_add_ref,
        release: second_release,
    },
    thumbnail,
};

/// The object that a pointer to its second interface belongs to.
unsafe fn first(this: *mut c_void) -> *mut c_void {
    this.cast::<*const c_void>().sub(1).cast()
}

unsafe extern "system" fn provider_query(
    this: *mut c_void,
    id: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    if out.is_null() || id.is_null() {
        return E_POINTER;
    }
    *out = match *id {
        IID_UNKNOWN | IID_INITIALIZE_WITH_STREAM => this,
        IID_THUMBNAIL_PROVIDER => this.cast::<*const c_void>().add(1).cast(),
        _ => {
            *out = ptr::null_mut();
            return E_NOINTERFACE;
        }
    };
    provider_add_ref(this);
    S_OK
}

unsafe extern "system" fn provider_add_ref(this: *mut c_void) -> u32 {
    (*this.cast::<Provider>()).references.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe extern "system" fn provider_release(this: *mut c_void) -> u32 {
    let left = (*this.cast::<Provider>()).references.fetch_sub(1, Ordering::AcqRel) - 1;
    if left == 0 {
        drop(Box::from_raw(this.cast::<Provider>()));
    }
    left
}

unsafe extern "system" fn second_query(
    this: *mut c_void,
    id: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    provider_query(first(this), id, out)
}

unsafe extern "system" fn second_add_ref(this: *mut c_void) -> u32 {
    provider_add_ref(first(this))
}

unsafe extern "system" fn second_release(this: *mut c_void) -> u32 {
    provider_release(first(this))
}

unsafe extern "system" fn initialize(
    this: *mut c_void,
    stream: *mut StreamObject,
    _mode: u32,
) -> Hresult {
    if stream.is_null() {
        return E_POINTER;
    }
    let Ok(mut slot) = (*this.cast::<Provider>()).stream.try_borrow_mut() else {
        return E_UNEXPECTED;
    };
    if slot.is_some() {
        return ERROR_ALREADY_INITIALIZED;
    }
    ((*(*stream).table).unknown.add_ref)(stream.cast());
    *slot = Some(Stream(stream));
    S_OK
}

unsafe extern "system" fn thumbnail(
    this: *mut c_void,
    size: u32,
    bitmap: *mut *mut c_void,
    alpha: *mut u32,
) -> Hresult {
    if bitmap.is_null() || alpha.is_null() {
        return E_POINTER;
    }
    *bitmap = ptr::null_mut();
    let provider = &*first(this).cast::<Provider>();
    let Some(mut stream) = provider.stream.try_borrow_mut().ok().and_then(|mut slot| slot.take())
    else {
        return E_UNEXPECTED;
    };
    let size = size.clamp(1, 4096) as i32;
    // A panic must not cross into Windows code.
    let frame = catch_unwind(AssertUnwindSafe(|| {
        let extension = stream.extension().unwrap_or_default();
        crate::thumbnail(&mut stream, &extension, size)
    }));
    let Some((picture, transparent)) = frame.ok().flatten().and_then(|frame| to_bitmap(&frame)) else {
        return E_FAIL;
    };
    const WTSAT_RGB: u32 = 1;
    const WTSAT_ARGB: u32 = 2;
    *bitmap = picture;
    *alpha = if transparent { WTSAT_ARGB } else { WTSAT_RGB };
    S_OK
}

#[repr(C)]
struct BitmapHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    compression: u32,
    image_size: u32,
    resolution: [i32; 2],
    colors: [u32; 2],
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateDIBSection(
        context: *mut c_void,
        header: *const BitmapHeader,
        usage: u32,
        bits: *mut *mut c_void,
        section: *mut c_void,
        offset: u32,
    ) -> *mut c_void;
}

/// The picture and whether parts of it are transparent. The caller owns it.
fn to_bitmap(frame: &Frame) -> Option<(*mut c_void, bool)> {
    let header = BitmapHeader {
        size: size_of::<BitmapHeader>() as u32,
        width: frame.width,
        // Negative: the first row is the top one.
        height: -frame.height,
        planes: 1,
        bits: 32,
        compression: 0,
        image_size: 0,
        resolution: [0; 2],
        colors: [0; 2],
    };
    let mut bits = ptr::null_mut();
    // SAFETY: on success `bits` holds width * height pixels of 4 bytes.
    unsafe {
        let bitmap =
            CreateDIBSection(ptr::null_mut(), &header, 0, &mut bits, ptr::null_mut(), 0);
        if bitmap.is_null() || bits.is_null() {
            return None;
        }
        let target = std::slice::from_raw_parts_mut(bits.cast::<u8>(), frame.pixels.len());
        for (to, from) in target.chunks_exact_mut(4).zip(frame.pixels.chunks_exact(4)) {
            to.copy_from_slice(&blended([from[0], from[1], from[2], from[3]]));
        }
        let transparent = frame.pixels.chunks_exact(4).any(|pixel| pixel[3] != 0xff);
        Some((bitmap, transparent))
    }
}

/// From RGBA to the order of Windows, with the colors scaled by the opacity.
fn blended([red, green, blue, opacity]: [u8; 4]) -> [u8; 4] {
    let scale = |color: u8| ((u32::from(color) * u32::from(opacity) + 127) / 255) as u8;
    [scale(blue), scale(green), scale(red), opacity]
}

/// It has no state, so one lasts as long as the library.
#[repr(C)]
struct Factory(&'static FactoryTable);

static FACTORY: Factory = Factory(&FactoryTable {
    unknown: Unknown {
        query: factory_query,
        add_ref: factory_count,
        release: factory_count,
    },
    create,
    lock,
});

unsafe extern "system" fn factory_query(
    this: *mut c_void,
    id: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    if out.is_null() || id.is_null() {
        return E_POINTER;
    }
    if [IID_UNKNOWN, IID_CLASS_FACTORY].contains(&*id) {
        *out = this;
        return S_OK;
    }
    *out = ptr::null_mut();
    E_NOINTERFACE
}

unsafe extern "system" fn factory_count(_this: *mut c_void) -> u32 {
    1
}

unsafe extern "system" fn create(
    _this: *mut c_void,
    outer: *mut c_void,
    id: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    if out.is_null() {
        return E_POINTER;
    }
    *out = ptr::null_mut();
    if !outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    let provider = Box::into_raw(Box::new(Provider {
        initialize: &INITIALIZE,
        thumbnail: &THUMBNAIL,
        references: AtomicU32::new(1),
        stream: RefCell::new(None),
    }));
    let result = provider_query(provider.cast(), id, out);
    provider_release(provider.cast());
    result
}

unsafe extern "system" fn lock(_this: *mut c_void, _lock: i32) -> Hresult {
    S_OK
}

#[no_mangle]
unsafe extern "system" fn DllGetClassObject(
    class: *const Guid,
    id: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    if class.is_null() || out.is_null() {
        return E_POINTER;
    }
    if *class != CLSID_THUMBNAILS {
        *out = ptr::null_mut();
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    factory_query(&FACTORY as *const Factory as *mut c_void, id, out)
}

/// libmpv and its libraries are not made to be unloaded, so they stay until the
/// host process ends, which it does on its own when it is idle.
#[no_mangle]
extern "system" fn DllCanUnloadNow() -> Hresult {
    S_FALSE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_colors_by_their_opacity() {
        assert_eq!(blended([10, 20, 30, 255]), [30, 20, 10, 255]);
        assert_eq!(blended([255, 100, 0, 128]), [0, 50, 128, 128]);
        assert_eq!(blended([255, 255, 255, 0]), [0, 0, 0, 0]);
    }
}
