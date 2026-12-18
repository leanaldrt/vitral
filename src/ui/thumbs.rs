// Playlist thumbnails: first frame of a video, embedded cover art of an
// audio file, or the image itself, decoded off the main loop.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::media::MediaKind;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

type Listener = Rc<dyn Fn(Option<&gdk::Texture>)>;

struct Job {
    path: String,
}

struct Thumbs {
    cache: RefCell<HashMap<String, Option<gdk::Texture>>>,
    waiters: RefCell<HashMap<String, Vec<Listener>>>,
    jobs: mpsc::Sender<Job>,
    results: RefCell<Option<mpsc::Receiver<(String, Option<Vec<u8>>)>>>,
    timer: Cell<bool>,
}

thread_local! {
    static THUMBS: RefCell<Option<Rc<Thumbs>>> = RefCell::new(None);
}

static PLAYING: AtomicBool = AtomicBool::new(false);

/// While a video is playing, thumbnail decoding pauses: one ffmpeg decode
/// per sibling file is exactly the background CPU/disk work that makes
/// playback stutter, especially on high-bitrate files. Music and pictures
/// leave room for it. `current` is the kind of the loaded item, if any.
pub fn set_playing(current: Option<MediaKind>, paused: bool) {
    PLAYING.store(holds_decoding(current, paused), Ordering::Relaxed);
}

fn holds_decoding(current: Option<MediaKind>, paused: bool) -> bool {
    // `Other` may still be a video, so it counts as one.
    !paused && matches!(current, Some(MediaKind::Video | MediaKind::Other))
}

fn instance() -> Rc<Thumbs> {
    THUMBS.with(|slot| {
        if let Some(thumbs) = slot.borrow().as_ref() {
            return thumbs.clone();
        }
        let thumbs = Rc::new(Thumbs::new());
        *slot.borrow_mut() = Some(thumbs.clone());
        thumbs
    })
}

/// Fetch a thumbnail for `path`, calling `listener` once (immediately when it
/// is already cached). Images decode in an idle callback; videos and audio
/// covers go through a single ffmpeg worker so a big folder cannot spawn one
/// process per row.
pub fn load(path: &str, kind: MediaKind, listener: impl Fn(Option<&gdk::Texture>) + 'static) {
    let listener: Listener = Rc::new(listener);
    let thumbs = instance();
    let key = path.to_string();

    if let Some(cached) = thumbs.cache.borrow().get(&key) {
        listener(cached.as_ref());
        return;
    }

    {
        let mut waiters = thumbs.waiters.borrow_mut();
        if let Some(list) = waiters.get_mut(&key) {
            list.push(listener);
            return;
        }
        waiters.insert(key.clone(), vec![listener]);
    }

    if kind == MediaKind::Image {
        let thumbs = thumbs.clone();
        let path = key.clone();
        glib::idle_add_local_once(move || {
            let texture = gdk::Texture::from_filename(&path).ok();
            thumbs.finish(&path, texture);
        });
        return;
    }

    if path.starts_with("http") {
        thumbs.finish(&key, None);
        return;
    }

    if thumbs.jobs.send(Job { path: key.clone() }).is_err() {
        thumbs.finish(&key, None);
        return;
    }
    thumbs.arm();
}

impl Thumbs {
    fn new() -> Self {
        let (jobs, job_rx) = mpsc::channel::<Job>();
        let (done_tx, done_rx) = mpsc::channel::<(String, Option<Vec<u8>>)>();
        std::thread::spawn(move || {
            while let Ok(job) = job_rx.recv() {
                while PLAYING.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(200));
                }
                let bytes = extract(&job.path);
                if done_tx.send((job.path, bytes)).is_err() {
                    break;
                }
            }
        });
        Self {
            cache: RefCell::new(HashMap::new()),
            waiters: RefCell::new(HashMap::new()),
            jobs,
            results: RefCell::new(Some(done_rx)),
            timer: Cell::new(false),
        }
    }

    fn arm(self: &Rc<Self>) {
        if self.timer.replace(true) {
            return;
        }
        let this = self.clone();
        glib::timeout_add_local(Duration::from_millis(40), move || {
            let received = this
                .results
                .borrow()
                .as_ref()
                .map(mpsc::Receiver::try_recv)
                .unwrap_or(Err(mpsc::TryRecvError::Disconnected));
            match received {
                Ok((path, bytes)) => {
                    let texture = bytes.and_then(|bytes| {
                        gdk::Texture::from_bytes(&glib::Bytes::from_owned(bytes)).ok()
                    });
                    this.finish(&path, texture);
                    if this.waiters.borrow().is_empty() {
                        this.timer.set(false);
                        glib::ControlFlow::Break
                    } else {
                        glib::ControlFlow::Continue
                    }
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    this.timer.set(false);
                    glib::ControlFlow::Break
                }
            }
        });
    }

    fn finish(&self, path: &str, texture: Option<gdk::Texture>) {
        let mut cache = self.cache.borrow_mut();
        if cache.len() > 300 && !cache.contains_key(path) {
            cache.clear();
        }
        cache.insert(path.to_string(), texture.clone());
        drop(cache);

        if let Some(list) = self.waiters.borrow_mut().remove(path) {
            for listener in list {
                listener(texture.as_ref());
            }
        }
    }
}

const THUMB_WIDTH: u32 = 128;

fn extract(path: &str) -> Option<Vec<u8>> {
    let scale = format!("scale={THUMB_WIDTH}:-2");
    let attempts: [&[&str]; 2] = [&["-ss", "1.5"], &[]];
    for seek in attempts {
        let mut command = crate::platform::command(crate::platform::helper_program("ffmpeg"));
        command.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
        command.args(seek);
        command.args(["-i", path, "-frames:v", "1", "-vf", &scale]);
        command.args(["-f", "image2pipe", "-vcodec", "png", "pipe:1"]);
        let output = command.output().ok()?;
        if output.status.success() && !output.stdout.is_empty() {
            return Some(output.stdout);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_playing_video_holds_thumbnail_decoding() {
        assert!(holds_decoding(Some(MediaKind::Video), false));
        assert!(holds_decoding(Some(MediaKind::Other), false));
        assert!(!holds_decoding(Some(MediaKind::Video), true));
        assert!(!holds_decoding(Some(MediaKind::Audio), false));
        assert!(!holds_decoding(Some(MediaKind::Image), false));
        assert!(!holds_decoding(None, false));
    }
}
