// Saves a part of a file as a video, a GIF or a sound, with the encoders that
// libmpv brings.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::mpv::Player;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// A GIF keeps all its pictures in memory while it is made.
pub const LONGEST_GIF: f64 = 20.0;
/// libmpv gave up without saying so.
const STALLED: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Video,
    Gif,
    Sound,
}

impl Format {
    fn extension(self) -> &'static str {
        match self {
            Self::Video => "mp4",
            Self::Gif => "gif",
            Self::Sound => "m4a",
        }
    }

    /// Videos and images go to <Videos>/Vitral and sounds to <Music>/Vitral.
    fn folder(self) -> PathBuf {
        let (known, name) = match self {
            Self::Sound => (glib::UserDirectory::Music, "Music"),
            _ => (glib::UserDirectory::Videos, "Videos"),
        };
        glib::user_special_dir(known).unwrap_or_else(|| glib::home_dir().join(name)).join("Vitral")
    }
}

#[derive(Clone, Debug)]
pub struct Clip {
    pub media: String,
    pub title: String,
    pub start: f64,
    pub end: f64,
    pub format: Format,
    /// Tracks and looks of the player: what is seen is what gets saved.
    pub tracks: Tracks,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracks {
    audio: Option<String>,
    subtitle: Option<String>,
    subtitle_file: Option<String>,
    looks: Vec<(&'static str, String)>,
}

/// How subtitles look, and when they come.
const LOOKS: [&str; 9] = [
    "sub-font",
    "sub-scale",
    "sub-color",
    "sub-back-color",
    "sub-border-size",
    "sub-border-style",
    "sub-margin-y",
    "sub-delay",
    "audio-delay",
];

impl Tracks {
    pub fn of(player: &Player) -> Self {
        let list = player.get_string("track-list").unwrap_or_default();
        // The language mode hides the subtitles of libmpv to draw them itself.
        let second = player.get_string("secondary-sid").is_some_and(|id| id != "no");
        let shown = second || player.get_flag("sub-visibility").unwrap_or(true);
        let looks = LOOKS.iter().filter_map(|name| Some((*name, player.get_string(name)?)));
        Self { looks: looks.collect(), ..Self::parse(&list, shown) }
    }

    fn parse(list: &str, subtitles: bool) -> Self {
        let list: serde_json::Value = serde_json::from_str(list).unwrap_or_default();
        let tracks = || list.as_array().into_iter().flatten();
        let file = |track: &serde_json::Value| track["external-filename"].as_str().map(String::from);
        let chosen = |kind: &str| {
            tracks().find(|track| {
                track["type"] == kind
                    && track["selected"] == true
                    && track["main-selection"].as_i64().unwrap_or(0) == 0
            })
        };
        let id = |track: &serde_json::Value| track["id"].as_i64().map(|id| id.to_string());
        let subtitle = chosen("sub").filter(|_| subtitles);
        let subtitle_file = subtitle.and_then(file);
        let subtitle = match &subtitle_file {
            // The only file that gets added comes after the tracks of the media.
            Some(_) => {
                let inside = tracks().filter(|track| track["type"] == "sub" && file(track).is_none());
                Some((inside.count() + 1).to_string())
            }
            None => subtitle.and_then(id),
        };
        Self {
            audio: chosen("audio").filter(|track| file(track).is_none()).and_then(id),
            subtitle,
            subtitle_file,
            looks: Vec::new(),
        }
    }
}

/// Writes the clip and returns its path. `progress` hears from 0 to 1.
pub fn save(clip: &Clip, cancel: &AtomicBool, progress: impl Fn(f64)) -> Result<PathBuf, String> {
    save_in(&clip.format.folder(), clip, cancel, progress)
}

fn save_in(
    folder: &Path,
    clip: &Clip,
    cancel: &AtomicBool,
    progress: impl Fn(f64),
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder).map_err(|err| err.to_string())?;
    let target = free_name(folder, clip);
    let mut partial = target.clone().into_os_string();
    partial.push(".partial");
    let partial = PathBuf::from(partial);
    let result = encode(clip, &partial, cancel, progress).and_then(|()| {
        if std::fs::metadata(&partial).map_or(0, |file| file.len()) == 0 {
            return Err("nothing was written".into());
        }
        std::fs::rename(&partial, &target).map_err(|err| err.to_string())
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result.map(|()| target)
}

/// "Film 1.02-1.09.mp4", or with a number when that one exists.
fn free_name(folder: &Path, clip: &Clip) -> PathBuf {
    let time = |seconds| crate::ui::window::format_time(seconds).replace(':', ".");
    let title: String = clip
        .title
        .chars()
        .map(|letter| if letter.is_control() || "<>:\"/\\|?*".contains(letter) { '_' } else { letter })
        .take(100)
        .collect();
    let name = format!("{} {}-{}", title.trim(), time(clip.start), time(clip.end));
    let extension = clip.format.extension();
    (1..)
        .map(|number| match number {
            1 => folder.join(format!("{name}.{extension}")),
            _ => folder.join(format!("{name} ({number}).{extension}")),
        })
        .find(|path| !path.exists())
        .unwrap_or_default()
}

fn encode(
    clip: &Clip,
    target: &Path,
    cancel: &AtomicBool,
    progress: impl Fn(f64),
) -> Result<(), String> {
    let (start, end) = (format!("{:.3}", clip.start), format!("{:.3}", clip.end));
    // Half the processor, so what plays meanwhile does not suffer.
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get() / 2).max(1);
    let video = format!("preset=veryfast,crf=20,threads={threads}");
    // The palette waits for the last picture, so the filter has to know which one it is.
    // Subtitles go before it: nothing can be drawn over a picture with a palette.
    let gif = format!(
        "lavfi=[trim=end={end},fps=12,scale='min(480,iw)':-2:flags=lanczos,format=yuv444p],\
         sub,lavfi=[split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse]"
    );
    let output = target.to_string_lossy();
    let audio = clip.tracks.audio.as_deref().unwrap_or("no");
    let mut options = vec![
        ("o", output.as_ref()),
        ("start", &start),
        ("end", &end),
        ("hr-seek", "yes"),
        ("hwdec", "no"),
        ("sub-auto", "no"),
        ("sid", clip.tracks.subtitle.as_deref().unwrap_or("no")),
        ("config", "no"),
        ("terminal", "no"),
        ("idle", "yes"),
        ("pause", "no"),
    ];
    options.extend_from_slice(&match clip.format {
        Format::Video => [
            ("of", "mp4"),
            ("ofopts", "movflags=+faststart"),
            ("aid", audio),
            ("ovc", "libx264"),
            ("ovcopts", video.as_str()),
            ("oac", "aac"),
            ("vf", "lavfi=[scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p]"),
        ],
        Format::Gif => [
            ("of", "gif"),
            ("ofopts", "loop=0"),
            ("aid", "no"),
            ("ovc", "gif"),
            ("ovcopts", ""),
            ("oac", ""),
            ("vf", gif.as_str()),
        ],
        Format::Sound => [
            ("of", "ipod"),
            ("ofopts", "movflags=+faststart"),
            ("aid", audio),
            ("vid", "no"),
            ("oac", "aac"),
            ("oacopts", "b=192k"),
            ("vf", ""),
        ],
    });
    let player = Player::new_encoder(&options)?;
    for (name, value) in &clip.tracks.looks {
        let _ = player.set_property_string(name, value);
    }
    if let Some(file) = &clip.tracks.subtitle_file {
        player.command(&["change-list", "sub-files", "append", file])?;
    }
    player.load_file(&clip.media, "replace")?;
    let mut moved = (Instant::now(), None);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        // The file is complete once the player is gone.
        if let Some(ended) = player.file_ended() {
            return ended;
        }
        let position = player.get_f64("time-pos");
        if position != moved.1 {
            moved = (Instant::now(), position);
            if let Some(position) = position {
                progress(((position - clip.start) / (clip.end - clip.start)).clamp(0.0, 1.0));
            }
        } else if moved.0.elapsed() > STALLED {
            return Err("the file stopped responding".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_has_the_tracks_that_play() {
        let list = r#"[
            {"type":"video","id":1,"selected":true},
            {"type":"audio","id":1,"selected":false},
            {"type":"audio","id":2,"selected":true},
            {"type":"sub","id":1,"selected":true,"main-selection":1},
            {"type":"sub","id":2,"selected":false,"external-filename":"C:\\a.srt"},
            {"type":"sub","id":3,"selected":true,"main-selection":0,"external-filename":"C:\\b.srt"}]"#;
        let tracks = Tracks::parse(list, true);
        assert_eq!(tracks.audio.as_deref(), Some("2"));
        assert_eq!(tracks.subtitle.as_deref(), Some("2"), "after the one inside");
        assert_eq!(tracks.subtitle_file.as_deref(), Some("C:\\b.srt"));
        let hidden = Tracks::parse(list, false);
        assert_eq!((hidden.subtitle, hidden.subtitle_file), (None, None));
    }

    #[test]
    fn a_name_is_never_taken_twice() {
        let dir = std::env::temp_dir().join(format!("vitral-clip-name-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = Clip {
            media: String::new(),
            title: "What? 1/2".into(),
            start: 62.0,
            end: 69.0,
            format: Format::Gif,
            tracks: Tracks::default(),
        };
        let first = free_name(&dir, &clip);
        assert_eq!(first, dir.join("What_ 1_2 1.02-1.09.gif"));
        std::fs::write(&first, "").unwrap();
        assert_eq!(free_name(&dir, &clip), dir.join("What_ 1_2 1.02-1.09 (2).gif"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sound_becomes_a_clip_of_its_length() {
        let dir = std::env::temp_dir().join(format!("vitral-clip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let media = dir.join("tone.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 8000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut wav = hound::WavWriter::create(&media, spec).unwrap();
        for n in 0..8000 * 5 {
            wav.write_sample((n % 64 * 200) as i16).unwrap();
        }
        wav.finalize().unwrap();
        let clip = Clip {
            media: media.to_string_lossy().into_owned(),
            title: "tone".into(),
            start: 1.0,
            end: 3.0,
            format: Format::Sound,
            tracks: Tracks { audio: Some("1".into()), ..Tracks::default() },
        };
        let saved = save_in(&dir, &clip, &AtomicBool::new(false), |_| ()).unwrap();
        let player = Player::new_probe().unwrap();
        player.load_file(&saved.to_string_lossy(), "replace").unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let length = loop {
            if let Some(length) = player.get_f64("duration") {
                break length;
            }
            assert!(Instant::now() < deadline, "the clip does not open");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!((length - 2.0).abs() < 0.1, "{length}");
        drop(player);

        assert!(save_in(&dir, &clip, &AtomicBool::new(true), |_| ()).is_err());
        let left = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(left, 2, "a cancelled clip leaves nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
