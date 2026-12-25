// The series of the home page: a card for each one, and a dialog with its episodes.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::i18n::{tr, tr_with};
use crate::media::MediaKind;
use crate::positions;
use crate::series::{self, Series};
use crate::settings::{self, Settings};
use crate::ui::popups::{hint, name};
use crate::ui::thumbs;
use crate::ui::window::format_time;
use gtk::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Plays a list of files from one of them.
type Play = Rc<dyn Fn(Vec<String>, usize)>;

/// What is known about the episodes at a given moment.
#[derive(Default)]
struct Progress {
    seen: HashSet<String>,
    /// When each one left halfway was played last.
    halfway: HashMap<String, i64>,
    left: HashMap<String, f64>,
    /// When each one was seen or played last.
    times: HashMap<String, i64>,
}

impl Progress {
    fn now() -> Self {
        let mut this = Self { times: series::seen(), ..Self::default() };
        this.seen = this.times.keys().cloned().collect();
        for (path, entry) in positions::all() {
            this.left.insert(path.clone(), (entry.duration - entry.position).max(0.0));
            this.times.insert(path.clone(), entry.time);
            this.halfway.insert(path, entry.time);
        }
        this
    }

    fn last(&self, series: &Series) -> i64 {
        series.episodes.iter().filter_map(|it| self.times.get(&it.path)).max().copied().unwrap_or(0)
    }
}

pub struct SeriesShelf {
    pub root: gtk::Box,
    cards: gtk::FlowBox,
    settings: Rc<RefCell<Settings>>,
    play: Play,
    /// Tells the newest search from those before it.
    load: Cell<u32>,
    /// Called with whether there is any series, after each search.
    found: RefCell<Option<Box<dyn Fn(bool)>>>,
}

impl SeriesShelf {
    pub fn new(settings: Rc<RefCell<Settings>>, play: impl Fn(Vec<String>, usize) + 'static) -> Rc<Self> {
        let heading = gtk::Label::new(Some(tr("Series")));
        heading.add_css_class("section-title");
        heading.set_xalign(0.0);
        heading.set_hexpand(true);
        let add = gtk::Button::from_icon_name("folder-new-symbolic");
        add.add_css_class("flat");
        name(&add, tr("Add a folder with series"));
        add.set_action_name(Some("win.add-series"));
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        top.append(&heading);
        top.append(&add);
        let cards = gtk::FlowBox::new();
        cards.set_selection_mode(gtk::SelectionMode::None);
        cards.set_homogeneous(true);
        cards.set_min_children_per_line(2);
        cards.set_max_children_per_line(6);
        cards.set_column_spacing(16);
        cards.set_row_spacing(20);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.set_visible(false);
        root.append(&top);
        root.append(&cards);
        Rc::new(Self {
            root,
            cards,
            settings,
            play: Rc::new(play),
            load: Cell::default(),
            found: RefCell::default(),
        })
    }

    pub fn connect_found(&self, found: impl Fn(bool) + 'static) {
        self.found.replace(Some(Box::new(found)));
    }

    /// Looks for the series again. Those on screen stay until then.
    pub fn reload(self: &Rc<Self>, played: Vec<String>) {
        let load = self.load.get() + 1;
        self.load.set(load);
        let folders = self.settings.borrow().series_folders.clone();
        let this = self.clone();
        glib::spawn_future_local(async move {
            // A sleeping or lost drive takes its time.
            let found = gio::spawn_blocking(move || series::find(&folders, &played)).await;
            if this.load.get() == load {
                this.fill(found.unwrap_or_default(), &Progress::now());
            }
        });
    }

    fn fill(self: &Rc<Self>, mut found: Vec<Series>, progress: &Progress) {
        // The ones being watched go first, the others by name.
        found.sort_by_key(|series| std::cmp::Reverse(progress.last(series)));
        self.cards.remove_all();
        for series in &found {
            let child = gtk::FlowBoxChild::new();
            child.set_focusable(false);
            child.set_child(Some(&self.card(Rc::new(series.clone()), progress)));
            self.cards.append(&child);
        }
        self.root.set_visible(!found.is_empty());
        if let Some(tell) = self.found.borrow().as_ref() {
            tell(!found.is_empty());
        }
    }

    fn card(self: &Rc<Self>, series: Rc<Series>, progress: &Progress) -> gtk::Button {
        let next = series.next(&progress.seen, &progress.halfway);
        let icon = gtk::Image::from_icon_name("video-x-generic-symbolic");
        icon.set_pixel_size(40);
        icon.add_css_class("empty-icon");
        icon.set_size_request(super::home::CARD_WIDTH, super::home::CARD_HEIGHT);
        let picture = gtk::Picture::new();
        picture.set_content_fit(gtk::ContentFit::Cover);
        let bar = gtk::ProgressBar::new();
        let (seen, all) = (series.seen(&progress.seen), series.episodes.len());
        bar.set_fraction(seen as f64 / all.max(1) as f64);
        bar.set_valign(gtk::Align::End);
        bar.set_visible(seen > 0);
        let frame = gtk::Overlay::new();
        frame.add_css_class("card-frame");
        frame.set_overflow(gtk::Overflow::Hidden);
        frame.set_child(Some(&icon));
        frame.add_overlay(&picture);
        frame.add_overlay(&bar);
        if let Some(episode) = series.episodes.get(next.unwrap_or(0)) {
            let picture = picture.downgrade();
            thumbs::load_at(
                &episode.path,
                MediaKind::Video,
                super::home::CARD_WIDTH * 2,
                None,
                move |texture| {
                    if let Some(picture) = picture.upgrade() {
                        picture.set_paintable(texture);
                    }
                },
            );
        }
        let label = |text: &str| {
            let label = gtk::Label::new(Some(text));
            label.set_xalign(0.0);
            label.set_hexpand(true);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label.set_max_width_chars(1);
            label
        };
        let about = label(&match next {
            Some(index) => tr_with("Next: {}", series.episodes[index].label()),
            None => tr("All seen").into(),
        });
        about.add_css_class("caption");
        about.add_css_class("dim-label");
        let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
        content.append(&frame);
        content.append(&label(&series.name));
        content.append(&about);
        let button = gtk::Button::new();
        button.add_css_class("flat");
        button.add_css_class("media-card");
        button.set_child(Some(&content));
        let title = series.name.clone();
        hint(&button, move || title.clone());
        let shelf = Rc::downgrade(self);
        button.connect_clicked(move |button| {
            if let Some(shelf) = shelf.upgrade() {
                shelf.present(button, &series);
            }
        });
        button
    }

    /// Shows the episodes of a series, a season at a time.
    fn present(self: &Rc<Self>, parent: &impl IsA<gtk::Widget>, series: &Rc<Series>) {
        let dialog = adw::Dialog::builder().content_width(560).content_height(660).build();
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::None);
        list.add_css_class("boxed-list");
        list.set_valign(gtk::Align::Start);
        list.set_margin_start(16);
        list.set_margin_end(16);
        list.set_margin_bottom(12);
        let scrolled = gtk::ScrolledWindow::new();
        scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scrolled.set_vexpand(true);
        scrolled.set_child(Some(&list));
        let seasons = adw::WrapBox::new();
        seasons.set_child_spacing(6);
        seasons.set_line_spacing(6);
        seasons.set_margin_start(16);
        seasons.set_margin_end(16);
        seasons.set_margin_bottom(12);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&seasons);
        content.append(&scrolled);
        let resume = gtk::Button::new();
        resume.add_css_class("suggested-action");
        resume.set_margin_top(12);
        resume.set_margin_bottom(16);
        resume.set_halign(gtk::Align::Center);
        let header = adw::HeaderBar::new();
        let title = adw::WindowTitle::new(&series.name, "");
        header.set_title_widget(Some(&title));
        let all = gtk::Button::from_icon_name("object-select-symbolic");
        all.add_css_class("flat");
        name(&all, tr("Mark the season as seen, or as not seen"));
        header.pack_start(&all);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&content));
        toolbar.add_bottom_bar(&resume);
        dialog.set_child(Some(&toolbar));

        let progress = Progress::now();
        let next = series.next(&progress.seen, &progress.halfway);
        let season = series.episodes[next.unwrap_or(0)].season;
        let page = Rc::new(Episodes {
            series: series.clone(),
            season: Cell::new(season),
            list,
            title,
            resume,
            play: self.play.clone(),
            dialog: dialog.downgrade(),
        });
        let numbers = series.seasons();
        seasons.set_visible(numbers.len() > 1);
        let mut first: Option<gtk::ToggleButton> = None;
        for number in numbers {
            let button = gtk::ToggleButton::with_label(&if number == 0 {
                tr("Specials").to_string()
            } else {
                tr_with("Season {}", number)
            });
            match &first {
                Some(first) => button.set_group(Some(first)),
                None => first = Some(button.clone()),
            }
            button.set_active(number == season);
            let page = Rc::downgrade(&page);
            button.connect_toggled(move |button| {
                if let Some(page) = page.upgrade().filter(|_| button.is_active()) {
                    page.season.set(number);
                    page.fill();
                }
            });
            seasons.append(&button);
        }
        page.fill();
        {
            let page = page.clone();
            all.connect_clicked(move |_| page.mark_season());
        }
        {
            let page = Rc::downgrade(&page);
            let button = page.upgrade().map(|page| page.resume.clone());
            if let Some(button) = button {
                button.connect_clicked(move |_| {
                    if let Some(page) = page.upgrade() {
                        page.play(page.next().unwrap_or(0));
                    }
                });
            }
        }
        {
            // The cards tell what was marked here.
            let shelf = Rc::downgrade(self);
            dialog.connect_closed(move |_| {
                if let Some(shelf) = shelf.upgrade() {
                    let _ = shelf.root.activate_action("win.reload-home", None);
                }
            });
        }
        crate::ui::dismiss::register(&dialog);
        dialog.present(Some(parent));
        page.resume.grab_focus();
    }
}

/// The open dialog of a series.
struct Episodes {
    series: Rc<Series>,
    season: Cell<u32>,
    list: gtk::ListBox,
    title: adw::WindowTitle,
    resume: gtk::Button,
    play: Play,
    dialog: glib::WeakRef<adw::Dialog>,
}

impl Episodes {
    fn next(&self) -> Option<usize> {
        let progress = Progress::now();
        self.series.next(&progress.seen, &progress.halfway)
    }

    fn play(&self, index: usize) {
        let paths = self.series.episodes.iter().map(|episode| episode.path.clone()).collect();
        if let Some(dialog) = self.dialog.upgrade() {
            dialog.close();
        }
        (self.play)(paths, index);
    }

    fn in_season(&self) -> impl Iterator<Item = (usize, &series::Episode)> {
        let season = self.season.get();
        self.series.episodes.iter().enumerate().filter(move |(_, it)| it.season == season)
    }

    /// Marks them all, or takes the marks away when all have them.
    fn mark_season(self: &Rc<Self>) {
        let seen = Progress::now().seen;
        let paths: Vec<String> = self.in_season().map(|(_, it)| it.path.clone()).collect();
        let every = paths.iter().all(|path| seen.contains(path));
        self.mark(&paths, !every);
        self.fill();
    }

    fn mark(&self, paths: &[String], seen: bool) {
        series::mark_seen(paths, seen);
        // Either way there is nothing halfway any more.
        for path in paths {
            positions::forget(path);
        }
        self.sum_up();
    }

    fn sum_up(&self) {
        let progress = Progress::now();
        let (seen, all) = (self.series.seen(&progress.seen), self.series.episodes.len());
        self.title.set_subtitle(&tr("{} of {} seen")
            .replacen("{}", &seen.to_string(), 1)
            .replacen("{}", &all.to_string(), 1));
        self.resume.set_label(&match self.series.next(&progress.seen, &progress.halfway) {
            Some(index) => tr_with("Play {}", self.series.episodes[index].label()),
            None => tr("Start Over").into(),
        });
    }

    fn fill(self: &Rc<Self>) {
        self.sum_up();
        self.list.remove_all();
        let progress = Progress::now();
        for (index, episode) in self.in_season() {
            let row = adw::ActionRow::new();
            row.set_use_markup(false);
            let named = !episode.title.is_empty();
            let number = tr_with("Episode {}", episode.number);
            row.set_title(if named { &episode.title } else { &number });
            let left = progress.left.get(&episode.path);
            let left = left.map(|left| tr_with("{} left", format_time(*left)));
            let about: Vec<String> = named.then_some(number).into_iter().chain(left).collect();
            row.set_subtitle(&about.join(" · "));
            let check = gtk::CheckButton::new();
            check.set_valign(gtk::Align::Center);
            check.set_active(progress.seen.contains(&episode.path));
            name(&check, tr("Seen"));
            {
                let (page, path) = (Rc::downgrade(self), episode.path.clone());
                let row = row.downgrade();
                check.connect_toggled(move |check| {
                    if let Some(page) = page.upgrade() {
                        page.mark(std::slice::from_ref(&path), check.is_active());
                    }
                    // Nor does it have time left.
                    if let Some(row) = row.upgrade().filter(|_| !named) {
                        row.set_subtitle("");
                    }
                });
            }
            row.add_prefix(&check);
            row.add_suffix(&gtk::Image::from_icon_name("media-playback-start-symbolic"));
            row.set_activatable(true);
            let page = Rc::downgrade(self);
            row.connect_activated(move |_| {
                if let Some(page) = page.upgrade() {
                    page.play(index);
                }
            });
            self.list.append(&row);
        }
    }
}

/// Asks for a folder and keeps it among those with series.
pub fn add_folder(
    window: &Option<adw::ApplicationWindow>,
    settings: &Rc<RefCell<Settings>>,
    done: impl Fn() + 'static,
) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(tr("Add a folder with series"));
    let settings = settings.clone();
    dialog.select_folder(window.as_ref(), None::<&gio::Cancellable>, move |result| {
        let folder = result.ok().and_then(|folder| folder.path());
        let Some(folder) = folder.and_then(|folder| Some(folder.to_str()?.to_string())) else {
            return;
        };
        {
            let mut settings = settings.borrow_mut();
            if !settings.series_folders.contains(&folder) {
                settings.series_folders.push(folder);
            }
        }
        settings::save(&settings.borrow());
        done();
    });
}
