// Video surface: GTK GLArea fed by libmpv's OpenGL render API.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::mpv::{Player, RenderContext};
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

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
        let needs_render = Arc::new(AtomicBool::new(true));

        {
            let render = render.clone();
            let player = player.clone();
            let needs_render = needs_render.clone();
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
                match RenderContext::new(&player, needs_render.clone()) {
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

        {
            let area = area.clone();
            glib::timeout_add_local(Duration::from_millis(16), move || {
                if needs_render.swap(false, Ordering::AcqRel) {
                    area.queue_render();
                }
                glib::ControlFlow::Continue
            });
        }

        Self {
            widget: area,
            _render: render,
        }
    }

}
