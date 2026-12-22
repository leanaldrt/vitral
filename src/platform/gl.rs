// OpenGL loader used by libmpv's render API. GTK creates the GL context, and
// WGL finds the functions (wglGetProcAddress, then the opengl32.dll exports).
// SPDX-License-Identifier: GPL-3.0-or-later

use std::ffi::{c_char, c_int, c_void};

/// Resolves an OpenGL function for the context that is current on this thread.
///
/// # Safety
/// The caller must run on the thread that owns a current GL context.
pub unsafe fn get_proc_address(name: *const c_char) -> *mut c_void {
    unsafe { imp::get_proc_address(name) }
}

/// Reads one integer GL state value, such as the framebuffer binding.
///
/// # Safety
/// The caller must run on the thread that owns a current GL context.
pub unsafe fn get_integer(pname: u32) -> i32 {
    let mut value: c_int = 0;
    unsafe { imp::get_integer(pname, &mut value) };
    value
}

mod imp {
    use super::*;

    #[link(name = "opengl32")]
    unsafe extern "system" {
        fn wglGetProcAddress(name: *const c_char) -> *mut c_void;
        fn glGetIntegerv(pname: u32, data: *mut c_int);
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleA(name: *const c_char) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    pub unsafe fn get_proc_address(name: *const c_char) -> *mut c_void {
        let address = unsafe { wglGetProcAddress(name) } as usize;
        // WGL reports failure with 0, 1, 2, 3 or -1, and returns no pointer
        // for the GL 1.1 core functions, which live in opengl32.dll itself.
        if matches!(address, 0 | 1 | 2 | 3) || address == usize::MAX {
            let module = unsafe { GetModuleHandleA(c"opengl32.dll".as_ptr()) };
            return unsafe { GetProcAddress(module, name) };
        }
        address as *mut c_void
    }

    pub unsafe fn get_integer(pname: u32, data: *mut c_int) {
        unsafe { glGetIntegerv(pname, data) }
    }
}
