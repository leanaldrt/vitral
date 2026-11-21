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
                let mut fbo: i32 = 0;
                unsafe {
                    crate::mpv::sys::glGetIntegerv(
                        crate::mpv::sys::GL_FRAMEBUFFER_BINDING,
                        &mut fbo,
                    );
                }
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
