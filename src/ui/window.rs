use libadwaita as adw;
// Main window: playback surface, controls and file opening.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::{tr, tr_message, tr_with};
use crate::history::{self, HistoryEntry};
use crate::media::{self, MediaItem, MediaKind, PlaylistState, TypeFilter};
use crate::media::Repeat;
use crate::mpv::Player;
use crate::playlist_file;
use crate::platform::Awake;
use crate::positions;
use crate::opensubtitles::{self, Client, Query, SubtitleResult};
use crate::series;
use crate::session;
use crate::settings::{self, Settings};
use crate::sites::is_address;
use crate::subs;
use crate::translate;
use crate::ui::autohide::AutoHide;
use crate::platform::media_controls::Button;
use crate::ui::backdrop::Backdrop;
use crate::ui::cast::TvPage;
use crate::ui::chapters::{chapters, step_chapter, Marks};
use crate::ui::hdr::Hdr;
use crate::ui::home::Home;
use crate::ui::mini::Mini;
use crate::ui::next_card::NextCard;
use crate::ui::now_playing::NowPlaying;
use crate::ui::opening::Opening;
use crate::ui::options::{next_speed, set_speed, set_voices, speed_of, voices_label, Options, Page};
use crate::ui::player_area::VideoArea;
use crate::ui::part_loop::PartLoop;
use crate::ui::playlist_panel::PlaylistPanel;
use crate::ui::popups::{hint, name, Popups};
use crate::ui::preview::Preview;
use crate::ui::updater::Updater;
use crate::voices::VoiceFilter;
use crate::ui::language_mode::LanguageMode;
use crate::ui::recap::{self, ResumeCard};
use crate::ui::repeat_line::RepeatLine;
use crate::ui::series_shelf::{self, SeriesShelf};
use crate::ui::skip::SkipButton;
use crate::ui::speech_search::{self, Library};
use crate::ui::subtitles_dialog;
use gio::prelude::*;
use glib::Propagation;
use gtk::prelude::*;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;
use std::time::Duration;

pub struct PlayerWindow {
    window: adw::ApplicationWindow,
    player: Rc<Player>,
    playlist: Rc<RefCell<PlaylistState>>,
    duration: Rc<Cell<f64>>,
    header: adw::HeaderBar,
    title: gtk::Label,
    stack: gtk::Stack,
    video_area: gtk::GLArea,
    toast: adw::ToastOverlay,
    popups: Popups,
    kind: Rc<Cell<MediaKind>>,
    audio: AudioPage,
    options: Rc<Options>,
    fullscreen_button: gtk::Button,
    volume: Volume,
    osd: Rc<Osd>,
    settings: Rc<RefCell<Settings>>,
    last_history: Rc<RefCell<Option<String>>>,
    filter_ui: FilterUi,
    panel: Rc<PlaylistPanel>,
    home: Rc<Home>,
    home_button: gtk::Button,
    opening: Rc<Opening>,
    next_card: Rc<NextCard>,
    search_button: gtk::Button,
    library: Rc<Library>,
    language: Rc<LanguageMode>,
    repeat_line: Rc<RepeatLine>,
    resume_card: Rc<ResumeCard>,
    cast: Rc<TvPage>,
    hdr: Rc<Hdr>,
    cast_button: gtk::Button,
    skip: Rc<SkipButton>,
    part_loop: Rc<PartLoop>,
    mini: Rc<Mini>,
    updater: Rc<Updater>,
    /// When the user last moved the seek bar.
    last_seek: Rc<Cell<Option<Instant>>>,
    quality_scaling: Rc<Vec<(&'static str, String)>>,
}

impl PlayerWindow {
    pub fn new(app: &adw::Application) -> Self {
        let settings = Rc::new(RefCell::new(settings::load()));
        let player = match Player::new_with(settings.borrow().gpu_next.unwrap_or(false), &crate::sites::name()) {
            Ok(player) => Rc::new(player),
            Err(err) => {
                eprintln!("Vitral: cannot start libmpv: {err}");
                std::process::exit(1);
            }
        };
        settings::apply_to_player(&player, &settings.borrow());
        crate::sites::prepare(&player, screen_lines());
        {
            let settings = settings.clone();
            player.resume_with(move |path| {
                let left_at = positions::opened(path);
                left_at.filter(|_| settings.borrow().resume.unwrap_or(true))
            });
        }
        let _ = std::fs::create_dir_all(crate::platform::pictures_dir());
        let playlist = Rc::new(RefCell::new(PlaylistState::default()));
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
            state.set_shuffle(settings.shuffle.unwrap_or(false));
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

        let popups = Popups::new();
        let toolbar = adw::ToolbarView::new();
        toolbar.set_extend_content_to_top_edge(true);
        let header = adw::HeaderBar::new();
        header.set_show_title(false);

        let home_button = gtk::Button::from_icon_name("go-previous-symbolic");
        name(&home_button, tr("Home"));
        home_button.set_action_name(Some("win.home"));
        home_button.set_visible(false);
        header.pack_start(&home_button);
        let title = gtk::Label::new(Some("Vitral"));
        title.add_css_class("now-title");
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        header.pack_start(&title);

        header.pack_end(&build_main_menu(app, &popups));

        let (filter_button, filter_ui) =
            build_filter_button(&popups, playlist.clone(), settings.clone());

        let playlist_button = gtk::Button::from_icon_name("view-list-symbolic");
        name(&playlist_button, tr("Playlist (Ctrl+P)"));
        playlist_button.set_action_name(Some("win.playlist"));
        header.pack_end(&playlist_button);
        let search_button = gtk::Button::from_icon_name("system-search-symbolic");
        name(&search_button, tr("Search what is said (Ctrl+F)"));
        search_button.set_action_name(Some("win.search-speech"));
        search_button.set_visible(false);
        header.pack_end(&search_button);

        let cast_button = gtk::Button::from_icon_name("tv-symbolic");
        name(&cast_button, tr("Watch on the TV"));
        cast_button.set_action_name(Some("win.cast"));
        cast_button.set_visible(false);
        header.pack_end(&cast_button);

        toolbar.add_top_bar(&header);

        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::Crossfade);

        let home = {
            let player = player.clone();
            let playlist = playlist.clone();
            let series = {
                let (player, playlist) = (player.clone(), playlist.clone());
                SeriesShelf::new(settings.clone(), move |paths, start| {
                    let items: Vec<MediaItem> = paths.iter().map(|path| media_item(path)).collect();
                    playlist.borrow_mut().replace_items(None, items.clone(), Some(start));
                    load_playlist(&player, &items, start);
                })
            };
            Home::new(series, move |path| {
                if is_address(path) {
                    open_url(&player, &playlist, path);
                } else {
                    play_file(&player, &playlist, path);
                }
            })
        };
        stack.add_named(&home.widget, Some("empty"));

        let video = VideoArea::new(player.clone());
        stack.add_named(&video.widget, Some("video"));

        let audio = build_audio_page();
        stack.add_named(&audio.backdrop.widget, Some("audio"));
        stack.set_visible_child_name("empty");

        let toast = adw::ToastOverlay::new();
        let osd = Osd::new();
        let controls = build_controls(
            &window,
            &popups,
            player.clone(),
            playlist.clone(),
            toast.clone(),
            settings.clone(),
            &osd,
        );
        let duration = Rc::new(Cell::new(0.0_f64));

        controls.widget.set_valign(gtk::Align::End);

        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&stack));
        let next_card = {
            let player = player.clone();
            let playlist = playlist.clone();
            NextCard::new(move || play_next(&player, &mut playlist.borrow_mut()))
        };
        let language = {
            let (window, player) = (window.clone(), player.clone());
            let (playlist, toast) = (playlist.clone(), toast.clone());
            LanguageMode::new(player.clone(), settings.clone(), move |target| {
                start_subtitle_job(&window, &player, &playlist, &toast, target);
            })
        };
        overlay.add_overlay(&language.widget);
        overlay.add_overlay(&next_card.widget);
        let skip = {
            let (next_player, playlist) = (player.clone(), playlist.clone());
            SkipButton::new(player.clone(), settings.clone(), move || {
                let mut state = playlist.borrow_mut();
                let another = state.advance_eof().filter(|next| Some(*next) != state.current);
                if another.is_some() {
                    play_next(&next_player, &mut state);
                }
                another.is_some()
            })
        };
        overlay.add_overlay(&skip.widget);
        let part_loop = PartLoop::new(
            &window,
            player.clone(),
            playlist.clone(),
            osd.clone(),
            controls.marks.clone(),
            toast.clone(),
        );
        overlay.add_overlay(&part_loop.widget);
        let resume_card = ResumeCard::new(player.clone());
        overlay.add_overlay(&resume_card.widget);
        let opening = Opening::new(player.clone(), settings.clone(), toast.clone());
        overlay.add_overlay(&opening.widget);
        let panel = PlaylistPanel::new(player.clone(), playlist.clone(), &filter_button);
        overlay.add_overlay(&panel.widget);
        overlay.add_overlay(&controls.widget);
        let cast = {
            let (step_player, step_list, osd) = (player.clone(), playlist.clone(), osd.clone());
            let (next_player, next_list) = (player.clone(), playlist.clone());
            TvPage::new(
                &window,
                toast.clone(),
                player.clone(),
                move |direction| play_step(&step_player, &step_list, &osd, direction),
                move || {
                    let mut state = next_list.borrow_mut();
                    let another = state.advance_eof().is_some();
                    play_next(&next_player, &mut state);
                    another
                },
            )
        };
        let preview = Preview::new();
        overlay.add_overlay(&preview.widget);
        overlay.add_overlay(&cast.widget);
        overlay.add_overlay(&osd.label);
        connect_preview(
            &controls.seek,
            &controls.marks,
            preview,
            player.clone(),
            playlist.clone(),
        );
        toast.set_child(Some(&overlay));
        toolbar.set_content(Some(&toast));
        popups.widget.set_child(Some(&toolbar));
        window.set_content(Some(&popups.widget));

        let mini = {
            let (step_player, playlist, osd) = (player.clone(), playlist.clone(), osd.clone());
            let texts = audio.title.parent();
            Mini::new(&window, &header, &stack, texts, player.clone(), move |direction| {
                play_step(&step_player, &playlist, &osd, direction);
            })
        };
        overlay.add_overlay(&mini.widget);
        let hdr = Hdr::new(
            &window,
            player.clone(),
            &video.widget,
            vec![
                header.clone().upcast(),
                overlay.clone().upcast(),
                toast.clone().upcast(),
                popups.widget.clone().upcast(),
            ],
            &osd.label,
            settings.clone(),
            toast.clone(),
        );

        let bars = AutoHide::install(
            &window,
            &header,
            &controls.widget,
            &popups,
            &[controls.volume.scale.upcast_ref()],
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
            popups: popups.clone(),
            kind: Rc::new(Cell::new(MediaKind::Video)),
            audio: audio.clone(),
            options: controls.options.clone(),
            fullscreen_button: controls.fullscreen_button.clone(),
            volume: controls.volume.clone(),
            osd: osd.clone(),
            settings: settings.clone(),
            last_history: Rc::new(RefCell::new(None)),
            filter_ui: filter_ui.clone(),
            panel,
            home,
            home_button,
            opening,
            next_card,
            search_button,
            library: Library::new(toast.clone()),
            language,
            repeat_line: RepeatLine::new(player.clone(), osd.clone()),
            resume_card,
            cast,
            hdr,
            cast_button,
            skip,
            part_loop,
            mini,
            updater: Updater::new(&window, &toast, settings.clone()),
            last_seek: Rc::default(),
            quality_scaling,
        };

        this.updater.start();
        this.connect_actions();
        this.connect_playback(&controls);
        this.connect_keys();
        this.connect_drop();
        this.connect_pointer();
        this.start_timer(&controls, bars);
        this.set_accels();
        if crate::platform::gpu_composition() {
            crate::ui::edges::install(&window);
        }

        {
            let playlist = this.playlist.clone();
            let settings = this.settings.clone();
            let updater = this.updater.clone();
            let cast = this.cast.clone();
            this.window.connect_close_request(move |_| {
                cast.finish();
                settings::flush();
                positions::flush();
                updater.finish();
                if !settings.borrow().restores_session() {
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

    /// Shows the home page, or the last playlist if the user prefers that.
    pub fn start(&self) {
        self.restore_session();
        if self.playlist.borrow().items.is_empty() {
            self.home.enter();
        }
    }

    fn restore_session(&self) {
        if !self.settings.borrow().restores_session() {
            return;
        }
        let Some(session) = session::load() else {
            return;
        };
        let items: Vec<MediaItem> = session
            .items
            .iter()
            .filter(|path| is_address(path) || std::path::Path::new(path).exists())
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

    pub fn open_paths(&self, paths: &[String]) {
        self.stack.set_visible_child_name("video");
        open_paths(&self.player, &self.playlist, &self.toast, paths);
    }

    /// Shows what plays in the media panel of Windows and follows its buttons.
    fn connect_media_buttons(&self) -> Rc<NowPlaying> {
        let (sender, mut pressed) = tokio::sync::mpsc::unbounded_channel();
        let player = self.player.clone();
        let playlist = self.playlist.clone();
        let osd = self.osd.clone();
        glib::spawn_future_local(async move {
            while let Some(button) = pressed.recv().await {
                match button {
                    Button::Play => drop(player.set_flag("pause", false)),
                    Button::Pause | Button::Stop => drop(player.set_flag("pause", true)),
                    Button::Next => play_step(&player, &playlist, &osd, 1),
                    Button::Previous => play_step(&player, &playlist, &osd, -1),
                }
            }
        });
        NowPlaying::new(self.window.clone(), sender)
    }

    /// The wheel changes the volume, or the zoom of an image, and a double
    /// click switches to fullscreen and back.
    fn connect_pointer(&self) {
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        {
            let stack = self.stack.clone();
            let player = self.player.clone();
            let kind = self.kind.clone();
            let volume = self.volume.clone();
            let osd = self.osd.clone();
            scroll.connect_scroll(move |scroll, _, dy| {
                if stack.visible_child_name().as_deref() == Some("empty") {
                    return Propagation::Proceed;
                }
                let steps = match scroll.unit() {
                    // A touchpad reports pixels instead of wheel steps.
                    gdk::ScrollUnit::Surface => dy / 40.0,
                    _ => dy,
                };
                if kind.get() == MediaKind::Image {
                    zoom_image(&player, -0.1 * steps);
                } else {
                    change_volume(&volume, &osd, -5.0 * steps);
                }
                Propagation::Stop
            });
        }
        self.stack.add_controller(scroll);

        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        {
            let stack = self.stack.clone();
            click.connect_pressed(move |_, presses, _, _| {
                if presses == 2 && stack.visible_child_name().as_deref() != Some("empty") {
                    let _ = stack.activate_action("win.fullscreen", None);
                }
            });
        }
        self.stack.add_controller(click);
    }

    /// Files and folders dropped anywhere on the window play right away.
    fn connect_drop(&self) {
        let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        let player = self.player.clone();
        let playlist = self.playlist.clone();
        let toast = self.toast.clone();
        target.connect_drop(move |_, value, _, _| {
            let Ok(files) = value.get::<gdk::FileList>() else {
                return false;
            };
            let paths = local_paths(&files.files());
            if paths.is_empty() {
                return false;
            }
            open_paths(&player, &playlist, &toast, &paths);
            true
        });
        // This widget shows the drop outline (see style.css).
        self.toast.add_css_class("drop-area");
        self.toast.add_controller(target);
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
            app.set_accels_for_action("win.shortcuts", &["F1"]);
            app.set_accels_for_action("win.search-speech", &["<primary>f"]);
            app.set_accels_for_action("win.save-playlist", &["<primary>s"]);
            app.set_accels_for_action("win.recap", &["<primary>r"]);
            app.set_accels_for_action("win.quit", &["<primary>q"]);
        }
    }

    fn connect_actions(&self) {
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

        let reload_home = gio::SimpleAction::new("reload-home", None);
        {
            let home = self.home.clone();
            reload_home.connect_activate(move |_, _| home.refresh());
        }
        window.add_action(&reload_home);
        let add_series = gio::SimpleAction::new("add-series", None);
        {
            let (window, home, settings) = (Some(window.clone()), self.home.clone(), settings.clone());
            add_series.connect_activate(move |_, _| {
                let home = home.clone();
                series_shelf::add_folder(&window, &settings, move || home.refresh());
            });
        }
        window.add_action(&add_series);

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
                subtitles_dialog::present(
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
                toast.add_toast(adw::Toast::new(tr("Screenshot saved to Pictures/Vitral")));
            });
        }
        window.add_action(&screenshot_action);

        let video_options_action = gio::SimpleAction::new("video-options", None);
        {
            let options = self.options.clone();
            let mini = self.mini.clone();
            video_options_action.connect_activate(move |_, _| {
                let options = options.clone();
                mini.leave_for(move || options.open(Page::Picture));
            });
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
                start_subtitle_job(&window, &player, &playlist, &toast, None);
            });
        }
        window.add_action(&generate_action);

        let search_action = gio::SimpleAction::new("search-speech", None);
        {
            let window = window.clone();
            let player = player.clone();
            let playlist = playlist.clone();
            let library = self.library.clone();
            search_action.connect_activate(move |_, _| {
                speech_search::present(&window, &player, &playlist, &library);
            });
        }
        window.add_action(&search_action);

        let language_action =
            gio::SimpleAction::new_stateful("language-mode", None, &false.to_variant());
        {
            let language = self.language.clone();
            let kind = self.kind.clone();
            let toast = self.toast.clone();
            language_action.connect_activate(move |action, _| {
                if !language.is_on() && kind.get() != MediaKind::Video {
                    toast.add_toast(adw::Toast::new(tr("Open a video first")));
                    return;
                }
                language.set_on(!language.is_on());
                action.set_state(&language.is_on().to_variant());
            });
        }
        window.add_action(&language_action);

        let repeat_line_action = gio::SimpleAction::new("repeat-line", None);
        {
            let repeat_line = self.repeat_line.clone();
            repeat_line_action.connect_activate(move |_, _| repeat_line.repeat());
        }
        window.add_action(&repeat_line_action);

        let skip_action = gio::SimpleAction::new("skip", None);
        {
            let skip = self.skip.clone();
            skip_action.connect_activate(move |_, _| skip.skip());
        }
        window.add_action(&skip_action);

        let part_action = gio::SimpleAction::new("repeat-part", None);
        {
            let part_loop = self.part_loop.clone();
            part_action.connect_activate(move |_, _| part_loop.press());
        }
        window.add_action(&part_action);

        let mini_action = gio::SimpleAction::new("mini", None);
        {
            let mini = self.mini.clone();
            let panel = self.panel.clone();
            let popups = self.popups.clone();
            let playlist = self.playlist.clone();
            let toast = self.toast.clone();
            mini_action.connect_activate(move |_, _| {
                if mini.is_on() {
                    mini.leave();
                } else if playlist.borrow().items.is_empty() {
                    toast.add_toast(adw::Toast::new(tr("Open a file first")));
                } else {
                    popups.close();
                    panel.set_open(false);
                    mini.enter();
                }
            });
        }
        window.add_action(&mini_action);

        let shuffled = self.playlist.borrow().shuffle.is_some();
        let shuffle_action = gio::SimpleAction::new_stateful("shuffle", None, &shuffled.to_variant());
        {
            let playlist = self.playlist.clone();
            let settings = self.settings.clone();
            let osd = self.osd.clone();
            shuffle_action.connect_activate(move |action, _| {
                let on = playlist.borrow().shuffle.is_none();
                playlist.borrow_mut().set_shuffle(on);
                action.set_state(&on.to_variant());
                settings.borrow_mut().shuffle = Some(on);
                settings::save(&settings.borrow());
                osd.show(if on { tr("Shuffle on") } else { tr("Shuffle off") });
            });
        }
        window.add_action(&shuffle_action);

        let save_action = gio::SimpleAction::new("save-playlist", None);
        {
            let window = window.clone();
            let playlist = self.playlist.clone();
            let toast = self.toast.clone();
            save_action.connect_activate(move |_, _| save_playlist(&window, &playlist, &toast));
        }
        window.add_action(&save_action);

        let cast_action = gio::SimpleAction::new("cast", None);
        {
            let (cast, playlist) = (self.cast.clone(), playlist.clone());
            let (toast, mini) = (self.toast.clone(), self.mini.clone());
            cast_action.connect_activate(move |_, _| {
                let state = playlist.borrow();
                let item = state.current.and_then(|index| state.items.get(index));
                if item.is_some_and(|item| !item.path.contains("://")) {
                    let cast = cast.clone();
                    mini.leave_for(move || cast.choose());
                } else {
                    toast.add_toast(adw::Toast::new(tr("Open a file of this PC first")));
                }
            });
        }
        window.add_action(&cast_action);

        let recap_action = gio::SimpleAction::new("recap", None);
        {
            let window = window.clone();
            let player = player.clone();
            let playlist = playlist.clone();
            let settings = self.settings.clone();
            let toast = self.toast.clone();
            let resume_card = self.resume_card.clone();
            recap_action.connect_activate(move |_, _| {
                resume_card.hide();
                let state = playlist.borrow();
                let video = state
                    .current
                    .and_then(|index| state.items.get(index))
                    .filter(|item| item.kind == MediaKind::Video && !item.path.contains("://"));
                match video {
                    Some(video) => {
                        let language = settings.borrow().subtitle_language();
                        recap::present(&window, &player, &video.path, language);
                    }
                    None => toast.add_toast(adw::Toast::new(tr("Open a local video first"))),
                }
            });
        }
        window.add_action(&recap_action);

        let playlist_action = gio::SimpleAction::new("playlist", None);
        {
            let panel = self.panel.clone();
            let mini = self.mini.clone();
            playlist_action.connect_activate(move |_, _| {
                let panel = panel.clone();
                mini.leave_for(move || panel.set_open(!panel.is_open()));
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
            let window = window.clone();
            shortcuts.connect_activate(move |_, _| {
                crate::ui::shortcuts_dialog::present(&window);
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
                    .developer_name(tr("Vitral contributors"))
                    .version(env!("CARGO_PKG_VERSION"))
                    .license_type(gtk::License::Gpl30)
                    .comments(tr("Video, audio and images in one playlist"))
                    .build();
                crate::ui::dismiss::register(&dialog);
                dialog.present(Some(&window));
            });
        }
        window.add_action(&about);

        let update = gio::SimpleAction::new("update", None);
        {
            let updater = self.updater.clone();
            update.connect_activate(move |_, _| updater.check(true));
        }
        window.add_action(&update);

        let quit = gio::SimpleAction::new("quit", None);
        {
            let window = window.clone();
            quit.connect_activate(move |_, _| window.close());
        }
        window.add_action(&quit);

        let home = gio::SimpleAction::new("home", None);
        {
            let window = window.clone();
            let header = self.header.clone();
            let button = self.fullscreen_button.clone();
            let player = player.clone();
            let playlist = playlist.clone();
            let panel = self.panel.clone();
            let last_history = self.last_history.clone();
            home.connect_activate(move |_, _| {
                let _ = player.command(&["stop"]);
                playlist.borrow_mut().replace_items(None, Vec::new(), None);
                // Opening the same file again is news for the history.
                last_history.take();
                panel.set_open(false);
                if window.is_fullscreen() {
                    toggle_fullscreen(&window, &header, &button);
                }
            });
        }
        window.add_action(&home);
    }

    fn connect_playback(&self, controls: &Controls) {
        let player = self.player.clone();
        let duration = self.duration.clone();
        let elapsed = controls.elapsed.clone();
        let last_seek = self.last_seek.clone();
        let settle: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
        controls.seek.connect_change_value(move |_scale, _scroll, value| {
            let duration = duration.get();
            if duration <= 0.0 {
                return Propagation::Proceed;
            }
            let seconds = (duration * value / 100.0).clamp(0.0, duration);
            elapsed.set_text(&format_time(seconds));
            // A click goes to the exact frame. A drag moves by keyframes, which
            // decode right away, and lands on the exact frame when it rests.
            let dragging = recent(&last_seek, DRAG_GAP);
            last_seek.set(Some(Instant::now()));
            if let Some(timer) = settle.take() {
                timer.remove();
            }
            if dragging {
                let target = format!("{seconds:.3}");
                let _ = player.command(&["seek", &target, "absolute+keyframes"]);
                let player = player.clone();
                let settled = settle.clone();
                let last_seek = last_seek.clone();
                let timer = glib::timeout_add_local_once(DRAG_REST, move || {
                    settled.take();
                    last_seek.set(Some(Instant::now()));
                    let _ = player.command(&["seek", &target, "absolute+exact"]);
                });
                settle.replace(Some(timer));
            } else {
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
        let options = self.options.clone();
        let panel = self.panel.clone();
        let volume = self.volume.clone();
        let osd = self.osd.clone();
        let popups = self.popups.clone();
        let settings = self.settings.clone();
        let mini = self.mini.clone();
        let cast = self.cast.clone();
        controller.connect_key_pressed(move |_, key, _code, state| {
            if key == gdk::Key::Escape && popups.close() {
                return Propagation::Stop;
            }
            if crate::ui::dismiss::any_open() || has_editable_focus(&window) {
                return Propagation::Proceed;
            }
            let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
            if !ctrl && cast.key(key) {
                return Propagation::Stop;
            }
            let is_image = {
                let state = playlist.borrow();
                state
                    .current
                    .and_then(|index| state.items.get(index))
                    .map(|item| item.kind == MediaKind::Image)
                    .unwrap_or(false)
            };
            if mini.is_on() {
                let needs_room = matches!(
                    key,
                    gdk::Key::Escape | gdk::Key::f | gdk::Key::F11 | gdk::Key::l
                );
                if needs_room {
                    mini.leave();
                }
                if key == gdk::Key::Escape {
                    return Propagation::Stop;
                }
            }
            match key {
                gdk::Key::space => {
                    let paused = player.get_flag("pause").unwrap_or(false);
                    let _ = player.set_flag("pause", !paused);
                    Propagation::Stop
                }
                gdk::Key::s if !ctrl => {
                    let options = options.clone();
                    mini.leave_for(move || options.open(Page::Subtitles));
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
                    let options = options.clone();
                    mini.leave_for(move || options.open(Page::Audio));
                    Propagation::Stop
                }
                gdk::Key::l if !ctrl && !is_image => {
                    let _ = WidgetExt::activate_action(&window, "win.language-mode", None);
                    Propagation::Stop
                }
                gdk::Key::i if !ctrl && !is_image => {
                    let _ = WidgetExt::activate_action(&window, "win.skip", None);
                    Propagation::Stop
                }
                gdk::Key::b if !ctrl && !is_image => {
                    let _ = WidgetExt::activate_action(&window, "win.repeat-part", None);
                    Propagation::Stop
                }
                gdk::Key::p if !ctrl => {
                    let _ = WidgetExt::activate_action(&window, "win.mini", None);
                    Propagation::Stop
                }
                gdk::Key::v if !ctrl && !is_image => {
                    let voices = settings.borrow().voices().next();
                    set_voices(&settings, voices);
                    osd.show(&tr_with("Voices: {}", voices_label(voices).to_lowercase()));
                    Propagation::Stop
                }
                gdk::Key::r if !ctrl && !is_image => {
                    let _ = WidgetExt::activate_action(&window, "win.repeat-line", None);
                    Propagation::Stop
                }
                gdk::Key::Left if is_image && !ctrl => {
                    play_step(&player, &playlist, &osd, -1);
                    Propagation::Stop
                }
                gdk::Key::Right if is_image && !ctrl => {
                    play_step(&player, &playlist, &osd, 1);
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
                    jump(&player, &osd, -5.0);
                    Propagation::Stop
                }
                gdk::Key::Right => {
                    jump(&player, &osd, 5.0);
                    Propagation::Stop
                }
                gdk::Key::Up => {
                    change_volume(&volume, &osd, 5.0);
                    Propagation::Stop
                }
                gdk::Key::Down => {
                    change_volume(&volume, &osd, -5.0);
                    Propagation::Stop
                }
                // The angle brackets have a key of their own on Spanish
                // keyboards, where the square ones need AltGr.
                gdk::Key::bracketleft | gdk::Key::less if !is_image => {
                    set_speed(&player, &osd, next_speed(speed_of(&player), -1));
                    Propagation::Stop
                }
                gdk::Key::bracketright | gdk::Key::greater if !is_image => {
                    set_speed(&player, &osd, next_speed(speed_of(&player), 1));
                    Propagation::Stop
                }
                gdk::Key::BackSpace if !is_image => {
                    set_speed(&player, &osd, 1.0);
                    Propagation::Stop
                }
                gdk::Key::Page_Up if !is_image => {
                    step_chapter(&player, &osd, -1);
                    Propagation::Stop
                }
                gdk::Key::Page_Down if !is_image => {
                    step_chapter(&player, &osd, 1);
                    Propagation::Stop
                }
                gdk::Key::f | gdk::Key::F11 if !ctrl => {
                    toggle_fullscreen(&window, &header, &fullscreen_button);
                    Propagation::Stop
                }
                gdk::Key::Escape => {
                    if panel.is_open() {
                        panel.set_open(false);
                        Propagation::Stop
                    } else if window.is_fullscreen() {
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
        let times = controls.times.clone();
        let title = self.title.clone();
        let stack = self.stack.clone();
        let kind = self.kind.clone();
        let audio = self.audio.clone();
        let options = controls.options.clone();
        let marks = controls.marks.clone();
        let volume = controls.volume.clone();
        let image_mode = Rc::new(Cell::new(false));
        let last_history = self.last_history.clone();
        let filter_ui = self.filter_ui.clone();
        let panel = self.panel.clone();
        let last_seek = self.last_seek.clone();
        let quality_scaling = self.quality_scaling.clone();
        let fast_scaling = Cell::new(false);
        let failed = Rc::new(Cell::new(false));
        let file_failed = failed.clone();
        let awake = Cell::new(Awake::No);
        let now_playing = self.connect_media_buttons();
        let home = self.home.clone();
        let home_button = self.home_button.clone();
        let opening = self.opening.clone();
        let next_card = self.next_card.clone();
        let search_button = self.search_button.clone();
        let language = self.language.clone();
        let repeat_line = self.repeat_line.clone();
        let resume_card = self.resume_card.clone();
        let cast = self.cast.clone();
        let hdr = self.hdr.clone();
        let cast_button = self.cast_button.clone();
        let skip = self.skip.clone();
        let settings = self.settings.clone();
        let part_loop = self.part_loop.clone();
        let mini = self.mini.clone();
        let voice_filter = VoiceFilter::default();
        let bar = controls.widget.clone();
        let refresh = Rc::new(move || {
            let position = player.get_f64("time-pos").unwrap_or(0.0);
            let length = player.get_f64("duration").unwrap_or(0.0);
            duration.set(length);
            let seeking = recent(&last_seek, SEEK_HOLD);
            if !seeking {
                elapsed.set_text(&format_time(position));
            }
            total.set_text(&format_time(length));
            if seeking {
                // The bar stays where the user put it.
            } else if length > 0.0 {
                seek.adjustment().set_value((position / length * 100.0).clamp(0.0, 100.0));
            } else {
                seek.adjustment().set_value(0.0);
            }
            seek_row.set_visible(length > 0.0);
            times.set_visible(length > 0.0);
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
            adopt_address(&player, &mut playlist.borrow_mut());
            opening.update({
                let state = playlist.borrow();
                state.current.and_then(|index| state.items.get(index)).map(|item| item.path.clone())
            }.as_deref());
            panel.sync();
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
                title.set_text(&item_title);
            } else if let Some(media_title) = player.get_string("media-title") {
                title.set_text(&media_title);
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
                // The television tells where it is, and here it does not move.
                if !seeking && length > 0.0 && !cast.is_on() {
                    positions::note(&path, position, length);
                    if series_ends(position, length) {
                        series::note_end(&path);
                    }
                }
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

            let current_kind = {
                let state = playlist.borrow();
                state
                    .current
                    .and_then(|index| state.items.get(index))
                    .map(|item| item.kind)
            };
            player.adapt_buffering();
            let playing = !paused
                && player.get_f64("time-pos").is_some()
                && !player.get_flag("eof-reached").unwrap_or(false);
            // The television takes the file from this PC, whose screen may turn off.
            let wanted = if cast.is_on() {
                Awake::System
            } else {
                Awake::during(current_kind, playing)
            };
            if awake.replace(wanted) != wanted {
                crate::platform::keep_awake(wanted);
            }
            now_playing.update(&player, &playlist.borrow(), playing);
            // At home there is nothing to control.
            let at_home = playlist.borrow().items.is_empty();
            if at_home {
                mini.leave();
            }
            bar.set_visible(!at_home && !mini.is_on());
            mini.update(bars.shown(), position, length, playing);
            home_button.set_visible(!at_home);
            part_loop.update(bars.shown(), !mini.is_on());
            search_button.set_visible(!at_home);
            cast_button.set_visible(!at_home);
            if at_home {
                stack.set_visible_child_name("empty");
                title.set_text("Vitral");
                next_card.hide();
                language.widget.set_visible(false);
                resume_card.hide();
                skip.hide();
                cast.leave();
                hdr.leave();
                home.enter();
                return;
            }
            home.leave();
            if cast.is_on() {
                mini.leave();
                let item = {
                    let state = playlist.borrow();
                    state.current.and_then(|index| state.items.get(index)).cloned()
                };
                cast.update(item.as_ref(), position, length);
            }
            // The two subtitles of the language mode are drawn over the picture, and
            // would cut it all the time.
            let alone = !cast.is_on() && !mini.is_on() && !language.is_on();
            hdr.update(alone && current_kind == Some(MediaKind::Video));
            repeat_line.update();
            resume_card.update(player.get_string("path").as_deref());
            language.update(bars.shown());
            if let Some(current_kind) = current_kind {
                kind.set(current_kind);
                // They do not fit in the mini window.
                if mini.is_on() {
                    next_card.hide();
                    resume_card.hide();
                } else {
                    next_card.update(&playlist.borrow(), position, length, speed_of(&player));
                }
                let voices = settings.borrow().voices();
                voice_filter.sync(&player, voices, current_kind == MediaKind::Video);
                skip.update(&playlist.borrow(), position, length);
                marks.update(chapters(&player), length);
                options.sync(current_kind, marks.any());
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
                    play_button.set_visible(chrome);
                    options.widget.set_visible(chrome);
                    volume.button.set_visible(chrome);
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
                    let stay = state
                        .current
                        .and_then(|index| state.items.get(index))
                        .is_some_and(|item| next_card.cancels(&item.path));
                    if let Some(next) = state.advance_eof().filter(|_| !stay) {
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
            let resume_card = self.resume_card.clone();
            let playlist = self.playlist.clone();
            let opening = self.opening.clone();
            glib::spawn_future_local(async move {
                loop {
                    events.notified().await;
                    let changes = player.poll();
                    if let Some(reason) = changes.failure {
                        failed.set(true);
                        let address = {
                            let state = playlist.borrow();
                            let item = state.current.and_then(|index| state.items.get(index));
                            item.filter(|item| is_address(&item.path))
                                .map(|item| (item.path.clone(), state.items.len() == 1))
                        };
                        if let Some((path, alone)) = address {
                            opening.failed(&path, &changes.site_answer.unwrap_or_default(), alone);
                        } else {
                            toast.add_toast(adw::Toast::new(&tr_with("Cannot play the file: {}", tr_message(&reason))));
                        }
                    }
                    if let Some((path, position)) = changes.resumed {
                        let video = media_item(&path).kind == MediaKind::Video;
                        resume_card.show(path, position, video);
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

/// Seek bar changes closer together than this belong to one drag.
const DRAG_GAP: Duration = Duration::from_millis(300);
/// How long a drag rests before it seeks to the exact frame.
const DRAG_REST: Duration = Duration::from_millis(150);
/// The seek bar keeps the user's position this long while playback catches up.
const SEEK_HOLD: Duration = Duration::from_millis(500);

fn recent(moment: &Cell<Option<Instant>>, limit: Duration) -> bool {
    moment.get().is_some_and(|moment| moment.elapsed() < limit)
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
    marks: Rc<Marks>,
    elapsed: gtk::Label,
    total: gtk::Label,
    play_button: gtk::Button,
    seek_row: gtk::Overlay,
    times: gtk::Box,
    options: Rc<Options>,
    fullscreen_button: gtk::Button,
    volume: Volume,
}

#[derive(Clone)]
struct AudioPage {
    backdrop: Rc<Backdrop>,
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
    let widget = gtk::Box::new(gtk::Orientation::Horizontal, 36);
    widget.set_valign(gtk::Align::Center);
    widget.set_halign(gtk::Align::Center);
    widget.add_css_class("music");

    let icon = gtk::Image::from_icon_name("audio-x-generic-symbolic");
    icon.set_pixel_size(96);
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

    let title = gtk::Label::new(Some(tr("Unknown title")));
    title.add_css_class("music-title");
    title.set_wrap(true);
    title.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    title.set_lines(3);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_max_width_chars(18);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 8);
    words.set_valign(gtk::Align::End);
    words.append(&title);

    let artist = gtk::Label::new(Some(""));
    artist.add_css_class("title-4");
    artist.add_css_class("dim-label");
    words.append(&artist);

    let album = gtk::Label::new(Some(""));
    album.add_css_class("dim-label");
    words.append(&album);
    for label in [&title, &artist, &album] {
        label.set_xalign(0.0);
    }
    for label in [&artist, &album] {
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    }
    widget.append(&words);

    AudioPage {
        backdrop: Rc::new(Backdrop::new(&widget)),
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
            audio.backdrop.set_cover(None);
            let audio = audio.clone();
            let path = item.path.clone();
            // Twice the size on screen, for dense displays.
            crate::ui::thumbs::load(&item.path, item.kind, COVER_SIZE * 2, move |texture| {
                if let Some(texture) = texture.filter(|_| *audio.covered.borrow() == path) {
                    audio.cover.set_paintable(Some(texture));
                    audio.covers.set_visible_child_name("cover");
                    audio.backdrop.set_cover(Some(texture));
                }
            });
        }
    }
    let field = |key: &str| tag(player, key);
    let title = field("title");
    let title = if title.is_empty() {
        player
            .get_string("media-title")
            .unwrap_or_else(|| tr("Unknown title").into())
    } else {
        title
    };
    audio.title.set_text(&title);
    audio.artist.set_text(&field("artist"));
    audio.album.set_text(&field("album"));
}

/// A tag of the file that plays, or an empty text.
pub(crate) fn tag(player: &Player, name: &str) -> String {
    let metadata = player.get_string("metadata").unwrap_or_default();
    let value: serde_json::Value = serde_json::from_str(&metadata).unwrap_or_default();
    value[name].as_str().unwrap_or_default().to_string()
}

fn build_controls(
    window: &adw::ApplicationWindow,
    popups: &Popups,
    player: Rc<Player>,
    playlist: Rc<RefCell<PlaylistState>>,
    toast: adw::ToastOverlay,
    settings: Rc<RefCell<Settings>>,
    osd: &Rc<Osd>,
) -> Controls {
    let controls = gtk::Box::new(gtk::Orientation::Vertical, 4);
    controls.add_css_class("controls");
    controls.set_visible(false);

    let time = |text| {
        let label = gtk::Label::new(Some(text));
        label.add_css_class("time-label");
        label
    };
    let elapsed = time("0:00");
    let total = time("0:00");
    let bar = time("/");
    for label in [&bar, &total] {
        label.add_css_class("dim-label");
    }
    let times = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    times.set_margin_start(8);
    for label in [&elapsed, &bar, &total] {
        times.append(label);
    }
    let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
    seek.set_draw_value(false);
    seek.set_hexpand(true);
    seek.add_css_class("seek");
    let marks = Marks::new(&seek);
    controls.append(&marks.widget);

    let left = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    left.set_hexpand(true);

    let prev = gtk::Button::from_icon_name("media-skip-backward-symbolic");
    prev.add_css_class("flat");
    name(&prev, tr("Previous"));
    {
        let player = player.clone();
        let playlist = playlist.clone();
        let osd = osd.clone();
        prev.connect_clicked(move |_| play_step(&player, &playlist, &osd, -1));
    }

    let play_button = gtk::Button::from_icon_name("media-playback-start-symbolic");
    play_button.add_css_class("play");
    name(&play_button, tr("Play / Pause"));

    let next = gtk::Button::from_icon_name("media-skip-forward-symbolic");
    next.add_css_class("flat");
    name(&next, tr("Next"));
    {
        let player = player.clone();
        let playlist = playlist.clone();
        let osd = osd.clone();
        next.connect_clicked(move |_| play_step(&player, &playlist, &osd, 1));
    }

    left.append(&play_button);
    left.append(&prev);
    left.append(&next);

    let volume = Volume::new(popups, settings.borrow().volume.unwrap_or(100.0));
    {
        let player = player.clone();
        let settings = settings.clone();
        volume.scale.connect_value_changed(move |scale| {
            let value = scale.value();
            let _ = player.set_property_string("volume", &value.to_string());
            settings.borrow_mut().volume = Some(value);
            settings::save(&settings.borrow());
        });
    }
    left.append(&volume.button);
    left.append(&times);

    let options = Options::new(window, popups, player, playlist, toast, settings);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    buttons.append(&left);
    buttons.append(&options.widget);

    let fullscreen = gtk::Button::from_icon_name("view-fullscreen-symbolic");
    fullscreen.add_css_class("flat");
    {
        let window = window.downgrade();
        hint(&fullscreen, move || {
            let on = window.upgrade().is_some_and(|window| window.is_fullscreen());
            tr(if on { "Exit fullscreen (F11)" } else { "Fullscreen (F11)" }).to_string()
        });
    }
    fullscreen.set_action_name(Some("win.fullscreen"));
    buttons.append(&fullscreen);

    controls.append(&buttons);
    Controls {
        widget: controls,
        seek,
        seek_row: marks.widget.clone(),
        marks,
        elapsed,
        total,
        play_button,
        times,
        options,
        fullscreen_button: fullscreen,
        volume,
    }
}

/// Shows the picture at the position under the pointer, drags included.
fn connect_preview(
    seek: &gtk::Scale,
    marks: &Rc<Marks>,
    preview: Rc<Preview>,
    player: Rc<Player>,
    playlist: Rc<RefCell<PlaylistState>>,
) {
    let motion = gtk::EventControllerMotion::new();
    // Ahead of the slider, which keeps the motion of a drag to itself.
    motion.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let preview = preview.clone();
        let seek = seek.clone();
        let marks = marks.clone();
        motion.connect_motion(move |_, x, _y| {
            let duration = player.get_f64("duration").unwrap_or(0.0);
            let state = playlist.borrow();
            let video = state
                .current
                .and_then(|index| state.items.get(index))
                .filter(|item| item.kind == MediaKind::Video && !is_address(&item.path));
            match video {
                Some(video) if duration > 0.0 => {
                    let seconds = duration * fraction_at(&seek, x);
                    let chapter = marks.title_at(seconds);
                    preview.show(&seek, x, &video.path, seconds, chapter.as_deref());
                }
                _ => preview.hide(),
            }
        });
    }
    motion.connect_leave(move |_| preview.hide());
    seek.add_controller(motion);
}

/// The part of the bar left of `x`, measured the way the slider itself does.
fn fraction_at(seek: &gtk::Scale, x: f64) -> f64 {
    let trough = seek.range_rect();
    let (start, end) = seek.slider_range();
    let slider = f64::from(end - start);
    let length = f64::from(trough.width()) - slider;
    if length <= 0.0 {
        return 0.0;
    }
    ((x - f64::from(trough.x()) - slider / 2.0) / length).clamp(0.0, 1.0)
}

/// The opposite of `fraction_at`.
pub(crate) fn x_of(seek: &gtk::Scale, fraction: f64) -> f64 {
    let trough = seek.range_rect();
    let (start, end) = seek.slider_range();
    let slider = f64::from(end - start);
    let length = f64::from(trough.width()) - slider;
    f64::from(trough.x()) + slider / 2.0 + length * fraction
}

fn jump(player: &Player, osd: &Rc<Osd>, seconds: f64) {
    let position = player.get_f64("time-pos").unwrap_or(0.0);
    let length = player.get_f64("duration").unwrap_or(0.0);
    let _ = player.command(&["seek", &seconds.to_string(), "relative+exact"]);
    if length > 0.0 {
        osd.show(&jump_note(position, length, seconds));
    }
}

/// How far a jump goes and where it lands.
fn jump_note(position: f64, length: f64, seconds: f64) -> String {
    let target = (position + seconds).clamp(0.0, length);
    let sign = if seconds < 0.0 { '−' } else { '+' };
    format!("{sign}{} s  ·  {}", seconds.abs(), format_time(target))
}

/// Changes the volume through its button, which also sets and saves it.
fn change_volume(volume: &Volume, osd: &Rc<Osd>, delta: f64) {
    volume.scale.set_value(volume.scale.value() + delta);
    osd.show(&tr_with("Volume {}%", volume.scale.value().round()));
}

/// A button that shows how loud it is and opens a slider.
#[derive(Clone)]
struct Volume {
    button: gtk::ToggleButton,
    scale: gtk::Scale,
}

impl Volume {
    fn new(popups: &Popups, value: f64) -> Self {
        let button = gtk::ToggleButton::new();
        button.add_css_class("flat");
        name(&button, tr("Volume"));
        let scale = gtk::Scale::with_range(gtk::Orientation::Vertical, 0.0, 150.0, 5.0);
        scale.set_inverted(true);
        scale.set_draw_value(false);
        scale.set_round_digits(0);
        scale.set_size_request(-1, 140);
        scale.set_value(value);
        popups.add(&button, &button).set_child(&scale);

        let icon = button.clone();
        let show = move |value: f64| icon.set_icon_name(volume_icon(value));
        show(scale.value());
        scale.connect_value_changed(move |scale| show(scale.value()));

        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let scrolled = scale.clone();
        wheel.connect_scroll(move |_, _, dy| {
            scrolled.set_value(scrolled.value() - 5.0 * dy);
            Propagation::Stop
        });
        button.add_controller(wheel);
        Self { button, scale }
    }
}

fn volume_icon(value: f64) -> &'static str {
    match value {
        value if value < 1.0 => "audio-volume-muted-symbolic",
        value if value < 50.0 => "audio-volume-low-symbolic",
        value if value < 100.0 => "audio-volume-medium-symbolic",
        _ => "audio-volume-high-symbolic",
    }
}

/// A short note over the picture, for changes made without a visible control.
pub(crate) struct Osd {
    label: gtk::Label,
    timer: RefCell<Option<glib::SourceId>>,
}

impl Osd {
    fn new() -> Rc<Self> {
        let label = gtk::Label::new(None);
        label.add_css_class("osd-note");
        label.set_halign(gtk::Align::Center);
        label.set_valign(gtk::Align::Center);
        label.set_can_target(false);
        label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        label.set_visible(false);
        Rc::new(Self {
            label,
            timer: RefCell::default(),
        })
    }

    pub(crate) fn show(self: &Rc<Self>, text: &str) {
        self.label.set_text(text);
        self.label.set_visible(true);
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        let this = self.clone();
        let timer = glib::timeout_add_local_once(Duration::from_millis(1100), move || {
            this.timer.take();
            this.label.set_visible(false);
        });
        self.timer.replace(Some(timer));
    }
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
        .heading(tr("Open URL"))
        .body(tr("The address of a video, a song or a list: YouTube, Vimeo, SoundCloud and many other sites."))
        .build();
    dialog.set_extra_child(Some(&entry));
    adw::prelude::AdwDialogExt::set_focus(&dialog, Some(&entry));
    {
        // Most people come here with the address already copied.
        let entry = entry.downgrade();
        window.clipboard().read_text_async(None::<&gio::Cancellable>, move |text| {
            let (Some(entry), Ok(Some(text))) = (entry.upgrade(), text) else { return };
            let text = text.trim();
            if is_address(text) && entry.text().is_empty() && !text.contains(char::is_whitespace) {
                entry.set_text(text);
                entry.select_region(0, -1);
            }
        });
    }
    dialog.add_response("cancel", tr("Cancel"));
    dialog.add_response("open", tr("Open"));
    dialog.set_response_appearance("open", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("open"));
    dialog.set_close_response("cancel");
    let player = player.clone();
    let playlist = playlist.clone();
    dialog.connect_response(None, move |_, response| {
        if response != "open" {
            return;
        }
        if let Some(url) = crate::sites::address(&entry.text()) {
            open_url(&player, &playlist, &url);
        }
    });
    crate::ui::dismiss::register(&dialog);
    dialog.present(Some(window));
}

fn open_url(player: &Rc<Player>, playlist: &Rc<RefCell<PlaylistState>>, url: &str) {
    let item = media_item(url);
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

/// The short side of the largest screen, in its own pixels.
fn screen_lines() -> i32 {
    let monitors = gdk::Display::default().map(|display| display.monitors());
    monitors
        .into_iter()
        .flat_map(|monitors| (0..monitors.n_items()).filter_map(move |index| monitors.item(index)))
        .filter_map(|monitor| monitor.downcast::<gdk::Monitor>().ok())
        .map(|monitor| {
            let area = monitor.geometry();
            (f64::from(area.width().min(area.height())) * monitor.scale()).round() as i32
        })
        .max()
        .unwrap_or(0)
}

/// Gives an address what is only known once it opens: the name of its video, whether
/// there is a picture, and the videos of a list, which libmpv opens in its place.
fn adopt_address(player: &Player, state: &mut PlaylistState) {
    let Some(index) = state.current.filter(|index| *index < state.items.len()) else {
        return;
    };
    let item = &state.items[index];
    let Some(path) = player.get_string("path").filter(|_| is_address(&item.path)) else {
        return;
    };
    let plays = player.get_f64("time-pos").is_some();
    if path != item.path {
        if state.items.len() == 1 && !plays {
            let playlist = player.get_string("playlist").unwrap_or_default();
            if let Some((items, start)) = crate::sites::list(&playlist, &path) {
                state.replace_items(None, items, Some(start));
            }
        }
        return;
    }
    if !plays {
        return;
    }
    let kind = if player.get_string("vid").as_deref() == Some("no") {
        MediaKind::Audio
    } else {
        MediaKind::Video
    };
    // A radio changes its title all the time, and the rest has only one.
    let mut title = tag(player, "icy-title");
    if title.trim().is_empty() && item.title == media_item(&path).title {
        title = crate::sites::title(player).unwrap_or_else(|| tag(player, "title"));
    }
    if title.trim().is_empty() {
        title = item.title.clone();
    }
    if item.kind != kind || item.title != title {
        let item = &mut state.items[index];
        (item.kind, item.title) = (kind, title);
        state.revision += 1;
    }
}

fn open_files_dialog(
    window: &adw::ApplicationWindow,
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    toast: &adw::ToastOverlay,
) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(tr("Open Files"));
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(tr("Media")));
    for mime in ["video/*", "audio/*", "image/*"] {
        filter.add_mime_type(mime);
    }
    filter.add_suffix("m3u8");
    filter.add_suffix("m3u");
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
        let files: Vec<gio::File> = (0..model.n_items())
            .filter_map(|index| model.item(index).and_downcast::<gio::File>())
            .collect();
        open_paths(&player, &playlist, &toast, &local_paths(&files));
    });
}

pub(crate) fn local_paths(files: &[gio::File]) -> Vec<String> {
    files
        .iter()
        .filter_map(|file| match file.path() {
            Some(path) => path.to_str().map(ToString::to_string),
            // `vitral https://…`
            None => Some(file.uri().to_string()).filter(|uri| is_address(uri)),
        })
        .collect()
}

/// Opens what the user picked, dropped or passed on the command line.
fn open_paths(
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    toast: &adw::ToastOverlay,
    paths: &[String],
) {
    if !paths.is_empty() && paths.iter().all(|path| is_subtitle(path)) {
        let playing = {
            let state = playlist.borrow();
            let current = state.current.and_then(|index| state.items.get(index));
            current.is_some_and(|item| item.kind == MediaKind::Video)
        };
        if !playing {
            toast.add_toast(adw::Toast::new(tr("Open a video first")));
            return;
        }
        for path in paths {
            let _ = player.command(&["sub-add", path, "select"]);
        }
        return;
    }
    match paths {
        [] => {}
        [path] if std::path::Path::new(path).is_dir() => {
            play_folder(player, playlist, path, toast);
        }
        [path] if playlist_file::is_playlist(path) => {
            open_playlist(player, playlist, toast, path);
        }
        [path] if is_address(path) => open_url(player, playlist, path),
        [path] => play_file(player, playlist, path),
        // An explicit multi-selection wins over the folder context.
        _ => {
            let items = selected_items(paths);
            if items.is_empty() {
                toast.add_toast(adw::Toast::new(tr("No playable media found")));
                return;
            }
            play_list(player, playlist, items);
        }
    }
}

/// Plays these files and no others.
fn play_list(player: &Rc<Player>, playlist: &Rc<RefCell<PlaylistState>>, items: Vec<MediaItem>) {
    {
        let mut state = playlist.borrow_mut();
        state.replace_items(None, items.clone(), Some(0));
        // A type that the filter hides could never play next.
        state.filter.video |= items.iter().any(|item| item.kind == MediaKind::Video);
        state.filter.audio |= items.iter().any(|item| item.kind == MediaKind::Audio);
        state.filter.image |= items.iter().any(|item| item.kind == MediaKind::Image);
    }
    load_playlist(player, &items, 0);
}

fn open_playlist(
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    toast: &adw::ToastOverlay,
    path: &str,
) {
    match playlist_file::load(std::path::Path::new(path)) {
        Ok(Some((items, missing))) => {
            if missing > 0 {
                toast.add_toast(adw::Toast::new(&tr_with(
                    "Files of this playlist that are gone: {}",
                    missing,
                )));
            }
            if items.is_empty() {
                toast.add_toast(adw::Toast::new(tr("No playable media found")));
            } else {
                play_list(player, playlist, items);
            }
        }
        // A stream.
        Ok(None) => open_url(player, playlist, path),
        Err(err) => {
            eprintln!("Vitral: cannot read {path}: {err}");
            toast.add_toast(adw::Toast::new(tr("Could not open the playlist")));
        }
    }
}

fn save_playlist(
    window: &adw::ApplicationWindow,
    playlist: &Rc<RefCell<PlaylistState>>,
    toast: &adw::ToastOverlay,
) {
    let (items, folder) = {
        let state = playlist.borrow();
        (state.items.clone(), state.folder.clone())
    };
    if items.is_empty() {
        toast.add_toast(adw::Toast::new(tr("There is nothing in the playlist")));
        return;
    }
    let dialog = gtk::FileDialog::new();
    dialog.set_title(tr("Save Playlist"));
    let folder_name = folder.as_ref().and_then(|folder| folder.file_name());
    let title = folder_name.map_or(tr("Playlist").into(), |name| name.to_string_lossy());
    dialog.set_initial_name(Some(&format!("{title}.m3u8")));
    if let Some(folder) = &folder {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    let toast = toast.clone();
    dialog.save(Some(window), None::<&gio::Cancellable>, move |result| {
        let Some(mut path) = result.ok().and_then(|file| file.path()) else {
            return;
        };
        if !playlist_file::is_playlist(&path.to_string_lossy()) {
            path.as_mut_os_string().push(".m3u8");
        }
        let note = match playlist_file::save(&path, &items) {
            Ok(()) => tr("Playlist saved. Open it like any other file."),
            Err(err) => {
                eprintln!("Vitral: cannot save {}: {err}", path.display());
                tr("Could not save the playlist")
            }
        };
        toast.add_toast(adw::Toast::new(note));
    });
}

/// The media in a selection, with folders replaced by what they contain.
fn selected_items(paths: &[String]) -> Vec<MediaItem> {
    paths
        .iter()
        .flat_map(|path| {
            let folder = std::path::Path::new(path);
            if folder.is_dir() {
                media::scan_folder(folder)
            } else {
                vec![media_item(path)]
            }
        })
        .filter(|item| item.kind.is_media())
        .collect()
}

const SUBTITLE_EXTS: [&str; 6] = ["srt", "ass", "ssa", "vtt", "sub", "sup"];

fn is_subtitle(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| SUBTITLE_EXTS.iter().any(|known| extension.eq_ignore_ascii_case(known)))
}

fn open_folder_dialog(
    window: &adw::ApplicationWindow,
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    toast: &adw::ToastOverlay,
) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(tr("Open Folder"));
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

pub(crate) fn media_item(path: &str) -> MediaItem {
    if is_address(path) {
        // Until it opens there is nothing better than the address itself.
        let title = path.split_once("://").map_or(path, |(_, rest)| rest);
        let (path, title) = (path.to_string(), title.to_string());
        return MediaItem { path, kind: MediaKind::Video, title };
    }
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
        let shuffled = state.shuffle.is_some();
        state.set_shuffle(shuffled);
        (state.items.clone(), index)
    };
    load_playlist(player, &items, index);
}

/// Plays `path` from `seconds` on, wherever it is now.
pub(crate) fn play_from(
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    path: &str,
    seconds: f64,
) {
    if player.get_string("path").as_deref() == Some(path) {
        let _ = player.command(&["seek", &format!("{seconds:.3}"), "absolute+exact"]);
        let _ = player.set_flag("pause", false);
        return;
    }
    player.open_at(path, seconds);
    let listed = playlist.borrow().index_of(path);
    let Some(index) = listed else {
        play_file(player, playlist, path);
        return;
    };
    {
        let mut state = playlist.borrow_mut();
        state.current = Some(index);
        state.eof_handled = false;
    }
    let _ = player.command(&["playlist-play-index", &index.to_string()]);
    let _ = player.set_flag("pause", false);
}

fn play_folder(
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    folder: &str,
    toast: &adw::ToastOverlay,
) {
    let items = media::scan_folder(std::path::Path::new(folder));
    if items.is_empty() {
        toast.add_toast(adw::Toast::new(tr("No playable media found in this folder")));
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

/// Whether the credits are on, which counts as having seen the video. Clips do not count.
pub(crate) fn series_ends(position: f64, length: f64) -> bool {
    length >= 60.0 && position >= length * 0.95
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

/// The next and previous buttons: they go around the list and always answer.
fn play_step(
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    osd: &Rc<Osd>,
    direction: i32,
) {
    let mut state = playlist.borrow_mut();
    let Some(index) = state.step_around(direction) else {
        osd.show(tr("There is nothing else in the playlist"));
        return;
    };
    state.current = Some(index);
    state.eof_handled = false;
    osd.show(&state.items[index].title);
    let _ = player.command(&["playlist-play-index", &index.to_string()]);
    let _ = player.set_flag("pause", false);
}

/// Leaves an episode during its last moments, which counts as having seen it.
fn play_next(player: &Rc<Player>, state: &mut PlaylistState) {
    let Some(next) = state.advance_eof() else {
        return;
    };
    if let Some(item) = state.current.and_then(|index| state.items.get(index)) {
        positions::forget(&item.path);
    }
    state.current = Some(next);
    state.eof_handled = false;
    let _ = player.command(&["playlist-play-index", &next.to_string()]);
    let _ = player.set_flag("pause", false);
}

/// The main menu, with the shortcut of each entry beside it.
fn build_main_menu(app: &adw::Application, popups: &Popups) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::new();
    button.set_icon_name("open-menu-symbolic");
    name(&button, tr("Main menu"));
    let popup = popups.add(&button, &button);
    let menu = gtk::Box::new(gtk::Orientation::Vertical, 0);
    menu.add_css_class("menu");
    for entry in [
        Some((tr("Open Files…"), "win.open-file")),
        Some((tr("Open Folder…"), "win.open-folder")),
        Some((tr("Open URL…"), "win.open-url")),
        Some((tr("Add a Series Folder…"), "win.add-series")),
        Some((tr("Search What Is Said…"), "win.search-speech")),
        Some((tr("What Did I Miss?"), "win.recap")),
        Some((tr("Mini Window"), "win.mini")),
        Some((tr("Watch on the TV"), "win.cast")),
        // A line between the two groups.
        None,
        Some((tr("History"), "win.history")),
        Some((tr("Preferences"), "win.preferences")),
        Some((tr("Video Settings"), "win.preferences-video")),
        Some((tr("Subtitle Settings"), "win.preferences-subtitles")),
        Some((tr("Keyboard Shortcuts"), "win.shortcuts")),
        Some((tr("Check for Updates"), "win.update")),
        Some((tr("About Vitral"), "win.about")),
        Some((tr("Quit"), "win.quit")),
    ] {
        let Some((text, action)) = entry else {
            menu.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            continue;
        };
        let label = gtk::Label::new(Some(text));
        label.set_halign(gtk::Align::Start);
        label.set_hexpand(true);
        let keys = gtk::Label::new(None);
        keys.add_css_class("dim-label");
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 24);
        line.append(&label);
        line.append(&keys);
        let entry = gtk::Button::new();
        entry.add_css_class("flat");
        entry.set_child(Some(&line));
        // The shortcuts are set after the menu is built.
        let app = app.clone();
        keys.connect_map(move |keys| {
            let shortcut = app.accels_for_action(action);
            let shortcut = shortcut.first().and_then(|keys| gtk::accelerator_parse(keys));
            keys.set_text(&shortcut.map_or_else(String::new, |(key, modifiers)| {
                gtk::accelerator_get_label(key, modifiers).into()
            }));
        });
        let popup = popup.clone();
        entry.connect_clicked(move |entry| {
            popup.close();
            let _ = entry.activate_action(action, None);
        });
        menu.append(&entry);
    }
    popup.set_child(&menu);
    button
}

fn build_filter_button(
    popups: &Popups,
    playlist: Rc<RefCell<PlaylistState>>,
    settings: Rc<RefCell<Settings>>,
) -> (gtk::ToggleButton, FilterUi) {
    let syncing = Rc::new(Cell::new(false));
    let mut switches: Vec<(u8, gtk::Switch)> = Vec::new();
    let button = gtk::ToggleButton::with_label(tr("Types"));
    hint(&button, || tr("Media types in the playlist").to_string());

    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.set_margin_top(10);
    content.set_margin_bottom(10);
    content.set_margin_start(12);
    content.set_margin_end(12);
    let heading = gtk::Label::new(Some(tr("Show in the playlist")));
    heading.add_css_class("heading");
    heading.set_halign(gtk::Align::Start);
    content.append(&heading);

    for (label, flag) in [
        (tr("Video"), 0u8),
        (tr("Audio"), 1u8),
        (tr("Images"), 2u8),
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

    popups.add(&button, &button).set_child(&content);
    (
        button,
        FilterUi {
            switches,
            syncing,
        },
    )
}

pub(crate) fn add_subtitle_dialog(window: &adw::ApplicationWindow, player: &Rc<Player>) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(tr("Add Subtitle"));
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(tr("Subtitles")));
    for suffix in SUBTITLE_EXTS {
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
    /// The subtitle file, and why its translation failed if it is the original one.
    Done(PathBuf, Option<String>),
    Failed(String),
}

/// What a subtitle job does with its video.
#[derive(Clone)]
struct SubtitleJob {
    media: PathBuf,
    /// The subtitle to translate. Without one, the video is transcribed first.
    source: Option<translate::Source>,
    /// The language to translate to, if any.
    target: Option<String>,
    /// Whether the transcription model has to be downloaded.
    download: bool,
}

/// Transcribes the video on screen. With a `target` language it translates instead,
/// and only transcribes a video that has no subtitles with text.
pub(crate) fn start_subtitle_job(
    window: &adw::ApplicationWindow,
    player: &Rc<Player>,
    playlist: &Rc<RefCell<PlaylistState>>,
    toast: &adw::ToastOverlay,
    target: Option<String>,
) {
    let media = {
        let state = playlist.borrow();
        state
            .current
            .and_then(|index| state.items.get(index))
            .cloned()
    };
    let Some(media) = media else {
        toast.add_toast(adw::Toast::new(tr("Open a video first")));
        return;
    };
    if media.kind != MediaKind::Video {
        toast.add_toast(adw::Toast::new(tr("Automatic subtitles need a video file")));
        return;
    }

    if target.is_some() && is_address(&media.path) {
        toast.add_toast(adw::Toast::new(tr("Open a local video first.")));
        return;
    }
    let source = target.as_ref().and_then(|_| {
        player.get_string("track-list").and_then(|tracks| translate::source(&tracks))
    });
    let mut job =
        SubtitleJob { media: PathBuf::from(&media.path), source, target, download: false };
    if job.source.is_some() {
        run_subtitle_pipeline(window, player, job, toast.clone());
        return;
    }

    let (parent, player, notes) = (window.clone(), player.clone(), toast.clone());
    with_pack(window, toast, move |download| {
        job.download = download;
        run_subtitle_pipeline(&parent, &player, job.clone(), notes.clone());
    });
}

/// Calls `start` when the transcription can go on: right away, or once the user agrees
/// to download the model, which it is told with a `true`.
pub(crate) fn with_pack(
    window: &adw::ApplicationWindow,
    toast: &adw::ToastOverlay,
    mut start: impl FnMut(bool) + 'static,
) {
    let pack = subs::pack();
    if subs::pack_ready(&pack) {
        start(false);
        return;
    }
    if let Some(err) = subs::missing_unmanaged_error(&pack) {
        toast.add_toast(adw::Toast::new(&tr_message(&err)));
        return;
    }
    let dialog = adw::AlertDialog::builder()
        .heading(tr("Download the Parakeet v3 pack?"))
        .body(tr("Subtitles run locally: nothing is uploaded. The app needs the Parakeet v3 model (about 740 MB), downloaded once and checked with SHA-256."))
        .build();
    dialog.add_response("cancel", tr("Cancel"));
    dialog.add_response("download", tr("Download"));
    dialog.set_response_appearance("download", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("download"));
    dialog.set_close_response("cancel");
    let start = RefCell::new(start);
    dialog.connect_response(None, move |_, response| {
        if response == "download" {
            (start.borrow_mut())(true);
        }
    });
    crate::ui::dismiss::register(&dialog);
    dialog.present(Some(window));
}

/// Does the job, away from the window. A failed translation still leaves the
/// transcription it started from.
fn run_subtitle_job(
    job: &SubtitleJob,
    cancel: &Arc<AtomicBool>,
    progress: &dyn Fn(f64, &str),
) -> Result<(PathBuf, Option<String>), String> {
    // The part of the progress that the transcription takes.
    let transcribed = match (&job.source, &job.target) {
        (Some(_), _) => 0.0,
        (None, Some(_)) => 0.8,
        (None, None) => 1.0,
    };
    let (source, original) = match &job.source {
        Some(source) => (source.clone(), None),
        None => {
            let pack = if job.download {
                subs::download_pack(cancel.clone(), &|done, status| {
                    progress(done * 0.15 * transcribed, status);
                })?
            } else {
                subs::pack()
            };
            let file = subs::generate(&pack, &job.media, cancel, &|done, status| {
                progress((0.15 + done * 0.80) * transcribed, status);
            })?;
            (translate::Source::File(file.to_string_lossy().into_owned()), Some(file))
        }
    };
    let translated = job.target.as_ref().map(|target| {
        translate::translate(&job.media, &source, target, cancel, &|done, status| {
            progress(transcribed + done * (1.0 - transcribed), status);
        })
    });
    match (translated, original) {
        (Some(Ok(file)), _) => Ok((file, None)),
        (Some(Err(err)), Some(original)) => Ok((original, Some(err))),
        (Some(Err(err)), None) => Err(err),
        (None, Some(original)) => Ok((original, None)),
        (None, None) => Err("nothing to do".into()),
    }
}

fn run_subtitle_pipeline(
    window: &adw::ApplicationWindow,
    player: &Rc<Player>,
    job: SubtitleJob,
    toast: adw::ToastOverlay,
) {
    let dialog = adw::Dialog::builder().content_width(460).build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(18);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    let label = gtk::Label::new(Some(tr("Preparing…")));
    label.set_halign(gtk::Align::Start);
    label.set_wrap(true);
    let progress = gtk::ProgressBar::new();
    progress.set_show_text(true);
    let cancel = gtk::Button::with_label(tr("Cancel"));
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
    let media = job.media.clone();
    let done = if job.target.is_some() { tr("Subtitles translated") } else { tr("Subtitles generated") };
    {
        // Dismissing the progress card (outside click included) also stops
        // the worker instead of leaving it running in the background.
        let cancelled = cancelled.clone();
        dialog.connect_closed(move |_| {
            cancelled.store(true, Ordering::Relaxed);
        });
    }
    std::thread::spawn(move || {
        let progress = |fraction: f64, status: &str| {
            let _ = sender.send(SubtitleEvent::Progress(fraction, status.into()));
        };
        let _ = sender.send(match run_subtitle_job(&job, &worker_cancel, &progress) {
            Ok((file, failed)) => SubtitleEvent::Done(file, failed),
            Err(err) => SubtitleEvent::Failed(err),
        });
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
                    label.set_text(&tr_message(&status));
                }
                Ok(SubtitleEvent::Done(path, failed)) => {
                    let applied = subtitles_dialog::apply(&player, &media, &path);
                    let message = match failed {
                        Some(err) => {
                            eprintln!("Vitral: subtitle translation failed: {err}");
                            tr_with("Subtitles generated, but not translated: {}", tr_message(&err))
                        }
                        None => applied.message(done, &media),
                    };
                    toast.add_toast(adw::Toast::new(&message));
                    receiver_done.close();
                    return glib::ControlFlow::Break;
                }
                Ok(SubtitleEvent::Failed(err)) => {
                    eprintln!("Vitral: subtitle generation failed: {err}");
                    toast.add_toast(adw::Toast::new(&tr_with("Subtitles failed: {}", tr_message(&err))));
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
}

pub(crate) fn auto_subtitle(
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
            .filter(|item| item.kind == MediaKind::Video && !is_address(&item.path))
            .cloned()
    };
    let Some(media) = media else {
        toast.add_toast(adw::Toast::new(tr("Open a local video first")));
        return;
    };
    let Some(key) = subtitles_dialog::api_key(&settings.borrow()) else {
        toast.add_toast(adw::Toast::new(
            tr("Add your OpenSubtitles API key in Preferences → Subtitles"),
        ));
        return;
    };
    let language = settings.borrow().subtitle_language();
    let path = PathBuf::from(&media.path);
    let destination = subs::subtitle_path(&path, &format!("{language}.opensubtitles"));

    toast.add_toast(adw::Toast::new(tr("Searching OpenSubtitles…")));
    let (sender, receiver) = mpsc::channel::<Result<SubtitleResult, String>>();
    let query = Query::parse(&media.title);
    let media_path = path.clone();
    let destination_for_worker = destination.clone();
    std::thread::spawn(move || {
        let hash = opensubtitles::movie_hash(&media_path);
        let result = Client::new(&key).download_best(
            &query,
            hash.as_deref(),
            &language,
            &destination_for_worker,
        );
        let _ = sender.send(result);
    });

    let player = player.clone();
    let toast = toast.clone();
    glib::timeout_add_local(Duration::from_millis(150), move || {
        match receiver.try_recv() {
            Ok(Ok(subtitle)) => {
                let applied = subtitles_dialog::apply(&player, &path, &destination);
                let name = if subtitle.release.is_empty() {
                    subtitle.file_name
                } else {
                    subtitle.release
                };
                let message = applied.message(&tr_with("Subtitle: {}", name), &path);
                toast.add_toast(adw::Toast::new(&message));
                glib::ControlFlow::Break
            }
            Ok(Err(err)) => {
                eprintln!("Vitral: automatic subtitle failed: {err}");
                toast.add_toast(adw::Toast::new(&tr_with("Subtitles: {}", tr_message(&err))));
                glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
        }
    });
}

pub(crate) fn adjust_sub_delay(player: &Player, delta: f64) {
    let current = player.get_f64("sub-delay").unwrap_or(0.0);
    let next = (current + delta).clamp(-30.0, 30.0);
    let _ = player.set_property_string("sub-delay", &format!("{next:.1}"));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_of_the_command_line_is_opened() {
        let files = [
            gio::File::for_commandline_arg("https://x.test/watch?v=a%20b&t=1"),
            gio::File::for_commandline_arg("mailto:someone"),
        ];
        assert_eq!(local_paths(&files)[0], "https://x.test/watch?v=a%20b&t=1");
        assert!(local_paths(&files[1..]).iter().all(|path| !is_address(path)));
    }

    #[test]
    fn a_selection_opens_folders_and_skips_other_files() {
        let dir = std::env::temp_dir().join(format!("vitral-drop-{}", std::process::id()));
        let season = dir.join("season");
        std::fs::create_dir_all(&season).unwrap();
        for file in ["season/Ep 10.mkv", "season/Ep 2.mkv", "song.mp3", "notes.txt"] {
            std::fs::write(dir.join(file), b"x").unwrap();
        }
        let paths = ["song.mp3", "notes.txt", "season"]
            .map(|name| dir.join(name).to_string_lossy().into_owned());
        let titles: Vec<String> =
            selected_items(&paths).into_iter().map(|item| item.title).collect();
        assert_eq!(titles, ["song", "Ep 2", "Ep 10"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_jump_tells_where_it_lands() {
        assert_eq!(jump_note(60.0, 600.0, 5.0), "+5 s  ·  1:05");
        assert_eq!(jump_note(3.0, 600.0, -5.0), "−5 s  ·  0:00");
        assert_eq!(jump_note(598.0, 600.0, 5.0), "+5 s  ·  10:00");
    }

    #[test]
    fn subtitle_files_are_told_by_their_extension() {
        assert!(is_subtitle("Movie.es.SRT"));
        assert!(!is_subtitle("Movie.mkv"));
        assert!(!is_subtitle("srt"));
    }
}
