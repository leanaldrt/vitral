// Small pictures of media files: a frame of a video, the cover of an audio file
// or the image itself, decoded by one background thread.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::media::MediaKind;
use crate::mpv::frames::{Frame, FrameGrabber, Position};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

type Listener = Box<dyn Fn(Option<&gdk::MemoryTexture>)>;

/// How long the last file stays open once there is nothing left to decode.
const KEEP_OPEN: Duration = Duration::from_secs(5);
/// Playlist pictures take about 80 KB each.
const CACHE_LIMIT: usize = 400;
/// Video thumbnails skip the first moments, which are often black.
const VIDEO_START: f64 = 3.0;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Job {
    path: String,
    kind: MediaKind,
    size: i32,
    /// Seconds into a video, instead of near its beginning.
    at: Option<u32>,
}

struct Thumbs {
    cache: RefCell<HashMap<Job, Option<gdk::MemoryTexture>>>,
    waiters: RefCell<HashMap<Job, Vec<Listener>>>,
    queue: Arc<Queue>,
}

/// The newest job goes first: it belongs to what is on screen now.
#[derive(Default)]
struct Queue {
    jobs: Mutex<Vec<Job>>,
    added: Condvar,
}

impl Queue {
    fn lock(&self) -> MutexGuard<'_, Vec<Job>> {
        self.jobs.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn next(&self, limit: Duration) -> Option<Job> {
        let (mut jobs, _) = self
            .added
            .wait_timeout_while(self.lock(), limit, |jobs| jobs.is_empty())
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        jobs.pop()
    }
}

thread_local! {
    static THUMBS: Rc<Thumbs> = Thumbs::start();
}

/// Calls `listener` once with the picture of `path`, at most `size` pixels on its
/// longest side: right away when it is known, later otherwise.
pub fn load(
    path: &str,
    kind: MediaKind,
    size: i32,
    listener: impl Fn(Option<&gdk::MemoryTexture>) + 'static,
) {
    load_at(path, kind, size, None, listener);
}

/// Like `load`, with the frame near `at` seconds of a video.
pub fn load_at(
    path: &str,
    kind: MediaKind,
    size: i32,
    at: Option<f64>,
    listener: impl Fn(Option<&gdk::MemoryTexture>) + 'static,
) {
    if path.starts_with("http") {
        listener(None);
        return;
    }
    let job = Job {
        path: path.into(),
        kind,
        size,
        at: at.map(|seconds| seconds as u32),
    };
    THUMBS.with(|thumbs| {
        let known = thumbs.cache.borrow().get(&job).cloned();
        if let Some(texture) = known {
            listener(texture.as_ref());
            return;
        }
        let mut waiters = thumbs.waiters.borrow_mut();
        let listeners = waiters.entry(job.clone()).or_default();
        listeners.push(Box::new(listener));
        if listeners.len() == 1 {
            thumbs.queue.lock().push(job);
            thumbs.queue.added.notify_one();
        }
    });
}

/// Drops the pictures of `path` that are still waiting for their turn, because
/// nothing on screen shows them any more.
pub fn forget(path: &str) {
    THUMBS.with(|thumbs| {
        let mut waiters = thumbs.waiters.borrow_mut();
        thumbs.queue.lock().retain(|job| {
            let keep = job.path != path;
            if !keep {
                waiters.remove(job);
            }
            keep
        });
    });
}

impl Thumbs {
    fn start() -> Rc<Self> {
        let queue = Arc::new(Queue::default());
        let (sender, mut results) = tokio::sync::mpsc::unbounded_channel();
        {
            let queue = queue.clone();
            std::thread::spawn(move || {
                let mut grabber: Option<FrameGrabber> = None;
                loop {
                    let Some(job) = queue.next(KEEP_OPEN) else {
                        grabber = None;
                        continue;
                    };
                    if grabber.is_none() {
                        grabber = FrameGrabber::new()
                            .inspect_err(|err| eprintln!("Vitral: no thumbnails: {err}"))
                            .ok();
                    }
                    let frame = grabber.as_mut().and_then(|grabber| decode(grabber, &job));
                    if sender.send((job, frame)).is_err() {
                        return;
                    }
                }
            });
        }
        let this = Rc::new(Self {
            cache: RefCell::default(),
            waiters: RefCell::default(),
            queue,
        });
        let thumbs = Rc::downgrade(&this);
        glib::spawn_future_local(async move {
            while let Some((job, frame)) = results.recv().await {
                let Some(thumbs) = thumbs.upgrade() else { break };
                thumbs.finish(job, frame.map(texture));
            }
        });
        this
    }

    fn finish(&self, job: Job, texture: Option<gdk::MemoryTexture>) {
        let listeners = self.waiters.borrow_mut().remove(&job).unwrap_or_default();
        {
            let mut cache = self.cache.borrow_mut();
            if cache.len() >= CACHE_LIMIT {
                cache.clear();
            }
            cache.insert(job, texture.clone());
        }
        for listener in listeners {
            listener(texture.as_ref());
        }
    }
}

fn decode(grabber: &mut FrameGrabber, job: &Job) -> Option<Frame> {
    let mut grab = |position| grabber.grab(&job.path, position, job.size, &|| false);
    match job.kind {
        MediaKind::Video => {
            let at = job.at.map_or(VIDEO_START, f64::from);
            grab(Position::Near(at)).or_else(|| grab(Position::Start))
        }
        _ => grab(Position::Start),
    }
}

pub fn texture(frame: Frame) -> gdk::MemoryTexture {
    let stride = frame.stride();
    gdk::MemoryTexture::new(
        frame.width,
        frame.height,
        gdk::MemoryFormat::R8g8b8x8,
        &glib::Bytes::from_owned(frame.pixels),
        stride,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_job_goes_first() {
        let queue = Queue::default();
        let job = |path: &str| Job {
            path: path.into(),
            kind: MediaKind::Image,
            size: 1,
            at: None,
        };
        queue.lock().extend([job("old"), job("new")]);
        assert_eq!(queue.next(Duration::ZERO), Some(job("new")));
        assert_eq!(queue.next(Duration::ZERO), Some(job("old")));
        assert_eq!(queue.next(Duration::ZERO), None);
    }

    #[test]
    fn a_video_shorter_than_the_start_still_has_a_picture() {
        let dir = std::env::temp_dir().join(format!("vitral-thumb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("short.y4m");
        let mut file = b"YUV4MPEG2 W64 H32 F2:1 C444\nFRAME\n".to_vec();
        file.extend([128; 64 * 32 * 3]);
        std::fs::write(&path, file).unwrap();
        let job = Job {
            path: path.to_string_lossy().into_owned(),
            kind: MediaKind::Video,
            size: 32,
            at: None,
        };
        let frame = decode(&mut FrameGrabber::new().unwrap(), &job);
        let _ = std::fs::remove_dir_all(dir);
        assert_eq!(frame.map(|frame| (frame.width, frame.height)), Some((32, 16)));
    }
}
