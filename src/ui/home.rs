// The page shown while nothing plays: what to continue, what was played lately
// and how to open something else.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::ui::popups::{hint, name};
use crate::history::{self, HistoryEntry};
use crate::i18n::{tr, tr_with};
use crate::media::{MediaItem, MediaKind};
use crate::positions::{self, Entry};
use crate::sites::is_address;
use crate::ui::series_shelf::SeriesShelf;
use crate::ui::thumbs;
use crate::ui::window::{format_time, media_item};
use gtk::prelude::*;
use libadwaita as adw;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

/// Cards per section.
const LIMIT: usize = 8;
pub const CARD_WIDTH: i32 = 216;
pub const CARD_HEIGHT: i32 = 122;
const FEATURE_HEIGHT: i32 = 380;
const FEATURE_PICTURE: i32 = 1280;

pub struct Home {
    pub widget: gtk::Stack,
    feature: Feature,
    watching: Section,
    series: Rc<SeriesShelf>,
    recent: Section,
    open: Box<dyn Fn(&str)>,
    shown: Cell<bool>,
    /// Tells the newest load from those before it.
    load: Cell<u32>,
}

/// The newest file, as large as the window allows.
struct Feature {
    root: gtk::Overlay,
    picture: gtk::Picture,
    eyebrow: gtk::Label,
    title: gtk::Label,
    left: gtk::Label,
    play: gtk::Button,
    remove: gtk::Button,
    path: RefCell<String>,
}

struct Section {
    root: gtk::Box,
    cards: gtk::FlowBox,
}

#[derive(Debug, PartialEq)]
struct Card {
    item: MediaItem,
    /// Where it was left and its length, in seconds.
    left_at: Option<(f64, f64)>,
}

#[derive(Debug, Default, PartialEq)]
struct Shelves {
    watching: Vec<Card>,
    recent: Vec<Card>,
}

impl Home {
    /// `open` plays the file of the card that was clicked.
    pub fn new(series: Rc<SeriesShelf>, open: impl Fn(&str) + 'static) -> Rc<Self> {
        let watching = Section::new(tr("Continue watching"));
        let recent = Section::new(tr("Recent"));

        let feature = Feature::new();

        let sections = gtk::Box::new(gtk::Orientation::Vertical, 28);
        sections.add_css_class("home");
        sections.append(&watching.root);
        sections.append(&series.root);
        sections.append(&recent.root);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&feature.root);
        content.append(&sections);
        let scrolled = gtk::ScrolledWindow::new();
        scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scrolled.set_child(Some(&content));

        let widget = gtk::Stack::new();
        // First the one with the buttons and no cards yet: a lost drive may keep
        // the files waiting, but never the way to open others.
        widget.add_named(&scrolled, Some("shelves"));
        widget.add_named(&welcome(), Some("welcome"));

        let this = Rc::new(Self {
            widget,
            feature,
            watching,
            series,
            recent,
            open: Box::new(open),
            shown: Cell::default(),
            load: Cell::default(),
        });
        {
            // Series of a new folder show up even when nothing was ever played.
            let home = Rc::downgrade(&this);
            this.series.connect_found(move |any| {
                if let Some(home) = home.upgrade().filter(|_| any) {
                    home.widget.set_visible_child_name("shelves");
                }
            });
        }
        {
            let home = Rc::downgrade(&this);
            this.feature.play.connect_clicked(move |_| {
                if let Some(home) = home.upgrade() {
                    let path = home.feature.path.borrow().clone();
                    (home.open)(&path);
                }
            });
        }
        {
            let home = Rc::downgrade(&this);
            this.feature.remove.connect_clicked(move |_| {
                if let Some(home) = home.upgrade() {
                    positions::forget(&home.feature.path.borrow());
                    home.reload();
                }
            });
        }
        this
    }

    /// Call it while the page is on screen: it loads once per visit.
    pub fn enter(self: &Rc<Self>) {
        if !self.shown.replace(true) {
            self.reload();
        }
    }

    pub fn leave(&self) {
        self.shown.set(false);
    }

    /// Loads everything again, if the page is on screen.
    pub fn refresh(self: &Rc<Self>) {
        if self.shown.get() {
            self.reload();
        }
    }

    fn reload(self: &Rc<Self>) {
        let load = self.load.get() + 1;
        self.load.set(load);
        let this = self.clone();
        let positions = positions::all();
        glib::spawn_future_local(async move {
            // Looking for the files may take long on a sleeping or lost drive.
            let shelves = gio::spawn_blocking(move || {
                let history = history::list();
                let played = history.iter().map(|entry| entry.filename.clone()).collect();
                (shelves(positions, history, |path| Path::new(path).exists()), played)
            });
            let (shelves, played) = shelves.await.unwrap_or_default();
            if this.load.get() == load {
                this.series.reload(played);
                this.fill(&shelves);
            }
        });
    }

    fn fill(self: &Rc<Self>, shelves: &Shelves) {
        let (feature, watching, recent) = shelves.split();
        self.watching.fill(self, watching);
        self.recent.fill(self, recent);
        if let Some(card) = feature {
            self.feature.show(card);
        }
        self.feature.root.set_visible(feature.is_some());
        self.widget.set_visible_child_name(if feature.is_none() { "welcome" } else { "shelves" });
    }
}

impl Shelves {
    /// The card shown large and what is left for each section.
    fn split(&self) -> (Option<&Card>, &[Card], &[Card]) {
        if let Some((first, rest)) = self.watching.split_first() {
            (Some(first), rest, &self.recent)
        } else if let Some((first, rest)) = self.recent.split_first() {
            (Some(first), &[], rest)
        } else {
            (None, &[], &[])
        }
    }
}

impl Feature {
    fn new() -> Self {
        let space = gtk::Box::new(gtk::Orientation::Vertical, 0);
        space.set_size_request(-1, FEATURE_HEIGHT);
        let picture = gtk::Picture::new();
        picture.set_content_fit(gtk::ContentFit::Cover);
        let label = |class: &str| {
            let label = gtk::Label::new(None);
            label.add_css_class(class);
            label.set_xalign(0.0);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label
        };
        let eyebrow = label("eyebrow");
        let title = label("feature-title");
        title.set_wrap(true);
        title.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        title.set_lines(2);
        let left = label("dim-label");

        let play = gtk::Button::new();
        play.add_css_class("primary");
        play.set_visible(false);
        let remove = gtk::Button::from_icon_name("window-close-symbolic");
        remove.add_css_class("flat");
        name(&remove, tr("Remove from this list"));
        remove.set_visible(false);
        // The buttons go on in a second line where the window is too narrow.
        let buttons = adw::WrapBox::new();
        buttons.set_child_spacing(8);
        buttons.set_line_spacing(8);
        buttons.set_margin_top(12);
        buttons.append(&play);
        for button in open_buttons() {
            buttons.append(&button);
        }
        buttons.append(&remove);

        let text = gtk::Box::new(gtk::Orientation::Vertical, 6);
        text.add_css_class("feature-text");
        for child in [&eyebrow, &title, &left] {
            text.append(child);
        }
        text.append(&buttons);
        // The words sit at the bottom of a shade that covers the whole picture.
        text.set_valign(gtk::Align::End);
        let shade = gtk::Box::new(gtk::Orientation::Vertical, 0);
        shade.add_css_class("feature-shade");
        text.set_vexpand(true);
        shade.append(&text);

        let root = gtk::Overlay::new();
        root.add_css_class("feature");
        root.set_overflow(gtk::Overflow::Hidden);
        root.set_child(Some(&space));
        root.add_overlay(&picture);
        root.add_overlay(&shade);
        Self {
            root,
            picture,
            eyebrow,
            title,
            left,
            play,
            remove,
            path: RefCell::default(),
        }
    }

    fn show(&self, card: &Card) {
        let started = card.left_at.is_some();
        self.path.replace(card.item.path.clone());
        self.eyebrow.set_text(if started { tr("Continue watching") } else { tr("Recent") });
        self.title.set_text(&card.item.title);
        self.left.set_visible(started);
        if let Some((position, length)) = card.left_at {
            self.left.set_text(&time_left(position, length));
        }
        self.play.set_label(if started { tr("Continue") } else { tr("Play") });
        self.play.set_visible(true);
        self.remove.set_visible(started);
        self.picture.set_paintable(gdk::Paintable::NONE);
        let picture = self.picture.downgrade();
        let at = card.left_at.map(|(position, _)| position);
        thumbs::load_at(&card.item.path, card.item.kind, FEATURE_PICTURE, at, move |texture| {
            if let Some(picture) = picture.upgrade() {
                picture.set_paintable(texture);
            }
        });
    }
}

fn time_left(position: f64, length: f64) -> String {
    tr_with("{} left", format_time((length - position).max(0.0)))
}

impl Section {
    fn new(title: &str) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.set_visible(false);
        let heading = gtk::Label::new(Some(title));
        heading.add_css_class("section-title");
        heading.set_halign(gtk::Align::Start);
        root.append(&heading);
        let cards = gtk::FlowBox::new();
        cards.set_selection_mode(gtk::SelectionMode::None);
        cards.set_homogeneous(true);
        cards.set_min_children_per_line(2);
        cards.set_max_children_per_line(6);
        cards.set_column_spacing(16);
        cards.set_row_spacing(20);
        root.append(&cards);
        Self { root, cards }
    }

    fn fill(&self, home: &Rc<Home>, cards: &[Card]) {
        self.cards.remove_all();
        for card in cards {
            let child = gtk::FlowBoxChild::new();
            // The button inside takes the focus.
            child.set_focusable(false);
            child.set_child(Some(&card_widget(home, card)));
            self.cards.append(&child);
        }
        self.root.set_visible(!cards.is_empty());
    }
}

fn card_widget(home: &Rc<Home>, card: &Card) -> gtk::Overlay {
    let icon = gtk::Image::from_icon_name(match card.item.kind {
        MediaKind::Audio => "audio-x-generic-symbolic",
        MediaKind::Image => "image-x-generic-symbolic",
        _ => "video-x-generic-symbolic",
    });
    icon.set_pixel_size(40);
    icon.add_css_class("empty-icon");
    icon.set_size_request(CARD_WIDTH, CARD_HEIGHT);
    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::Cover);
    // Over the icon, so it covers it and never asks for its own size.
    let frame = gtk::Overlay::new();
    frame.add_css_class("card-frame");
    frame.set_overflow(gtk::Overflow::Hidden);
    frame.set_child(Some(&icon));
    frame.add_overlay(&picture);
    {
        let picture = picture.downgrade();
        let at = card.left_at.map(|(position, _)| position);
        // Twice the size on screen, for dense displays.
        thumbs::load_at(&card.item.path, card.item.kind, CARD_WIDTH * 2, at, move |texture| {
            if let Some(picture) = picture.upgrade() {
                picture.set_paintable(texture);
            }
        });
    }

    let title = gtk::Label::new(Some(&card.item.title));
    title.set_halign(gtk::Align::Start);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_max_width_chars(1);
    title.set_hexpand(true);
    title.set_halign(gtk::Align::Fill);
    title.set_xalign(0.0);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&frame);
    content.append(&title);
    if let Some((position, length)) = card.left_at {
        let progress = gtk::ProgressBar::new();
        progress.set_fraction(watched(position, length));
        progress.set_valign(gtk::Align::End);
        frame.add_overlay(&progress);
        let left = gtk::Label::new(Some(&time_left(position, length)));
        left.add_css_class("caption");
        left.add_css_class("dim-label");
        left.set_halign(gtk::Align::Start);
        content.append(&left);
    }

    let button = gtk::Button::new();
    button.add_css_class("flat");
    button.add_css_class("media-card");
    button.set_child(Some(&content));
    let title = card.item.title.clone();
    hint(&button, move || title.clone());
    {
        let home = Rc::downgrade(home);
        let path = card.item.path.clone();
        button.connect_clicked(move |_| {
            if let Some(home) = home.upgrade() {
                (home.open)(&path);
            }
        });
    }
    let root = gtk::Overlay::new();
    root.add_css_class("card-root");
    root.set_child(Some(&button));
    if card.left_at.is_some() {
        let remove = gtk::Button::from_icon_name("window-close-symbolic");
        remove.add_css_class("card-remove");
        name(&remove, tr("Remove from this list"));
        remove.set_halign(gtk::Align::End);
        remove.set_valign(gtk::Align::Start);
        let home = Rc::downgrade(home);
        let path = card.item.path.clone();
        remove.connect_clicked(move |_| {
            positions::forget(&path);
            if let Some(home) = home.upgrade() {
                home.reload();
            }
        });
        root.add_overlay(&remove);
    }
    root
}

/// The share already seen, from 0 to 1, whatever a damaged file says.
fn watched(position: f64, length: f64) -> f64 {
    if length > 0.0 {
        (position / length).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The newest first. A file to continue is not repeated among the recent ones,
/// and of each folder of images only the last one seen is there.
fn shelves(
    positions: Vec<(String, Entry)>,
    history: Vec<HistoryEntry>,
    exists: impl Fn(&str) -> bool,
) -> Shelves {
    let available = |path: &str| is_address(path) || exists(path);
    let mut positions = positions;
    positions.sort_by_key(|(_, entry)| std::cmp::Reverse(entry.time));
    // An address says nothing by itself, and only the history has the name of its video.
    let names: HashMap<String, String> = history
        .iter()
        .rev()
        .filter(|entry| is_address(&entry.filename))
        .map(|entry| (entry.filename.clone(), entry.title.clone()))
        .collect();
    let named = |path: &str| {
        let mut item = media_item(path);
        if let Some(name) = names.get(path) {
            item.title = name.clone();
        }
        item
    };
    let watching: Vec<Card> = positions
        .into_iter()
        .filter(|(path, _)| available(path))
        .take(LIMIT)
        .map(|(path, entry)| Card {
            item: named(&path),
            left_at: Some((entry.position, entry.duration)),
        })
        .collect();

    let mut seen: HashSet<String> = watching.iter().map(|card| card.item.path.clone()).collect();
    let recent = history
        .into_iter()
        .filter(|entry| seen.insert(entry.filename.clone()))
        .map(|entry| MediaItem {
            title: entry.title,
            ..media_item(&entry.filename)
        })
        .collect::<Vec<_>>();
    let mut folders = HashSet::new();
    let recent = recent
        .into_iter()
        .filter(|item| {
            item.kind != MediaKind::Image
                || folders.insert(Path::new(&item.path).parent().map(Path::to_path_buf))
        })
        .filter(|item| available(&item.path))
        .take(LIMIT)
        .map(|item| Card { item, left_at: None })
        .collect();
    Shelves { watching, recent }
}

fn open_buttons() -> [gtk::Button; 3] {
    let file = gtk::Button::with_label(tr("Open Files"));
    file.set_action_name(Some("win.open-file"));
    let folder = gtk::Button::with_label(tr("Open Folder"));
    folder.set_action_name(Some("win.open-folder"));
    let address = gtk::Button::with_label(tr("Open URL"));
    address.set_action_name(Some("win.open-url"));
    for button in [&file, &folder, &address] {
        button.add_css_class("open-button");
    }
    [file, folder, address]
}

fn welcome() -> gtk::Box {
    let widget = gtk::Box::new(gtk::Orientation::Vertical, 12);
    widget.set_valign(gtk::Align::Center);
    widget.set_halign(gtk::Align::Center);
    widget.add_css_class("empty-state");

    let icon = gtk::Image::from_icon_name(crate::app::APP_ID);
    icon.set_pixel_size(112);
    widget.append(&icon);

    let title = gtk::Label::new(Some(tr("Drop in something to play")));
    title.add_css_class("title-1");
    widget.append(&title);

    let subtitle = gtk::Label::new(Some(tr(
        "Video, audio and images from the same folder become one playlist.",
    )));
    subtitle.add_css_class("dim-label");
    subtitle.set_justify(gtk::Justification::Center);
    subtitle.set_wrap(true);
    widget.append(&subtitle);
    let buttons = adw::WrapBox::new();
    buttons.set_child_spacing(8);
    buttons.set_line_spacing(8);
    buttons.set_align(0.5);
    for button in open_buttons() {
        buttons.append(&button);
    }
    widget.append(&buttons);
    widget
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(path: &str, time: i64) -> (String, Entry) {
        (path.into(), Entry { position: 60.0, duration: 600.0, time })
    }

    fn played(path: &str, time: i64) -> HistoryEntry {
        HistoryEntry { time, filename: path.into(), title: format!("T {path}"), duration: None }
    }

    fn paths(cards: &[Card]) -> Vec<&str> {
        cards.iter().map(|card| card.item.path.as_str()).collect()
    }

    #[test]
    fn the_newest_goes_first_and_nothing_is_repeated() {
        let positions = vec![left("d/a.mkv", 1), left("d/b.mkv", 2), left("d/gone.mkv", 3)];
        let history = vec![
            played("d/b.mkv", 9),
            played("d/c.mp3", 8),
            played("d/c.mp3", 7),
            played("d/gone.mp4", 6),
            played("https://x.test/v", 5),
        ];
        let shelves = shelves(positions, history, |path| !path.contains("gone"));
        assert_eq!(paths(&shelves.watching), ["d/b.mkv", "d/a.mkv"]);
        assert_eq!(shelves.watching[0].left_at, Some((60.0, 600.0)));
        assert_eq!(paths(&shelves.recent), ["d/c.mp3", "https://x.test/v"]);
        assert_eq!(shelves.recent[0].item.title, "T d/c.mp3");
    }

    #[test]
    fn the_file_shown_large_is_not_repeated_below() {
        let history = || vec![played("c.mp3", 8), played("d.mp3", 7)];
        let started = shelves(vec![left("a.mkv", 1), left("b.mkv", 2)], history(), |_| true);
        let (feature, watching, recent) = started.split();
        assert_eq!(feature.map(|card| card.item.path.as_str()), Some("b.mkv"));
        assert_eq!((paths(watching), paths(recent)), (vec!["a.mkv"], vec!["c.mp3", "d.mp3"]));

        let played = shelves(Vec::new(), history(), |_| true);
        let (feature, watching, recent) = played.split();
        assert_eq!(feature.map(|card| card.item.path.as_str()), Some("c.mp3"));
        assert_eq!((watching.len(), paths(recent)), (0, vec!["d.mp3"]));
        assert!(Shelves::default().split().0.is_none());
    }

    #[test]
    fn an_address_to_continue_has_the_name_of_its_video() {
        let address = "https://x.test/watch?v=1";
        let shelves = shelves(vec![left(address, 1)], vec![played(address, 5)], |_| false);
        assert_eq!(shelves.watching[0].item.title, format!("T {address}"));
        assert_eq!(shelves.watching[0].item.kind, MediaKind::Video);
        assert!(shelves.recent.is_empty());
    }

    #[test]
    fn a_folder_of_images_takes_one_card() {
        let history = vec![played("p/1.png", 3), played("p/2.png", 2), played("q/3.png", 1)];
        assert_eq!(paths(&shelves(Vec::new(), history, |_| true).recent), ["p/1.png", "q/3.png"]);
    }

    #[test]
    fn progress_survives_damaged_positions() {
        assert_eq!(watched(150.0, 600.0), 0.25);
        assert_eq!(watched(700.0, 600.0), 1.0);
        assert_eq!(watched(0.0, 0.0), 0.0);
        assert_eq!(watched(5.0, -1.0), 0.0);
    }

    #[test]
    fn each_section_has_a_limit() {
        let positions = (0..20).map(|index| left(&format!("{index}.mkv"), index)).collect();
        let shelves = shelves(positions, Vec::new(), |_| true);
        assert_eq!(shelves.watching.len(), LIMIT);
        assert_eq!(shelves.watching[0].item.path, "19.mkv");
    }
}
