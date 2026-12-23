// Auto-hide for the header and the playback bar: both go away after a short
// time without input and come back as soon as the user does something.
// SPDX-License-Identifier: GPL-3.0-or-later

use gtk::prelude::*;
use libadwaita as adw;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const IDLE_HIDE: Duration = Duration::from_millis(2400);

pub struct AutoHide {
    header: adw::HeaderBar,
    controls: gtk::Box,
    menus: Vec<gtk::MenuButton>,
    last_activity: Cell<Instant>,
    pointer_on_bar: Cell<bool>,
    engaged: Cell<bool>,
}

impl AutoHide {
    /// Watches the window for activity and both bars for a resting pointer.
    /// `menus` are the buttons in either bar whose open menu must keep the bars.
    pub fn install(
        window: &adw::ApplicationWindow,
        header: &adw::HeaderBar,
        controls: &gtk::Box,
        menus: &[&gtk::MenuButton],
        interactives: &[&gtk::Widget],
    ) -> Rc<Self> {
        let this = Rc::new(Self {
            header: header.clone(),
            controls: controls.clone(),
            menus: menus.iter().map(|menu| (*menu).clone()).collect(),
            last_activity: Cell::new(Instant::now()),
            pointer_on_bar: Cell::new(false),
            engaged: Cell::default(),
        });
        // Dragging a slider (seek, volume) is continuous activity even
        // though the pointer barely moves and the child gesture swallows
        // the motion events the window controller would otherwise see.
        for widget in interactives {
            if let Some(scale) = widget.downcast_ref::<gtk::Scale>() {
                let this = this.clone();
                scale.connect_value_changed(move |_| this.wake());
            }
            if let Some(button) = widget.downcast_ref::<gtk::ScaleButton>() {
                let this = this.clone();
                button.connect_value_changed(move |_, _| this.wake());
            }
        }
        this.watch_bar(header);
        this.watch_bar(controls);
        this.watch_window(window);
        this
    }

    /// Periodic check, driven by the playback timer. `over_media` is true while
    /// the picture of a loaded file is on screen: only then may the header go,
    /// because elsewhere it is how files are opened and the window is closed.
    pub fn tick(&self, over_media: bool) {
        let menu_open = self
            .menus
            .iter()
            .any(|menu| menu.popover().is_some_and(|popover| popover.is_visible()));
        let held = self.pointer_on_bar.get() || self.engaged.get() || menu_open;
        let idle = self.last_activity.get().elapsed();
        if let Some((controls, header)) = bars_after(idle, held, over_media) {
            self.show(controls, header);
        }
    }

    fn wake(&self) {
        self.last_activity.set(Instant::now());
        self.show(true, true);
    }

    /// Hidden bars stay in place and only turn transparent. A bar that slides
    /// in or is built again loses a click made while it comes back.
    fn show(&self, controls: bool, header: bool) {
        fade(&self.controls, controls);
        fade(&self.header, header);
    }

    fn watch_bar(self: &Rc<Self>, bar: &impl IsA<gtk::Widget>) {
        let motion = gtk::EventControllerMotion::new();
        let this = self.clone();
        motion.connect_enter(move |_, _, _| {
            this.pointer_on_bar.set(true);
            this.last_activity.set(Instant::now());
        });
        let this = self.clone();
        motion.connect_leave(move |_| {
            this.pointer_on_bar.set(false);
            this.last_activity.set(Instant::now());
        });
        bar.add_controller(motion);
        // Press-and-hold on any bar control (slider drags included) keeps
        // the bars up until release, however slowly the value changes.
        // Raw events, not a click gesture: a slider claims the press, which
        // cancels any gesture on the bar before it can report the release.
        let press = gtk::EventControllerLegacy::new();
        press.set_propagation_phase(gtk::PropagationPhase::Capture);
        let this = self.clone();
        press.connect_event(move |_, event| {
            if let Some(engaged) = engaged_after(event.event_type()) {
                this.engaged.set(engaged);
                this.wake();
            }
            glib::Propagation::Proceed
        });
        bar.add_controller(press);
    }

    fn watch_window(self: &Rc<Self>, window: &adw::ApplicationWindow) {
        let motion = gtk::EventControllerMotion::new();
        let this = self.clone();
        let last_position = Cell::new((-1.0_f64, -1.0_f64));
        motion.connect_motion(move |motion, x, y| {
            // Moving the window by its header hands the pointer to the system,
            // which keeps the release; motion with no button down ends the hold.
            if !motion
                .current_event_state()
                .contains(gdk::ModifierType::BUTTON1_MASK)
            {
                this.engaged.set(false);
            }
            // Some compositors/engines emit repeated motion at the same
            // coordinates; only real movement keeps the bars alive.
            if last_position.get() != (x, y) {
                last_position.set((x, y));
                this.wake();
            }
        });
        window.add_controller(motion);

        // Clicks, keys, scrolling and touch count as activity too.
        let input = gtk::EventControllerLegacy::new();
        input.set_propagation_phase(gtk::PropagationPhase::Capture);
        let this = self.clone();
        input.connect_event(move |_, event| {
            if matches!(
                event.event_type(),
                gdk::EventType::ButtonPress
                    | gdk::EventType::KeyPress
                    | gdk::EventType::Scroll
                    | gdk::EventType::TouchBegin
            ) {
                this.wake();
            }
            glib::Propagation::Proceed
        });
        window.add_controller(input);
    }
}

fn fade(bar: &impl IsA<gtk::Widget>, shown: bool) {
    if shown {
        bar.remove_css_class("faded");
    } else {
        bar.add_css_class("faded");
    }
}

/// Whether a bar is being held after an event on it, or `None` if the event
/// does not change that.
fn engaged_after(event: gdk::EventType) -> Option<bool> {
    match event {
        gdk::EventType::ButtonPress | gdk::EventType::TouchBegin => Some(true),
        gdk::EventType::ButtonRelease
        | gdk::EventType::TouchEnd
        | gdk::EventType::TouchCancel
        | gdk::EventType::GrabBroken => Some(false),
        _ => None,
    }
}

/// Visibility of (playback bar, header) after `idle` without input, or `None`
/// to leave both as they are. `held` means the pointer rests on a bar or one
/// of their menus is open.
fn bars_after(idle: Duration, held: bool, over_media: bool) -> Option<(bool, bool)> {
    if held {
        Some((true, true))
    } else if idle > IDLE_HIDE {
        Some((false, !over_media))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_holds_the_bars_until_it_ends_or_is_cancelled() {
        use gdk::EventType::*;
        assert_eq!(engaged_after(ButtonPress), Some(true));
        assert_eq!(engaged_after(TouchBegin), Some(true));
        for end in [ButtonRelease, TouchEnd, TouchCancel, GrabBroken] {
            assert_eq!(engaged_after(end), Some(false));
        }
        assert_eq!(engaged_after(MotionNotify), None);
    }

    #[test]
    fn idle_bars_leave_the_picture_but_keep_the_header_elsewhere() {
        let idle = IDLE_HIDE + Duration::from_millis(1);
        assert_eq!(bars_after(idle, false, true), Some((false, false)));
        assert_eq!(bars_after(idle, false, false), Some((false, true)));
        assert_eq!(bars_after(idle, true, true), Some((true, true)));
        assert_eq!(bars_after(IDLE_HIDE, false, true), None);
    }
}
