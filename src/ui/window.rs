use libadwaita as adw;
// Main window: playback surface, controls and file opening.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::history::{self, HistoryEntry};
use crate::media::{self, MediaItem, MediaKind, PlaylistState, TypeFilter};
use crate::mpris::{self, Command as MprisCommand, Snapshot as MprisSnapshot};
use crate::media::Repeat;
use crate::mpv::Player;
use crate::opensubtitles;
use crate::session;
use crate::settings::{self, Settings};
use crate::subs;
use crate::ui::autohide::AutoHide;
use crate::ui::player_area::VideoArea;
use gio::prelude::*;
use glib::Propagation;
use gtk::prelude::*;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;
use std::time::Duration;

pub struct PlayerWindow {
    window: adw::ApplicationWindow,
    player: Rc<Player>,
    playlist: Rc<RefCell<PlaylistState>>,
    duration: Rc<Cell<f64>>,
    header: adw::HeaderBar,
    title: adw::WindowTitle,
    stack: gtk::Stack,
    video_area: gtk::GLArea,
    toast: adw::ToastOverlay,
    kind: Rc<Cell<MediaKind>>,
    audio: AudioPage,
    subtitle_button: gtk::MenuButton,
    audio_button: gtk::MenuButton,
    video_button: gtk::MenuButton,
    repeat_button: gtk::Button,
    fullscreen_button: gtk::Button,
    settings: Rc<RefCell<Settings>>,
    last_history: Rc<RefCell<Option<String>>>,
    filter_ui: FilterUi,
    quality_scaling: Rc<Vec<(&'static str, String)>>,
}

impl PlayerWindow {
    pub fn new(app: &adw::Application) -> Self {
        let settings = Rc::new(RefCell::new(settings::load()));
        let player = match Player::new_with(settings.borrow().gpu_next.unwrap_or(false)) {
            Ok(player) => Rc::new(player),
            Err(err) => {
                eprintln!("Vitral: cannot start libmpv: {err}");
                std::process::exit(1);
            }
        };
        settings::apply_to_player(&player, &settings.borrow());
        let _ = std::fs::create_dir_all(crate::platform::pictures_dir());
        let playlist = Rc::new(RefCell::new(PlaylistState::default()));
        let (mpris_commands, mpris_receiver) = mpsc::channel();
        let mpris_updates = mpris::start(mpris_commands);
        {
            let settings = settings.borrow();
            let mut state = playlist.borrow_mut();
            if let Some(value) = settings.filter_video {
                state.filter.video = value;
            }
            if let Some(value) = settings.filter_audio {
                state.filter.audio = value;
            }
            if let Some(value) = settings.filter_image {
                state.filter.image = value;
            }
            if let Some(value) = &settings.repeat {
                state.repeat = Repeat::from_str(value);
            }
            if let Some(volume) = settings.volume {
                let _ = player.set_property_string("volume", &volume.to_string());
            }
        }

        let quality_scaling = Rc::new(player.quality_scaling());

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Vitral")
            .icon_name(crate::app::APP_ID)
            .default_width(980)
            .default_height(640)
            .build();
        crate::ui::dismiss::install(&window);

        let toolbar = adw::ToolbarView::new();
        toolbar.set_extend_content_to_top_edge(true);
        let header = adw::HeaderBar::new();
        let title = adw::WindowTitle::new("Vitral", "Video, audio and images");
        header.set_title_widget(Some(&title));

        let open_menu = gio::Menu::new();
        open_menu.append(Some("Open Files…"), Some("win.open-file"));
        open_menu.append(Some("Open Folder…"), Some("win.open-folder"));
        open_menu.append(Some("Open URL…"), Some("win.open-url"));

        let open_button = gtk::MenuButton::new();
        open_button.set_icon_name("folder-open-symbolic");
        open_button.set_tooltip_text(Some("Open media"));
        open_button.set_menu_model(Some(&open_menu));
        header.pack_start(&open_button);

        let main_menu = gio::Menu::new();
        main_menu.append(Some("History"), Some("win.history"));
        main_menu.append(Some("Preferences"), Some("win.preferences"));
        main_menu.append(Some("Video Settings"), Some("win.preferences-video"));
        main_menu.append(Some("Subtitle Settings"), Some("win.preferences-subtitles"));
        main_menu.append(Some("Keyboard Shortcuts"), Some("win.shortcuts"));
        main_menu.append(Some("About Vitral"), Some("win.about"));
        main_menu.append(Some("Quit"), Some("win.quit"));

        let menu_button = gtk::MenuButton::new();
        menu_button.set_icon_name("open-menu-symbolic");
        menu_button.set_tooltip_text(Some("Main menu"));
        menu_button.set_menu_model(Some(&main_menu));
        header.pack_end(&menu_button);

        let (filter_button, filter_ui) =
            build_filter_button(playlist.clone(), settings.clone());
        header.pack_end(&filter_button);

        let playlist_button = gtk::Button::from_icon_name("view-list-symbolic");
        playlist_button.set_tooltip_text(Some("Playlist (Ctrl+P)"));
        playlist_button.set_action_name(Some("win.playlist"));
        header.pack_end(&playlist_button);

        toolbar.add_top_bar(&header);

        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::Crossfade);

        let empty = build_empty_state();
        stack.add_named(&empty.widget, Some("empty"));

        let video = VideoArea::new(player.clone());
        stack.add_named(&video.widget, Some("video"));

        let audio = build_audio_page();
        stack.add_named(&audio.widget, Some("audio"));
        stack.set_visible_child_name("empty");

        let toast = adw::ToastOverlay::new();
        let controls = build_controls(
            &window,
            player.clone(),
            playlist.clone(),
            toast.clone(),
            settings.clone(),
        );
        let duration = Rc::new(Cell::new(0.0_f64));

        let controls_revealer = gtk::Revealer::new();
        controls_revealer.set_transition_type(gtk::RevealerTransitionType::SlideUp);
        controls_revealer.set_transition_duration(220);
        controls_revealer.set_valign(gtk::Align::End);
        controls_revealer.set_child(Some(&controls.widget));
        controls_revealer.set_reveal_child(true);

        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&stack));
        overlay.add_overlay(&controls_revealer);
        toast.set_child(Some(&overlay));
        toolbar.set_content(Some(&toast));
        window.set_content(Some(&toolbar));

        let bars = AutoHide::install(
            &window,
            &toolbar,
            &header,
            &controls_revealer,
            &[
                &open_button,
                &menu_button,
                &filter_button,
                &controls.audio_button,
                &controls.subtitle_button,
                &controls.video_button,
            ],
            &[&controls.volume.clone().upcast::<gtk::Widget>()],
        );

        let this = Self {
            window: window.clone(),
            player: player.clone(),
            playlist: playlist.clone(),
            duration: duration.clone(),
            header: header.clone(),
            title: title.clone(),
            stack: stack.clone(),
            video_area: video.widget.clone(),
            toast: toast.clone(),
            kind: Rc::new(Cell::new(MediaKind::Video)),
            audio: audio.clone(),
            subtitle_button: controls.subtitle_button.clone(),
            audio_button: controls.audio_button.clone(),
            video_button: controls.video_button.clone(),
            repeat_button: controls.repeat_button.clone(),
            fullscreen_button: controls.fullscreen_button.clone(),
            settings: settings.clone(),
            last_history: Rc::new(RefCell::new(None)),
            filter_ui: filter_ui.clone(),
            quality_scaling,
        };

        this.connect_actions(&empty.open_file, &empty.open_folder);
        this.connect_playback(&controls);
        this.connect_keys();
        this.start_timer(&controls, mpris_receiver, mpris_updates, bars);
        this.set_accels();
        if crate::platform::gpu_composition() {
            crate::ui::edges::install(&window);
        }

        {
            let playlist = this.playlist.clone();
            let settings = this.settings.clone();
            this.window.connect_close_request(move |_| {
                settings::flush();
                if settings.borrow().save_session == Some(false) {
                    return Propagation::Proceed;
                }
                let state = playlist.borrow();
                if !state.items.is_empty() {
                    let paths: Vec<String> =
                        state.items.iter().map(|item| item.path.clone()).collect();
                    session::save(&paths, state.current.unwrap_or(0));
                }
                Propagation::Proceed
            });
        }

        this
    }

    pub fn restore_session(&self) {
        if self.settings.borrow().save_session == Some(false) {
            return;
        }
        let Some(session) = session::load() else {
            return;
        };
        let items: Vec<MediaItem> = session
            .items
            .iter()
            .filter(|path| path.starts_with("http") || std::path::Path::new(path).exists())
            .map(|path| media_item(path))
            .collect();
        if items.is_empty() {
            return;
        }
        let start = session.current.min(items.len() - 1);
        {
            let mut state = self.playlist.borrow_mut();
            state.replace_items(None, items.clone(), Some(start));
        }
        self.stack.set_visible_child_name("video");
        load_playlist(&self.player, &items, start);
    }

    pub fn present(&self) {
        self.window.present();
        // The stack realizes a page only once it shows it, and libmpv gives up
        // on the picture of a file loaded before its render context exists.
        self.video_area.realize();
    }

    pub fn open_path(&self, path: String) {
        self.stack.set_visible_child_name("video");
        if std::path::Path::new(&path).is_dir() {
            play_folder(&self.player, &self.playlist, &path, &self.toast);
        } else {
            play_file(&self.player, &self.playlist, &path);
        }
    }

    fn set_accels(&self) {
        if let Some(app) = self.window.application() {
            app.set_accels_for_action("win.open-file", &["<primary>o"]);
            app.set_accels_for_action("win.open-folder", &["<primary>i"]);
            app.set_accels_for_action("win.playlist", &["<primary>p"]);
            app.set_accels_for_action("win.generate-subtitles", &["<primary><shift>S"]);
            app.set_accels_for_action("win.history", &["<primary>h"]);
            app.set_accels_for_action("win.open-url", &["<primary>u"]);
            app.set_accels_for_action("win.preferences", &["<primary>comma"]);
            app.set_accels_for_action("win.opensubtitles", &["<primary><shift>O"]);
            app.set_accels_for_action("win.video-options", &["<primary><shift>V"]);
            app.set_accels_for_action("win.screenshot", &["<primary><shift>P"]);
            app.set_accels_for_action("win.auto-subtitle", &["<primary><shift>A"]);
            app.set_accels_for_action("win.fullscreen", &["F11"]);
            app.set_accels_for_action("win.quit", &["<primary>q"]);
        }
    }

    fn connect_actions(&self, empty_open_file: &gtk::Button, empty_open_folder: &gtk::Button) {
        let window = self.window.clone();
        let player = self.player.clone();
        let playlist = self.playlist.clone();
        let toast = self.toast.clone();
        let settings = self.settings.clone();
        let open_files = gio::SimpleAction::new("open-file", None);
        {
            let window = window.clone();
            let player = player.clone();
            let playlist = playlist.clone();
            let toast = toast.clone();
            open_files.connect_activate(move |_, _| {
                open_files_dialog(&window, &player, &playlist, &toast);
            });
        }
        window.add_action(&open_files);

        let open_folder = gio::SimpleAction::new("open-folder", None);
        {
            let window = window.clone();
            let player = player.clone();
            let playlist = playlist.clone();
            let toast = toast.clone();
            open_folder.connect_activate(move |_, _| {
                open_folder_dialog(&window, &player, &playlist, &toast);
            });
        }
        window.add_action(&open_folder);

        let fullscreen = gio::SimpleAction::new("fullscreen", None);
        {
            let window = window.clone();
            let header = self.header.clone();
            let button = self.fullscreen_button.clone();
            fullscreen.connect_activate(move |_, _| toggle_fullscreen(&window, &header, &button));
        }
        window.add_action(&fullscreen);

        let open_url_action = gio::SimpleAction::new("open-url", None);
        {
            let window = window.clone();
            let player = player.clone();
            let playlist = playlist.clone();
            open_url_action.connect_activate(move |_, _| {
                open_url_dialog(&window, &player, &playlist);
            });
        }
        window.add_action(&open_url_action);

        let opensubtitles_action = gio::SimpleAction::new("opensubtitles", None);
        {
            let window = window.clone();
            let player = player.clone();
            let playlist = playlist.clone();
            let settings = settings.clone();
            let toast = toast.clone();
            opensubtitles_action.connect_activate(move |_, _| {
                crate::ui::subtitles_dialog::present(
                    &window,
                    player.clone(),
                    playlist.clone(),
                    settings.clone(),
                    toast.clone(),
                );
            });
        }
        window.add_action(&opensubtitles_action);

        let auto_subtitle_action = gio::SimpleAction::new("auto-subtitle", None);
        {
            let player = player.clone();
            let playlist = playlist.clone();
            let settings = settings.clone();
            let toast = toast.clone();
            auto_subtitle_action.connect_activate(move |_, _| {
                auto_subtitle(&player, &playlist, &settings, &toast);
            });
        }
        window.add_action(&auto_subtitle_action);

        let screenshot_action = gio::SimpleAction::new("screenshot", None);
        {
            let player = player.clone();
            let toast = toast.clone();
            screenshot_action.connect_activate(move |_, _| {
                let _ = player.command(&["screenshot"]);
                toast.add_toast(adw::Toast::new("Screenshot saved to Pictures/Vitral"));
            });
        }
        window.add_action(&screenshot_action);

        let video_options_action = gio::SimpleAction::new("video-options", None);
        {
            let button = self.video_button.clone();
            video_options_action.connect_activate(move |_, _| button.popup());
        }
        window.add_action(&video_options_action);

        let history_action = gio::SimpleAction::new("history", None);
        {
            let window = window.clone();
            let player = player.clone();
            let playlist = playlist.clone();
            history_action.connect_activate(move |_, _| {
                crate::ui::history_dialog::present(&window, player.clone(), playlist.clone());
            });
        }
        window.add_action(&history_action);

        let generate_action = gio::SimpleAction::new("generate-subtitles", None);
        {
            let window = window.clone();
            let player = player.clone();
            let playlist = playlist.clone();
            let toast = toast.clone();
            generate_action.connect_activate(move |_, _| {
                start_subtitle_job(&window, &player, &playlist, &toast);
            });
        }
        window.add_action(&generate_action);

        let playlist_action = gio::SimpleAction::new("playlist", None);
        {
            let window = window.clone();
            let player = player.clone();
            let playlist = playlist.clone();
            playlist_action.connect_activate(move |_, _| {
                crate::ui::playlist_dialog::present(&window, player.clone(), playlist.clone());
            });
        }
        window.add_action(&playlist_action);

        let preferences = gio::SimpleAction::new("preferences", None);
        {
            let window = window.clone();
            let player = player.clone();
            let settings = settings.clone();
            preferences.connect_activate(move |_, _| {
                crate::ui::preferences::present(&window, player.clone(), settings.clone());
            });
        }
        window.add_action(&preferences);

        let preferences_video = gio::SimpleAction::new("preferences-video", None);
        {
            let window = window.clone();
            let player = player.clone();
            let settings = settings.clone();
            preferences_video.connect_activate(move |_, _| {
                crate::ui::preferences::present_at(
                    &window,
                    player.clone(),
                    settings.clone(),
                    crate::ui::preferences::Page::Video,
                );
            });
        }
        window.add_action(&preferences_video);

        let preferences_subtitles = gio::SimpleAction::new("preferences-subtitles", None);
        {
            let window = window.clone();
            let player = player.clone();
            let settings = settings.clone();
            preferences_subtitles.connect_activate(move |_, _| {
                crate::ui::preferences::present_at(
                    &window,
                    player.clone(),
                    settings.clone(),
                    crate::ui::preferences::Page::Subtitles,
                );
            });
        }
        window.add_action(&preferences_subtitles);

        let shortcuts = gio::SimpleAction::new("shortcuts", None);
        {
            let toast = self.toast.clone();
            shortcuts.connect_activate(move |_, _| {
                toast.add_toast(adw::Toast::new(
                    "Space play/pause · ←/→ seek · ↑/↓ volume · F fullscreen",
                ));
            });
        }
        window.add_action(&shortcuts);

        let about = gio::SimpleAction::new("about", None);
        {
            let window = window.clone();
            about.connect_activate(move |_, _| {
                let dialog = adw::AboutDialog::builder()
                    .application_name("Vitral")
                    .application_icon(crate::app::APP_ID)
                    .developer_name("Vitral contributors")
                    .version(env!("CARGO_PKG_VERSION"))
                    .license_type(gtk::License::Gpl30)
                    .comments("Video, audio and images in one playlist")
                    .build();
                crate::ui::dismiss::register(&dialog);
                dialog.present(Some(&window));
            });
        }
        window.add_action(&about);

        let quit = gio::SimpleAction::new("quit", None);
        {
            let window = window.clone();
            quit.connect_activate(move |_, _| window.close());
        }
        window.add_action(&quit);

        {
            let window = self.window.clone();
            let player = self.player.clone();
            let playlist = self.playlist.clone();
            let toast = self.toast.clone();
            empty_open_file.connect_clicked(move |_| {
                open_files_dialog(&window, &player, &playlist, &toast)
            });
        }
        {
            let window = self.window.clone();
            let player = self.player.clone();
            let playlist = self.playlist.clone();
            let toast = self.toast.clone();
            empty_open_folder.connect_clicked(move |_| {
                open_folder_dialog(&window, &player, &playlist, &toast)
            });
        }
    }

    fn connect_playback(&self, controls: &Controls) {
        let player = self.player.clone();
        let duration = self.duration.clone();
        let seek = controls.seek.clone();
        seek.connect_change_value(move |_scale, _scroll, value| {
            let duration = duration.get();
            if duration > 0.0 {
                let seconds = duration * value / 100.0;
                let _ = player.command(&["seek", &format!("{seconds:.3}"), "absolute+exact"]);
            }
            Propagation::Proceed
        });

        {
            let player = self.player.clone();
            let play_button = controls.play_button.clone();
            play_button.connect_clicked(move |_| {
                let paused = player.get_flag("pause").unwrap_or(false);
                let _ = player.set_flag("pause", !paused);
            });
        }
    }

    fn connect_keys(&self) {
        let controller = gtk::EventControllerKey::new();
        // Capture phase: a focused button or scale would otherwise eat Space
        // before it reaches the window.
        controller.set_propagation_phase(gtk::PropagationPhase::Capture);
        let window = self.window.clone();
        let header = self.header.clone();
        let fullscreen_button = self.fullscreen_button.clone();
        let player = self.player.clone();
        let playlist = self.playlist.clone();
        let subtitle_button = self.subtitle_button.clone();
        let audio_button = self.audio_button.clone();
        controller.connect_key_pressed(move |_, key, _code, state| {
            if crate::ui::dismiss::any_open() || has_editable_focus(&window) {
                return Propagation::Proceed;
            }
            let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
            let is_image = {
                let state = playlist.borrow();
                state
                    .current
                    .and_then(|index| state.items.get(index))
                    .map(|item| item.kind == MediaKind::Image)
                    .unwrap_or(false)
            };
            match key {
                gdk::Key::space => {
                    let paused = player.get_flag("pause").unwrap_or(false);
                    let _ = player.set_flag("pause", !paused);
                    Propagation::Stop
                }
                gdk::Key::s if !ctrl => {
                    subtitle_button.popup();
                    Propagation::Stop
                }
                gdk::Key::z if !ctrl => {
                    adjust_sub_delay(&player, -0.1);
                    Propagation::Stop
                }
                gdk::Key::Z => {
                    adjust_sub_delay(&player, 0.1);
                    Propagation::Stop
                }
                gdk::Key::a if !ctrl => {
                    audio_button.popup();
                    Propagation::Stop
                }
                gdk::Key::Left if is_image && !ctrl => {
                    play_step(&player, &playlist, -1);
                    Propagation::Stop
                }
                gdk::Key::Right if is_image && !ctrl => {
                    play_step(&player, &playlist, 1);
                    Propagation::Stop
                }
                gdk::Key::Left if is_image && ctrl => {
                    pan_image(&player, "video-pan-x", 0.05);
                    Propagation::Stop
                }
                gdk::Key::Right if is_image && ctrl => {
                    pan_image(&player, "video-pan-x", -0.05);
                    Propagation::Stop
                }
                gdk::Key::Up if is_image && ctrl => {
                    pan_image(&player, "video-pan-y", 0.05);
                    Propagation::Stop
                }
                gdk::Key::Down if is_image && ctrl => {
                    pan_image(&player, "video-pan-y", -0.05);
                    Propagation::Stop
                }
                gdk::Key::plus | gdk::Key::equal if is_image => {
                    zoom_image(&player, 0.1);
                    Propagation::Stop
                }
                gdk::Key::minus if is_image => {
                    zoom_image(&player, -0.1);
                    Propagation::Stop
                }
                gdk::Key::_0 if is_image => {
                    let _ = player.set_property_string("video-zoom", "0");
                    let _ = player.set_property_string("video-pan-x", "0");
                    let _ = player.set_property_string("video-pan-y", "0");
                    Propagation::Stop
                }
                gdk::Key::Left => {
                    let _ = player.command(&["seek", "-5", "relative+exact"]);
                    Propagation::Stop
                }
                gdk::Key::Right => {
                    let _ = player.command(&["seek", "5", "relative+exact"]);
                    Propagation::Stop
                }
                gdk::Key::Up => {
                    let volume = player.get_f64("volume").unwrap_or(100.0);
                    let _ = player.set_property_string("volume", &(volume + 5.0).min(150.0).to_string());
                    Propagation::Stop
                }
                gdk::Key::Down => {
                    let volume = player.get_f64("volume").unwrap_or(100.0);
                    let _ = player.set_property_string("volume", &(volume - 5.0).max(0.0).to_string());
                    Propagation::Stop
                }
                gdk::Key::f | gdk::Key::F11 => {
                    toggle_fullscreen(&window, &header, &fullscreen_button);
                    Propagation::Stop
                }
                gdk::Key::Escape => {
                    if window.is_fullscreen() {
                        toggle_fullscreen(&window, &header, &fullscreen_button);
                        Propagation::Stop
                    } else {
                        Propagation::Proceed
                    }
                }
                _ if ctrl => Propagation::Proceed,
                _ => Propagation::Proceed,
            }
        });
        self.window.add_controller(controller);
    }

    fn start_timer(
        &self,
        controls: &Controls,
        mpris_receiver: mpsc::Receiver<MprisCommand>,
        mpris_updates: tokio::sync::mpsc::UnboundedSender<MprisSnapshot>,
        bars: Rc<AutoHide>,
    ) {
        let player = self.player.clone();
        let playlist = self.playlist.clone();
        let duration = self.duration.clone();
        let seek = controls.seek.clone();
        let elapsed = controls.elapsed.clone();
        let total = controls.total.clone();
        let play_button = controls.play_button.clone();
        let seek_row = controls.seek_row.clone();
        let title = self.title.clone();
        let stack = self.stack.clone();
        let kind = self.kind.clone();
        let audio = self.audio.clone();
        let repeat_button = self.repeat_button.clone();
        let audio_button = controls.audio_button.clone();
        let subtitle_button = controls.subtitle_button.clone();
        let video_button = controls.video_button.clone();
        let volume = controls.volume.clone();
        let image_mode = Rc::new(Cell::new(false));
        let last_history = self.last_history.clone();
        let filter_ui = self.filter_ui.clone();
        let last_snapshot = Cell::new(Instant::now());
        let quality_scaling = self.quality_scaling.clone();
        let fast_scaling = Cell::new(false);
        let failed = Rc::new(Cell::new(false));
        let file_failed = failed.clone();
        let refresh = Rc::new(move || {
            while let Ok(command) = mpris_receiver.try_recv() {
                match command {
                    MprisCommand::PlayPause => {
                        let paused = player.get_flag("pause").unwrap_or(false);
                        let _ = player.set_flag("pause", !paused);
                    }
                    MprisCommand::Play => {
                        let _ = player.set_flag("pause", false);
                    }
                    MprisCommand::Pause => {
                        let _ = player.set_flag("pause", true);
                    }
                    MprisCommand::Next => play_step(&player, &playlist, 1),
                    MprisCommand::Previous => play_step(&player, &playlist, -1),
                    MprisCommand::Stop => {
                        let _ = player.command(&["stop"]);
                    }
                    MprisCommand::SeekRelative(micros) => {
                        let seconds = micros as f64 / 1_000_000.0;
                        let _ = player.command(&["seek", &seconds.to_string(), "relative"]);
                    }
                    MprisCommand::SetPosition(micros) => {
                        let seconds = micros as f64 / 1_000_000.0;
                        let _ = player.command(&["seek", &seconds.to_string(), "absolute"]);
                    }
                    MprisCommand::SetVolume(volume) => {
                        let _ = player.set_property_string("volume", &(volume * 100.0).to_string());
                    }
                }
            }

            let position = player.get_f64("time-pos").unwrap_or(0.0);
            let length = player.get_f64("duration").unwrap_or(0.0);
            duration.set(length);
            elapsed.set_text(&format_time(position));
            total.set_text(&format_time(length));
            if length > 0.0 {
                seek.adjustment().set_value((position / length * 100.0).clamp(0.0, 100.0));
            } else {
                seek.adjustment().set_value(0.0);
            }
            seek_row.set_visible(length > 0.0);
            let paused = player.get_flag("pause").unwrap_or(false);
            if file_failed.get() {
                // libmpv already moved on to the next file it could open.
                let mut state = playlist.borrow_mut();
                let playing = player.get_f64("playlist-pos").map(|position| position as usize);
                let path = player.get_string("path");
                if let Some(index) = playing.filter(|index| {
                    path.is_some() && state.items.get(*index).map(|item| &item.path) == path.as_ref()
                }) {
                    state.current = Some(index);
                    file_failed.set(false);
                }
            }
            let over_media = stack.visible_child_name().as_deref() == Some("video")
                && playlist.borrow().current.is_some();
            bars.tick(over_media);
            play_button.set_icon_name(if paused {
                "media-playback-start-symbolic"
            } else {
                "media-playback-pause-symbolic"
            });
            if let Some((_, item_title)) = {
                let state = playlist.borrow();
                state
                    .current
                    .and_then(|index| state.items.get(index))
                    .map(|item| (item.path.clone(), item.title.clone()))
            } {
                title.set_subtitle(&item_title);
            } else if let Some(media_title) = player.get_string("media-title") {
                title.set_subtitle(&media_title);
            }

            // Only once libmpv plays it: until then the times are not its own.
            let record = {
                let state = playlist.borrow();
                state
                    .current
                    .and_then(|index| state.items.get(index))
                    .filter(|item| player.get_string("path").as_ref() == Some(&item.path))
                    .filter(|item| {
                        item.kind == MediaKind::Image || player.get_f64("time-pos").is_some()
                    })
                    .map(|item| (item.path.clone(), item.title.clone()))
            };
            if let Some((path, item_title)) = record {
                let mut last = last_history.borrow_mut();
                if last.as_deref() != Some(path.as_str()) {
                    let time = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|duration| duration.as_secs() as i64)
                        .unwrap_or(0);
                    history::append(&HistoryEntry {
                        time,
                        filename: path.clone(),
                        title: item_title,
                        duration: (length > 0.0).then_some(length),
                    });
                    *last = Some(path);
                }
            }

            {
                let state = playlist.borrow();
                let wanted = [state.filter.video, state.filter.audio, state.filter.image];
                for (index, (_, switch)) in filter_ui.switches.iter().enumerate() {
                    if switch.is_active() != wanted[index] {
                        filter_ui.syncing.set(true);
                        switch.set_active(wanted[index]);
                        filter_ui.syncing.set(false);
                    }
                }
            }

            let repeat = playlist.borrow().repeat;
            repeat_button.set_icon_name(repeat_icon(repeat));
            if repeat == Repeat::Off {
                repeat_button.remove_css_class("accent");
            } else {
                repeat_button.add_css_class("accent");
            }

            let current_kind = {
                let state = playlist.borrow();
                state
                    .current
                    .and_then(|index| state.items.get(index))
                    .map(|item| item.kind)
            };
            player.adapt_buffering();
            if playlist.borrow().items.is_empty() {
                stack.set_visible_child_name("empty");
                return;
            }
            if let Some(current_kind) = current_kind {
                kind.set(current_kind);
                let mut fast = fast_scaling.get();
                player.adapt_scaling(
                    current_kind == MediaKind::Video,
                    &quality_scaling,
                    &mut fast,
                );
                fast_scaling.set(fast);
                // Images keep only navigation and fullscreen: no audio, no
                // subtitles, no play/pause, no video adjustments.
                let is_image = current_kind == MediaKind::Image;
                if image_mode.get() != is_image {
                    image_mode.set(is_image);
                    let chrome = !is_image;
                    audio_button.set_visible(chrome);
                    subtitle_button.set_visible(chrome);
                    play_button.set_visible(chrome);
                    video_button.set_visible(chrome);
                    repeat_button.set_visible(chrome);
                    volume.set_visible(chrome);
                }
                match current_kind {
                    MediaKind::Audio => {
                        stack.set_visible_child_name("audio");
                        update_audio_page(&audio, &player, &playlist.borrow());
                    }
                    _ => stack.set_visible_child_name("video"),
                }
            }

            // Auto-advance only through media types allowed by the filter.
            let eof = player.get_flag("eof-reached").unwrap_or(false);
            {
                let mut state = playlist.borrow_mut();
                if eof && !state.eof_handled {
                    state.eof_handled = true;
                    if let Some(next) = state.advance_eof() {
                        if next == state.current.unwrap_or(usize::MAX) {
                            let _ = player.command(&["seek", "0", "absolute"]);
                        } else {
                            state.current = Some(next);
                            let _ = player.command(&["playlist-play-index", &next.to_string()]);
                        }
                        let _ = player.set_flag("pause", false);
                    } else {
                        let _ = player.set_flag("pause", true);
                    }

                } else if !eof {
                    state.eof_handled = false;
                }
            }

            if last_snapshot.get().elapsed().as_millis() >= 900 {
                last_snapshot.set(Instant::now());
                let (item_title, artist, album) = {
                    let state = playlist.borrow();
                    let item_title = state
                        .current
                        .and_then(|index| state.items.get(index))
                        .map(|item| item.title.clone())
                        .unwrap_or_default();
                    let metadata = player.get_string("metadata").unwrap_or_default();
                    let value: serde_json::Value =
                        serde_json::from_str(&metadata).unwrap_or(serde_json::Value::Null);
                    let field = |key: &str| {
                        value
                            .get(key)
                            .and_then(|entry| entry.as_str())
                            .unwrap_or("")
                            .to_string()
                    };
                    (item_title, field("artist"), field("album"))
                };
                let _ = mpris_updates.send(MprisSnapshot {
                    title: item_title,
                    artist,
                    album,
                    length_us: (length * 1_000_000.0) as i64,
                    position_us: (position * 1_000_000.0) as i64,
                    playing: !paused,
                    volume: player.get_f64("volume").unwrap_or(100.0) / 100.0,
                });
            }

        });

        // Changes show up as soon as libmpv reports them; the slow timer only
        // moves the clock and hides the bars.
        let events = std::sync::Arc::new(tokio::sync::Notify::new());
        let notify = events.clone();
        if let Err(err) = self.player.watch(move || notify.notify_one()) {
            eprintln!("Vitral: cannot follow the player: {err}");
        }
        {
            let refresh = refresh.clone();
            let player = self.player.clone();
            let toast = self.toast.clone();
            glib::spawn_future_local(async move {
                loop {
                    events.notified().await;
                    let changes = player.poll();
                    if let Some(reason) = changes.failure {
                        failed.set(true);
                        toast.add_toast(adw::Toast::new(&format!("Cannot play the file: {reason}")));
                    }
                    if changes.properties {
                        refresh();
                    }
                }
            });
        }
        glib::timeout_add_local(Duration::from_millis(250), move || {
            refresh();
            glib::ControlFlow::Continue
        });
    }
}

struct EmptyState {
    widget: gtk::Box,
    open_file: gtk::Button,
    open_folder: gtk::Button,
}

fn build_empty_state() -> EmptyState {
    let widget = gtk::Box::new(gtk::Orientation::Vertical, 12);
    widget.set_valign(gtk::Align::Center);
    widget.set_halign(gtk::Align::Center);
    widget.add_css_class("empty-state");

    let icon = gtk::Image::from_icon_name("video-x-generic-symbolic");
    icon.set_pixel_size(96);
    icon.add_css_class("empty-icon");
    widget.append(&icon);

    let title = gtk::Label::new(Some("Drop in something to play"));
    title.add_css_class("title-1");
    widget.append(&title);

    let subtitle = gtk::Label::new(Some(
        "Video, audio and images from the same folder become one playlist.",
    ));
    subtitle.add_css_class("dim-label");
    subtitle.set_justify(gtk::Justification::Center);
    subtitle.set_wrap(true);
    widget.append(&subtitle);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::Center);
    let open_file = gtk::Button::with_label("Open Files");
    open_file.add_css_class("suggested-action");
    let open_folder = gtk::Button::with_label("Open Folder");
    buttons.append(&open_file);
    buttons.append(&open_folder);
    widget.append(&buttons);

    EmptyState {
        widget,
        open_file,
        open_folder,
    }
}

#[derive(Clone)]
struct FilterUi {
    switches: Vec<(u8, gtk::Switch)>,
    syncing: Rc<Cell<bool>>,
}

#[derive(Clone)]
struct Controls {
    widget: gtk::Box,
    seek: gtk::Scale,
    elapsed: gtk::Label,
    total: gtk::Label,
    play_button: gtk::Button,
    seek_row: gtk::Box,
    subtitle_button: gtk::MenuButton,
    audio_button: gtk::MenuButton,
    video_button: gtk::MenuButton,
    repeat_button: gtk::Button,
    fullscreen_button: gtk::Button,
    volume: gtk::ScaleButton,
}

#[derive(Clone)]
struct AudioPage {
    widget: gtk::Box,
    title: gtk::Label,
    artist: gtk::Label,
    album: gtk::Label,
    cover: gtk::Picture,
    covers: gtk::Stack,
    /// The file whose cover was asked for.
    covered: Rc<RefCell<String>>,
}

const COVER_SIZE: i32 = 280;

fn build_audio_page() -> AudioPage {
    let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
    widget.set_valign(gtk::Align::Center);
    widget.set_halign(gtk::Align::Center);
    widget.add_css_class("empty-state");

    let icon = gtk::Image::from_icon_name("audio-x-generic-symbolic");
    icon.set_pixel_size(128);
    icon.add_css_class("empty-icon");
    let cover = gtk::Picture::new();
    cover.set_content_fit(gtk::ContentFit::Cover);
    let covers = gtk::Stack::new();
    covers.add_named(&icon, Some("icon"));
    covers.add_named(&cover, Some("cover"));
    covers.set_overflow(gtk::Overflow::Hidden);
    covers.add_css_class("cover");
    // A picture asks for its own size; the clamps hold it to the square.
    let square = adw::Clamp::new();
    square.set_maximum_size(COVER_SIZE);
    square.set_tightening_threshold(COVER_SIZE);
    square.set_child(Some(&covers));
    covers.set_size_request(COVER_SIZE, COVER_SIZE);
    cover.set_can_shrink(true);
    let square_height = adw::Clamp::new();
    square_height.set_orientation(gtk::Orientation::Vertical);
    square_height.set_maximum_size(COVER_SIZE);
    square_height.set_tightening_threshold(COVER_SIZE);
    square_height.set_child(Some(&square));
    widget.append(&square_height);

    let title = gtk::Label::new(Some("Unknown title"));
    title.add_css_class("title-1");
    title.set_wrap(true);
    title.set_justify(gtk::Justification::Center);
    widget.append(&title);

    let artist = gtk::Label::new(Some(""));
    artist.add_css_class("title-4");
    artist.add_css_class("dim-label");
    widget.append(&artist);

    let album = gtk::Label::new(Some(""));
    album.add_css_class("dim-label");
    widget.append(&album);

    AudioPage {
        widget,
        title,
        artist,
        album,
        cover,
        covers,
        covered: Rc::default(),
    }
}

fn update_audio_page(audio: &AudioPage, player: &Player, state: &PlaylistState) {
    if let Some(item) = state.current.and_then(|index| state.items.get(index)) {
        if *audio.covered.borrow() != item.path {
            audio.covered.replace(item.path.clone());
            audio.covers.set_visible_child_name("icon");
            let audio = audio.clone();
            let path = item.path.clone();
            // Twice the size on screen, for dense displays.
            crate::ui::thumbs::load(&item.path, item.kind, COVER_SIZE * 2, move |texture| {
                if let Some(texture) = texture.filter(|_| *audio.covered.borrow() == path) {
                    audio.cover.set_paintable(Some(texture));
                    audio.covers.set_visible_child_name("cover");
                }
            });
        }
    }
    let metadata = player.get_string("metadata").unwrap_or_default();
    let value: serde_json::Value =
        serde_json::from_str(&metadata).unwrap_or(serde_json::Value::Null);
    let field = |key: &str| {
        value
            .get(key)
            .and_then(|entry| entry.as_str())
            .unwrap_or("")
            .to_string()
    };
    let title = field("title");
    let title = if title.is_empty() {
        player
            .get_string("media-title")
            .unwrap_or_else(|| "Unknown title".into())
    } else {
        title
    };
    audio.title.set_text(&title);
    audio.artist.set_text(&field("artist"));
    audio.album.set_text(&field("album"));
}

fn build_controls(
    window: &adw::ApplicationWindow,
    player: Rc<Player>,
    playlist: Rc<RefCell<PlaylistState>>,
    toast: adw::ToastOverlay,
    settings: Rc<RefCell<Settings>>,
) -> Controls {
    let controls = gtk::Box::new(gtk::Orientation::Vertical, 4);
    controls.add_css_class("controls");

    let seek_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let elapsed = gtk::Label::new(Some("0:00"));
    elapsed.add_css_class("time-label");
    elapsed.set_halign(gtk::Align::Start);
    let total = gtk::Label::new(Some("0:00"));
    total.add_css_class("time-label");
    total.set_halign(gtk::Align::End);
    let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
    seek.set_draw_value(false);
    seek.set_hexpand(true);
    setup_scrub_preview(&seek, player.clone(), playlist.clone());
    seek_row.append(&elapsed);
    seek_row.append(&seek);
    seek_row.append(&total);
    controls.append(&seek_row);

    let buttons = gtk::CenterBox::new();
    let left = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    let right = gtk::Box::new(gtk::Orientation::Horizontal, 2);

    let audio_button = gtk::MenuButton::new();
    audio_button.set_icon_name("audio-speakers-symbolic");
    audio_button.set_tooltip_text(Some("Audio track"));
    let (audio_popover, _) = build_track_popover(player.clone(), "audio", "aid");
    audio_button.set_popover(Some(&audio_popover));
    left.append(&audio_button);

    let subtitle_button = gtk::MenuButton::new();
    subtitle_button.set_icon_name("format-justify-left-symbolic");
    subtitle_button.set_tooltip_text(Some("Subtitles"));
    let (subtitle_popover, subtitle_actions) = build_track_popover(player.clone(), "sub", "sid");
    {
        let add = gtk::Button::with_label("Add Subtitle File…");
        add.add_css_class("flat");
        add.set_halign(gtk::Align::Fill);
        {
            let window = window.clone();
            let player = player.clone();
            let popover = subtitle_popover.clone();
            add.connect_clicked(move |_| {
                popover.popdown();
                add_subtitle_dialog(&window, &player);
            });
        }
        subtitle_actions.append(&add);

        let generate = gtk::Button::with_label("Generate Subtitles (Parakeet v3)");
        generate.add_css_class("flat");
        generate.set_halign(gtk::Align::Fill);
        {
            let window = window.clone();
            let player = player.clone();
            let playlist = playlist.clone();
            let toast = toast.clone();
            let popover = subtitle_popover.clone();
            generate.connect_clicked(move |_| {
                popover.popdown();
                start_subtitle_job(&window, &player, &playlist, &toast);
            });
        }
        subtitle_actions.append(&generate);

        let search_online = gtk::Button::with_label("Search OpenSubtitles…");
        search_online.add_css_class("flat");
        search_online.set_halign(gtk::Align::Fill);
        {
            let window = window.clone();
            let player = player.clone();
            let playlist = playlist.clone();
            let settings = settings.clone();
            let toast = toast.clone();
            let popover = subtitle_popover.clone();
            search_online.connect_clicked(move |_| {
                popover.popdown();
                crate::ui::subtitles_dialog::present(
                    &window,
                    player.clone(),
                    playlist.clone(),
                    settings.clone(),
                    toast.clone(),
                );
            });
        }
        subtitle_actions.append(&search_online);

        let auto_online = gtk::Button::with_label("Download Best Match");
        auto_online.add_css_class("flat");
        auto_online.set_halign(gtk::Align::Fill);
        {
            let player = player.clone();
            let playlist = playlist.clone();
            let settings = settings.clone();
            let toast = toast.clone();
            let popover = subtitle_popover.clone();
            auto_online.connect_clicked(move |_| {
                popover.popdown();
                auto_subtitle(&player, &playlist, &settings, &toast);
            });
        }
        subtitle_actions.append(&auto_online);

        let delay_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let minus = gtk::Button::with_label("−0.1s");
        minus.add_css_class("flat");
        let delay_label = gtk::Label::new(Some("0.0s"));
        delay_label.add_css_class("caption");
        delay_label.add_css_class("dim-label");
        let plus = gtk::Button::with_label("+0.1s");
        plus.add_css_class("flat");
        {
            let player = player.clone();
            let delay_label = delay_label.clone();
            minus.connect_clicked(move |_| {
                adjust_sub_delay(&player, -0.1);
                delay_label.set_text(&format!("{:.1}s", player.get_f64("sub-delay").unwrap_or(0.0)));
            });
        }
        {
            let player = player.clone();
            let delay_label = delay_label.clone();
            plus.connect_clicked(move |_| {
                adjust_sub_delay(&player, 0.1);
                delay_label.set_text(&format!("{:.1}s", player.get_f64("sub-delay").unwrap_or(0.0)));
            });
        }
        delay_row.append(&minus);
        delay_row.append(&delay_label);
        delay_row.append(&plus);
        subtitle_actions.append(&delay_row);
    }
    subtitle_button.set_popover(Some(&subtitle_popover));
    left.append(&subtitle_button);

    let prev = gtk::Button::from_icon_name("media-skip-backward-symbolic");
    prev.add_css_class("flat");
    prev.set_tooltip_text(Some("Previous"));
    {
        let player = player.clone();
        let playlist = playlist.clone();
        prev.connect_clicked(move |_| play_step(&player, &playlist, -1));
    }

    let play_button = gtk::Button::from_icon_name("media-playback-start-symbolic");
    play_button.add_css_class("circular");
    play_button.add_css_class("suggested-action");
    play_button.set_tooltip_text(Some("Play / Pause"));

    let next = gtk::Button::from_icon_name("media-skip-forward-symbolic");
    next.add_css_class("flat");
    next.set_tooltip_text(Some("Next"));
    {
        let player = player.clone();
        let playlist = playlist.clone();
        next.connect_clicked(move |_| play_step(&player, &playlist, 1));
    }

    let center = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    center.append(&prev);
    center.append(&play_button);
    center.append(&next);
    buttons.set_center_widget(Some(&center));
    buttons.set_start_widget(Some(&left));
    buttons.set_end_widget(Some(&right));

    let volume_adjustment = gtk::Adjustment::new(100.0, 0.0, 150.0, 5.0, 10.0, 0.0);
    let volume = gtk::ScaleButton::new(
        0.0,
        150.0,
        5.0,
        &[
            "audio-volume-muted-symbolic",
            "audio-volume-low-symbolic",
            "audio-volume-medium-symbolic",
            "audio-volume-high-symbolic",
        ],
    );
    volume.set_adjustment(&volume_adjustment);
    volume.set_value(settings.borrow().volume.unwrap_or(100.0));
    volume.set_tooltip_text(Some("Volume"));
    {
        let player = player.clone();
        let settings = settings.clone();
        volume.connect_value_changed(move |_button, value| {
            let _ = player.set_property_string("volume", &value.to_string());
            settings.borrow_mut().volume = Some(value);
            settings::save(&settings.borrow());
        });
    }
    right.append(&volume);

    let video_button = gtk::MenuButton::new();
    video_button.set_icon_name("video-display-symbolic");
    video_button.set_tooltip_text(Some("Video adjustments"));
    video_button.set_popover(Some(&build_video_popover(
        player.clone(),
        settings.clone(),
        toast.clone(),
    )));
    right.append(&video_button);

    let repeat_button = gtk::Button::from_icon_name("media-playlist-repeat-symbolic");
    repeat_button.add_css_class("flat");
    repeat_button.set_tooltip_text(Some("Repeat: off / playlist / file"));
    {
        let playlist = playlist.clone();
        let settings = settings.clone();
        let handler = repeat_button.clone();
        let button = repeat_button.clone();
        handler.connect_clicked(move |_| {
            let repeat = {
                let mut state = playlist.borrow_mut();
                state.repeat = state.repeat.next();
                state.repeat
            };
            button.set_icon_name(repeat_icon(repeat));
            if repeat == Repeat::Off {
                button.remove_css_class("accent");
            } else {
                button.add_css_class("accent");
            }
            settings.borrow_mut().repeat = Some(repeat.as_str().into());
            settings::save(&settings.borrow());
        });
    }
    right.append(&repeat_button);

    let fullscreen = gtk::Button::from_icon_name("view-fullscreen-symbolic");
    fullscreen.add_css_class("flat");
    fullscreen.set_tooltip_text(Some("Fullscreen (F11)"));
    fullscreen.set_action_name(Some("win.fullscreen"));
    right.append(&fullscreen);

    controls.append(&buttons);
    Controls {
        widget: controls,
        seek,
        elapsed,
        total,
        play_button,
        seek_row,
        subtitle_button,
        audio_button,
        video_button,
        repeat_button,
        fullscreen_button: fullscreen,
        volume,
    }
}

fn setup_scrub_preview(
    seek: &gtk::Scale,
    player: Rc<Player>,
    playlist: Rc<RefCell<PlaylistState>>,
) {
    let popover = gtk::Popover::new();
    popover.set_parent(seek);
    popover.set_has_arrow(false);
    popover.set_autohide(false);
    popover.set_position(gtk::PositionType::Bottom);
    popover.set_can_focus(false);
    popover.set_focusable(false);
    popover.add_css_class("scrub-preview");

    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_size_request(160, 90);
    picture.set_can_shrink(true);
    let time = gtk::Label::new(Some("0:00"));
    time.add_css_class("scrub-time");
    time.set_halign(gtk::Align::Start);
    time.set_valign(gtk::Align::End);

    let staged = gtk::Overlay::new();
    staged.set_child(Some(&picture));
    staged.add_overlay(&time);

    let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
    frame.add_css_class("scrub-frame");
    frame.set_overflow(gtk::Overflow::Hidden);
    frame.append(&staged);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&frame);
    popover.set_child(Some(&content));

    let scrub = Rc::new(RefCell::new(Scrub::default()));

    let motion = gtk::EventControllerMotion::new();
    {
        let popover = popover.clone();
        let picture = picture.clone();
        let time = time.clone();
        let scrub = scrub.clone();
        let player = player.clone();
        let playlist = playlist.clone();
        let seek = seek.clone();
        motion.connect_motion(move |_, x, _y| {
            let duration = player.get_f64("duration").unwrap_or(0.0);
            let current = {
                let state = playlist.borrow();
                state
                    .current
                    .and_then(|index| state.items.get(index))
                    .map(|item| (item.path.clone(), item.kind))
            };
            let Some((path, kind)) = current else {
                popover.popdown();
                return;
            };
            if duration <= 0.0 || kind != MediaKind::Video || path.starts_with("http") {
                scrub.borrow_mut().wanted = None;
                popover.popdown();
                return;
            }
            let width = seek.width().max(1) as f64;
            let seconds = duration * (x / width).clamp(0.0, 1.0);
            time.set_text(&format_time(seconds));
            let rect = gdk::Rectangle::new(x as i32, 0, 1, 1);
            popover.set_pointing_to(Some(&rect));
            popover.popup();

            // Only the newest position is kept: while the pointer moves, each
            // decode finishes and the next one starts from wherever it is now.
            {
                let mut state = scrub.borrow_mut();
                let new_key = (path.clone(), (seconds * 2.0).round() as i64);
                if state.busy && state.in_flight.as_ref() != Some(&new_key) {
                    // Supersede the in-flight decode: its thread notices the
                    // generation change, kills ffmpeg and frees the slot so
                    // the newest position starts right away.
                    state.generation.fetch_add(1, Ordering::Relaxed);
                }
                state.wanted = Some(Frame { path, seconds });
                state.last_motion = Some(Instant::now());
            }
            fetch_next(&scrub, &picture, false);
        });
    }
    {
        let popover = popover.clone();
        let scrub = scrub.clone();
        motion.connect_leave(move |_| {
            scrub.borrow_mut().wanted = None;
            popover.popdown();
        });
    }
    seek.add_controller(motion);
    // When the pointer stops, refine the preview to the exact frame: the
    // fast pass shows the nearest keyframe (skip-frame decode), which can
    // be a few seconds off on long-GOP files.
    {
        let scrub = scrub.clone();
        let picture = picture.clone();
        glib::timeout_add_local(Duration::from_millis(60), move || {
            let due = {
                let state = scrub.borrow();
                !state.busy
                    && state.wanted_key().is_some()
                    && state.wanted_key() != state.exact_for
                    && state
                        .last_motion
                        .is_some_and(|t| t.elapsed() > Duration::from_millis(180))
            };
            if due {
                fetch_next(&scrub, &picture, true);
            }
            glib::ControlFlow::Continue
        });
    }
}

/// A position under the pointer. Frames are keyed by half a second, so
/// neighbouring pixels share one decoded picture.
struct Frame {
    path: String,
    seconds: f64,
}

#[derive(Default)]
struct Scrub {
    cache: HashMap<(String, i64), gdk::Texture>,
    wanted: Option<Frame>,
    busy: bool,
    generation: Arc<AtomicU64>,
    in_flight: Option<(String, i64)>,
    exact_for: Option<(String, i64)>,
    last_motion: Option<Instant>,
    last_spawn: Option<Instant>,
}

impl Scrub {
    fn wanted_key(&self) -> Option<(String, i64)> {
        self.wanted
            .as_ref()
            .map(|frame| (frame.path.clone(), (frame.seconds * 2.0).round() as i64))
    }
}

/// Shows the wanted frame, decoding it when it is not cached. At most one
/// ffmpeg runs at a time; when it finishes, the newest wanted frame starts.
fn fetch_next(scrub: &Rc<RefCell<Scrub>>, picture: &gtk::Picture, exact: bool) {
    let key = {
        let state = scrub.borrow();
        if state.busy {
            return;
        }
        match state.wanted_key() {
            Some(key) => key,
            None => return,
        }
    };
    {
        let state = scrub.borrow();
        if let Some(texture) = state.cache.get(&key).cloned() {
            if !exact || state.exact_for.as_ref() == Some(&key) {
                picture.set_paintable(Some(&texture));
                return;
            }
        }
        // Spawn throttle while the pointer sweeps: at most ~11 ffmpeg
        // launches per second; the pollers retry until the slot frees.
        if state.last_spawn.is_some_and(|t| t.elapsed() < Duration::from_millis(90)) {
            return;
        }
    }

    {
        let mut state = scrub.borrow_mut();
        state.busy = true;
        state.in_flight = Some(key.clone());
        state.last_spawn = Some(Instant::now());
    }
    let generation = scrub.borrow().generation.clone();
    let my_generation = generation.load(Ordering::Relaxed);
    let (sender, receiver) = mpsc::channel::<Option<Vec<u8>>>();
    {
        let path = key.0.clone();
        let timestamp = format!("{:.2}", key.1 as f64 / 2.0);
        let args: Vec<String> = {
            let mut v: Vec<String> = ["-hide_banner", "-loglevel", "error"]
                .into_iter()
                .map(|s| s.to_string())
                .collect();
            if !exact {
                // Fast pass while moving: decode only keyframes. The frame
                // can be a few seconds early on long-GOP files; the exact
                // pass replaces it once the pointer stops.
                v.push("-skip_frame".into());
                v.push("nokey".into());
            }
            v.extend([
                "-ss".to_string(),
                timestamp.clone(),
                "-i".to_string(),
                path.clone(),
                "-frames:v".into(),
                "1".into(),
                "-vf".into(),
                "scale=160:-2".into(),
                "-f".into(),
                "image2pipe".into(),
                "-vcodec".into(),
                "png".into(),
                "pipe:1".into(),
            ]);
            v
        };
        std::thread::spawn(move || {
            let mut ffmpeg =
                crate::platform::command(crate::platform::helper_program("ffmpeg"));
            let bytes = crate::platform::output_cancellable(ffmpeg.args(&args), || {
                generation.load(Ordering::Relaxed) != my_generation
            });
            let _ = sender.send(bytes);
        });
    }

    let scrub = scrub.clone();
    let picture = picture.clone();
    glib::timeout_add_local(Duration::from_millis(8), move || {
        let bytes = match receiver.try_recv() {
            Ok(bytes) => bytes,
            Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        let texture = bytes.and_then(|bytes| {
            gdk::Texture::from_bytes(&glib::Bytes::from(&bytes)).ok()
        });
        let stale = {
            let mut state = scrub.borrow_mut();
            state.busy = false;
            state.in_flight = None;
            // A frame that cannot be decoded counts as done too; otherwise the
            // refine timer would start ffmpeg again and again for it.
            let superseded = state.generation.load(Ordering::Relaxed) != my_generation;
            if exact && (texture.is_some() || !superseded) {
                state.exact_for = Some(key.clone());
            }
            if let Some(texture) = &texture {
                if state.cache.len() > 240 {
                    state.cache.clear();
                }
                state.cache.insert(key.clone(), texture.clone());
            }
            state.wanted_key().as_ref() != Some(&key)
        };
        if stale {
            // The pointer moved on while this frame decoded: fetch the newest.
            fetch_next(&scrub, &picture, false);
        } else if let Some(texture) = texture {
            picture.set_paintable(Some(&texture));
        }
        glib::ControlFlow::Break
    });
}

#[allow(deprecated)]
fn build_video_popover(
    player: Rc<Player>,
    settings: Rc<RefCell<Settings>>,
    toast: adw::ToastOverlay,
) -> gtk::Popover {
    let popover = gtk::Popover::new();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_top(10);
    content.set_margin_bottom(10);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_size_request(300, -1);

    let heading = gtk::Label::new(Some("Picture"));
    heading.add_css_class("heading");
    heading.set_halign(gtk::Align::Start);
    content.append(&heading);

    let fields: [(&str, &str, f64); 5] = [
        ("Brightness", "brightness", settings.borrow().video_brightness.unwrap_or(0.0)),
        ("Contrast", "contrast", settings.borrow().video_contrast.unwrap_or(0.0)),
        ("Gamma", "gamma", settings.borrow().video_gamma.unwrap_or(0.0)),
        ("Saturation", "saturation", settings.borrow().video_saturation.unwrap_or(0.0)),
        ("Zoom", "video-zoom", settings.borrow().video_zoom.unwrap_or(0.0)),
    ];
    for (label, property, value) in fields {
        let row = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let name = gtk::Label::new(Some(label));
        name.set_halign(gtk::Align::Start);
        name.add_css_class("caption");
        name.add_css_class("dim-label");
        let (min, max) = if property == "video-zoom" {
            (-1.0, 2.0)
        } else {
            (-100.0, 100.0)
        };
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, 0.5);
        scale.set_value(value);
        scale.set_draw_value(true);
        scale.set_hexpand(true);
        {
            let settings = settings.clone();
            let player = player.clone();
            scale.connect_value_changed(move |scale| {
                let value = scale.value();
                {
                    let mut settings = settings.borrow_mut();
                    match property {
                        "brightness" => settings.video_brightness = Some(value),
                        "contrast" => settings.video_contrast = Some(value),
                        "gamma" => settings.video_gamma = Some(value),
                        "saturation" => settings.video_saturation = Some(value),
                        _ => settings.video_zoom = Some(value),
                    }
                    settings::save(&settings);
                }
                let _ = player.set_property_string(property, &value.to_string());
            });
        }
        row.append(&name);
        row.append(&scale);
        content.append(&row);
    }

    let separator = gtk::Separator::new(gtk::Orientation::Horizontal);
    content.append(&separator);

    let geometry = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let rotate = gtk::Button::with_label("Rotate 90°");
    rotate.add_css_class("flat");
    {
        let settings = settings.clone();
        let player = player.clone();
        rotate.connect_clicked(move |button| {
            let next = (settings.borrow().video_rotate.unwrap_or(0) + 90) % 360;
            settings.borrow_mut().video_rotate = Some(next);
            settings::save(&settings.borrow());
            let _ = player.set_property_string("video-rotate", &next.to_string());
            button.set_label(&format!("Rotate {next}°"));
        });
    }
    geometry.append(&rotate);

    let flip_h = gtk::ToggleButton::with_label("H");
    flip_h.set_tooltip_text(Some("Flip horizontally"));
    flip_h.set_active(settings.borrow().flip_h.unwrap_or(false));
    {
        let settings = settings.clone();
        let player = player.clone();
        flip_h.connect_toggled(move |button| {
            settings.borrow_mut().flip_h = Some(button.is_active());
            settings::save(&settings.borrow());
            apply_video_filters(&player, &settings.borrow());
        });
    }
    geometry.append(&flip_h);

    let flip_v = gtk::ToggleButton::with_label("V");
    flip_v.set_tooltip_text(Some("Flip vertically"));
    flip_v.set_active(settings.borrow().flip_v.unwrap_or(false));
    {
        let settings = settings.clone();
        let player = player.clone();
        flip_v.connect_toggled(move |button| {
            settings.borrow_mut().flip_v = Some(button.is_active());
            settings::save(&settings.borrow());
            apply_video_filters(&player, &settings.borrow());
        });
    }
    geometry.append(&flip_v);
    content.append(&geometry);

    let aspect = gtk::ComboBoxText::new();
    for (value, label) in [
        ("auto", "Auto aspect"),
        ("16:9", "16:9"),
        ("4:3", "4:3"),
        ("21:9", "21:9"),
        ("1:1", "1:1"),
    ] {
        aspect.append(Some(value), label);
    }
    aspect.set_active_id(Some(
        &settings.borrow().video_aspect.clone().unwrap_or_else(|| "auto".into()),
    ));
    {
        let settings = settings.clone();
        let player = player.clone();
        aspect.connect_changed(move |combo| {
            let value = combo.active_id().unwrap_or_else(|| "auto".into());
            settings.borrow_mut().video_aspect = Some(value.to_string());
            settings::save(&settings.borrow());
            let _ = player.set_property_string(
                "video-aspect-override",
                if value == "auto" { "no" } else { &value },
            );
        });
    }
    content.append(&aspect);

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let screenshot = gtk::Button::with_label("Screenshot");
    screenshot.add_css_class("flat");
    {
        let player = player.clone();
        let toast = toast.clone();
        screenshot.connect_clicked(move |_| {
            let _ = player.command(&["screenshot"]);
            toast.add_toast(adw::Toast::new("Screenshot saved to Pictures/Vitral"));
        });
    }
    actions.append(&screenshot);
    content.append(&actions);

    popover.set_child(Some(&content));
    popover
}

fn apply_video_filters(player: &Player, settings: &Settings) {
    let mut filters: Vec<&str> = Vec::new();
    if settings.flip_h.unwrap_or(false) {
        filters.push("hflip");
    }
    if settings.flip_v.unwrap_or(false) {
        filters.push("vflip");
    }
    let _ = player.set_property_string("vf", &filters.join(","));
}

fn build_track_popover(
    player: Rc<Player>,
    kind: &'static str,
    property: &'static str,
) -> (gtk::Popover, gtk::Box) {
    let popover = gtk::Popover::new();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 2);
    root.add_css_class("track-list");
    let tracks = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let actions = gtk::Box::new(gtk::Orientation::Vertical, 2);
    root.append(&tracks);
    root.append(&actions);
    popover.set_child(Some(&root));

    {
        let tracks = tracks.clone();
        let player = player.clone();
        popover.connect_map(move |_| {
            fill_tracks(&tracks, &player, kind, property);
        });
    }

    (popover, actions)
}

fn fill_tracks(content: &gtk::Box, player: &Rc<Player>, kind: &'static str, property: &'static str) {
    while let Some(child) = content.first_child() {
        content.remove(&child);
    }

    let entries = track_entries(player, kind);
    let group: Rc<std::cell::RefCell<Option<gtk::CheckButton>>> =
        Rc::new(std::cell::RefCell::new(None));

    let none_label = if kind == "audio" {
        "No audio"
    } else {
        "No subtitles"
    };
    let none = gtk::CheckButton::with_label(none_label);
    none.set_halign(gtk::Align::Start);
    none.set_active(!entries.iter().any(|entry| entry.2));
    {
        let player = player.clone();
        none.connect_toggled(move |button| {
            if button.is_active() {
                let _ = player.set_property_string(property, "no");
            }
        });
    }
    *group.borrow_mut() = Some(none.clone());
    content.append(&none);

    for (id, title, selected) in entries {
        let button = gtk::CheckButton::with_label(&title);
        button.set_halign(gtk::Align::Start);
        if let Some(first) = group.borrow().as_ref() {
            button.set_group(Some(first));
        }
        button.set_active(selected);
        {
            let player = player.clone();
            button.connect_toggled(move |button| {
                if button.is_active() {
                    let _ = player.set_property_string(property, &id.to_string());
                }
            });
        }
        content.append(&button);
    }
}

fn track_entries(player: &Player, kind: &str) -> Vec<(i64, String, bool)> {
    let Some(json) = player.get_string("track-list") else {
        return Vec::new();
    };
    let value: serde_json::Value = serde_json::from_str(&json).unwrap_or(serde_json::Value::Null);
    let Some(list) = value.as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter(|track| track["type"].as_str() == Some(kind))
        .map(|track| {
            let id = track["id"].as_i64().unwrap_or(-1);
            let title = track["title"]
                .as_str()
                .or_else(|| track["lang"].as_str())
                .unwrap_or("Track")
                .to_string();
            let selected = track["selected"].as_bool().unwrap_or(false);
            (id, title, selected)
        })
        .collect()
}

fn open_url_dialog(
    window: &adw::ApplicationWindow,
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
) {
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("https://…"));
    entry.set_activates_default(true);
    let dialog = adw::AlertDialog::builder()
        .heading("Open URL")
        .body("Video or audio from a network URL. yt-dlp handles supported sites.")
        .build();
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("open", "Open");
    dialog.set_response_appearance("open", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("open"));
    dialog.set_close_response("cancel");
    let player = player.clone();
    let playlist = playlist.clone();
    dialog.connect_response(None, move |_, response| {
        if response != "open" {
            return;
        }
        let url = entry.text().to_string();
        if url.trim().is_empty() {
            return;
        }
        open_url(&player, &playlist, url.trim());
    });
    crate::ui::dismiss::register(&dialog);
    dialog.present(Some(window));
}

fn open_url(player: &Rc<Player>, playlist: &Rc<RefCell<PlaylistState>>, url: &str) {
    let item = MediaItem {
        path: url.to_string(),
        kind: MediaKind::Video,
        title: url.to_string(),
    };
    {
        let mut state = playlist.borrow_mut();
        state.replace_items(None, vec![item.clone()], Some(0));
    }
    let _ = player.command(&["stop"]);
    if let Err(err) = player.load_file(&item.path, "replace") {
        eprintln!("Vitral: cannot open URL {url}: {err}");
    }
    let _ = player.set_flag("pause", false);
}

fn open_files_dialog(
    window: &adw::ApplicationWindow,
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    toast: &adw::ToastOverlay,
) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title("Open Files");
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Media"));
    for mime in ["video/*", "audio/*", "image/*"] {
        filter.add_mime_type(mime);
    }
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));
    dialog.set_default_filter(Some(&filter));

    let player = player.clone();
    let playlist = playlist.clone();
    let toast = toast.clone();
    dialog.open_multiple(Some(window), None::<&gio::Cancellable>, move |result| {
        let Ok(model) = result else {
            return;
        };
        let paths: Vec<String> = (0..model.n_items())
            .filter_map(|index| model.item(index).and_downcast::<gio::File>())
            .filter_map(|file| file.path())
            .filter_map(|path| path.to_str().map(ToString::to_string))
            .collect();
        if paths.is_empty() {
            return;
        }
        if paths.len() == 1 {
            play_file(&player, &playlist, &paths[0]);
            return;
        }
        // An explicit multi-selection wins over the folder context.
        let items: Vec<MediaItem> = paths
            .iter()
            .map(|path| media_item(path))
            .collect();
        {
            let mut state = playlist.borrow_mut();
            state.replace_items(None, items.clone(), Some(0));
        }
        load_playlist(&player, &items, 0);
        if items.is_empty() {
            toast.add_toast(adw::Toast::new("No playable media found"));
        }
    });
}

fn open_folder_dialog(
    window: &adw::ApplicationWindow,
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    toast: &adw::ToastOverlay,
) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title("Open Folder");
    let player = player.clone();
    let playlist = playlist.clone();
    let toast = toast.clone();
    dialog.select_folder(Some(window), None::<&gio::Cancellable>, move |result| {
        if let Ok(folder) = result {
            if let Some(path) = folder.path().and_then(|path| path.to_str().map(ToString::to_string)) {
                play_folder(&player, &playlist, &path, &toast);
            }
        }
    });
}

fn media_item(path: &str) -> MediaItem {
    let path_ref = std::path::Path::new(path);
    MediaItem {
        path: path.to_string(),
        kind: media::classify_path(path_ref),
        title: path_ref
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(path)
            .to_string(),
    }
}

/// Opening a single item always rebuilds the playlist from its folder so the
/// rest of the siblings are reachable, filtered by the active media types.
pub(crate) fn play_file(
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    path: &str,
) {
    let parent = std::path::Path::new(path).parent().map(|parent| parent.to_path_buf());
    let (items, index) = {
        let mut state = playlist.borrow_mut();
        let need_scan = state.folder != parent || state.items.is_empty();
        if need_scan {
            let items = parent.as_deref().map(media::scan_folder).unwrap_or_default();
            state.replace_items(parent.clone(), items, None);
        }
        if state.index_of(path).is_none() {
            state.items.push(media_item(path));
            state.revision += 1;
        }
        let opened_kind = media::classify_path(std::path::Path::new(path));
        if opened_kind.is_media() {
            state.filter = TypeFilter::only(opened_kind);
        }
        let index = state.index_of(path).unwrap_or(0);
        state.current = Some(index);
        state.eof_handled = false;
        (state.items.clone(), index)
    };
    load_playlist(player, &items, index);
}

fn play_folder(
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    folder: &str,
    toast: &adw::ToastOverlay,
) {
    let items = media::scan_folder(std::path::Path::new(folder));
    if items.is_empty() {
        toast.add_toast(adw::Toast::new("No playable media found in this folder"));
        return;
    }
    let start = {
        let state = playlist.borrow();
        let filter = state.filter;
        items
            .iter()
            .position(|item| filter.accepts(item.kind))
            .unwrap_or(0)
    };
    {
        let mut state = playlist.borrow_mut();
        state.replace_items(Some(PathBuf::from(folder)), items.clone(), Some(start));
    }
    load_playlist(player, &items, start);
}

fn load_playlist(player: &Rc<Player>, items: &[MediaItem], start: usize) {
    let _ = player.command(&["stop"]);
    for item in items {
        if let Err(err) = player.load_file(&item.path, "append") {
            eprintln!("Vitral: cannot append {}: {err}", item.path);
        }
    }
    let _ = player.command(&["playlist-play-index", &start.to_string()]);
    let _ = player.set_flag("pause", false);
}

fn play_step(player: &Rc<Player>, playlist: &Rc<RefCell<PlaylistState>>, direction: i32) {
    let mut state = playlist.borrow_mut();
    if let Some(index) = state.step(direction) {
        state.current = Some(index);
        state.eof_handled = false;
        let _ = player.command(&["playlist-play-index", &index.to_string()]);
        let _ = player.set_flag("pause", false);
    }
}

fn build_filter_button(
    playlist: Rc<RefCell<PlaylistState>>,
    settings: Rc<RefCell<Settings>>,
) -> (gtk::MenuButton, FilterUi) {
    let syncing = Rc::new(Cell::new(false));
    let mut switches: Vec<(u8, gtk::Switch)> = Vec::new();
    let button = gtk::MenuButton::new();
    button.set_label("Types");
    button.set_tooltip_text(Some("Media types in the playlist"));

    let popover = gtk::Popover::new();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.set_margin_top(10);
    content.set_margin_bottom(10);
    content.set_margin_start(12);
    content.set_margin_end(12);
    let heading = gtk::Label::new(Some("Show in the playlist"));
    heading.add_css_class("heading");
    heading.set_halign(gtk::Align::Start);
    content.append(&heading);

    for (label, flag) in [
        ("Video", 0u8),
        ("Audio", 1u8),
        ("Images", 2u8),
    ] {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let name = gtk::Label::new(Some(label));
        name.set_halign(gtk::Align::Start);
        name.set_hexpand(true);
        let switch = gtk::Switch::new();
        switch.set_active({
            let state = playlist.borrow();
            match flag {
                0 => state.filter.video,
                1 => state.filter.audio,
                _ => state.filter.image,
            }
        });
        {
            let playlist = playlist.clone();
            let settings = settings.clone();
            let syncing = syncing.clone();
            switch.connect_state_set(move |_, active| {
                if syncing.get() {
                    return glib::Propagation::Proceed;
                }
                {
                    let mut state = playlist.borrow_mut();
                    match flag {
                        0 => state.filter.video = active,
                        1 => state.filter.audio = active,
                        _ => state.filter.image = active,
                    }
                }
                {
                    let mut settings = settings.borrow_mut();
                    match flag {
                        0 => settings.filter_video = Some(active),
                        1 => settings.filter_audio = Some(active),
                        _ => settings.filter_image = Some(active),
                    }
                    settings::save(&settings);
                }
                glib::Propagation::Proceed
            });
        }
        row.append(&name);
        row.append(&switch);
        content.append(&row);
        switches.push((flag, switch));
    }

    popover.set_child(Some(&content));
    button.set_popover(Some(&popover));
    (
        button,
        FilterUi {
            switches,
            syncing,
        },
    )
}

fn add_subtitle_dialog(window: &adw::ApplicationWindow, player: &Rc<Player>) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title("Add Subtitle");
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Subtitles"));
    for suffix in ["srt", "ass", "ssa", "vtt", "sub", "sup"] {
        filter.add_suffix(suffix);
    }
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));
    dialog.set_default_filter(Some(&filter));

    let player = player.clone();
    dialog.open(Some(window), None::<&gio::Cancellable>, move |result| {
        let Ok(file) = result else {
            return;
        };
        if let Some(path) = file.path().and_then(|path| path.to_str().map(ToString::to_string)) {
            let _ = player.command(&["sub-add", &path, "select"]);
        }
    });
}

enum SubtitleEvent {
    Progress(f64, String),
    Done(PathBuf),
    Failed(String),
}

fn start_subtitle_job(
    window: &adw::ApplicationWindow,
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    toast: &adw::ToastOverlay,
) {
    let media = {
        let state = playlist.borrow();
        state
            .current
            .and_then(|index| state.items.get(index))
            .cloned()
    };
    let Some(media) = media else {
        toast.add_toast(adw::Toast::new("Open a video first"));
        return;
    };
    if media.kind != MediaKind::Video {
        toast.add_toast(adw::Toast::new("Automatic subtitles need a video file"));
        return;
    }

    let pack = subs::pack();
    if !subs::pack_ready(&pack) {
        if let Some(err) = subs::missing_unmanaged_error(&pack) {
            toast.add_toast(adw::Toast::new(&err));
            return;
        }
        let dialog = adw::AlertDialog::builder()
            .heading("Download the Parakeet v3 pack?")
            .body("Subtitles run locally: nothing is uploaded. The app needs the Parakeet v3 model (about 740 MB), downloaded once and checked with SHA-256.")
            .build();
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("download", "Download");
        dialog.set_response_appearance("download", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("download"));
        dialog.set_close_response("cancel");
        let window_clone = window.clone();
        let player = player.clone();
        let toast = toast.clone();
        let path = PathBuf::from(&media.path);
        dialog.connect_response(None, move |_, response| {
            if response == "download" {
                run_subtitle_pipeline(&window_clone, &player, path.clone(), toast.clone(), true);
            }
        });
        crate::ui::dismiss::register(&dialog);
        dialog.present(Some(window));
        return;
    }

    run_subtitle_pipeline(
        window,
        player,
        PathBuf::from(&media.path),
        toast.clone(),
        false,
    );
}

fn run_subtitle_pipeline(
    window: &adw::ApplicationWindow,
    player: &Rc<Player>,
    media: PathBuf,
    toast: adw::ToastOverlay,
    download: bool,
) {
    let dialog = adw::Dialog::builder().content_width(460).build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(18);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    let label = gtk::Label::new(Some("Preparing…"));
    label.set_halign(gtk::Align::Start);
    label.set_wrap(true);
    let progress = gtk::ProgressBar::new();
    progress.set_show_text(true);
    let cancel = gtk::Button::with_label("Cancel");
    content.append(&label);
    content.append(&progress);
    content.append(&cancel);
    dialog.set_child(Some(&content));

    let cancelled = Arc::new(AtomicBool::new(false));
    {
        let cancelled = cancelled.clone();
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| {
            cancelled.store(true, Ordering::Relaxed);
            dialog.close();
        });
    }

    let (sender, receiver) = mpsc::channel::<SubtitleEvent>();
    let worker_cancel = cancelled.clone();
    {
        // Dismissing the progress card (outside click included) also stops
        // the worker instead of leaving it running in the background.
        let cancelled = cancelled.clone();
        dialog.connect_closed(move |_| {
            cancelled.store(true, Ordering::Relaxed);
        });
    }
    std::thread::spawn(move || {
        let send = |event: SubtitleEvent| {
            let _ = sender.send(event);
        };
        let pack = subs::pack();
        let pack = if download {
            let progress = {
                let sender = sender.clone();
                move |fraction: f64, status: &str| {
                    let _ = sender.send(SubtitleEvent::Progress(fraction * 0.15, status.into()));
                }
            };
            match subs::download_pack(worker_cancel.clone(), &progress) {
                Ok(pack) => pack,
                Err(err) => {
                    send(SubtitleEvent::Failed(err));
                    return;
                }
            }
        } else {
            pack
        };
        let temp = subs::data_dir().join("tmp");
        let _ = std::fs::create_dir_all(&temp);
        let wav = temp.join("audio.wav");
        {
            let sender = sender.clone();
            let progress = move |fraction: f64| {
                let _ = sender.send(SubtitleEvent::Progress(
                    0.15 + fraction * 0.20,
                    "Extracting audio".into(),
                ));
            };
            if let Err(err) = subs::extract_wav(&media, &wav, &worker_cancel, &progress) {
                send(SubtitleEvent::Failed(err));
                return;
            }
        }
        let words = {
            let sender = sender.clone();
            let progress = move |fraction: f64| {
                let _ = sender.send(SubtitleEvent::Progress(
                    0.35 + fraction * 0.60,
                    "Transcribing with Parakeet v3".into(),
                ));
            };
            match subs::transcribe(&pack, &wav, &worker_cancel, &progress) {
                Ok(words) => words,
                Err(err) => {
                    send(SubtitleEvent::Failed(err));
                    return;
                }
            }
        };
        let srt = subs::subtitle_path(&media);
        if let Err(err) = subs::write_srt(&srt, &words) {
            send(SubtitleEvent::Failed(err));
            return;
        }
        if std::env::var_os("VITRAL_KEEP_WAV").is_none() {
            let _ = std::fs::remove_file(&wav);
        }
        send(SubtitleEvent::Done(srt));
    });

    let player = player.clone();
    let receiver_done = dialog.clone();
    let cancelled_done = cancelled.clone();
    glib::timeout_add_local(Duration::from_millis(150), move || {
        loop {
            match receiver.try_recv() {
                Ok(SubtitleEvent::Progress(fraction, status)) => {
                    if cancelled_done.load(Ordering::Relaxed) {
                        return glib::ControlFlow::Break;
                    }
                    progress.set_fraction(fraction.clamp(0.0, 1.0));
                    label.set_text(&status);
                }
                Ok(SubtitleEvent::Done(path)) => {
                    let _ = player.command(&[
                        "sub-add",
                        &path.to_string_lossy(),
                        "select",
                    ]);
                    toast.add_toast(adw::Toast::new("Subtitles generated"));
                    receiver_done.close();
                    return glib::ControlFlow::Break;
                }
                Ok(SubtitleEvent::Failed(err)) => {
                    eprintln!("Vitral: subtitle generation failed: {err}");
                    toast.add_toast(adw::Toast::new(&format!("Subtitles failed: {err}")));
                    receiver_done.close();
                    return glib::ControlFlow::Break;
                }
                Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => return glib::ControlFlow::Break,
            }
        }
    });

    crate::ui::dismiss::register(&dialog);
    dialog.present(Some(window));
}

fn has_editable_focus(window: &adw::ApplicationWindow) -> bool {
    let mut widget = gtk::prelude::GtkWindowExt::focus(window);
    while let Some(current) = widget {
        if current.is::<gtk::Editable>() {
            return true;
        }
        if current.is::<gtk::Window>() {
            break;
        }
        widget = current.parent();
    }
    false
}

fn toggle_fullscreen(
    window: &adw::ApplicationWindow,
    header: &adw::HeaderBar,
    button: &gtk::Button,
) {
    let enter = !window.is_fullscreen();
    if enter {
        window.fullscreen();
    } else {
        window.unfullscreen();
    }
    // The controls stay mounted so moving the pointer still reveals the
    // playback bar; only the header goes away in fullscreen.
    header.set_visible(!enter);
    button.set_icon_name(if enter {
        "view-restore-symbolic"
    } else {
        "view-fullscreen-symbolic"
    });
    button.set_tooltip_text(Some(if enter {
        "Exit fullscreen (F11)"
    } else {
        "Fullscreen (F11)"
    }));
}

fn auto_subtitle(
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    settings: &Rc<RefCell<Settings>>,
    toast: &adw::ToastOverlay,
) {
    let media = {
        let state = playlist.borrow();
        state
            .current
            .and_then(|index| state.items.get(index))
            .filter(|item| item.kind == MediaKind::Video && !item.path.starts_with("http"))
            .cloned()
    };
    let Some(media) = media else {
        toast.add_toast(adw::Toast::new("Open a local video first"));
        return;
    };
    let key = settings
        .borrow()
        .opensubtitles_key
        .clone()
        .filter(|key| !key.trim().is_empty())
        .or_else(|| std::env::var("VITRAL_OPENSUBTITLES_API_KEY").ok());
    let Some(key) = key else {
        toast.add_toast(adw::Toast::new(
            "Add your OpenSubtitles API key in Preferences → Subtitles",
        ));
        return;
    };
    let language = settings
        .borrow()
        .subtitle_language
        .clone()
        .unwrap_or_else(|| "es".into());
    let path = std::path::PathBuf::from(&media.path);
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("subtitle");
    let destination = path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join(format!("{stem}.{language}.opensubtitles.srt"));

    toast.add_toast(adw::Toast::new("Searching OpenSubtitles…"));
    let (sender, receiver) = mpsc::channel::<Result<(String, String), String>>();
    let query = media.title.clone();
    let destination_for_worker = destination.clone();
    std::thread::spawn(move || {
        let result = opensubtitles::download_best(
            &key,
            &query,
            &language,
            &destination_for_worker,
        );
        let _ = sender.send(result);
    });

    let player = player.clone();
    let toast = toast.clone();
    glib::timeout_add_local(Duration::from_millis(150), move || {
        match receiver.try_recv() {
            Ok(Ok((release, _language))) => {
                let _ = player.command(&[
                    "sub-add",
                    &destination.to_string_lossy(),
                    "select",
                ]);
                toast.add_toast(adw::Toast::new(&format!("Subtitle: {release}")));
                glib::ControlFlow::Break
            }
            Ok(Err(err)) => {
                eprintln!("Vitral: automatic subtitle failed: {err}");
                toast.add_toast(adw::Toast::new(&format!("Subtitles: {err}")));
                glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
        }
    });
}

fn adjust_sub_delay(player: &Player, delta: f64) {
    let current = player.get_f64("sub-delay").unwrap_or(0.0);
    let next = (current + delta).clamp(-30.0, 30.0);
    let _ = player.set_property_string("sub-delay", &format!("{next:.1}"));
}

fn repeat_icon(repeat: Repeat) -> &'static str {
    match repeat {
        Repeat::Off | Repeat::Playlist => "media-playlist-repeat-symbolic",
        Repeat::File => "media-playlist-repeat-song-symbolic",
    }
}

fn zoom_image(player: &Player, delta: f64) {
    let zoom = player.get_f64("video-zoom").unwrap_or(0.0) + delta;
    let _ = player.set_property_string("video-zoom", &zoom.clamp(-1.0, 4.0).to_string());
}

fn pan_image(player: &Player, property: &str, delta: f64) {
    let pan = player.get_f64(property).unwrap_or(0.0) + delta;
    let _ = player.set_property_string(property, &pan.clamp(-1.0, 1.0).to_string());
}

pub fn format_time(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as i64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}
