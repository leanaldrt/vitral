// Video surface: GTK GLArea fed by libmpv's OpenGL render API.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::mpv::{Player, RenderContext};
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct VideoArea {
    pub widget: gtk::GLArea,
    _render: Rc<RefCell<Option<RenderContext>>>,
}

impl VideoArea {
    pub fn new(player: Rc<Player>) -> Self {
        let area = gtk::GLArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_auto_render(false);
        area.set_required_version(3, 3);

        let render: Rc<RefCell<Option<RenderContext>>> = Rc::new(RefCell::new(None));
        {
            let render = render.clone();
            let player = player.clone();
            area.connect_realize(move |area| {
                if let Some(context) = area.context() {
                    context.make_current();
                }
                if std::env::var_os("VITRAL_GL_DEBUG").is_some() {
                    // Diagnostic: which GL implementation/back-end GTK gave us
                    // and whether D3D11 interop extensions exist (decides if a
                    // zero-copy GPU-texture presentation path is even possible
                    // inside this GLArea without losing the GTK overlays).
                    unsafe {
                        let get_string: unsafe extern "system" fn(u32) -> *const u8 =
                            std::mem::transmute(crate::platform::gl::get_proc_address(
                                b"glGetString\0".as_ptr() as *const i8,
                            ));
                        for (name, code) in [
                            ("VERSION", 0x1F02u32),
                            ("VENDOR", 0x1F00),
                            ("RENDERER", 0x1F04),
                        ] {
                            let ptr = get_string(code);
                            if !ptr.is_null() {
                                eprintln!(
                                    "GL {name}: {}",
                                    std::ffi::CStr::from_ptr(ptr as *const i8).to_string_lossy()
                                );
                            }
                        }
                        let ext_ptr = get_string(0x1F03);
                        if !ext_ptr.is_null() {
                            let exts = std::ffi::CStr::from_ptr(ext_ptr as *const i8)
                                .to_string_lossy()
                                .to_lowercase();
                            for token in exts.split_whitespace() {
                                if token.contains("dx")
                                    || token.contains("interop")
                                    || token.contains("external")
                                    || token.contains("angle")
                                {
                                    eprintln!("GL EXT MATCH: {token}");
                                }
                            }
                        }
                    }
                }
                match RenderContext::new(&player, redraw_request(area)) {
                    Ok(context) => {
                        *render.borrow_mut() = Some(context);
                        area.queue_render();
                    }
                    Err(err) => eprintln!("Vitral: cannot create the mpv render context: {err}"),
                }
            });
        }

        {
            let render = render.clone();
            area.connect_render(move |area, _context| {
                let fbo = unsafe {
                    crate::platform::gl::get_integer(crate::mpv::sys::GL_FRAMEBUFFER_BINDING)
                };
                if let Some(context) = render.borrow().as_ref() {
                    let scale = area.scale_factor();
                    let width = area.width() * scale;
                    let height = area.height() * scale;
                    if let Err(err) = context.render(fbo, width, height) {
                        eprintln!("Vitral: render failed: {err}");
                    }
                }
                glib::Propagation::Stop
            });
        }

        area.connect_resize(|area, _width, _height| area.queue_render());

        Self {
            widget: area,
            _render: render,
        }
    }

}

/// Display refreshes without a new frame after which the area stops following
/// the frame clock (about a second at 60 Hz), so a paused player stays idle.
const QUIET_TICKS: u32 = 60;

/// Returns a callback for any thread that tells `area` there is a new frame.
/// While frames keep coming, the area checks for one on every display refresh.
/// The frame clock keeps running that way; starting it again for each frame
/// misses refreshes and drops frames.
fn redraw_request(area: &gtk::GLArea) -> impl Fn() + Send + Sync + 'static {
    let area: glib::SendWeakRef<gtk::GLArea> = area.downgrade().into();
    let new_frame = Arc::new(AtomicBool::new(false));
    let following = Arc::new(AtomicBool::new(false));
    move || {
        new_frame.store(true, Ordering::SeqCst);
        if following.swap(true, Ordering::SeqCst) {
            return;
        }
        let area = area.clone();
        let new_frame = new_frame.clone();
        let following = following.clone();
        glib::idle_add_full(glib::Priority::HIGH, move || {
            if let Some(area) = area.upgrade() {
                follow_frame_clock(&area, new_frame.clone(), following.clone());
            }
            glib::ControlFlow::Break
        });
    }
}

fn follow_frame_clock(
    area: &gtk::GLArea,
    new_frame: Arc<AtomicBool>,
    following: Arc<AtomicBool>,
) {
    let quiet = Cell::new(0);
    area.add_tick_callback(move |area, _clock| {
        if new_frame.swap(false, Ordering::SeqCst) {
            quiet.set(0);
            area.queue_render();
            return glib::ControlFlow::Continue;
        }
        quiet.set(quiet.get() + 1);
        if quiet.get() < QUIET_TICKS {
            return glib::ControlFlow::Continue;
        }
        following.store(false, Ordering::SeqCst);
        // A frame that arrived just before the store saw `following` still set
        // and asked for nothing, so take the area back for it.
        if new_frame.load(Ordering::SeqCst) && !following.swap(true, Ordering::SeqCst) {
            quiet.set(0);
            return glib::ControlFlow::Continue;
        }
        glib::ControlFlow::Break
    });
}
