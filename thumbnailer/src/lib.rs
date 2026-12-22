// Explorer thumbnails for videos and images. Windows makes them only for the
// formats it has a decoder for, which leaves out AV1, VP9, WebP and others; this
// uses libmpv.
//
// Windows loads this library in a separate process (dllhost.exe), gives it the
// video as a stream and asks for one picture. A failure there cannot take
// Explorer down, and Explorer shows the icon of the default app instead.
// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(windows)]

mod com;
mod stream;

#[allow(dead_code)]
#[path = "../../src/mpv/mod.rs"]
mod mpv;

/// The parts of the app's platform layer that the player code asks for. This
/// library draws no window and saves no screenshots.
mod platform {
    use std::path::PathBuf;

    /// The host process never changes the locale, so numbers use the "C" one.
    pub fn pin_numeric_locale() {}

    pub fn pictures_dir() -> PathBuf {
        std::env::temp_dir()
    }

    pub mod gl {
        use std::ffi::{c_char, c_void};

        pub unsafe fn get_proc_address(_name: *const c_char) -> *mut c_void {
            std::ptr::null_mut()
        }
    }
}

use mpv::frames::{Frame, FrameGrabber, Position};
use mpv::source::Source;
use stream::Relay;
use std::io::{Read, Seek};

const PROTOCOL: &str = "vitral-shell";

/// Decodes one picture of `video`, at most `size` pixels on its longest side.
/// `extension` helps with the formats that cannot be told by their content.
/// Every read of `video` happens on the calling thread, where COM allows it.
fn thumbnail(video: &mut (impl Read + Seek), extension: &str, size: i32) -> Option<Frame> {
    let (relay, mut requests) = Relay::new();
    let address = format!("{PROTOCOL}://file.{extension}");
    let worker = std::thread::spawn(move || {
        let mut grabber = FrameGrabber::new().ok()?;
        let source = relay.clone();
        grabber
            .serve(PROTOCOL, Box::new(move |_| Some(Box::new(source.clone()) as Box<dyn Source>)))
            .ok()?;
        drop(relay);
        // The first moments are often black or a logo.
        [Position::Percent(15.0), Position::Start]
            .into_iter()
            .find_map(|position| grabber.grab(&address, position, size, &|| false))
    });
    requests.answer(video);
    worker.join().ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn makes_a_picture_from_a_stream() {
        let dir = std::env::temp_dir().join(format!("vitral-shell-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = std::fs::read(mpv::frames::test_video(&dir)).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        let frame = thumbnail(&mut Cursor::new(video), "y4m", 32).unwrap();
        assert_eq!((frame.width, frame.height), (32, 16));
        assert!(frame.pixels[0] > 200 && frame.pixels[2] < 60, "{:?}", &frame.pixels[..3]);

        assert!(thumbnail(&mut Cursor::new(b"not a video".to_vec()), "mp4", 32).is_none());
    }

    #[test]
    fn reads_images_that_only_their_name_identifies() {
        // TGA: no palette, 24 bits, 2 x 1 pixels stored as BGR.
        let mut image = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1, 0, 24, 0x20];
        image.extend([0, 0, 255, 0, 0, 255]);
        let frame = thumbnail(&mut Cursor::new(image), "tga", 2).unwrap();
        assert_eq!((frame.width, frame.height), (2, 1));
        assert!(frame.pixels[0] > 200 && frame.pixels[3] == 255, "{:?}", frame.pixels);
    }

    #[test]
    fn keeps_transparency() {
        // PAM with opacity: a half transparent green pixel and an empty one.
        let mut image = b"P7\nWIDTH 2\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n".to_vec();
        image.extend([0, 200, 0, 128, 0, 0, 0, 0]);
        let frame = thumbnail(&mut Cursor::new(image), "pam", 2).unwrap();
        let opacity = [frame.pixels[3], frame.pixels[7]];
        assert!(opacity[0].abs_diff(128) < 3 && opacity[1] < 3, "{:?}", frame.pixels);
        assert!(frame.pixels[1].abs_diff(200) < 6, "{:?}", frame.pixels);
    }
}
