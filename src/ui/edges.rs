// Window frame for GPU composition on Windows. GTK keeps a transparent margin
// around its windows for shadows and resizing, and an opaque surface shows that
// margin black, so the frame is turned off and the edges resize from here.
// SPDX-License-Identifier: GPL-3.0-or-later

use gtk::prelude::*;
use libadwaita as adw;
use std::cell::Cell;

/// Width in pixels of the strip along each edge that resizes the window.
const EDGE: f64 = 5.0;
/// Reach of a corner along both of its edges.
const CORNER: f64 = 14.0;

pub fn install(window: &adw::ApplicationWindow) {
    window.set_decorated(false);
    window.add_css_class("gpu-window");
    window.connect_realize(crate::platform::round_corners);
    round_popovers(window.upcast_ref());

    let motion = gtk::EventControllerMotion::new();
    motion.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let window = window.clone();
        let on_edge = Cell::new(false);
        motion.connect_motion(move |_, x, y| {
            let edge = edge_of(&window, x, y);
            if edge.is_none() && !on_edge.get() {
                return;
            }
            on_edge.set(edge.is_some());
            // Set on the surface: a cursor set on the window widget would be
            // hidden by the widgets that cover its edges.
            if let Some(surface) = window.surface() {
                let cursor = edge.and_then(|edge| gdk::Cursor::from_name(cursor_name(edge), None));
                surface.set_cursor(cursor.as_ref());
            }
        });
    }
    window.add_controller(motion);

    let press = gtk::GestureClick::new();
    press.set_button(gdk::BUTTON_PRIMARY);
    press.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let window = window.clone();
        press.connect_pressed(move |gesture, _, x, y| {
            let Some(edge) = edge_of(&window, x, y) else {
                return;
            };
            let Some(toplevel) = window.surface().and_downcast::<gdk::Toplevel>() else {
                return;
            };
            gesture.set_state(gtk::EventSequenceState::Claimed);
            toplevel.begin_resize(
                edge,
                gesture.device().as_ref(),
                gdk::BUTTON_PRIMARY as i32,
                x,
                y,
                gesture.current_event_time(),
            );
            gesture.reset();
        });
    }
    window.add_controller(press);
}

/// Rounds every popover below `widget`: each one is a window of its own. Their
/// arrows go, since the strip around an arrow would show black.
fn round_popovers(widget: &gtk::Widget) {
    if let Some(popover) = widget.downcast_ref::<gtk::Popover>() {
        popover.set_has_arrow(false);
        popover.connect_realize(crate::platform::round_corners);
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        round_popovers(&current);
        child = current.next_sibling();
    }
}

fn edge_of(window: &adw::ApplicationWindow, x: f64, y: f64) -> Option<gdk::SurfaceEdge> {
    if window.is_maximized() || window.is_fullscreen() {
        return None;
    }
    edge_at(x, y, f64::from(window.width()), f64::from(window.height()))
}

fn edge_at(x: f64, y: f64, width: f64, height: f64) -> Option<gdk::SurfaceEdge> {
    use gdk::SurfaceEdge::*;
    let on_edge = x < EDGE || y < EDGE || x >= width - EDGE || y >= height - EDGE;
    if !on_edge {
        return None;
    }
    let (west, east) = (x < CORNER, x >= width - CORNER);
    let (north, south) = (y < CORNER, y >= height - CORNER);
    Some(match (north, south, west, east) {
        (true, _, true, _) => NorthWest,
        (true, _, _, true) => NorthEast,
        (_, true, true, _) => SouthWest,
        (_, true, _, true) => SouthEast,
        (true, ..) => North,
        (_, true, ..) => South,
        (_, _, true, _) => West,
        _ => East,
    })
}

fn cursor_name(edge: gdk::SurfaceEdge) -> &'static str {
    use gdk::SurfaceEdge::*;
    match edge {
        NorthWest | SouthEast => "nwse-resize",
        NorthEast | SouthWest => "nesw-resize",
        North | South => "ns-resize",
        _ => "ew-resize",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdk::SurfaceEdge::*;

    #[test]
    fn edges_and_corners_resize_and_the_inside_does_not() {
        let at = |x, y| edge_at(x, y, 800.0, 600.0);
        assert_eq!(at(400.0, 300.0), None);
        assert_eq!(at(10.0, 10.0), None);
        assert_eq!(at(2.0, 300.0), Some(West));
        assert_eq!(at(798.0, 300.0), Some(East));
        assert_eq!(at(400.0, 1.0), Some(North));
        assert_eq!(at(400.0, 598.0), Some(South));
        assert_eq!(at(2.0, 10.0), Some(NorthWest));
        assert_eq!(at(790.0, 1.0), Some(NorthEast));
        assert_eq!(at(1.0, 595.0), Some(SouthWest));
        assert_eq!(at(799.0, 590.0), Some(SouthEast));
    }
}
