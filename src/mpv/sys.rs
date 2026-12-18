// Raw FFI for libmpv (client API + OpenGL render API).
// SPDX-License-Identifier: GPL-3.0-or-later

use std::ffi::{c_char, c_int, c_void};

pub enum MpvHandle {}
pub enum MpvRenderContext {}

pub type RenderUpdateFn = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
pub struct MpvOpenglInitParams {
    pub get_proc_address: Option<
        unsafe extern "C" fn(ctx: *mut c_void, name: *const c_char) -> *mut c_void,
    >,
    pub get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
pub struct MpvOpenglFbo {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}

#[repr(C)]
pub struct MpvRenderParam {
    pub type_: c_int,
    pub data: *mut c_void,
}

pub const MPV_RENDER_PARAM_INVALID: c_int = 0;
pub const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
pub const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
pub const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
pub const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;

pub const MPV_EVENT_NONE: c_int = 0;
pub const MPV_EVENT_END_FILE: c_int = 7;
pub const MPV_END_FILE_REASON_ERROR: c_int = 4;

#[repr(C)]
pub struct MpvEvent {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

/// Leading fields of `mpv_event_end_file`; it is only read through a pointer
/// that libmpv owns, so the trailing fields are not needed.
#[repr(C)]
pub struct MpvEventEndFile {
    pub reason: c_int,
    pub error: c_int,
}

pub const MPV_FORMAT_FLAG: c_int = 3;
pub const MPV_FORMAT_DOUBLE: c_int = 5;

#[link(name = "mpv")]
extern "C" {
    pub fn mpv_error_string(error: c_int) -> *const c_char;

    pub fn mpv_create() -> *mut MpvHandle;
    pub fn mpv_initialize(ctx: *mut MpvHandle) -> c_int;
    pub fn mpv_terminate_destroy(ctx: *mut MpvHandle);
    pub fn mpv_set_option_string(
        ctx: *mut MpvHandle,
        name: *const c_char,
        data: *const c_char,
    ) -> c_int;
    pub fn mpv_command(ctx: *mut MpvHandle, args: *const *const c_char) -> c_int;
    pub fn mpv_set_property_string(
        ctx: *mut MpvHandle,
        name: *const c_char,
        data: *const c_char,
    ) -> c_int;
    pub fn mpv_get_property_string(ctx: *mut MpvHandle, name: *const c_char) -> *mut c_char;
    pub fn mpv_get_property(
        ctx: *mut MpvHandle,
        name: *const c_char,
        format: c_int,
        data: *mut c_void,
    ) -> c_int;
    pub fn mpv_free(data: *mut c_void);
    pub fn mpv_wait_event(ctx: *mut MpvHandle, timeout: f64) -> *mut MpvEvent;

    pub fn mpv_render_context_create(
        res: *mut *mut MpvRenderContext,
        mpv: *mut MpvHandle,
        params: *mut MpvRenderParam,
    ) -> c_int;
    pub fn mpv_render_context_render(
        ctx: *mut MpvRenderContext,
        params: *mut MpvRenderParam,
    ) -> c_int;
    pub fn mpv_render_context_free(ctx: *mut MpvRenderContext);
    pub fn mpv_render_context_set_update_callback(
        ctx: *mut MpvRenderContext,
        callback: Option<RenderUpdateFn>,
        callback_ctx: *mut c_void,
    );
}

pub const GL_FRAMEBUFFER_BINDING: u32 = 0x8CA6;
