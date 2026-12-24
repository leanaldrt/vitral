// Panels and hints that open inside the window. A GTK popover or tooltip is a
// window of its own on Windows and may end up outside the player, so these are
// children of the window instead and are placed again whenever it changes size.
// SPDX-License-Identifier: GPL-3.0-or-later

use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Space left between a panel and the borders of the window.
const MARGIN: i32 = 8;
/// Space between a panel and the button it belongs to.
const GAP: i32 = 6;
const HINT_DELAY: Duration = Duration::from_millis(500);

thread_local! {
    static HINTS: RefCell<Vec<Hint>> = const { RefCell::new(Vec::new()) };
}

/// The place over a window, or a dialog, where its panels and hints go.
#[derive(Clone)]
pub struct Popups {
    pub widget: gtk::Overlay,
    panels: Rc<RefCell<Vec<Popup>>>,
    /// Every hint of this place is shown in it.
    hint: gtk::Label,
}

/// A panel that shows while its button is active.
#[derive(Clone)]
pub struct Popup {
    card: gtk::ScrolledWindow,
    button: gtk::ToggleButton,
    /// Presses in here do not close the panel.
    area: gtk::Widget,
}

/// The label with the hints of one `Popups`.
#[derive(Clone)]
struct Hint {
    layer: glib::WeakRef<gtk::Overlay>,
    label: glib::WeakRef<gtk::Label>,
    target: Rc<RefCell<glib::WeakRef<gtk::Widget>>>,
}

impl Popups {
    pub fn new() -> Self {
        let widget = gtk::Overlay::new();
        let label = gtk::Label::new(None);
        label.add_css_class("hint");
        label.set_wrap(true);
        label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        label.set_max_width_chars(50);
        label.set_can_target(false);
        label.set_visible(false);
        widget.add_overlay(&label);

        let hint = Hint {
            layer: widget.downgrade(),
            label: label.downgrade(),
            target: Rc::default(),
        };
        HINTS.with_borrow_mut(|hints| {
            hints.retain(|hint| hint.layer.upgrade().is_some());
            hints.push(hint.clone());
        });

        let panels: Rc<RefCell<Vec<Popup>>> = Rc::default();
        {
            let panels = panels.clone();
            widget.connect_get_child_position(move |layer, child| {
                let anchor = if child.is::<gtk::Label>() {
                    hint.target.borrow().upgrade()?
                } else {
                    let panels = panels.borrow();
                    let popup = panels.iter().find(|popup| popup.card == *child)?;
                    popup.button.clone().upcast()
                };
                position(layer, &anchor, child)
            });
        }
        let this = Self { widget, panels, hint: label };
        let press = gtk::GestureClick::new();
        press.set_button(0);
        press.set_propagation_phase(gtk::PropagationPhase::Capture);
        {
            let panels = Rc::downgrade(&this.panels);
            press.connect_pressed(move |press, _, x, y| {
                let target =
                    press.widget().and_then(|layer| layer.pick(x, y, gtk::PickFlags::DEFAULT));
                let Some(panels) = panels.upgrade() else { return };
                if press_at(&panels.borrow().clone(), target.as_ref()) {
                    press.set_state(gtk::EventSequenceState::Claimed);
                }
            });
        }
        this.widget.add_controller(press);
        this
    }

    /// Adds a panel for `button`. Set what it shows with `set_child`.
    pub fn add(&self, button: &gtk::ToggleButton, area: &impl IsA<gtk::Widget>) -> Popup {
        let card = gtk::ScrolledWindow::new();
        card.add_css_class("popup");
        card.set_propagate_natural_width(true);
        card.set_propagate_natural_height(true);
        card.set_visible(false);
        self.widget.add_overlay(&card);
        // The last child is drawn over the rest: the hints of a panel's buttons
        // must not end up behind it.
        self.hint.insert_before(&self.widget, None::<&gtk::Widget>);
        let popup =
            Popup { card, button: button.clone(), area: area.clone().upcast() };
        self.panels.borrow_mut().push(popup.clone());

        let this = popup.clone();
        let all = self.panels.clone();
        button.connect_toggled(move |button| {
            if button.is_active() {
                let others: Vec<Popup> =
                    all.borrow().iter().filter(|popup| popup.button != *button).cloned().collect();
                for other in others {
                    other.close();
                }
                this.card.set_visible(true);
                this.card.child_focus(gtk::DirectionType::TabForward);
            } else {
                // Focus must not stay on something that is no longer shown.
                if this.card.focus_child().is_some() {
                    button.grab_focus();
                }
                this.card.set_visible(false);
            }
        });
        button.connect_unmap(|button| button.set_active(false));
        popup
    }

    pub fn any_open(&self) -> bool {
        self.panels.borrow().iter().any(Popup::is_open)
    }

    /// Closes the open panel and tells whether there was one.
    pub fn close(&self) -> bool {
        let open = self.panels.borrow().iter().find(|popup| popup.is_open()).cloned();
        if let Some(popup) = &open {
            popup.close();
        }
        open.is_some()
    }
}

impl Popup {
    pub fn set_child(&self, child: &impl IsA<gtk::Widget>) {
        self.card.set_child(Some(child));
    }

    pub fn is_open(&self) -> bool {
        self.button.is_active()
    }

    pub fn open(&self) {
        self.button.set_active(true);
    }

    pub fn close(&self) {
        self.button.set_active(false);
    }
}

/// Closes the panels that a press on `target` is out of, and tells whether the
/// press was only for that and must not reach what is under the pointer.
fn press_at(panels: &[Popup], target: Option<&gtk::Widget>) -> bool {
    let within = |parent: &gtk::Widget| {
        target.is_some_and(|it| it == parent || it.is_ancestor(parent))
    };
    let mut closed = false;
    let mut on_panel = false;
    for popup in panels {
        if within(popup.card.upcast_ref()) || within(&popup.area) {
            on_panel = true;
        } else if popup.is_open() {
            popup.close();
            closed = true;
        }
    }
    closed && !on_panel
}

/// Names a button that only has an icon, and shows the name as its hint.
pub fn name(widget: &impl IsA<gtk::Widget>, text: &'static str) {
    widget.upcast_ref::<gtk::Widget>().update_property(&[gtk::accessible::Property::Label(text)]);
    hint(widget, move || text.to_string());
}

/// Shows `text` next to `widget` while the pointer rests on it.
pub fn hint(widget: &impl IsA<gtk::Widget>, text: impl Fn() -> String + 'static) {
    let widget = widget.upcast_ref::<gtk::Widget>();
    let text = Rc::new(text);
    let timer: Rc<Cell<Option<glib::SourceId>>> = Rc::default();
    let stop = {
        let timer = timer.clone();
        move |widget: &gtk::Widget| {
            if let Some(timer) = timer.take() {
                timer.remove();
            }
            hide_hint(widget);
        }
    };

    let motion = gtk::EventControllerMotion::new();
    motion.connect_enter(move |motion, _, _| {
        let Some(widget) = motion.widget() else { return };
        let widget = widget.downgrade();
        let text = text.clone();
        let running = timer.clone();
        let source = glib::timeout_add_local_once(HINT_DELAY, move || {
            running.take();
            if let Some(widget) = widget.upgrade() {
                show_hint(&widget, &text());
            }
        });
        if let Some(previous) = timer.replace(Some(source)) {
            previous.remove();
        }
    });
    {
        let stop = stop.clone();
        motion.connect_leave(move |motion| {
            if let Some(widget) = motion.widget() {
                stop(&widget);
            }
        });
    }
    widget.add_controller(motion);
    let press = gtk::GestureClick::new();
    press.set_button(0);
    press.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let stop = stop.clone();
        press.connect_pressed(move |press, _, _, _| {
            if let Some(widget) = press.widget() {
                stop(&widget);
            }
        });
    }
    widget.add_controller(press);
    widget.connect_unmap(stop);
}

fn show_hint(widget: &gtk::Widget, text: &str) {
    if !widget.is_mapped() || text.is_empty() {
        return;
    }
    let hint = HINTS.with_borrow(|hints| {
        hints
            .iter()
            .find(|hint| hint.layer.upgrade().is_some_and(|layer| widget.is_ancestor(&layer)))
            .cloned()
    });
    let Some((hint, label)) = hint.and_then(|hint| Some((hint.clone(), hint.label.upgrade()?)))
    else {
        return;
    };
    hint.target.replace(widget.downgrade());
    label.set_text(text);
    label.set_visible(true);
    label.queue_resize();
}

fn hide_hint(widget: &gtk::Widget) {
    let label = HINTS.with_borrow(|hints| {
        hints
            .iter()
            .find(|hint| hint.target.borrow().upgrade().as_ref() == Some(widget))
            .and_then(|hint| hint.label.upgrade())
    });
    if let Some(label) = label {
        label.set_visible(false);
    }
}

fn position(
    layer: &gtk::Overlay,
    anchor: &gtk::Widget,
    child: &gtk::Widget,
) -> Option<gdk::Rectangle> {
    let bounds = anchor.compute_bounds(layer)?;
    let anchor = gdk::Rectangle::new(
        bounds.x() as i32,
        bounds.y() as i32,
        bounds.width() as i32,
        bounds.height() as i32,
    );
    let window = (layer.width(), layer.height());
    let (_, width, _, _) = child.measure(gtk::Orientation::Horizontal, -1);
    let height = |width| child.measure(gtk::Orientation::Vertical, width).1;
    Some(place(&anchor, width, height, window))
}

/// Where a panel goes for a button at `anchor`: under it, or over it where there
/// is more room, and always whole inside `window`. What does not fit is cut from
/// its size, and the panel scrolls. `height` tells how tall it is for a width.
fn place(
    anchor: &gdk::Rectangle,
    width: i32,
    height: impl Fn(i32) -> i32,
    window: (i32, i32),
) -> gdk::Rectangle {
    let width = width.min(window.0 - 2 * MARGIN).max(1);
    let height = height(width);
    let x = (anchor.x() + (anchor.width() - width) / 2)
        .min(window.0 - MARGIN - width)
        .max(MARGIN);
    let top = anchor.y() + anchor.height() + GAP;
    let below = window.1 - MARGIN - top;
    let above = anchor.y() - GAP - MARGIN;
    if height <= below || below >= above {
        gdk::Rectangle::new(x, top, width, height.min(below).max(1))
    } else {
        let height = height.min(above).max(1);
        gdk::Rectangle::new(x, anchor.y() - GAP - height, width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_stay_whole_inside_a_window_of_any_size() {
        for window in [(360, 240), (560, 420), (980, 640), (1920, 1080)] {
            let (w, h) = window;
            // Buttons in the four corners and in the middle.
            for (x, y) in [(6, 6), (w - 42, 6), (6, h - 42), (w - 42, h - 42), (w / 2, h / 2)] {
                for size in [(60, 24), (330, 260), (2400, 1600)] {
                    let anchor = gdk::Rectangle::new(x, y, 36, 36);
                    let at = place(&anchor, size.0, |_| size.1, window);
                    let context = format!("{size:?} at {x},{y} in {window:?}");
                    assert!(at.x() >= MARGIN && at.y() >= MARGIN, "{context}");
                    assert!(at.x() + at.width() <= w - MARGIN, "{context}");
                    assert!(at.y() + at.height() <= h - MARGIN, "{context}");
                    assert!(at.intersect(&anchor).is_none(), "covers its button: {context}");
                }
            }
        }
    }

    #[test]
    fn a_panel_that_fits_keeps_its_size_next_to_its_button() {
        let over = place(&gdk::Rectangle::new(400, 590, 36, 36), 200, |_| 100, (980, 640));
        assert_eq!((over.x(), over.y(), over.width(), over.height()), (318, 484, 200, 100));
        let under = place(&gdk::Rectangle::new(400, 6, 36, 36), 200, |_| 100, (980, 640));
        assert_eq!((under.x(), under.y(), under.width(), under.height()), (318, 48, 200, 100));
    }

    fn two_panels() -> (Popups, [Popup; 2], gtk::Button) {
        let popups = Popups::new();
        let under = gtk::Button::new();
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        content.append(&under);
        let panels = [(); 2].map(|()| {
            let button = gtk::ToggleButton::new();
            content.append(&button);
            let popup = popups.add(&button, &button);
            popup.set_child(&gtk::Button::new());
            popup
        });
        popups.widget.set_child(Some(&content));
        (popups, panels, under)
    }

    #[gtk::test]
    fn a_hint_is_drawn_over_every_panel() {
        let (popups, _, _) = two_panels();
        assert_eq!(popups.widget.last_child().as_ref(), Some(popups.hint.upcast_ref()));
    }

    #[gtk::test]
    fn a_press_outside_only_closes_the_panel() {
        let (popups, [first, second], under) = two_panels();
        let press = |target: &gtk::Widget| press_at(&popups.panels.borrow().clone(), Some(target));

        assert!(!press(under.upcast_ref()), "nothing was open");
        first.open();
        assert!(press(under.upcast_ref()), "the press must stop at the panel");
        assert!(!popups.any_open());

        first.open();
        assert!(!press(&first.card.child().unwrap()), "a press in the panel is for it");
        assert!(first.is_open());
        assert!(!press(first.button.upcast_ref()), "its button closes it by itself");
        assert!(first.is_open());
        assert!(!press(second.button.upcast_ref()), "another panel opens with one press");
        assert!(!first.is_open());
    }

    #[gtk::test]
    fn only_one_panel_is_open_at_a_time() {
        let (popups, [first, second], _) = two_panels();
        assert!(!popups.close());
        first.open();
        second.open();
        assert!(!first.is_open() && !first.card.is_visible());
        assert!(second.is_open() && second.card.is_visible());
        assert!(popups.close());
        assert!(!popups.any_open() && !second.card.is_visible());
    }
}
