// Playlist panel over the right side of the window. Its rows are recycled, so a
// folder with thousands of files opens as fast as a small one.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::ui::popups::{hint, name};
use crate::i18n::{tr, tr_with};
use crate::media::{MediaItem, MediaKind, PlaylistState, TypeFilter};
use crate::mpv::Player;
use crate::ui::thumbs;
use gtk::gdk;
use gtk::prelude::*;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

const THUMB_WIDTH: i32 = 80;
const THUMB_HEIGHT: i32 = 45;
/// How long building rows may hold up the window at a time.
const BUILD_LIMIT: Duration = Duration::from_millis(6);
/// Rows built above and below the visible ones.
const NEAR_ROWS: f64 = 3.0;
/// How far the pointer goes before a row follows it.
const DRAG: f64 = 6.0;
const ROW_HEIGHT: i32 = THUMB_HEIGHT + 12;

pub struct PlaylistPanel {
    pub widget: gtk::Revealer,
    list: gtk::ListView,
    scrolled: gtk::ScrolledWindow,
    pages: gtk::Stack,
    count: gtk::Label,
    /// One object per row with the item's index in the playlist.
    store: gio::ListStore,
    rows: RefCell<HashMap<gtk::ListItem, Rc<Row>>>,
    state: Rc<RefCell<PlaylistState>>,
    player: Rc<Player>,
    /// Search text in lower case.
    query: RefCell<String>,
    shown: Cell<Option<(u64, TypeFilter)>>,
    playing: Cell<Option<usize>>,
    /// Whether `complete_rows` is about to run.
    completing: Cell<bool>,
    held: RefCell<Option<Held>>,
}

/// The row on its way to another place.
struct Held {
    index: usize,
    item: MediaItem,
    /// Its place among the rows, which the filter and the search can change.
    position: u32,
    /// Where the pointer is.
    y: f64,
    timer: glib::SourceId,
}

/// GTK keeps about 200 rows around the visible ones, and building all of them
/// at once takes most of a second. A row gets its contents when it comes near.
struct Row {
    root: gtk::Box,
    contents: OnceCell<Contents>,
    /// What the row shows now, while it has something to show.
    item: RefCell<Option<MediaItem>>,
    playing: Cell<bool>,
}

struct Contents {
    pages: gtk::Stack,
    icon: gtk::Image,
    picture: gtk::Picture,
    title: gtk::Label,
    detail: gtk::Label,
}

impl PlaylistPanel {
    /// `types` chooses which kinds of files the list shows.
    pub fn new(
        player: Rc<Player>,
        state: Rc<RefCell<PlaylistState>>,
        types: &gtk::ToggleButton,
    ) -> Rc<Self> {
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::NoSelection::new(Some(store.clone()));
        let list = gtk::ListView::new(Some(selection), None::<gtk::SignalListItemFactory>);
        list.set_single_click_activate(true);
        list.add_css_class("playlist");

        let title = gtk::Label::new(Some(tr("Playlist")));
        title.add_css_class("heading");
        let count = gtk::Label::new(None);
        count.add_css_class("dim-label");
        count.add_css_class("numeric");
        count.set_hexpand(true);
        count.set_halign(gtk::Align::Start);
        let clear = gtk::Button::from_icon_name("edit-clear-all-symbolic");
        clear.add_css_class("flat");
        name(&clear, tr("Clear the playlist"));
        let close = gtk::Button::from_icon_name("window-close-symbolic");
        close.add_css_class("flat");
        name(&close, tr("Close (Esc)"));
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        for child in [title.upcast_ref::<gtk::Widget>(), count.upcast_ref()] {
            header.append(child);
        }
        header.append(types);
        let shuffle = gtk::ToggleButton::new();
        shuffle.set_icon_name("media-playlist-shuffle-symbolic");
        shuffle.add_css_class("flat");
        shuffle.set_action_name(Some("win.shuffle"));
        name(&shuffle, tr("Shuffle"));
        header.append(&shuffle);
        let save = gtk::Button::from_icon_name("document-save-symbolic");
        save.add_css_class("flat");
        save.set_action_name(Some("win.save-playlist"));
        name(&save, tr("Save the playlist (Ctrl+S)"));
        header.append(&save);
        header.append(&clear);
        header.append(&close);

        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some(tr("Search")));
        let scrolled = gtk::ScrolledWindow::new();
        scrolled.set_vexpand(true);
        scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scrolled.set_child(Some(&list));
        let nothing = gtk::Label::new(Some(tr("Nothing to show")));
        nothing.add_css_class("dim-label");
        let pages = gtk::Stack::new();
        pages.add_named(&nothing, Some("nothing"));
        pages.add_named(&scrolled, Some("list"));

        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        content.add_css_class("side-panel");
        content.set_size_request(340, -1);
        content.append(&header);
        content.append(&search);
        content.append(&pages);

        let widget = gtk::Revealer::new();
        widget.set_transition_type(gtk::RevealerTransitionType::SlideLeft);
        widget.set_transition_duration(140);
        widget.set_halign(gtk::Align::End);
        widget.set_child(Some(&content));

        let this = Rc::new(Self {
            widget,
            list,
            scrolled,
            pages,
            count,
            store,
            rows: RefCell::default(),
            state,
            player,
            query: RefCell::default(),
            shown: Cell::default(),
            playing: Cell::default(),
            completing: Cell::default(),
            held: RefCell::default(),
        });
        this.connect_rows();
        this.connect_keys();
        this.connect_drag();
        let panel = Rc::downgrade(&this);
        let complete = move || {
            if let Some(panel) = panel.upgrade() {
                panel.complete_rows_soon();
            }
        };
        let scroll = this.scrolled.vadjustment();
        scroll.connect_changed({
            let complete = complete.clone();
            move |_| complete()
        });
        scroll.connect_value_changed(move |_| complete());

        let panel = Rc::downgrade(&this);
        search.connect_search_changed(move |search| {
            if let Some(panel) = panel.upgrade() {
                panel.search(&search.text());
            }
        });
        let panel = Rc::downgrade(&this);
        let hide = move || {
            if let Some(panel) = panel.upgrade() {
                panel.set_open(false);
            }
        };
        search.connect_stop_search({
            let hide = hide.clone();
            move |_| hide()
        });
        close.connect_clicked(move |_| hide());
        let panel = Rc::downgrade(&this);
        clear.connect_clicked(move |_| {
            if let Some(panel) = panel.upgrade() {
                let _ = panel.player.command(&["stop"]);
                let mut state = panel.state.borrow_mut();
                state.replace_items(None, Vec::new(), None);
                drop(state);
                panel.set_open(false);
            }
        });
        this
    }

    pub fn is_open(&self) -> bool {
        self.widget.reveals_child()
    }

    pub fn set_open(self: &Rc<Self>, open: bool) {
        if open {
            self.sync();
            if let Some(position) = self.position_of(self.state.borrow().current) {
                self.list.scroll_to(position, gtk::ListScrollFlags::NONE, None);
            }
        }
        self.widget.set_reveal_child(open);
        self.widget.set_can_target(open);
    }

    /// Shows what the playlist holds now. It costs nothing when that is already
    /// on screen, so it can be called all the time.
    pub fn sync(&self) {
        let (contents, current) = {
            let state = self.state.borrow();
            ((state.revision, state.filter), state.current)
        };
        if self.shown.replace(Some(contents)) != Some(contents) {
            self.fill();
        }
        if self.playing.replace(current) != current {
            for (row_item, row) in self.rows.borrow().iter() {
                row.mark_playing(index_in(row_item) == current && current.is_some());
            }
        }
    }

    fn search(&self, text: &str) {
        self.query.replace(text.trim().to_lowercase());
        self.fill();
    }

    fn fill(&self) {
        let indices = matching(&self.state.borrow(), &self.query.borrow());
        let objects: Vec<glib::BoxedAnyObject> = indices
            .into_iter()
            .map(|index| glib::BoxedAnyObject::new(Cell::new(index)))
            .collect();
        self.playing.set(self.state.borrow().current);
        self.store.splice(0, self.store.n_items(), &objects);
        self.update_count();
    }

    fn update_count(&self) {
        let count = self.store.n_items();
        self.count.set_text(&count.to_string());
        self.pages.set_visible_child_name(if count == 0 { "nothing" } else { "list" });
    }

    fn position_of(&self, index: Option<usize>) -> Option<u32> {
        let index = index?;
        (0..self.store.n_items()).find(|position| self.index_at(*position) == Some(index))
    }

    fn index_at(&self, position: u32) -> Option<usize> {
        index_of(&self.store.item(position)?)
    }

    fn play(&self, index: usize) {
        {
            let mut state = self.state.borrow_mut();
            state.current = Some(index);
            state.eof_handled = false;
        }
        let _ = self.player.command(&["playlist-play-index", &index.to_string()]);
        let _ = self.player.set_flag("pause", false);
        self.sync();
    }

    /// Removes one item and leaves the rest of the list where it is.
    fn remove(&self, index: usize) {
        let Some(position) = self.position_of(Some(index)) else {
            return;
        };
        remove_item(&self.player, &self.state, index);
        self.store.remove(position);
        for position in 0..self.store.n_items() {
            let Some(object) = self.store.item(position).and_downcast::<glib::BoxedAnyObject>()
            else {
                continue;
            };
            let place = object.borrow::<Cell<usize>>();
            if place.get() > index {
                place.set(place.get() - 1);
            }
        }
        let state = self.state.borrow();
        self.shown.set(Some((state.revision, state.filter)));
        drop(state);
        self.playing.set(None);
        self.sync();
        self.update_count();
    }

    /// Puts an item just before or after another one of the list.
    fn move_next_to(&self, from: usize, target: usize, after: bool) {
        // Taking the item away moves back those that come after it.
        let to = (target + usize::from(after)).saturating_sub(usize::from(from < target + usize::from(after)));
        if from == to {
            return;
        }
        self.state.borrow_mut().move_item(from, to);
        // libmpv counts the place before the item leaves its own.
        let place = to + usize::from(from < to);
        let _ = self.player.command(&["playlist-move", &from.to_string(), &place.to_string()]);
        let scroll = self.scrolled.vadjustment();
        let value = scroll.value();
        self.sync();
        scroll.set_value(value);
    }

    /// Alt with the arrows moves the row that has the focus.
    fn connect_keys(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let panel = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let down = match key {
                gdk::Key::Down => true,
                gdk::Key::Up => false,
                _ => return glib::Propagation::Proceed,
            };
            let Some(panel) = panel.upgrade().filter(|_| modifiers.contains(gdk::ModifierType::ALT_MASK))
            else {
                return glib::Propagation::Proceed;
            };
            let position = panel.rows.borrow().iter().find_map(|(row_item, row)| {
                let focused = row.root.parent()?.has_focus();
                focused.then(|| row_item.position())
            });
            if let Some(position) = position {
                let other = if down { position.checked_add(1) } else { position.checked_sub(1) };
                let target = other.and_then(|other| Some((other, panel.index_at(other)?)));
                if let (Some(from), Some((other, target))) = (panel.index_at(position), target) {
                    panel.move_next_to(from, target, down);
                    panel.list.scroll_to(other, gtk::ListScrollFlags::FOCUS, None);
                }
            }
            glib::Propagation::Stop
        });
        self.list.add_controller(keys);
    }

    /// A row can be taken to another place of the list. The list follows the
    /// pointer by itself: the drag and drop of Windows is made for taking things to
    /// other apps, and loses or breaks on what only this one understands.
    fn connect_drag(self: &Rc<Self>) {
        let drag = gtk::GestureDrag::new();
        let panel = Rc::downgrade(self);
        drag.connect_drag_update(move |drag, x, y| {
            let (Some(panel), Some((_, start))) = (panel.upgrade(), drag.start_point()) else {
                return;
            };
            if panel.held.borrow().is_none() {
                if x.hypot(y) < DRAG {
                    return;
                }
                // A finger scrolls the list.
                let finger = drag.device().is_some_and(|it| it.source() == gdk::InputSource::Touchscreen);
                if finger || !panel.hold(start) {
                    drag.set_state(gtk::EventSequenceState::Denied);
                    return;
                }
                drag.set_state(gtk::EventSequenceState::Claimed);
            }
            if let Some(held) = panel.held.borrow_mut().as_mut() {
                held.y = start + y;
            }
            panel.mark_drop();
        });
        let panel = Rc::downgrade(self);
        drag.connect_drag_end(move |_, _, _| {
            if let Some(panel) = panel.upgrade() {
                panel.let_go(true);
            }
        });
        let panel = Rc::downgrade(self);
        drag.connect_cancel(move |_, _| {
            if let Some(panel) = panel.upgrade() {
                panel.let_go(false);
            }
        });
        self.scrolled.add_controller(drag);
    }

    /// The place in the list at `y`, with the part of the row as decimals. All rows
    /// are equally high.
    fn place_at(&self, y: f64) -> Option<f64> {
        let (scroll, count) = (self.scrolled.vadjustment(), f64::from(self.store.n_items()));
        let place = (scroll.value() + y) / scroll.upper().max(1.0) * count;
        // A short list leaves room below its last row.
        let place = if scroll.upper() <= scroll.page_size() {
            (scroll.value() + y) / f64::from(self.list.first_child()?.height().max(1))
        } else {
            place
        };
        (count > 0.0).then_some(place)
    }

    fn hold(self: &Rc<Self>, y: f64) -> bool {
        let Some(position) = self.place_at(y).filter(|place| *place >= 0.0).map(|place| place as u32)
        else {
            return false;
        };
        let Some(index) = self.index_at(position) else { return false };
        let Some(item) = self.state.borrow().items.get(index).cloned() else { return false };
        // Near the top or the bottom, the rest of the list comes along.
        let panel = Rc::downgrade(self);
        let timer = glib::timeout_add_local(Duration::from_millis(16), move || {
            if let Some(panel) = panel.upgrade() {
                let y = panel.held.borrow().as_ref().map_or(0.0, |held| held.y);
                let pace = drag_pace(y, f64::from(panel.scrolled.height()));
                if pace != 0.0 {
                    let scroll = panel.scrolled.vadjustment();
                    scroll.set_value(scroll.value() + pace);
                    panel.mark_drop();
                }
            }
            glib::ControlFlow::Continue
        });
        self.held.replace(Some(Held { index, item, position, y, timer }));
        true
    }

    /// The row next to which the held one would land, and whether after it.
    fn drop_place(&self) -> Option<(u32, bool)> {
        let y = self.held.borrow().as_ref()?.y;
        Some(drop_beside(self.place_at(y)?, self.store.n_items()))
    }

    fn mark_drop(&self) {
        let place = self.drop_place();
        let held = self.held.borrow().as_ref().map(|held| held.position);
        for (row_item, row) in self.rows.borrow().iter() {
            let position = row_item.position();
            for (class, on) in [
                ("dragged", held == Some(position)),
                ("drop-before", place == Some((position, false))),
                ("drop-after", place == Some((position, true))),
            ] {
                if on {
                    row.root.add_css_class(class);
                } else {
                    row.root.remove_css_class(class);
                }
            }
        }
    }

    fn let_go(&self, here: bool) {
        let place = self.drop_place();
        let Some(held) = self.held.take() else { return };
        held.timer.remove();
        self.mark_drop();
        // The list may have changed meanwhile.
        let same = self.state.borrow().items.get(held.index) == Some(&held.item);
        if let (true, Some((position, after))) = (here && same, place) {
            if let Some(target) = self.index_at(position) {
                self.move_next_to(held.index, target, after);
            }
        }
    }

    /// Runs once the rows are in place, after the next drawing.
    fn complete_rows_soon(self: &Rc<Self>) {
        if self.completing.replace(true) {
            return;
        }
        let panel = Rc::downgrade(self);
        // Not when idle: a slow computer that plays a video never is.
        glib::timeout_add_local_once(Duration::from_millis(1), move || {
            if let Some(panel) = panel.upgrade() {
                panel.completing.set(false);
                panel.complete_rows();
            }
        });
    }

    /// Fills in the rows on screen and those just outside it.
    fn complete_rows(self: &Rc<Self>) {
        let scroll = self.scrolled.vadjustment();
        let count = self.store.n_items();
        if scroll.page_size() <= 0.0 || count == 0 {
            // Not on screen yet; `changed` runs this again.
            return;
        }
        // All rows are equally high. Asking the widgets where they are does not
        // work: those far away were never placed.
        let row_height = scroll.upper() / f64::from(count);
        let first = scroll.value() / row_height - NEAR_ROWS;
        let last = (scroll.value() + scroll.page_size()) / row_height + NEAR_ROWS;
        let near: Vec<_> = self
            .rows
            .borrow()
            .iter()
            .filter(|(row_item, row)| {
                row.item.borrow().is_some()
                    && (first..last).contains(&f64::from(row_item.position()))
            })
            .map(|(row_item, row)| (row_item.clone(), row.clone()))
            .collect();
        let started = Instant::now();
        for (row_item, row) in near {
            if row.contents.get().is_none() {
                // The video is drawn by this same thread, so let it go on.
                if started.elapsed() > BUILD_LIMIT {
                    self.complete_rows_soon();
                    return;
                }
                let remove = row.build();
                let (panel, row_item) = (Rc::downgrade(self), row_item.downgrade());
                remove.connect_clicked(move |_| {
                    let (Some(panel), Some(row_item)) = (panel.upgrade(), row_item.upgrade())
                    else {
                        return;
                    };
                    if let Some(index) = index_in(&row_item) {
                        panel.remove(index);
                    }
                });
                row.show();
            }
        }
    }

    fn connect_rows(self: &Rc<Self>) {
        let factory = gtk::SignalListItemFactory::new();
        let panel = Rc::downgrade(self);
        factory.connect_setup(move |_, object| {
            let (Some(panel), Some(row_item)) =
                (panel.upgrade(), object.downcast_ref::<gtk::ListItem>())
            else {
                return;
            };
            let row = Rc::new(Row::new());
            row_item.set_child(Some(&row.root));
            panel.rows.borrow_mut().insert(row_item.clone(), row);
        });
        let panel = Rc::downgrade(self);
        factory.connect_bind(move |_, object| {
            let (Some(panel), Some(row_item)) =
                (panel.upgrade(), object.downcast_ref::<gtk::ListItem>())
            else {
                return;
            };
            let Some(index) = index_in(row_item) else {
                return;
            };
            let state = panel.state.borrow();
            let row = panel.rows.borrow().get(row_item).cloned();
            if let (Some(row), Some(item)) = (row, state.items.get(index)) {
                row.item.replace(Some(item.clone()));
                row.mark_playing(state.current == Some(index));
                row.show();
                panel.complete_rows_soon();
            }
        });
        let panel = Rc::downgrade(self);
        factory.connect_unbind(move |_, object| {
            let (Some(panel), Some(row_item)) =
                (panel.upgrade(), object.downcast_ref::<gtk::ListItem>())
            else {
                return;
            };
            let row = panel.rows.borrow().get(row_item).cloned();
            let Some(item) = row.and_then(|row| row.item.take()) else {
                return;
            };
            // While the list moves, another row can already show the same file.
            let elsewhere = panel.rows.borrow().values().any(|row| {
                row.item.borrow().as_ref().is_some_and(|other| other.path == item.path)
            });
            if !elsewhere {
                thumbs::forget(&item.path);
            }
        });
        let panel = Rc::downgrade(self);
        factory.connect_teardown(move |_, object| {
            if let (Some(panel), Some(row_item)) =
                (panel.upgrade(), object.downcast_ref::<gtk::ListItem>())
            {
                panel.rows.borrow_mut().remove(row_item);
            }
        });
        self.list.set_factory(Some(&factory));

        let panel = Rc::downgrade(self);
        self.list.connect_activate(move |_, position| {
            if let Some(panel) = panel.upgrade() {
                if let Some(index) = panel.index_at(position) {
                    panel.play(index);
                }
            }
        });
    }
}

/// The row beside which something let go at `place` lands, and whether after it.
fn drop_beside(place: f64, count: u32) -> (u32, bool) {
    if place >= f64::from(count) {
        return (count.saturating_sub(1), true);
    }
    let place = place.max(0.0);
    (place as u32, place.fract() > 0.5)
}

/// How fast the list moves for a row held at `y`, in pixels each time.
fn drag_pace(y: f64, height: f64) -> f64 {
    const EDGE: f64 = 48.0;
    if y < EDGE {
        (y - EDGE) / 4.0
    } else if y > height - EDGE {
        (y - height + EDGE) / 4.0
    } else {
        0.0
    }
}

/// Playlist indices that pass the type filter and contain `query`.
fn matching(state: &PlaylistState, query: &str) -> Vec<usize> {
    let mut indices = state.visible();
    if !query.is_empty() {
        indices.retain(|index| state.items[*index].title.to_lowercase().contains(query));
    }
    indices
}

fn index_of(object: &glib::Object) -> Option<usize> {
    let object = object.downcast_ref::<glib::BoxedAnyObject>()?;
    let index = object.borrow::<Cell<usize>>().get();
    Some(index)
}

fn index_in(row_item: &gtk::ListItem) -> Option<usize> {
    index_of(&row_item.item()?)
}

fn remove_item(player: &Player, state: &Rc<RefCell<PlaylistState>>, index: usize) {
    let removed_current = state.borrow_mut().remove(index);
    let _ = player.command(&["playlist-remove", &index.to_string()]);
    if removed_current {
        if let Some(current) = state.borrow().current {
            let _ = player.command(&["playlist-play-index", &current.to_string()]);
        }
    }
}

impl Row {
    fn new() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        root.add_css_class("playlist-row");
        root.set_size_request(-1, ROW_HEIGHT);
        Self {
            root,
            contents: OnceCell::new(),
            item: RefCell::default(),
            playing: Cell::default(),
        }
    }

    /// Adds the widgets of the row and returns its remove button.
    fn build(&self) -> gtk::Button {
        let icon = gtk::Image::new();
        icon.set_pixel_size(20);
        icon.add_css_class("dim-label");
        let picture = gtk::Picture::new();
        picture.set_content_fit(gtk::ContentFit::Cover);
        let pages = gtk::Stack::new();
        pages.add_named(&icon, Some("icon"));
        pages.add_named(&picture, Some("picture"));
        pages.set_size_request(THUMB_WIDTH, THUMB_HEIGHT);
        pages.set_valign(gtk::Align::Center);
        pages.set_overflow(gtk::Overflow::Hidden);
        pages.add_css_class("playlist-thumb");

        let title = gtk::Label::new(None);
        title.set_halign(gtk::Align::Start);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        {
            let title = title.downgrade();
            hint(&self.root, move || title.upgrade().map_or_else(String::new, |it| it.text().into()));
        }
        let detail = gtk::Label::new(None);
        detail.set_halign(gtk::Align::Start);
        detail.add_css_class("caption");
        detail.add_css_class("dim-label");
        let labels = gtk::Box::new(gtk::Orientation::Vertical, 2);
        labels.set_hexpand(true);
        labels.set_valign(gtk::Align::Center);
        labels.append(&title);
        labels.append(&detail);

        let remove = gtk::Button::from_icon_name("user-trash-symbolic");
        name(&remove, tr("Remove from the playlist"));
        remove.set_valign(gtk::Align::Center);
        remove.add_css_class("flat");
        remove.add_css_class("row-action");

        self.root.append(&pages);
        self.root.append(&labels);
        self.root.append(&remove);
        let _ = self.contents.set(Contents {
            pages,
            icon,
            picture,
            title,
            detail,
        });
        remove
    }

    /// Puts the current item into the widgets of the row, if it has them.
    fn show(self: &Rc<Self>) {
        let (Some(contents), Some(item)) = (self.contents.get(), self.item.borrow().clone())
        else {
            return;
        };
        contents.title.set_text(&item.title);
        contents.icon.set_icon_name(Some(kind_icon(item.kind)));
        contents.pages.set_visible_child_name("icon");
        self.show_detail();
        let row = Rc::downgrade(self);
        let path = item.path.clone();
        // Twice the size on screen, which keeps it sharp on dense displays.
        thumbs::load(&item.path, item.kind, THUMB_WIDTH * 2, move |texture| {
            let (Some(row), Some(texture)) = (row.upgrade(), texture) else {
                return;
            };
            // The row may show another file by now.
            let current = row.item.borrow().as_ref().is_some_and(|item| item.path == path);
            if let (true, Some(contents)) = (current, row.contents.get()) {
                contents.picture.set_paintable(Some(texture));
                contents.pages.set_visible_child_name("picture");
            }
        });
    }

    fn mark_playing(&self, playing: bool) {
        self.playing.set(playing);
        if playing {
            self.root.add_css_class("playing");
        } else {
            self.root.remove_css_class("playing");
        }
        self.show_detail();
    }

    fn show_detail(&self) {
        let Some(contents) = self.contents.get() else {
            return;
        };
        let kind = self.item.borrow().as_ref().map_or("", |item| kind_label(item.kind));
        if self.playing.get() {
            contents.detail.set_text(&tr_with("Now playing · {}", kind));
        } else {
            contents.detail.set_text(kind);
        }
    }
}

fn kind_icon(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Video => "video-x-generic-symbolic",
        MediaKind::Audio => "audio-x-generic-symbolic",
        MediaKind::Image => "image-x-generic-symbolic",
        MediaKind::Other => "text-x-generic-symbolic",
    }
}

fn kind_label(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Video => tr("Video"),
        MediaKind::Audio => tr("Audio"),
        MediaKind::Image => tr("Image"),
        MediaKind::Other => tr("Other"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_lands_beside_the_one_under_the_pointer() {
        assert_eq!(drop_beside(-0.4, 3), (0, false));
        assert_eq!(drop_beside(1.2, 3), (1, false));
        assert_eq!(drop_beside(1.8, 3), (1, true));
        assert_eq!(drop_beside(7.0, 3), (2, true));
    }

    #[test]
    fn removing_the_playing_item_starts_the_next_one() {
        let dir = std::env::temp_dir().join(format!("vitral-playlist-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let items: Vec<MediaItem> = ["a", "b", "c"]
            .map(|title| {
                // One pixel, so every item loads without any other file.
                let path = dir.join(format!("{title}.ppm"));
                std::fs::write(&path, b"P6 1 1 255\n\x00\x00\x00").unwrap();
                MediaItem {
                    path: path.to_string_lossy().into_owned(),
                    kind: MediaKind::Image,
                    title: title.into(),
                }
            })
            .to_vec();
        let player = Player::new_probe().unwrap();
        for item in &items {
            player.load_file(&item.path, "append-play").unwrap();
        }
        let wait_for = |title: &str| {
            let name = format!("{title}.ppm");
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
            while player.get_string("filename").as_deref() != Some(name.as_str())
                || player.get_f64("video-params/w").is_none()
            {
                assert!(std::time::Instant::now() < deadline, "{name} never played");
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        };
        let state = Rc::new(RefCell::new(PlaylistState {
            items,
            current: Some(1),
            ..Default::default()
        }));
        player.command(&["playlist-play-index", "1"]).unwrap();
        wait_for("b");

        remove_item(&player, &state, 1);
        wait_for("c");
        assert_eq!(state.borrow().current, Some(1));

        // Nothing follows the last item, so playback goes back to the previous.
        remove_item(&player, &state, 1);
        wait_for("a");
        assert_eq!(state.borrow().current, Some(0));
        drop(player);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[gtk::test]
    fn the_panel_follows_the_playlist() {
        let items = |count: usize| -> Vec<MediaItem> {
            (0..count)
                .map(|index| MediaItem {
                    path: format!("http://invalid.test/{index}"),
                    kind: MediaKind::Video,
                    title: format!("{} {index}", if index % 2 == 0 { "Even" } else { "Odd" }),
                })
                .collect()
        };
        let state = Rc::new(RefCell::new(PlaylistState::default()));
        let panel = PlaylistPanel::new(
            Rc::new(Player::new_probe().unwrap()),
            state.clone(),
            &gtk::ToggleButton::new(),
        );
        let indices = || -> Vec<usize> {
            (0..panel.store.n_items()).filter_map(|position| panel.index_at(position)).collect()
        };
        state.borrow_mut().replace_items(None, items(5), Some(3));
        panel.set_open(true);
        assert_eq!(indices(), [0, 1, 2, 3, 4]);

        panel.search("EVEN");
        assert_eq!(indices(), [0, 2, 4]);
        panel.remove(2);
        let titles: Vec<String> =
            state.borrow().items.iter().map(|item| item.title.clone()).collect();
        assert_eq!(titles, ["Even 0", "Odd 1", "Odd 3", "Even 4"]);
        assert_eq!(state.borrow().current, Some(2), "still playing the same item");
        assert_eq!(indices(), [0, 3], "the search still applies");

        // Another folder with as many files must not leave the old rows.
        state.borrow_mut().replace_items(None, items(4), Some(0));
        panel.sync();
        assert_eq!(indices(), [0, 2]);

        panel.search("");
        for item in &state.borrow().items {
            panel.player.load_file(&item.path, "append").unwrap();
        }
        // libmpv must end with the same order after each move.
        let in_step = || {
            for (index, item) in state.borrow().items.iter().enumerate() {
                let property = format!("playlist/{index}/filename");
                assert_eq!(panel.player.get_string(&property).as_deref(), Some(item.path.as_str()));
            }
        };
        for (from, target, after) in [(0, 3, true), (3, 0, false), (1, 2, true), (2, 0, true)] {
            panel.move_next_to(from, target, after);
            in_step();
        }
        panel.move_next_to(0, 2, false);
        panel.move_next_to(3, 0, false);
        in_step();
        let titles: Vec<String> =
            state.borrow().items.iter().map(|item| item.title.clone()).collect();
        assert_eq!(titles, ["Odd 3", "Odd 1", "Even 0", "Even 2"]);
        assert_eq!(state.borrow().current, Some(2), "still playing the same item");
        assert_eq!(indices(), [0, 1, 2, 3]);

        state.borrow_mut().replace_items(None, items(20_000), Some(19_999));
        let started = std::time::Instant::now();
        panel.sync();
        let elapsed = started.elapsed();
        assert_eq!(panel.store.n_items(), 20_000);
        assert!(elapsed.as_millis() < 500, "took {elapsed:?}");
    }
}
