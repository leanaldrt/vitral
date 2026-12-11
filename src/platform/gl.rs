// OpenGL loader used by libmpv's render API. GTK creates the GL context; each
// OS exposes its GL entry points differently:
//   Linux   -> EGL (GTK's Wayland/EGL context), as before.
//   Windows -> WGL (wglGetProcAddress, falling back to opengl32.dll exports).
//   macOS   -> the OpenGL framework, resolved with dlopen/dlsym.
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

#[cfg(target_os = "linux")]
mod imp {
    use super::*;

    #[link(name = "EGL")]
    unsafe extern "C" {
        fn eglGetProcAddress(name: *const c_char) -> *mut c_void;
    }

    #[link(name = "GL")]
    unsafe extern "C" {
        fn glGetIntegerv(pname: u32, data: *mut c_int);
    }

    pub unsafe fn get_proc_address(name: *const c_char) -> *mut c_void {
        unsafe { eglGetProcAddress(name) }
    }

    pub unsafe fn get_integer(pname: u32, data: *mut c_int) {
        unsafe { glGetIntegerv(pname, data) }
    }
}

#[cfg(windows)]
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

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::ffi::CStr;

    const OPENGL_FRAMEWORK: &CStr = c"/System/Library/Frameworks/OpenGL.framework/OpenGL";
    const RTLD_LAZY: c_int = 0x1;

    #[link(name = "OpenGL", kind = "framework")]
    unsafe extern "C" {
        fn glGetIntegerv(pname: u32, data: *mut c_int);
    }

    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    pub unsafe fn get_proc_address(name: *const c_char) -> *mut c_void {
        let handle = unsafe { dlopen(OPENGL_FRAMEWORK.as_ptr(), RTLD_LAZY) };
        if handle.is_null() {
            return std::ptr::null_mut();
        }
        unsafe { dlsym(handle, name) }
    }

    pub unsafe fn get_integer(pname: u32, data: *mut c_int) {
        unsafe { glGetIntegerv(pname, data) }
    }
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod imp {
    compile_error!("Vitral supports Linux, Windows and macOS only");
}
