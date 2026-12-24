// Close floating dialogs when the user clicks outside them.
// SPDX-License-Identifier: GPL-3.0-or-later

use gtk::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;

thread_local! {
    static OPEN: RefCell<Vec<glib::WeakRef<adw::Dialog>>> = RefCell::new(Vec::new());
}

/// Remember a dialog so a click outside its card can dismiss it.
pub fn register<D: IsA<adw::Dialog>>(dialog: &D) {
    let dialog = dialog.upcast_ref::<adw::Dialog>();
    OPEN.with(|open| {
        let mut open = open.borrow_mut();
        open.retain(|weak| weak.upgrade().is_some_and(|dialog| dialog.is_visible()));
        open.push(dialog.downgrade());
    });
    // A closed dialog still calls itself visible for as long as something keeps it, and
    // would take the keys of the player away.
    dialog.connect_closed(|closed| {
        OPEN.with(|open| {
            open.borrow_mut().retain(|weak| weak.upgrade().is_some_and(|dialog| dialog != *closed));
        });
    });
    let dialog_widget = dialog.clone().upcast::<gtk::Widget>();
    glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
        attach(dialog_widget);
    });
}

fn find_type(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if widget.type_().name() == name {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find_type(&current, name) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

fn find_css(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if widget.css_name() == name {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find_css(&current, name) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

/// Watches the floating sheet the dialog is rendered in. Presses over the
/// dimming area are delivered there (it sits above the video surface), so a
/// press whose target is not inside the card closes the dialog.
fn attach(dialog: gtk::Widget) {
    let Some(sheet) = find_type(&dialog, "AdwFloatingSheet") else {
        return;
    };
    let Some(card) = find_css(&sheet, "sheet") else {
        return;
    };
    let dialog_weak = dialog.downgrade();
    let card_weak = card.downgrade();
    let sheet_widget = sheet.clone();
    let controller = gtk::EventControllerLegacy::new();
    controller.set_propagation_phase(gtk::PropagationPhase::Capture);
    controller.connect_event(move |_controller, event| {
        if event.event_type() != gdk::EventType::ButtonPress {
            return glib::Propagation::Proceed;
        }
        let Some((x, y)) = event.position() else {
            return glib::Propagation::Proceed;
        };
        let Some(target) = sheet_widget.pick(x, y, gtk::PickFlags::DEFAULT) else {
            return glib::Propagation::Proceed;
        };
        let (Some(card), Some(dialog)) = (card_weak.upgrade(), dialog_weak.upgrade()) else {
            return glib::Propagation::Proceed;
        };
        if !target.is_ancestor(&card) {
            if let Some(dialog) = dialog.downcast_ref::<adw::Dialog>() {
                dialog.close();
            }
        }
        glib::Propagation::Proceed
    });
    sheet.add_controller(controller);
}

/// True while any registered dialog is on screen.
pub fn any_open() -> bool {
    OPEN.with(|open| {
        open.borrow()
            .iter()
            .any(|weak| weak.upgrade().is_some_and(|dialog| dialog.is_visible()))
    })
}

/// Observe presses delivered to the window's dialog host (outside the video
/// area) as well, so dialogs also close from clicks on the header or controls.
pub fn install(window: &adw::ApplicationWindow) {
    let host: gtk::Widget = window.child().unwrap_or_else(|| window.clone().upcast());
    let controller = gtk::EventControllerLegacy::new();
    controller.set_propagation_phase(gtk::PropagationPhase::Capture);
    let host_widget = host.clone();
    controller.connect_event(move |_controller, event| {
        if event.event_type() != gdk::EventType::ButtonPress {
            return glib::Propagation::Proceed;
        }
        let Some((x, y)) = event.position() else {
            return glib::Propagation::Proceed;
        };
        let Some(target) = host_widget.pick(x, y, gtk::PickFlags::DEFAULT) else {
            return glib::Propagation::Proceed;
        };
        // Closing changes the list, so it is not in use by then.
        let outside: Vec<adw::Dialog> = OPEN.with(|open| {
            let open = open.borrow();
            let dialogs = open.iter().filter_map(|weak| weak.upgrade());
            dialogs.filter(|dialog| !target.is_ancestor(dialog)).collect()
        });
        for dialog in outside {
            dialog.close();
        }
        glib::Propagation::Proceed
    });
    host.add_controller(controller);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gtk::test]
    fn a_closed_dialog_gives_the_keys_back_even_if_something_keeps_it() {
        let dialog = adw::Dialog::new();
        register(&dialog);
        assert!(any_open());
        dialog.emit_by_name::<()>("closed", &[]);
        assert!(dialog.is_visible(), "the reason why it has to be forgotten");
        assert!(!any_open());
    }
}
