// Safe-ish wrapper around the libmpv client API.
// SPDX-License-Identifier: GPL-3.0-or-later

pub mod frames;
pub mod source;
pub mod sys;
pub mod timeline;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr;
use std::sync::{mpsc, Arc};

pub struct Player {
    handle: *mut sys::MpvHandle,
    /// Last known values, once `watch` was called.
    watched: RefCell<Option<Watched>>,
    /// What events told since the last `poll`.
    changes: RefCell<Changes>,
    /// What `serve` registered; libmpv uses it until the handle is destroyed.
    openers: RefCell<Vec<Box<source::Opener>>>,
    /// Gives the second at which a file has to start.
    start_of: RefCell<Option<StartOf>>,
    /// The file that has to start at a chosen second, whatever `start_of` says.
    open_at: RefCell<Option<(String, f64)>>,
    /// Whether an address is a video list with the name of something else.
    hides_list: Cell<fn(&str) -> bool>,
}

type StartOf = Box<dyn Fn(&str) -> Option<f64>>;

struct Watched {
    values: HashMap<&'static str, Value>,
    check: fn(&str) -> Option<String>,
    /// Checks run on their own threads, so a slow disk cannot hold the interface.
    checked: (mpsc::Sender<Checked>, mpsc::Receiver<Checked>),
    on_event: Arc<dyn Fn() + Send + Sync>,
    _wakeup: Box<UpdateData>,
}

/// Sites where libmpv asks yt-dlp at once, instead of trying to play the page first. Lua
/// patterns; the first four are its own.
const SITES: &str = r"^%w+%.youtube%.com/|^youtube%.com/|^youtu%.be/|^[%w%.]*twitch%.tv/|^[%w%.]*vimeo%.com/|^[%w%.]*soundcloud%.com/|^[%w%.]*dailymotion%.com/|^[%w%.]*tiktok%.com/|^[%w%.]*instagram%.com/|^[%w%.]*facebook%.com/|^[%w%.]*reddit%.com/|^[%w%.]*twitter%.com/|^x%.com/";

/// Where libmpv leaves what yt-dlp said, until the file ends.
pub const SITE_ANSWER: &str = "user-data/mpv/ytdl/json-subprocess-result";

/// A file that libmpv is waiting to open.
struct Checked {
    hook: u64,
    path: String,
    /// What to open instead.
    address: Option<String>,
    /// Open it as a video list (HLS), whatever its name says.
    is_list: bool,
}

/// How to open a list that hides its name. Its pieces hide theirs too, so names cannot
/// tell them from the files of this PC: without `file` among the protocols it reaches none.
const HIDDEN_LIST: [(&CStr, &CStr); 2] = [
    (c"file-local-options/demuxer-lavf-format", c"hls"),
    (
        c"file-local-options/demuxer-lavf-o",
        c"extension_picky=0,allowed_extensions=ALL,allowed_segment_extensions=ALL,protocol_whitelist=[http,https,tls,tcp,crypto,data]",
    ),
];

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Number(f64),
    Flag(bool),
    Text(String),
}

/// The properties the window reads. libmpv may answer a direct read only after
/// the window drew its next frame, which the thread that reads cannot do.
const WATCHED: &[(&str, c_int)] = &[
    ("time-pos", sys::MPV_FORMAT_DOUBLE),
    ("duration", sys::MPV_FORMAT_DOUBLE),
    ("volume", sys::MPV_FORMAT_DOUBLE),
    ("sub-delay", sys::MPV_FORMAT_DOUBLE),
    ("video-zoom", sys::MPV_FORMAT_DOUBLE),
    ("video-pan-x", sys::MPV_FORMAT_DOUBLE),
    ("video-pan-y", sys::MPV_FORMAT_DOUBLE),
    ("video-params/w", sys::MPV_FORMAT_DOUBLE),
    ("video-params/h", sys::MPV_FORMAT_DOUBLE),
    ("playlist-pos", sys::MPV_FORMAT_DOUBLE),
    ("speed", sys::MPV_FORMAT_DOUBLE),
    ("pause", sys::MPV_FORMAT_FLAG),
    ("eof-reached", sys::MPV_FORMAT_FLAG),
    ("demuxer-via-network", sys::MPV_FORMAT_FLAG),
    ("cache-pause", sys::MPV_FORMAT_FLAG),
    ("path", sys::MPV_FORMAT_STRING),
    ("media-title", sys::MPV_FORMAT_STRING),
    ("metadata", sys::MPV_FORMAT_STRING),
    ("track-list", sys::MPV_FORMAT_STRING),
    ("chapter-list", sys::MPV_FORMAT_STRING),
    ("sub-text", sys::MPV_FORMAT_STRING),
    ("secondary-sub-text", sys::MPV_FORMAT_STRING),
    ("sub-start", sys::MPV_FORMAT_DOUBLE),
    ("sub-end", sys::MPV_FORMAT_DOUBLE),
    ("video-params/gamma", sys::MPV_FORMAT_STRING),
    ("current-vo", sys::MPV_FORMAT_STRING),
    ("vid", sys::MPV_FORMAT_STRING),
    ("sid", sys::MPV_FORMAT_STRING),
    (SITE_ANSWER, sys::MPV_FORMAT_STRING),
];

/// For addresses. The one that libmpv prefers takes 0.3 seconds more to start, and both
/// give the same picture.
const QUICK_HWDEC: &CStr = c"dxva2-copy,auto-safe";

/// What happened since the last call to `Player::poll`.
#[derive(Default)]
pub struct Changes {
    /// A watched property other than the position has a new value.
    pub properties: bool,
    /// Why a file could not be played.
    pub failure: Option<String>,
    /// What yt-dlp said about that file, as JSON.
    pub site_answer: Option<String>,
    /// A file that opened at a later position, and that position.
    pub resumed: Option<(String, f64)>,
}

// The player is only used from the GTK main thread.
unsafe impl Send for Player {}
unsafe impl Sync for Player {}

impl Player {
    #[allow(dead_code)]
    pub fn new() -> Result<Self, String> {
        Self::new_with(false, "")
    }

    /// `yt_dlp` is the program that opens sites such as YouTube (see sites.rs). Without
    /// it libmpv looks for one in PATH.
    pub fn new_with(_gpu_next: bool, yt_dlp: &str) -> Result<Self, String> {
        // The embedded render API uses the OpenGL backend; the preference is
        // kept for a future "opengl-next" render path.
        let screenshots = crate::platform::pictures_dir().to_string_lossy().into_owned();
        // With its length, the path may have commas.
        let sites = format!("ytdl_hook-ytdl_path=%{}%{yt_dlp},ytdl_hook-include={SITES}", yt_dlp.len());
        // For finding out what takes long: libmpv writes there what it does, with times.
        let log = std::env::var("VITRAL_LOG").unwrap_or_default();
        Self::with_options(&[
            ("log-file", log.as_str()),
            ("script-opts", sites.as_str()),
            ("vo", "libmpv"),
            ("osc", "no"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("load-scripts", "no"),
            ("config", "no"),
            ("terminal", "no"),
            ("keep-open", "always"),
            ("idle", "yes"),
            ("hwdec", "auto-safe"),
            // A deeper cache keeps high-bitrate files from re-reading the
            // disk mid-scene; seekable cache avoids re-demuxing on scrub.
            ("cache", "yes"),
            ("demuxer-seekable-cache", "yes"),
            // Local files only: `adapt_buffering` turns this on for streams.
            ("cache-pause", "no"),
            ("video-sync", "display-resample"),
            // Frames are drawn on the GTK thread. With the default offset
            // libmpv hands them over early and then sleeps inside the render
            // call until their time comes, which freezes the whole interface.
            ("video-timing-offset", "0"),
            ("demuxer-max-bytes", "512M"),
            ("ytdl", "yes"),
            ("audio-display", "embedded-first"),
            ("image-display-duration", "inf"),
            ("sub-auto", "fuzzy"),
            ("sid", "no"),
            ("audio-file-auto", "fuzzy"),
            ("osd-level", "0"),
            ("volume-max", "150"),
            ("cursor-autohide", "no"),
            ("screenshot-directory", screenshots.as_str()),
            ("screenshot-template", "vitral_%n"),
        ])
    }

    /// Headless instance that decodes the audio track into a 16 kHz mono WAV.
    pub fn new_extractor(wav_path: &str) -> Result<Self, String> {
        Self::with_options(&[
            ("vo", "null"),
            ("ao", "pcm"),
            ("ao-pcm-file", wav_path),
            ("ao-pcm-waveheader", "yes"),
            ("audio-samplerate", "16000"),
            ("audio-channels", "mono"),
            ("vid", "no"),
            ("untimed", "yes"),
            ("config", "no"),
            ("terminal", "no"),
            ("keep-open", "always"),
            ("idle", "yes"),
            ("pause", "no"),
        ])
    }

    /// Headless instance that writes `length` seconds of the sound of a file to a small
    /// WAV, from `start`, which counts from the end when it is negative.
    pub fn new_listener(wav_path: &str, start: &str, length: f64) -> Result<Self, String> {
        Self::with_options(&[
            ("vo", "null"),
            ("ao", "pcm"),
            ("ao-pcm-file", wav_path),
            ("ao-pcm-waveheader", "yes"),
            ("audio-samplerate", "8000"),
            ("audio-channels", "mono"),
            ("audio-format", "s16"),
            ("start", start),
            ("length", &length.to_string()),
            ("hr-seek", "yes"),
            ("vid", "no"),
            ("sid", "no"),
            ("untimed", "yes"),
            ("config", "no"),
            ("terminal", "no"),
            ("keep-open", "always"),
            ("idle", "yes"),
            ("pause", "no"),
        ])
    }

    /// Instance that writes what it plays to a file, as told by the `options`.
    pub fn new_encoder(options: &[(&str, &str)]) -> Result<Self, String> {
        Self::with_options(options)
    }

    /// Headless instance that goes through a file as fast as it can to list the lines
    /// of its subtitle `track`. Without one it waits, paused, for a subtitle file. Only a
    /// video without sound needs the `picture`, which takes longer to go through.
    pub fn new_subtitle_reader(track: Option<i64>, picture: bool) -> Result<Self, String> {
        let sid = track.map_or("no".into(), |track| track.to_string());
        Self::with_options(&[
            ("vo", "null"),
            ("ao", "null"),
            ("ao-null-untimed", "yes"),
            ("vid", if picture { "auto" } else { "no" }),
            ("vd-lavc-skipframe", "nonkey"),
            ("sub-auto", "no"),
            ("sid", &sid),
            ("untimed", "yes"),
            ("config", "no"),
            ("terminal", "no"),
            ("keep-open", "always"),
            ("idle", "yes"),
            ("pause", if track.is_some() { "no" } else { "yes" }),
        ])
    }

    /// Headless instance used by diagnostics: opens the file without playing.
    pub fn new_probe() -> Result<Self, String> {
        Self::with_options(&[
            ("vo", "null"),
            ("ao", "null"),
            ("config", "no"),
            ("terminal", "no"),
            ("keep-open", "always"),
            ("idle", "yes"),
            ("pause", "yes"),
            ("image-display-duration", "1"),
        ])
    }

    fn with_options(options: &[(&str, &str)]) -> Result<Self, String> {
        // Startup code pins LC_NUMERIC, but GUI initialization can reset it first.
        crate::platform::pin_numeric_locale();
        unsafe {
            let handle = sys::mpv_create();
            if handle.is_null() {
                return Err("mpv_create failed".into());
            }
            let player = Player {
                handle,
                watched: RefCell::new(None),
                changes: RefCell::default(),
                openers: RefCell::default(),
                start_of: RefCell::default(),
                hides_list: Cell::new(|_| false),
                open_at: RefCell::default(),
            };

            for (name, value) in options {
                player.set_option(name, value)?;
            }

            let err = sys::mpv_initialize(handle);
            if err < 0 {
                // Dropping `player` destroys the handle.
                return Err(player.error_string(err));
            }
            player.serve(timeline::PROTOCOL, Box::new(timeline::open))?;
            Ok(player)
        }
    }

    pub fn error_string(&self, code: c_int) -> String {
        unsafe {
            let ptr = sys::mpv_error_string(code);
            if ptr.is_null() {
                return format!("mpv error {code}");
            }
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    }

    pub fn set_option(&self, name: &str, value: &str) -> Result<(), String> {
        let name = CString::new(name).map_err(|e| e.to_string())?;
        let value = CString::new(value).map_err(|e| e.to_string())?;
        let err = unsafe { sys::mpv_set_option_string(self.handle, name.as_ptr(), value.as_ptr()) };
        if err < 0 {
            Err(self.error_string(err))
        } else {
            Ok(())
        }
    }

    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        let cstrings = args
            .iter()
            .map(|a| CString::new(*a))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let mut ptrs = cstrings
            .iter()
            .map(|s| s.as_ptr())
            .collect::<Vec<*const c_char>>();
        ptrs.push(ptr::null());
        if self.watched.borrow().is_some() {
            self.expect_after(args);
            loop {
                let err = unsafe { sys::mpv_command_async(self.handle, 0, ptrs.as_ptr()) };
                if err != sys::MPV_ERROR_EVENT_QUEUE_FULL {
                    return self.check(err);
                }
                // Only so many replies can be pending: make room for one more.
                // A direct call instead would overtake the commands in line.
                self.take_events();
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        let err = unsafe { sys::mpv_command(self.handle, ptrs.as_ptr()) };
        if err < 0 {
            Err(self.error_string(err))
        } else {
            Ok(())
        }
    }

    fn check(&self, err: c_int) -> Result<(), String> {
        if err < 0 {
            Err(self.error_string(err))
        } else {
            Ok(())
        }
    }

    /// Starts following the properties in `WATCHED`. From here on reads return
    /// their last known value, and commands and writes do not wait for libmpv.
    /// `on_event` runs on any thread when `poll` has something to pick up.
    pub fn watch(&self, on_event: impl Fn() + Send + Sync + 'static) -> Result<(), String> {
        self.watch_with(on_event, timeline::corrected)
    }

    /// `check` gives the address to open instead of a path, if there is one.
    fn watch_with(
        &self,
        on_event: impl Fn() + Send + Sync + 'static,
        check: fn(&str) -> Option<String>,
    ) -> Result<(), String> {
        let on_event: Arc<dyn Fn() + Send + Sync> = Arc::new(on_event);
        let notify = on_event.clone();
        let wakeup = Box::new(UpdateData {
            on_update: Box::new(move || notify()),
        });
        for (name, format) in WATCHED {
            let name = CString::new(*name).map_err(|e| e.to_string())?;
            self.check(unsafe {
                sys::mpv_observe_property(self.handle, 0, name.as_ptr(), *format)
            })?;
        }
        // SAFETY: the box lives as long as the handle: `Drop` destroys the
        // handle before the fields go.
        unsafe {
            sys::mpv_set_wakeup_callback(
                self.handle,
                Some(update_cb),
                &*wakeup as *const UpdateData as *mut c_void,
            );
        }
        // `take_events` answers this one before each file of the playlist opens.
        self.check(unsafe { sys::mpv_hook_add(self.handle, 0, c"on_load".as_ptr(), 0) })?;
        // libmpv forgets what yt-dlp said (at priority 0) as soon as a file ends. This one
        // makes it wait until `take_events` has read it.
        self.check(unsafe {
            sys::mpv_hook_add(self.handle, 0, c"on_after_end_file".as_ptr(), -50)
        })?;
        *self.watched.borrow_mut() = Some(Watched {
            values: HashMap::new(),
            check,
            checked: mpsc::channel(),
            on_event,
            _wakeup: wakeup,
        });
        Ok(())
    }

    /// Takes in the pending events, which is how watched values are updated.
    pub fn poll(&self) -> Changes {
        self.take_events();
        self.changes.take()
    }

    fn take_events(&self) {
        self.open_checked();
        let mut changes = self.changes.borrow_mut();
        loop {
            // SAFETY: the event and its data stay valid until the next
            // mpv_wait_event call on this handle, which this loop makes.
            unsafe {
                let event = &*sys::mpv_wait_event(self.handle, 0.0);
                match event.event_id {
                    sys::MPV_EVENT_NONE => return,
                    sys::MPV_EVENT_COMMAND_REPLY | sys::MPV_EVENT_SET_PROPERTY_REPLY
                        if event.error < 0 =>
                    {
                        eprintln!("Vitral: libmpv: {}", self.error_string(event.error));
                    }
                    sys::MPV_EVENT_END_FILE if !event.data.is_null() => {
                        let end = &*(event.data as *const sys::MpvEventEndFile);
                        if end.reason == sys::MPV_END_FILE_REASON_ERROR {
                            changes.failure = Some(self.error_string(end.error));
                            // The news of what yt-dlp said may still be on its way.
                            changes.site_answer = self.read_string(SITE_ANSWER);
                        }
                    }
                    sys::MPV_EVENT_HOOK if !event.data.is_null() => {
                        let hook = &*(event.data as *const sys::MpvEventHook);
                        if CStr::from_ptr(hook.name) == c"on_after_end_file" {
                            sys::mpv_hook_continue(self.handle, hook.id);
                        } else {
                            self.check_timeline(hook.id, &mut changes);
                        }
                    }
                    sys::MPV_EVENT_PROPERTY_CHANGE if !event.data.is_null() => {
                        let property = &*(event.data as *const sys::MpvEventProperty);
                        let name = CStr::from_ptr(property.name).to_string_lossy();
                        changes.properties |= name != "time-pos";
                        self.remember(&name, read_value(property));
                    }
                    _ => {}
                }
            }
        }
    }

    /// Looks for a wrong clock in the file that is about to open. libmpv waits
    /// until `open_checked` lets it go on.
    fn check_timeline(&self, hook: u64, changes: &mut Changes) {
        // SAFETY: libmpv returns a string that has to go back to `mpv_free`.
        let path = unsafe {
            let text = sys::mpv_get_property_string(self.handle, c"path".as_ptr());
            if text.is_null() {
                sys::mpv_hook_continue(self.handle, hook);
                return;
            }
            let path = CStr::from_ptr(text).to_string_lossy().into_owned();
            sys::mpv_free(text.cast());
            path
        };
        if path.contains("://") && self.read_string("hwdec").as_deref() == Some("auto-safe") {
            // SAFETY: as in `start_at`.
            unsafe {
                sys::mpv_set_property_string(
                    self.handle,
                    c"file-local-options/hwdec".as_ptr(),
                    QUICK_HWDEC.as_ptr(),
                )
            };
        }
        // It always has to hear about the file, even if its answer is not used.
        let left_at = self.start_of.borrow().as_ref().and_then(|start_of| start_of(&path));
        let asked = self.open_at.take().filter(|(wanted, _)| *wanted == path);
        if let Some((_, position)) = asked {
            self.start_at(position);
        } else if let Some(position) = left_at.filter(|position| self.start_at(*position)) {
            changes.resumed = Some((path.clone(), position));
        }
        let watched = self.watched.borrow();
        let hides_list = self.hides_list.get();
        let checks = timeline::can_correct(&path) || path.contains("://");
        let work = watched.as_ref().filter(|_| checks).map(|watched| {
            let (check, done) = (watched.check, watched.checked.0.clone());
            let (path, notify) = (path, watched.on_event.clone());
            move || {
                // libmpv waits for an answer, so a panic is one too.
                let address = std::panic::catch_unwind(|| check(&path)).unwrap_or(None);
                let is_list = std::panic::catch_unwind(|| hides_list(&path)).unwrap_or(false);
                // It fails only when the player is gone.
                let _ = done.send(Checked { hook, path, address, is_list });
                notify();
            }
        });
        let started = work.is_some_and(|work| std::thread::Builder::new().spawn(work).is_ok());
        if !started {
            // SAFETY: `hook` belongs to this handle and has no answer yet.
            unsafe { sys::mpv_hook_continue(self.handle, hook) };
        }
    }

    /// Asks `start_of` before each file of a watched player opens, so the
    /// picture never shows the beginning first.
    pub fn resume_with(&self, start_of: impl Fn(&str) -> Option<f64> + 'static) {
        self.start_of.replace(Some(Box::new(start_of)));
    }

    /// Makes the next file, if it is `path`, start there instead of where it was left.
    pub fn open_at(&self, path: &str, position: f64) {
        self.open_at.replace(Some((path.into(), position)));
    }

    /// Sets where the file that is about to open starts.
    fn start_at(&self, position: f64) -> bool {
        let Ok(value) = CString::new(format!("{position:.3}")) else {
            return false;
        };
        // SAFETY: plain call on a live handle; libmpv copies both strings. It
        // answers right away, because it is waiting for the hook.
        let err = unsafe {
            sys::mpv_set_property_string(
                self.handle,
                c"file-local-options/start".as_ptr(),
                value.as_ptr(),
            )
        };
        err >= 0
    }

    /// Lets libmpv open the files whose check has ended. Those with a wrong
    /// clock play in sync, while `path` keeps naming the file itself.
    fn open_checked(&self) {
        let watched = self.watched.borrow();
        let Some(watched) = watched.as_ref() else {
            return;
        };
        for Checked { hook, path, address, is_list } in watched.checked.1.try_iter() {
            // SAFETY: `hook` belongs to this handle and has no answer yet.
            unsafe {
                if let Some(address) = address.and_then(|address| CString::new(address).ok()) {
                    eprintln!("Vitral: the audio and video times of {path} do not match; correcting them");
                    sys::mpv_set_property_string(
                        self.handle,
                        c"stream-open-filename".as_ptr(),
                        address.as_ptr(),
                    );
                }
                for (name, value) in HIDDEN_LIST.iter().filter(|_| is_list) {
                    sys::mpv_set_property_string(self.handle, name.as_ptr(), value.as_ptr());
                }
                sys::mpv_hook_continue(self.handle, hook);
            }
        }
    }

    /// Sets how to tell a video list that has the name of something else. It runs on
    /// another thread, and libmpv waits for it.
    pub fn find_lists_with(&self, hides_list: fn(&str) -> bool) {
        self.hides_list.set(hides_list);
    }

    fn remember(&self, name: &str, value: Option<Value>) {
        let mut watched = self.watched.borrow_mut();
        let Some(watched) = watched.as_mut() else {
            return;
        };
        let Some((name, _)) = WATCHED.iter().find(|(watched, _)| *watched == name) else {
            return;
        };
        match value {
            Some(value) => watched.values.insert(name, value),
            None => watched.values.remove(name),
        };
    }

    /// The outer option is `None` when the property has to be read directly.
    fn watched(&self, name: &str) -> Option<Option<Value>> {
        let watched = self.watched.borrow();
        let known = watched.as_ref()?;
        WATCHED.iter().find(|(watched, _)| *watched == name)?;
        Some(known.values.get(name).cloned())
    }

    /// Updates the values that a command is about to change, so a read before
    /// libmpv got to it does not see the end of the previous file.
    fn expect_after(&self, args: &[&str]) {
        let stale: &[&str] = match args.first() {
            Some(&"seek") => &["eof-reached"],
            Some(&("playlist-play-index" | "stop")) => &["eof-reached", "time-pos", "duration"],
            _ => &[],
        };
        for name in stale {
            self.remember(name, None);
        }
    }

    pub fn set_property_string(&self, name: &str, value: &str) -> Result<(), String> {
        if self.watched.borrow().is_some() {
            if let Some((_, format)) = WATCHED.iter().find(|(watched, _)| *watched == name) {
                let value = match *format {
                    sys::MPV_FORMAT_DOUBLE => value.parse().ok().map(Value::Number),
                    sys::MPV_FORMAT_FLAG => Some(Value::Flag(value == "yes")),
                    _ => Some(Value::Text(value.into())),
                };
                self.remember(name, value);
            }
            let name = CString::new(name).map_err(|e| e.to_string())?;
            let value = CString::new(value).map_err(|e| e.to_string())?;
            let mut data = value.as_ptr();
            let err = unsafe {
                sys::mpv_set_property_async(
                    self.handle,
                    0,
                    name.as_ptr(),
                    sys::MPV_FORMAT_STRING,
                    (&raw mut data).cast(),
                )
            };
            return self.check(err);
        }
        let name = CString::new(name).map_err(|e| e.to_string())?;
        let value = CString::new(value).map_err(|e| e.to_string())?;
        let err = unsafe {
            sys::mpv_set_property_string(self.handle, name.as_ptr(), value.as_ptr())
        };
        if err < 0 {
            Err(self.error_string(err))
        } else {
            Ok(())
        }
    }

    pub fn get_string(&self, name: &str) -> Option<String> {
        if let Some(value) = self.watched(name) {
            return match value? {
                Value::Text(text) => Some(text),
                Value::Number(number) => Some(number.to_string()),
                Value::Flag(flag) => Some(if flag { "yes" } else { "no" }.into()),
            };
        }
        self.read_string(name)
    }

    fn read_string(&self, name: &str) -> Option<String> {
        let name = CString::new(name).ok()?;
        unsafe {
            let ptr = sys::mpv_get_property_string(self.handle, name.as_ptr());
            if ptr.is_null() {
                return None;
            }
            let value = CStr::from_ptr(ptr).to_string_lossy().into_owned();
            sys::mpv_free(ptr as *mut c_void);
            Some(value)
        }
    }

    pub fn get_f64(&self, name: &str) -> Option<f64> {
        if let Some(value) = self.watched(name) {
            return match value? {
                Value::Number(number) => Some(number),
                _ => None,
            };
        }
        let name = CString::new(name).ok()?;
        let mut value: f64 = 0.0;
        let err = unsafe {
            sys::mpv_get_property(
                self.handle,
                name.as_ptr(),
                sys::MPV_FORMAT_DOUBLE,
                &mut value as *mut f64 as *mut c_void,
            )
        };
        (err >= 0).then_some(value)
    }

    pub fn get_flag(&self, name: &str) -> Option<bool> {
        if let Some(value) = self.watched(name) {
            return match value? {
                Value::Flag(flag) => Some(flag),
                _ => None,
            };
        }
        let name = CString::new(name).ok()?;
        let mut value: c_int = 0;
        let err = unsafe {
            sys::mpv_get_property(
                self.handle,
                name.as_ptr(),
                sys::MPV_FORMAT_FLAG,
                &mut value as *mut c_int as *mut c_void,
            )
        };
        (err >= 0).then_some(value != 0)
    }

    pub fn set_flag(&self, name: &str, value: bool) -> Result<(), String> {
        self.set_property_string(name, if value { "yes" } else { "no" })
    }

    /// The scaling settings to go back to after `adapt_scaling` replaced them.
    /// This waits for libmpv, so call it before anything plays.
    pub fn quality_scaling(&self) -> Vec<(&'static str, String)> {
        FAST_SCALING
            .iter()
            .filter_map(|(name, _)| Some((*name, self.get_string(name)?)))
            .collect()
    }

    /// Trades scaling quality for speed on pictures above 2560x1440, where the
    /// default scalers cost an integrated GPU half of the frames at 60 fps.
    /// `fast` tells which settings are active; `quality` holds the best ones.
    pub fn adapt_scaling(
        &self,
        is_video: bool,
        quality: &[(&'static str, String)],
        fast: &mut bool,
    ) {
        let width = self.get_f64("video-params/w").unwrap_or(0.0);
        let height = self.get_f64("video-params/h").unwrap_or(0.0);
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let wanted = needs_fast_scaling(is_video, width, height);
        if wanted == *fast {
            return;
        }
        *fast = wanted;
        for (name, best) in quality {
            let quick = FAST_SCALING.iter().find(|(fast, _)| fast == name);
            let value = quick.filter(|_| wanted).map_or(best.as_str(), |(_, value)| value);
            let _ = self.set_property_string(name, value);
        }
    }

    /// Lets a network stream pause to rebuffer when its cache runs dry. Local
    /// files keep playing through a short stall instead.
    pub fn adapt_buffering(&self) {
        let Some(network) = self.get_flag("demuxer-via-network") else {
            return;
        };
        if self.get_flag("cache-pause") != Some(network) {
            let _ = self.set_flag("cache-pause", network);
        }
    }

    pub fn load_file(&self, path: &str, mode: &str) -> Result<(), String> {
        // A watched player corrects each file as it opens.
        let corrected = if self.watched.borrow().is_none() {
            timeline::corrected(path)
        } else {
            None
        };
        self.command(&["loadfile", corrected.as_deref().unwrap_or(path), mode])
    }

    /// Drains the pending events and reports how the file ended, if it did:
    /// `Err` when libmpv could not play it. With `keep-open=always` a normal
    /// end shows up in the `eof-reached` property instead.
    pub fn file_ended(&self) -> Option<Result<(), String>> {
        let mut ended = None;
        loop {
            // SAFETY: the event and its data stay valid until the next
            // mpv_wait_event call on this handle, which this loop makes.
            unsafe {
                let event = &*sys::mpv_wait_event(self.handle, 0.0);
                match event.event_id {
                    sys::MPV_EVENT_NONE => return ended,
                    sys::MPV_EVENT_END_FILE if !event.data.is_null() => {
                        let end = &*(event.data as *const sys::MpvEventEndFile);
                        ended = Some(if end.reason == sys::MPV_END_FILE_REASON_ERROR {
                            Err(self.error_string(end.error))
                        } else {
                            Ok(())
                        });
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn handle(&self) -> *mut sys::MpvHandle {
        self.handle
    }
}

/// SAFETY: `property` must come from a property change event that is current.
unsafe fn read_value(property: &sys::MpvEventProperty) -> Option<Value> {
    if property.data.is_null() {
        return None;
    }
    match property.format {
        sys::MPV_FORMAT_DOUBLE => Some(Value::Number(*(property.data as *const f64))),
        sys::MPV_FORMAT_FLAG => Some(Value::Flag(*(property.data as *const c_int) != 0)),
        sys::MPV_FORMAT_STRING => {
            let text = *(property.data as *const *const c_char);
            Some(Value::Text(CStr::from_ptr(text).to_string_lossy().into_owned()))
        }
        _ => None,
    }
}

/// The options of mpv's built-in "fast" profile that affect scaling. The profile also
/// turns off dithering and the peak detection of HDR, which take 0.2 and 0.5 ms of a 4K
/// frame on an integrated GPU: without them, shadows show bands and films look dark.
const FAST_SCALING: &[(&str, &str)] = &[
    ("scale", "bilinear"),
    ("dscale", "bilinear"),
    ("correct-downscaling", "no"),
    ("linear-downscaling", "no"),
    ("sigmoid-upscaling", "no"),
];

/// Still images are drawn once, so they always get the quality scalers.
fn needs_fast_scaling(is_video: bool, width: f64, height: f64) -> bool {
    is_video && width * height > 2560.0 * 1440.0
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            if !self.handle.is_null() {
                sys::mpv_terminate_destroy(self.handle);
            }
        }
    }
}

/// Called from a libmpv thread when there is a new frame to draw. It must not
/// call libmpv.
type OnUpdate = Box<dyn Fn() + Send + Sync>;

struct UpdateData {
    on_update: OnUpdate,
}

unsafe extern "C" fn update_cb(data: *mut c_void) {
    if data.is_null() {
        return;
    }
    let data = &*(data as *const UpdateData);
    (data.on_update)();
}

pub struct RenderContext {
    ctx: *mut sys::MpvRenderContext,
    _update: Box<UpdateData>,
}

unsafe impl Send for RenderContext {}

impl RenderContext {
    pub fn new(
        player: &Player,
        on_update: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        unsafe {
            let mut init = sys::MpvOpenglInitParams {
                get_proc_address: Some(get_proc_address),
                get_proc_address_ctx: ptr::null_mut(),
            };
            let api = b"opengl\0".as_ptr() as *mut c_void;
            let mut params = [
                sys::MpvRenderParam {
                    type_: sys::MPV_RENDER_PARAM_API_TYPE,
                    data: api,
                },
                sys::MpvRenderParam {
                    type_: sys::MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                    data: &mut init as *mut _ as *mut c_void,
                },
                sys::MpvRenderParam {
                    type_: sys::MPV_RENDER_PARAM_INVALID,
                    data: ptr::null_mut(),
                },
            ];
            let mut ctx: *mut sys::MpvRenderContext = ptr::null_mut();
            let err =
                sys::mpv_render_context_create(&mut ctx, player.handle(), params.as_mut_ptr());
            if err < 0 {
                return Err(player.error_string(err));
            }

            let update = Box::new(UpdateData {
                on_update: Box::new(on_update),
            });
            sys::mpv_render_context_set_update_callback(
                ctx,
                Some(update_cb),
                &*update as *const UpdateData as *mut c_void,
            );
            Ok(RenderContext {
                ctx,
                _update: update,
            })
        }
    }

    pub fn render(&self, fbo: i32, width: i32, height: i32) -> Result<(), String> {
        unsafe {
            let mut fbo = sys::MpvOpenglFbo {
                fbo,
                w: width.max(1),
                h: height.max(1),
                internal_format: 0,
            };
            let mut flip: c_int = 1;
            let mut params = [
                sys::MpvRenderParam {
                    type_: sys::MPV_RENDER_PARAM_OPENGL_FBO,
                    data: &mut fbo as *mut _ as *mut c_void,
                },
                sys::MpvRenderParam {
                    type_: sys::MPV_RENDER_PARAM_FLIP_Y,
                    data: &mut flip as *mut c_int as *mut c_void,
                },
                sys::MpvRenderParam {
                    type_: sys::MPV_RENDER_PARAM_INVALID,
                    data: ptr::null_mut(),
                },
            ];
            let err = sys::mpv_render_context_render(self.ctx, params.as_mut_ptr());
            if err < 0 {
                Err(format!("mpv render error {err}"))
            } else {
                Ok(())
            }
        }
    }
}

impl Drop for RenderContext {
    fn drop(&mut self) {
        unsafe {
            if !self.ctx.is_null() {
                sys::mpv_render_context_free(self.ctx);
            }
        }
    }
}

unsafe extern "C" fn get_proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    unsafe { crate::platform::gl::get_proc_address(name) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_large_videos_use_fast_scaling() {
        assert!(needs_fast_scaling(true, 3840.0, 2160.0));
        assert!(needs_fast_scaling(true, 2160.0, 3840.0));
        assert!(!needs_fast_scaling(true, 2560.0, 1440.0));
        assert!(!needs_fast_scaling(false, 6000.0, 4000.0));
    }

    /// Four seconds of silence in the AU format, whose header is all a player
    /// needs to start.
    fn silence() -> Vec<u8> {
        const RATE: u32 = 192_000;
        const CHANNELS: u32 = 8;
        let size = 4 * RATE * CHANNELS * 2;
        let mut file = b".snd".to_vec();
        // Header size, data size, 16-bit PCM, rate and channels.
        for field in [24, size, 3, RATE, CHANNELS] {
            file.extend(field.to_be_bytes());
        }
        file.resize(24 + size as usize, 0);
        file
    }

    fn wait_for(what: &str, done: impl Fn() -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !done() {
            assert!(std::time::Instant::now() < deadline, "timed out: {what}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn only_network_streams_pause_to_rebuffer() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/tone.au", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut client in server.incoming().flatten() {
                let _ = client.read(&mut [0; 4096]);
                let body = silence();
                let _ = write!(
                    client,
                    "HTTP/1.1 200 OK\r\nContent-Type: audio/basic\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                // Enough to start playing, then far less than playback needs.
                let (start, rest) = body.split_at(4_000_000);
                let _ = client.write_all(start);
                for chunk in rest.chunks(12_800) {
                    if client.write_all(chunk).is_err() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
        });
        let file = std::env::temp_dir().join(format!("vitral-buffering-{}.au", std::process::id()));
        std::fs::write(&file, silence()).unwrap();

        let player = Player::new_probe().unwrap();
        // The setting the window's player starts with.
        player.set_flag("cache-pause", false).unwrap();
        player.set_flag("pause", false).unwrap();
        for (path, network) in [(url.as_str(), true), (file.to_str().unwrap(), false)] {
            player.load_file(path, "replace").unwrap();
            wait_for(path, || player.get_flag("demuxer-via-network") == Some(network));
            player.adapt_buffering();
            assert_eq!(player.get_flag("cache-pause"), Some(network), "{path}");
            if network {
                wait_for("rebuffering", || player.get_flag("paused-for-cache") == Some(true));
            }
        }
        drop(player);
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn a_watched_player_answers_from_events_and_keeps_command_order() {
        let dir = std::env::temp_dir().join(format!("vitral-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files: Vec<String> = (0..1500)
            .map(|index| dir.join(format!("{index}.ppm")).to_string_lossy().into_owned())
            .collect();
        for index in [0, 1400] {
            std::fs::write(&files[index], b"P6 1 1 255\n\x00\x00\x00").unwrap();
        }
        let player = Player::new_probe().unwrap();
        player.watch(|| {}).unwrap();
        assert_eq!(player.get_f64("duration"), None);

        // More commands than libmpv keeps replies for.
        for file in &files {
            player.load_file(file, "append").unwrap();
        }
        player.command(&["playlist-play-index", "1400"]).unwrap();
        wait_for("the last command", || {
            player.poll();
            player.get_string("path").as_deref() == Some(files[1400].as_str())
        });
        wait_for("the picture size", || {
            player.poll();
            player.get_f64("video-params/w") == Some(1.0)
        });

        // A write is visible at once, so two quick steps add up.
        for expected in [95.0, 90.0] {
            let volume = player.get_f64("volume").unwrap() - 5.0;
            player.set_property_string("volume", &volume.to_string()).unwrap();
            assert_eq!(player.get_f64("volume"), Some(expected));
        }

        player.command(&["playlist-play-index", "1"]).unwrap();
        wait_for("the missing file", || player.poll().failure.is_some());
        drop(player);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_opens_at_its_last_position_and_the_next_one_does_not() {
        let dir = std::env::temp_dir().join(format!("vitral-resume-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files: Vec<String> = ["left.au", "new.au"]
            .map(|name| dir.join(name).to_string_lossy().into_owned())
            .to_vec();
        for file in &files {
            std::fs::write(file, silence()).unwrap();
        }
        let player = Player::new_probe().unwrap();
        let left = files[0].clone();
        player.resume_with(move |path| (path == left).then_some(2.5));
        player.watch(|| {}).unwrap();
        for file in &files {
            player.load_file(file, "append").unwrap();
        }
        for (index, start) in [(0, 2.5), (1, 0.0)] {
            player.command(&["playlist-play-index", &index.to_string()]).unwrap();
            let mut resumed = None;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
            loop {
                resumed = player.poll().resumed.or(resumed);
                let opened = player.get_string("path").as_ref() == Some(&files[index]);
                let position = player.get_f64("time-pos");
                if opened && position.is_some_and(|position| (position - start).abs() < 0.2) {
                    break;
                }
                assert!(std::time::Instant::now() < deadline, "at {position:?}, not {start}");
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            assert_eq!(resumed, (index == 0).then(|| (files[0].clone(), 2.5)));
        }
        drop(player);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A 4K film keeps smooth shadows and its peak brightness: both are nearly free.
    #[test]
    fn fast_scaling_leaves_the_colours_alone() {
        let player = Player::new_probe().unwrap();
        let colours = || ["dither", "hdr-compute-peak"].map(|name| player.get_string(name));
        let before = colours();
        for (name, value) in FAST_SCALING {
            player.set_property_string(name, value).unwrap();
        }
        assert_eq!(colours(), before);
    }

    #[test]
    fn mpv_accepts_every_fast_scaling_option() {
        let player = Player::new_probe().unwrap();
        for (name, value) in FAST_SCALING {
            let quality = player.get_string(name).unwrap();
            player.set_property_string(name, value).unwrap();
            assert_eq!(player.get_string(name).as_deref(), Some(*value));
            player.set_property_string(name, &quality).unwrap();
        }
    }
}
