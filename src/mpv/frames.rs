// Still frames of media files, decoded in this process by a libmpv instance that
// stays open. Starting a helper program for each frame costs more than decoding it.
// SPDX-License-Identifier: GPL-3.0-or-later

use super::{sys, Player};
use std::ffi::{c_int, c_void};
use std::ptr;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long one frame may take before the file counts as unreadable.
const TIMEOUT: Duration = Duration::from_secs(8);

/// A decoded picture: rows of 4 bytes per pixel, RGB and how opaque it is.
pub struct Frame {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

impl Frame {
    pub const BYTES_PER_PIXEL: usize = 4;

    pub fn stride(&self) -> usize {
        self.width as usize * Self::BYTES_PER_PIXEL
    }

    /// Turns the picture clockwise by the closest multiple of 90 degrees.
    fn rotated(self, degrees: f64) -> Self {
        let turns = (degrees / 90.0).round().rem_euclid(4.0) as i32;
        if turns == 0 {
            return self;
        }
        let (from_width, from_height) = (self.width, self.height);
        let (width, height) = match turns {
            2 => (from_width, from_height),
            _ => (from_height, from_width),
        };
        let mut pixels = Vec::with_capacity(self.pixels.len());
        for y in 0..height {
            for x in 0..width {
                let (column, row) = match turns {
                    1 => (y, from_height - 1 - x),
                    2 => (from_width - 1 - x, from_height - 1 - y),
                    _ => (from_width - 1 - y, x),
                };
                let at = (row * from_width + column) as usize * Self::BYTES_PER_PIXEL;
                pixels.extend_from_slice(&self.pixels[at..at + Self::BYTES_PER_PIXEL]);
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Position {
    /// Wherever the file opens: images and cover art.
    Start,
    /// The closest keyframe, which is the fastest frame to decode.
    Near(f64),
    /// The frame at exactly these seconds.
    Exact(f64),
    /// The keyframe closest to this share of the length, from 0 to 100.
    #[allow(dead_code)] // Only the Explorer thumbnails use it.
    Percent(f64),
}

/// Decodes frames one at a time. The last file stays open, so more frames of it
/// cost only a seek.
pub struct FrameGrabber {
    // Dropped before the player, as libmpv requires.
    render: SoftwareRender,
    player: Player,
    open: Option<String>,
}

impl FrameGrabber {
    pub fn new() -> Result<Self, String> {
        let player = Player::with_options(&[
            ("vo", "libmpv"),
            ("ao", "null"),
            ("config", "no"),
            ("terminal", "no"),
            ("load-scripts", "no"),
            ("ytdl", "no"),
            ("idle", "yes"),
            ("pause", "yes"),
            ("keep-open", "always"),
            ("aid", "no"),
            ("sid", "no"),
            ("sub-auto", "no"),
            ("audio-file-auto", "no"),
            ("image-display-duration", "inf"),
            ("audio-display", "embedded-first"),
            ("hwdec", "no"),
            ("osd-level", "0"),
            // One frame is wanted, not smooth playback.
            ("cache", "no"),
            ("demuxer-max-bytes", "8M"),
            ("demuxer-readahead-secs", "0"),
            ("video-timing-offset", "0"),
            ("vd-lavc-fast", "yes"),
            ("vd-lavc-skiploopfilter", "all"),
            ("vd-lavc-threads", "4"),
            ("sws-scaler", "bilinear"),
        ])?;
        let render = SoftwareRender::new(&player)?;
        Ok(Self {
            render,
            player,
            open: None,
        })
    }

    /// Keeps a file from opening others: playlists, linked parts and network
    /// addresses. For files that the user did not open themselves.
    #[allow(dead_code)] // Only the Explorer thumbnails use it.
    pub fn forbid_references(&self) -> Result<(), String> {
        self.player.set_property_string("access-references", "no")
    }

    /// Lets `grab` open `<protocol>://` addresses (see `Player::serve`).
    #[allow(dead_code)] // Only the Explorer thumbnails use it.
    pub fn serve(&self, protocol: &str, opener: super::source::Opener) -> Result<(), String> {
        self.player.serve(protocol, opener)
    }

    /// The frame of `path` at `position`, scaled to fit a square of `size`
    /// pixels. `None` when it has no picture there or `cancelled` turns true.
    pub fn grab(
        &mut self,
        path: &str,
        position: Position,
        size: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> Option<Frame> {
        let same_file = self.open.as_deref() == Some(path);
        while self.next_event().is_some() {}
        self.render.forget_frame();
        if same_file {
            let (target, mode) = match position {
                Position::Start => (0.0, "absolute+keyframes"),
                Position::Near(seconds) => (seconds, "absolute+keyframes"),
                Position::Exact(seconds) => (seconds, "absolute+exact"),
                Position::Percent(share) => (share, "absolute-percent+keyframes"),
            };
            self.player.command(&["seek", &format!("{target:.3}"), mode]).ok()?;
        } else {
            self.open = None;
            let (start, exact) = match position {
                Position::Start => ("none".to_string(), "no"),
                Position::Near(seconds) => (format!("{seconds:.3}"), "no"),
                Position::Exact(seconds) => (format!("{seconds:.3}"), "yes"),
                Position::Percent(share) => (format!("{share:.3}%"), "no"),
            };
            self.player.set_property_string("start", &start).ok()?;
            self.player.set_property_string("hr-seek", exact).ok()?;
            self.player.load_file(path, "replace").ok()?;
        }
        let frame = self.wait(size, cancelled);
        if frame.is_some() {
            self.open = Some(path.to_string());
        } else if !same_file {
            let _ = self.player.command(&["stop"]);
        }
        frame
    }

    fn wait(&mut self, size: i32, cancelled: &dyn Fn() -> bool) -> Option<Frame> {
        let deadline = Instant::now() + TIMEOUT;
        let mut drawn = false;
        let mut settled: Option<Instant> = None;
        loop {
            self.render.wait_for_update(Duration::from_millis(5));
            while let Some((event, failed)) = self.next_event() {
                match event {
                    sys::MPV_EVENT_PLAYBACK_RESTART => settled = Some(Instant::now()),
                    // The file that was replaced also ends, without an error.
                    sys::MPV_EVENT_END_FILE if failed => return None,
                    _ => {}
                }
            }
            // libmpv holds its core until a new frame is drawn, so asking for
            // the picture size here would stall for its 200 ms timeout. Take
            // the frame at any size and draw it properly once the core is free.
            if self.render.has_new_frame() {
                drawn |= self.render.draw(2, 2).is_some();
            }
            if let Some(settled) = settled {
                if drawn {
                    let (width, height) = self.fitted_size(size)?;
                    // Phones store upright videos sideways, and this renderer
                    // leaves the turn to its caller.
                    let turn = self.player.get_f64("video-out-params/rotate").unwrap_or(0.0);
                    return self.render.draw(width, height).map(|frame| frame.rotated(turn));
                }
                // Audio without a cover settles and never draws anything.
                if settled.elapsed() > Duration::from_millis(250) {
                    return None;
                }
            }
            if cancelled() || Instant::now() > deadline {
                return None;
            }
        }
    }

    fn fitted_size(&self, size: i32) -> Option<(i32, i32)> {
        let width = self.player.get_f64("dwidth").filter(|width| *width > 0.0)?;
        let height = self.player.get_f64("dheight").filter(|height| *height > 0.0)?;
        Some(fit(width, height, size))
    }

    /// The next pending event and whether it reports a failure.
    fn next_event(&self) -> Option<(c_int, bool)> {
        // SAFETY: the event stays valid until the next call on this handle.
        unsafe {
            let event = &*sys::mpv_wait_event(self.player.handle(), 0.0);
            match event.event_id {
                sys::MPV_EVENT_NONE => None,
                sys::MPV_EVENT_END_FILE if !event.data.is_null() => {
                    let end = &*(event.data as *const sys::MpvEventEndFile);
                    let failed = end.reason == sys::MPV_END_FILE_REASON_ERROR;
                    Some((event.event_id, failed))
                }
                id => Some((id, false)),
            }
        }
    }
}

/// The largest size with the picture's proportions inside a square of `size`.
fn fit(width: f64, height: f64, size: i32) -> (i32, i32) {
    let scale = f64::from(size) / width.max(height);
    let side = |length: f64| ((length * scale).round() as i32).max(1);
    (side(width), side(height))
}

struct SoftwareRender {
    ctx: *mut sys::MpvRenderContext,
    updates: mpsc::Receiver<()>,
    _notify: Box<mpsc::Sender<()>>,
}

// Only the thread that owns the grabber uses the context.
unsafe impl Send for SoftwareRender {}

unsafe extern "C" fn notify(sender: *mut c_void) {
    let sender = &*(sender as *const mpsc::Sender<()>);
    let _ = sender.send(());
}

impl SoftwareRender {
    fn new(player: &Player) -> Result<Self, String> {
        let (sender, updates) = mpsc::channel();
        let sender = Box::new(sender);
        let mut ctx = ptr::null_mut();
        let mut params = [
            sys::MpvRenderParam {
                type_: sys::MPV_RENDER_PARAM_API_TYPE,
                data: c"sw".as_ptr() as *mut c_void,
            },
            END,
        ];
        // SAFETY: the parameters outlive the call, and the callback data lives
        // in a box that is freed after the context.
        unsafe {
            let err = sys::mpv_render_context_create(&mut ctx, player.handle(), params.as_mut_ptr());
            if err < 0 {
                return Err(player.error_string(err));
            }
            sys::mpv_render_context_set_update_callback(
                ctx,
                Some(notify),
                &*sender as *const mpsc::Sender<()> as *mut c_void,
            );
        }
        Ok(Self {
            ctx,
            updates,
            _notify: sender,
        })
    }

    fn wait_for_update(&self, limit: Duration) {
        let _ = self.updates.recv_timeout(limit);
    }

    fn has_new_frame(&self) -> bool {
        unsafe { sys::mpv_render_context_update(self.ctx) & sys::MPV_RENDER_UPDATE_FRAME != 0 }
    }

    fn forget_frame(&self) {
        while self.updates.try_recv().is_ok() {}
        self.has_new_frame();
    }

    fn draw(&self, width: i32, height: i32) -> Option<Frame> {
        // libmpv asks for rows aligned to 64 bytes to scale at full speed.
        let row = width as usize * Frame::BYTES_PER_PIXEL;
        let mut stride = row.next_multiple_of(64);
        let mut padded = vec![0u8; stride * height as usize];
        let mut size = [width, height];
        let mut block: c_int = 0;
        let mut params = [
            sys::MpvRenderParam {
                type_: sys::MPV_RENDER_PARAM_SW_SIZE,
                data: size.as_mut_ptr().cast(),
            },
            sys::MpvRenderParam {
                type_: sys::MPV_RENDER_PARAM_SW_FORMAT,
                data: c"rgba".as_ptr() as *mut c_void,
            },
            sys::MpvRenderParam {
                type_: sys::MPV_RENDER_PARAM_SW_STRIDE,
                data: (&mut stride as *mut usize).cast(),
            },
            sys::MpvRenderParam {
                type_: sys::MPV_RENDER_PARAM_SW_POINTER,
                data: padded.as_mut_ptr().cast(),
            },
            sys::MpvRenderParam {
                type_: sys::MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                data: (&mut block as *mut c_int).cast(),
            },
            END,
        ];
        // SAFETY: the buffer holds `height` rows of `stride` bytes.
        let err = unsafe { sys::mpv_render_context_render(self.ctx, params.as_mut_ptr()) };
        if err < 0 {
            return None;
        }
        let pixels = padded.chunks(stride).flat_map(|line| &line[..row]).copied().collect();
        Some(Frame {
            width,
            height,
            pixels,
        })
    }
}

const END: sys::MpvRenderParam = sys::MpvRenderParam {
    type_: sys::MPV_RENDER_PARAM_INVALID,
    data: ptr::null_mut(),
};

impl Drop for SoftwareRender {
    fn drop(&mut self) {
        unsafe { sys::mpv_render_context_free(self.ctx) }
    }
}

/// A Y4M video of 20 one-second frames that turns from red to blue half way.
#[cfg(test)]
pub fn test_video(dir: &std::path::Path) -> String {
    let mut file = b"YUV4MPEG2 W64 H32 F1:1 C444\n".to_vec();
    for second in 0..20 {
        file.extend(b"FRAME\n");
        let (y, u, v) = if second < 10 { (81, 90, 240) } else { (41, 240, 110) };
        for plane in [y, u, v] {
            file.extend([plane; 64 * 32]);
        }
    }
    let path = dir.join("red-blue.y4m");
    std::fs::write(&path, file).unwrap();
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 3] = [255, 0, 0];
    const BLUE: [u8; 3] = [0, 0, 255];

    fn never() -> bool {
        false
    }

    fn assert_color(frame: &Frame, color: [u8; 3]) {
        let middle = frame.stride() * (frame.height as usize / 2) + frame.stride() / 2;
        for (found, wanted) in frame.pixels[middle..middle + 3].iter().zip(color) {
            assert!(found.abs_diff(wanted) < 40, "{:?}", &frame.pixels[middle..middle + 3]);
        }
    }

    #[test]
    fn grabs_the_frame_at_each_position_and_survives_bad_files() {
        let dir = std::env::temp_dir().join(format!("vitral-frames-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = test_video(&dir);
        let broken = dir.join("broken.mp4").to_string_lossy().into_owned();
        std::fs::write(&broken, b"not a video").unwrap();
        let mut grabber = FrameGrabber::new().unwrap();

        let frame = grabber.grab(&video, Position::Near(2.0), 32, &never).unwrap();
        assert_eq!((frame.width, frame.height), (32, 16));
        assert_eq!(frame.pixels.len(), 32 * 16 * 4);
        assert_color(&frame, RED);
        let frame = grabber.grab(&video, Position::Exact(15.0), 32, &never).unwrap();
        assert_color(&frame, BLUE);
        let frame = grabber.grab(&video, Position::Near(3.0), 32, &never).unwrap();
        assert_color(&frame, RED);

        assert!(grabber.grab(&broken, Position::Start, 32, &never).is_none());
        let frame = grabber.grab(&video, Position::Near(15.0), 32, &never).unwrap();
        assert_color(&frame, BLUE);
        drop(grabber);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn turns_pictures_clockwise() {
        // Two rows of three pixels: 1 2 3 / 4 5 6.
        let turned = |degrees| {
            let pixels = (1..=6).flat_map(|value| [value; 4]).collect();
            let frame = Frame { width: 3, height: 2, pixels }.rotated(degrees);
            let values: Vec<u8> = frame.pixels.iter().step_by(4).copied().collect();
            (frame.width, frame.height, values)
        };
        assert_eq!(turned(0.0), (3, 2, vec![1, 2, 3, 4, 5, 6]));
        assert_eq!(turned(90.0), (2, 3, vec![4, 1, 5, 2, 6, 3]));
        assert_eq!(turned(180.0), (3, 2, vec![6, 5, 4, 3, 2, 1]));
        assert_eq!(turned(270.0), (2, 3, vec![3, 6, 2, 5, 1, 4]));
    }

    #[test]
    fn keeps_the_proportions() {
        assert_eq!(fit(1920.0, 1080.0, 160), (160, 90));
        assert_eq!(fit(1080.0, 1920.0, 160), (90, 160));
        assert_eq!(fit(10_000.0, 1.0, 160), (160, 1));
    }

    /// Times real files: `VITRAL_BENCH="a.mp4;b.mp4" cargo test bench -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn bench() {
        let files = std::env::var("VITRAL_BENCH").unwrap();
        let mut grabber = FrameGrabber::new().unwrap();
        for file in files.split(';') {
            for position in [
                Position::Near(1.5), Position::Near(3.5), Position::Near(7.5), Position::Near(5.5),
                Position::Exact(3.5), Position::Exact(7.6), Position::Exact(5.9),
            ] {
                let started = Instant::now();
                let frame = grabber.grab(file, position, 160, &never);
                let size = frame.map(|frame| (frame.width, frame.height));
                println!("{file} {position:?} {size:?} {} ms", started.elapsed().as_millis());
            }
        }
    }
}
