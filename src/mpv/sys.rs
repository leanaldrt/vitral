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
pub const MPV_EVENT_SET_PROPERTY_REPLY: c_int = 4;
pub const MPV_EVENT_COMMAND_REPLY: c_int = 5;
pub const MPV_EVENT_END_FILE: c_int = 7;
pub const MPV_EVENT_PLAYBACK_RESTART: c_int = 21;
pub const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;
pub const MPV_EVENT_HOOK: c_int = 25;
pub const MPV_ERROR_LOADING_FAILED: c_int = -13;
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

/// `name`, then the value in the format it was observed with. The value is
/// missing (format none) while the property is unavailable.
#[repr(C)]
pub struct MpvEventProperty {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct MpvEventHook {
    pub name: *const c_char,
    pub id: u64,
}

#[repr(C)]
pub struct MpvStreamCbInfo {
    pub cookie: *mut c_void,
    pub read: Option<unsafe extern "C" fn(*mut c_void, *mut c_char, u64) -> i64>,
    pub seek: Option<unsafe extern "C" fn(*mut c_void, i64) -> i64>,
    pub size: Option<unsafe extern "C" fn(*mut c_void) -> i64>,
    pub close: Option<unsafe extern "C" fn(*mut c_void)>,
    pub cancel: Option<unsafe extern "C" fn(*mut c_void)>,
}

pub type StreamOpenFn =
    unsafe extern "C" fn(*mut c_void, *mut c_char, *mut MpvStreamCbInfo) -> c_int;

pub const MPV_ERROR_EVENT_QUEUE_FULL: c_int = -1;

pub const MPV_FORMAT_STRING: c_int = 1;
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
    pub fn mpv_command_async(
        ctx: *mut MpvHandle,
        reply_userdata: u64,
        args: *const *const c_char,
    ) -> c_int;
    pub fn mpv_set_property_async(
        ctx: *mut MpvHandle,
        reply_userdata: u64,
        name: *const c_char,
        format: c_int,
        data: *mut c_void,
    ) -> c_int;
    pub fn mpv_observe_property(
        ctx: *mut MpvHandle,
        reply_userdata: u64,
        name: *const c_char,
        format: c_int,
    ) -> c_int;
    pub fn mpv_set_wakeup_callback(
        ctx: *mut MpvHandle,
        callback: Option<RenderUpdateFn>,
        data: *mut c_void,
    );
    pub fn mpv_hook_add(
        ctx: *mut MpvHandle,
        reply_userdata: u64,
        name: *const c_char,
        priority: c_int,
    ) -> c_int;
    pub fn mpv_hook_continue(ctx: *mut MpvHandle, id: u64) -> c_int;
    pub fn mpv_stream_cb_add_ro(
        ctx: *mut MpvHandle,
        protocol: *const c_char,
        user_data: *mut c_void,
        open: StreamOpenFn,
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
    pub fn mpv_render_context_update(ctx: *mut MpvRenderContext) -> u64;
    pub fn mpv_render_context_free(ctx: *mut MpvRenderContext);
    pub fn mpv_render_context_set_update_callback(
        ctx: *mut MpvRenderContext,
        callback: Option<RenderUpdateFn>,
        callback_ctx: *mut c_void,
    );
}

pub const GL_FRAMEBUFFER_BINDING: u32 = 0x8CA6;

// Software rendering: the frame lands in memory the caller owns, so it works on
// any thread and needs no window.
pub const MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;
pub const MPV_RENDER_PARAM_SW_SIZE: c_int = 17;
pub const MPV_RENDER_PARAM_SW_FORMAT: c_int = 18;
pub const MPV_RENDER_PARAM_SW_STRIDE: c_int = 19;
pub const MPV_RENDER_PARAM_SW_POINTER: c_int = 20;
pub const MPV_RENDER_UPDATE_FRAME: u64 = 1;
