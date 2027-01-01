use libadwaita as adw;
// Application entry point.
// SPDX-License-Identifier: GPL-3.0-or-later

use gtk::prelude::*;

pub const APP_ID: &str = "io.github.vitral.Vitral";

pub fn run() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();

    crate::i18n::init(crate::settings::load().language.as_deref());

    app.connect_startup(|_| {
        // Pictures and video look best on a dark surround.
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        load_css();
        register_icons();
    });
    app.connect_activate(|app| {
        let window = crate::ui::window::PlayerWindow::new(app);
        // Present before loading anything: libmpv can only open its video
        // output once the video area is realized, and a file loaded earlier
        // plays with a black picture.
        window.present();
        window.start();
    });
    app.connect_open(|app, files, _hint| {
        let window = crate::ui::window::PlayerWindow::new(app);
        window.present();
        // `vitral https://…`: read as it was typed, because as a file GIO changes it on
        // Windows ("%20" becomes "%2520").
        let address = std::env::args().skip(1).find(|arg| crate::sites::is_address(arg));
        let paths = match address {
            Some(address) => vec![address],
            None => crate::ui::window::local_paths(files),
        };
        window.open_paths(&paths);
    });

    app.run()
}

fn register_icons() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let theme = gtk::IconTheme::for_display(&display);
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            theme.add_search_path(dir.join("../share/vitral/icons"));
        }
    }
    theme.add_search_path(concat!(env!("CARGO_MANIFEST_DIR"), "/data/icons"));
}

fn load_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(include_str!("style.css"));
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
