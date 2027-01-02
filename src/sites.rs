// Videos of sites such as YouTube. libmpv asks yt-dlp for them, which ships with
// Vitral next to Deno, which solves the JavaScript of YouTube (QuickJS is
// smaller, but takes 12 seconds more for each video). Sites change often,
// so yt-dlp is also kept up to date apart from Vitral.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::media::{MediaItem, MediaKind};
use crate::mpv::{Player, SITE_ANSWER};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, OnceLock};

mod service;
use service::Service;

static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();
/// What `prepare` got, for the yt-dlp that stays open.
static LINES: AtomicI32 = AtomicI32::new(0);

pub const DAY: u64 = 24 * 60 * 60;
/// The smallest quality that is asked for, whatever the screen.
const LEAST_LINES: i32 = 1080;

/// Whether libmpv may need yt-dlp for this.
pub fn is_address(path: &str) -> bool {
    path.starts_with("http://") || path.starts_with("https://") || path.starts_with("ytdl://")
}

/// What the user typed as a full address: "youtu.be/x" also counts.
pub fn address(typed: &str) -> Option<String> {
    let typed = typed.trim();
    if typed.is_empty() || typed.chars().any(char::is_control) {
        None
    } else if typed.contains("://") {
        Some(typed.into())
    } else {
        Some(format!("https://{typed}"))
    }
}

/// The copy that ships with Vitral. Without it libmpv looks for one in PATH.
pub fn program() -> Option<PathBuf> {
    Some(crate::platform::helper_program("yt-dlp")).filter(|path| path.is_absolute())
}

/// The program that libmpv has to run. Empty for the one in PATH.
pub fn name() -> String {
    let asker = crate::platform::helper_program("vitral-ask");
    if program().is_some() && asker.is_absolute() {
        if SERVICE.get().is_some() {
            return asker.to_string_lossy().into_owned();
        }
        match Service::start(open_command) {
            Ok((service, place)) => {
                // `vitral-ask` inherits it from libmpv.
                std::env::set_var("VITRAL_SITES", place);
                let _ = SERVICE.set(service);
                return asker.to_string_lossy().into_owned();
            }
            Err(err) => eprintln!("Vitral: yt-dlp will not stay open: {err}"),
        }
    }
    program().map_or_else(String::new, |program| program.to_string_lossy().into_owned())
}

/// Opens the yt-dlp that answers `Service`, with what libmpv asks for.
fn open_command() -> Result<std::process::Command, String> {
    let program = program().ok_or("it does not come with this copy")?;
    let plugins = service::install_plugin()?;
    let mut command = crate::platform::command(program);
    command.args(["--no-plugin-dirs", "--plugin-dirs"]).arg(plugins);
    let engine = crate::platform::helper_program("deno");
    for option in options(true, &engine, LINES.load(Ordering::Relaxed)) {
        let (name, value) = option.split_once('=').unwrap_or((&option, ""));
        command.arg(format!("--{name}"));
        if !value.is_empty() {
            command.arg(value);
        }
    }
    command.args([
        "--no-warnings", "-J", "--flat-playlist", "--no-playlist", "--socket-timeout", "15",
        "--format", "bestvideo*+bestaudio/bestvideo+bestaudio/best",
        "--sub-format", "ass/srt/best", "--sub-langs", "all", "--write-subs",
        "vitral:serve",
    ]);
    Ok(command)
}

/// Gets yt-dlp ready for an address that will come soon.
pub fn warm_up() {
    if let Some(service) = SERVICE.get() {
        service.warm_up();
    }
}

/// Asks already for an address that will probably be opened. Only for YouTube: in other
/// places, a link may work only once.
pub fn expect(path: &str) {
    if let Some(service) = SERVICE.get().filter(|_| is_youtube(path)) {
        service.prepare(path);
    }
}

fn is_youtube(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    host == "youtu.be" || host == "youtube.com" || host.ends_with(".youtube.com")
}

/// yt-dlp gave a video that does not play. Whether asking again may give another.
pub fn try_carefully(path: &str) -> bool {
    SERVICE.get().is_some_and(|service| service.try_carefully(path))
}

/// Some servers give a video list the name of a picture. libmpv goes by the name, so this
/// looks at how the file begins.
fn hides_list(path: &str) -> bool {
    may_hide_list(path) && starts_as_list(path).unwrap_or(false)
}

/// Whether the name of an address is that of a file, but not of a video or a list.
fn may_hide_list(path: &str) -> bool {
    let Some((scheme, rest)) = path.split_once("://") else { return false };
    let path = rest.split(['?', '#']).next().unwrap_or_default();
    let name = path.split_once('/').and_then(|(_, path)| path.rsplit('/').next());
    let extension = name.and_then(|name| name.rsplit_once('.')).map(|(_, extension)| extension);
    scheme.starts_with("http")
        && extension.is_some_and(|extension| {
            let known = ["m3u8", "m3u", "mpd"].iter().any(|list| extension.eq_ignore_ascii_case(list));
            !known && !crate::media::is_playable_extension(extension)
        })
}

fn starts_as_list(path: &str) -> std::io::Result<bool> {
    use std::io::Read;
    let mut child = crate::platform::curl_command()
        .args(["-sfL", "--proto", "=http,https", "--max-time", "8", "-r", "0-15", "--url", path])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let mut start = Vec::new();
    // Not every server obeys the range.
    let read = child.stdout.take().map_or(Ok(0), |out| out.take(16).read_to_end(&mut start));
    let _ = child.kill();
    let _ = child.wait();
    read?;
    Ok(start.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&start).starts_with(b"#EXTM3U"))
}

/// Tells a player how to run yt-dlp, for a screen of `lines` pixels of height.
pub fn prepare(player: &Player, lines: i32) {
    LINES.store(lines, Ordering::Relaxed);
    player.find_lists_with(hides_list);
    let engine = crate::platform::helper_program("deno");
    for option in options(program().is_some(), &engine, lines) {
        if let Err(err) = player.command(&["change-list", "ytdl-raw-options", "append", &option]) {
            eprintln!("Vitral: cannot set {option}: {err}");
        }
    }
}

fn options(bundled: bool, engine: &Path, lines: i32) -> Vec<String> {
    // A picture larger than the screen only costs work. This counts the short side, so
    // vertical videos are not cut down. AV1 goes last: many graphics cards cannot decode it.
    let lines = lines.max(LEAST_LINES);
    let mut options = vec![format!("format-sort=res:{lines},fps,hdr:12,vcodec:vp9.2")];
    if bundled {
        // What someone set for another yt-dlp must not change this one.
        options.push("ignore-config=".into());
        options.push(format!("js-runtimes=deno:{}", engine.display()));
    }
    options
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Failure {
    pub reason: &'static str,
    /// A newer yt-dlp may open it.
    pub outdated: bool,
}

/// The name that a site gives to what plays. libmpv only passes it on for some sites.
pub fn title(player: &Player) -> Option<String> {
    let said = player.get_string(SITE_ANSWER)?;
    let said: serde_json::Value = serde_json::from_str(&said).ok()?;
    let video: serde_json::Value = serde_json::from_str(said["stdout"].as_str()?).ok()?;
    let title = video["title"].as_str().map(str::trim).filter(|title| !title.is_empty());
    title.map(str::to_string)
}

/// Why an address could not be opened, from what yt-dlp said (`Changes::site_answer`).
pub fn explain(answer: &str) -> Failure {
    let answer: serde_json::Value = serde_json::from_str(answer).unwrap_or_default();
    if answer["error_string"] == "init" {
        let reason = "yt-dlp is missing. Install Vitral again.";
        return Failure { reason, outdated: false };
    }
    let said = answer["stderr"].as_str().unwrap_or_default().to_lowercase();
    if said.contains("yt-dlp is missing") {
        let reason = "yt-dlp is missing. Install Vitral again.";
        return Failure { reason, outdated: false };
    }
    // The first one that matches counts.
    let known: [(&[&str], &str, bool); 8] = [
        (&["not a bot"], "The site asks to sign in to show it", true),
        (&["getaddrinfo", "failed to resolve", "timed out", "winerror 10051", "winerror 10065"], "There is no connection with the site", false),
        (&["unsupported url"], "There is no video that Vitral can open there", false),
        (&["private"], "It is private", false),
        (&["drm"], "It is protected against copies (DRM)", false),
        (&["your country", "your location", "geo restrict", "geo-restrict"], "It is not available in your country", false),
        (&["sign in", "log in", "login", "logged-in", "members-only", "confirm your age"], "The site asks to sign in to show it", false),
        (&["video unavailable", "has been removed", "no longer available", "http error 404"], "It is not available any more", false),
    ];
    known
        .into_iter()
        .find(|(signs, _, _)| signs.iter().any(|sign| said.contains(sign)))
        .map(|(_, reason, outdated)| Failure { reason, outdated })
        .unwrap_or(Failure { reason: "The site did not give the video", outdated: true })
}

/// Brings yt-dlp up to date. It checks the SHA-256 of what it downloads. Says whether
/// there was a new version.
pub fn update() -> Result<bool, String> {
    let program = program().ok_or("yt-dlp does not come with this copy")?;
    let output = crate::platform::command(program)
        .args(["--ignore-config", "--socket-timeout", "15", "--update"])
        .output()
        .map_err(|err| format!("cannot run yt-dlp: {err}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let updated = updated(&String::from_utf8_lossy(&output.stdout));
    if let Some(service) = SERVICE.get().filter(|_| updated) {
        service.restart();
    }
    Ok(updated)
}

fn updated(said: &str) -> bool {
    said.contains("Updated yt-dlp to")
}

/// The videos of a list that libmpv opened in place of its address, and the one that
/// plays. `None` while `path` is not in it.
pub fn list(playlist: &str, path: &str) -> Option<(Vec<MediaItem>, usize)> {
    let entries: Vec<serde_json::Value> = serde_json::from_str(playlist).ok()?;
    let items: Vec<MediaItem> = entries
        .iter()
        .filter_map(|entry| {
            let path = entry["filename"].as_str()?;
            Some(MediaItem {
                path: path.into(),
                kind: MediaKind::Video,
                title: entry["title"].as_str().unwrap_or(path).into(),
            })
        })
        .collect();
    let index = items.iter().position(|item| item.path == path)?;
    // Positions have to match the ones of libmpv.
    (items.len() == entries.len()).then_some((items, index))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_may_come_without_its_scheme() {
        assert_eq!(address(" youtu.be/x \n").as_deref(), Some("https://youtu.be/x"));
        assert_eq!(address("rtsp://cam/1").as_deref(), Some("rtsp://cam/1"));
        assert_eq!(address("  "), None);
        assert_eq!(address("https://a.test/\nhttps://b.test/"), None);
    }

    #[test]
    fn only_youtube_is_asked_before_it_is_opened() {
        assert!(is_youtube("https://www.youtube.com/watch?v=1"));
        assert!(is_youtube("https://youtu.be/1?t=5"));
        assert!(!is_youtube("https://x.test/youtube.com/"));
        assert!(!is_youtube("https://notyoutube.com/1"));
    }

    #[test]
    fn a_list_may_hide_behind_the_name_of_a_picture() {
        use std::io::{Read, Write};
        assert!(may_hide_list("https://a.test/hls/list.jpg?x=1.mp4"));
        for other in ["https://a.test", "https://a.test/watch", "https://a.test/v.MP4", "https://a.test/l.m3u8?a", "C:\\a.jpg"] {
            assert!(!may_hide_list(other), "{other}");
        }
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let place = format!("http://{}", door.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut stream in door.incoming().flatten() {
                let mut asked = [0; 1000];
                let length = stream.read(&mut asked).unwrap();
                let list = asked[..length].starts_with(b"GET /list");
                let body = if list { "#EXTM3U\n#EXT-X-VERSION:3\n" } else { "\u{fffd}JFIF, a real picture" };
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        assert!(hides_list(&format!("{place}/list.jpg")));
        assert!(!hides_list(&format!("{place}/photo.jpg")));
    }

    #[test]
    fn the_quality_follows_the_screen() {
        let engine = Path::new("C:\\V, x\\deno.exe");
        let all = options(true, engine, 2160);
        assert!(all[0].starts_with("format-sort=res:2160,"));
        assert!(all.contains(&"js-runtimes=deno:C:\\V, x\\deno.exe".to_string()));
        let own = options(false, engine, 768);
        assert_eq!(own.len(), 1);
        assert!(own[0].starts_with("format-sort=res:1080,"));
    }

    #[test]
    fn libmpv_takes_the_options_whole() {
        let program = "C:\\V, x\\yt-dlp.exe";
        let player = Player::new_with(false, program).unwrap();
        prepare(&player, 1440);
        assert!(player.get_string("script-opts").unwrap().contains(program));
        let set = player.get_string("ytdl-raw-options").unwrap();
        assert!(set.contains("res:1440,fps,hdr:12,vcodec:vp9.2"), "{set}");
    }

    #[test]
    fn failures_say_what_happened() {
        let explain = |said: &str| {
            explain(&serde_json::json!({ "status": 1, "stderr": said }).to_string())
        };
        assert_eq!(explain("ERROR: [generic] Unsupported URL: https://a.test/").reason, "There is no video that Vitral can open there");
        assert_eq!(explain("ERROR: Video unavailable. This video is private").reason, "It is private");
        assert!(explain("ERROR: [youtube] x: Sign in to confirm you’re not a bot").outdated);
        assert!(!explain("ERROR: Unable to download: [Errno 11001] getaddrinfo failed").outdated);
        assert!(explain("ERROR: Signature extraction failed").outdated);
        assert!(super::explain("").outdated);
        assert!(super::explain(r#"{"error_string":"init"}"#).reason.contains("yt-dlp"));
    }

    #[test]
    fn only_a_new_version_counts_as_an_update() {
        assert!(updated("Updating to stable@2026.12.12 ...\nUpdated yt-dlp to stable@2026.12.12 from yt-dlp/yt-dlp\n"));
        assert!(!updated("yt-dlp is up to date (stable@2026.12.12 from yt-dlp/yt-dlp)\n"));
    }

    #[test]
    fn a_list_takes_the_place_of_its_address() {
        let playlist = r#"[{"filename":"https://youtu.be/a","title":"One"},{"filename":"https://youtu.be/b","current":true}]"#;
        let (items, index) = list(playlist, "https://youtu.be/b").unwrap();
        assert_eq!((items[0].title.as_str(), items[1].title.as_str(), index), ("One", "https://youtu.be/b", 1));
        assert!(list(playlist, "https://other.test/").is_none());
        assert!(list("", "x").is_none());
    }
}
