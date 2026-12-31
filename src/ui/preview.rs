// Picture shown over the seek bar for the position under the pointer.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::mpv::frames::{Frame, FrameGrabber, Position};
use gtk::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

const WIDTH: i32 = 224;
const HEIGHT: i32 = 126;
/// Gap between the picture and whatever is next to it.
const GAP: f64 = 10.0;
/// How long the pointer rests before the exact frame replaces the keyframe.
const SETTLE: Duration = Duration::from_millis(120);
/// How long an unused file stays open.
const KEEP_OPEN: Duration = Duration::from_secs(10);
/// A picture takes about 110 KB.
const CACHE_LIMIT: usize = 240;

pub struct Preview {
    pub widget: gtk::Box,
    picture: gtk::Picture,
    time: gtk::Label,
    wanted: Arc<Wanted>,
    cache: RefCell<Cache>,
}

/// Positions are kept in half seconds, so nearby pixels share one picture.
#[derive(Clone, PartialEq)]
struct Target {
    path: String,
    half_seconds: i64,
}

impl Target {
    fn new(path: &str, seconds: f64) -> Self {
        Self {
            path: path.into(),
            half_seconds: (seconds * 2.0).round() as i64,
        }
    }

    fn seconds(&self) -> f64 {
        self.half_seconds as f64 / 2.0
    }
}

#[derive(Default)]
struct Cache {
    path: String,
    /// Pictures by position, and whether each is the exact frame.
    pictures: HashMap<i64, (gdk::MemoryTexture, bool)>,
}

struct Decoded {
    target: Target,
    exact: bool,
    frame: Frame,
}

impl Preview {
    pub fn new() -> Rc<Self> {
        let picture = gtk::Picture::new();
        picture.set_content_fit(gtk::ContentFit::Contain);
        picture.set_size_request(WIDTH, HEIGHT);
        let time = gtk::Label::new(None);
        time.add_css_class("scrub-time");
        time.set_ellipsize(gtk::pango::EllipsizeMode::End);
        time.set_halign(gtk::Align::Center);
        time.set_valign(gtk::Align::End);
        let stage = gtk::Overlay::new();
        stage.set_child(Some(&picture));
        stage.add_overlay(&time);
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("scrub-frame");
        widget.set_overflow(gtk::Overflow::Hidden);
        widget.set_halign(gtk::Align::Start);
        widget.set_valign(gtk::Align::End);
        widget.set_can_target(false);
        widget.set_visible(false);
        widget.append(&stage);

        let (sender, mut decoded) = tokio::sync::mpsc::unbounded_channel();
        let wanted = Arc::new(Wanted::default());
        {
            let wanted = wanted.clone();
            std::thread::spawn(move || decode_wanted(&wanted, &sender));
        }
        let this = Rc::new(Self {
            widget,
            picture,
            time,
            wanted,
            cache: RefCell::default(),
        });
        let weak = Rc::downgrade(&this);
        glib::spawn_future_local(async move {
            while let Some(decoded) = decoded.recv().await {
                let Some(this) = weak.upgrade() else { break };
                this.received(decoded);
            }
        });
        this
    }

    /// Shows the picture of `path` at `seconds`, above the point `x` of `seek`,
    /// with the name of its chapter if it has one.
    pub fn show(
        &self,
        seek: &gtk::Scale,
        x: f64,
        path: &str,
        seconds: f64,
        chapter: Option<&str>,
    ) {
        let time = super::window::format_time(seconds);
        self.time.set_text(&match chapter {
            Some(chapter) => format!("{time} · {chapter}"),
            None => time,
        });
        self.place(seek, x);
        if crate::sites::is_address(path) {
            // Each picture would ask the site again. The time is enough.
            self.picture.set_visible(false);
            self.wanted.set(None);
            self.widget.set_visible(true);
            return;
        }
        self.picture.set_visible(true);
        let target = Target::new(path, seconds);
        let mut cache = self.cache.borrow_mut();
        if cache.path != path {
            cache.path = path.into();
            cache.pictures.clear();
            self.picture.set_paintable(gdk::Paintable::NONE);
        }
        let known = cache.pictures.get(&target.half_seconds);
        if let Some((picture, _)) = known {
            self.picture.set_paintable(Some(picture));
        }
        let complete = known.is_some_and(|(_, exact)| *exact);
        self.wanted.set((!complete).then_some(target));
        self.widget.set_visible(true);
    }

    pub fn hide(&self) {
        self.wanted.set(None);
        self.widget.set_visible(false);
    }

    fn place(&self, seek: &gtk::Scale, x: f64) {
        let Some(parent) = self.widget.parent() else {
            return;
        };
        let point = gtk::graphene::Point::new(x as f32, 0.0);
        let Some(point) = seek.compute_point(&parent, &point) else {
            return;
        };
        let start = left_edge(f64::from(point.x()), f64::from(parent.width()));
        self.widget.set_margin_start(start);
        let bottom = f64::from(parent.height()) - f64::from(point.y()) + GAP;
        self.widget.set_margin_bottom(bottom.max(0.0) as i32);
    }

    fn received(&self, decoded: Decoded) {
        let Decoded { target, exact, frame } = decoded;
        let mut cache = self.cache.borrow_mut();
        if cache.path != target.path {
            return;
        }
        let picture = super::thumbs::texture(frame);
        // While the pointer moves, the newest finished picture is shown even if
        // the pointer is already elsewhere. An exact one only fits its position.
        if !exact || self.wanted.is(&target) {
            self.picture.set_paintable(Some(&picture));
        }
        if cache.pictures.len() >= CACHE_LIMIT {
            cache.pictures.clear();
        }
        cache.pictures.insert(target.half_seconds, (picture, exact));
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.wanted.close();
    }
}

/// Left edge of the picture, centered on `x` but inside a parent of `width`.
fn left_edge(x: f64, width: f64) -> i32 {
    let last = (width - f64::from(WIDTH) - GAP).max(GAP);
    (x - f64::from(WIDTH) / 2.0).clamp(GAP, last) as i32
}

/// The one position to decode next. A new one replaces it.
#[derive(Default)]
struct Wanted {
    state: Mutex<WantedState>,
    changed: Condvar,
}

#[derive(Default)]
struct WantedState {
    target: Option<Target>,
    /// Counts the changes, so a decode can tell that it is out of date.
    serial: u64,
    closed: bool,
}

impl Wanted {
    fn lock(&self) -> MutexGuard<'_, WantedState> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn set(&self, target: Option<Target>) {
        let mut state = self.lock();
        if state.target != target {
            state.target = target;
            state.serial += 1;
            self.changed.notify_one();
        }
    }

    fn is(&self, target: &Target) -> bool {
        self.lock().target.as_ref() == Some(target)
    }

    fn close(&self) {
        self.lock().closed = true;
        self.changed.notify_one();
    }

    /// Waits up to `limit` while nothing changed since `serial`.
    fn wait(&self, serial: u64, limit: Duration) -> MutexGuard<'_, WantedState> {
        let (state, _) = self
            .changed
            .wait_timeout_while(self.lock(), limit, |state| {
                state.serial == serial && !state.closed
            })
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state
    }
}

fn decode_wanted(wanted: &Wanted, results: &UnboundedSender<Decoded>) {
    let mut grabber: Option<FrameGrabber> = None;
    let mut seen = 0;
    loop {
        let (target, serial) = {
            let state = wanted.wait(seen, KEEP_OPEN);
            if state.closed {
                return;
            }
            if state.serial == seen && state.target.is_none() {
                grabber = None;
            }
            (state.target.clone().filter(|_| state.serial != seen), state.serial)
        };
        seen = serial;
        let Some(target) = target else {
            continue;
        };
        if grabber.is_none() {
            match FrameGrabber::new() {
                Ok(new) => grabber = Some(new),
                Err(err) => {
                    eprintln!("Vitral: no seek preview: {err}");
                    return;
                }
            }
        }
        let Some(grabber) = grabber.as_mut() else {
            continue;
        };
        for exact in [false, true] {
            if exact && wanted.wait(serial, SETTLE).serial != serial {
                break;
            }
            let position = if exact {
                Position::Exact(target.seconds())
            } else {
                Position::Near(target.seconds())
            };
            // A keyframe is quick, so it is finished even if the pointer moved:
            // that way there is always a new picture while it moves.
            let cancelled = || {
                let state = wanted.lock();
                let other_file = state.target.as_ref().is_none_or(|new| new.path != target.path);
                state.closed || (state.serial != serial && (exact || other_file))
            };
            let Some(frame) = grabber.grab(&target.path, position, WIDTH, &cancelled) else {
                break;
            };
            let decoded = Decoded {
                target: target.clone(),
                exact,
                frame,
            };
            if results.send(decoded).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_stays_inside_the_window() {
        assert_eq!(left_edge(500.0, 1000.0), 388);
        assert_eq!(left_edge(5.0, 1000.0), 10);
        assert_eq!(left_edge(995.0, 1000.0), 766);
        assert_eq!(left_edge(50.0, 100.0), 10);
    }

    /// The pointer sweeps faster than frames decode, then stops.
    #[test]
    fn a_sweep_shows_pictures_on_the_way_and_ends_on_the_exact_frame() {
        let dir = std::env::temp_dir().join(format!("vitral-preview-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = crate::mpv::frames::test_video(&dir);
        let wanted = Arc::new(Wanted::default());
        let (sender, mut results) = tokio::sync::mpsc::unbounded_channel();
        let worker = {
            let wanted = wanted.clone();
            std::thread::spawn(move || decode_wanted(&wanted, &sender))
        };
        for second in 0..16 {
            wanted.set(Some(Target::new(&path, f64::from(second))));
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut on_the_way = 0;
        let last = loop {
            let decoded = results.blocking_recv().unwrap();
            if decoded.exact {
                break decoded;
            }
            on_the_way += 1;
        };
        assert!(on_the_way > 1);
        assert!(last.target == Target::new(&path, 15.0));
        wanted.close();
        worker.join().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}
