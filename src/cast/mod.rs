// Sends what plays here to a television of the same network, by DLNA: the television
// plays the file, which it takes from this computer, and Vitral is its remote control.
// SPDX-License-Identifier: GPL-3.0-or-later

mod discover;
mod http;
mod server;

pub use discover::{find, Tv};

use crate::media::MediaKind;
use http::{escape, Url};
use server::{Links, Server};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

const TRANSPORT: &str = "urn:schemas-upnp-org:service:AVTransport:1";
const RENDERING: &str = "urn:schemas-upnp-org:service:RenderingControl:1";
const POLL: Duration = Duration::from_secs(1);
/// A television that did not come for the file in this time cannot reach this computer.
const REACH: Duration = Duration::from_secs(12);
/// Answers missed in a row before it counts as turned off.
const MISSED: u32 = 4;
/// A jump that ends this close, in seconds, got there.
const ARRIVED: f64 = 5.0;
const TRIES: u32 = 4;
/// It ended by itself when it stops this close to the end.
const NEAR_END: f64 = 15.0;

#[derive(Clone, Debug)]
pub struct Media {
    pub path: PathBuf,
    pub title: String,
    pub kind: MediaKind,
    pub duration: f64,
    /// In SRT.
    pub subtitles: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Loading,
    Playing,
    Paused,
    /// It played until the end.
    Ended,
    /// Somebody stopped it with the remote control of the television.
    Stopped,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    State { phase: Phase, position: f64, duration: f64 },
    Volume(u32),
    /// It does not go on after this.
    Failed(String),
}

enum Order {
    Play(Box<Media>, f64),
    Pause(bool),
    Seek(f64),
    Volume(u32),
}

/// A television in use. Dropping it stops what it plays.
pub struct Session {
    orders: Option<Sender<Order>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Session {
    /// `tell` is called from another thread.
    pub fn new(tv: Tv, tell: impl Fn(Event) + Send + 'static) -> Self {
        let (orders, received) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            if let Err(err) = follow(&tv, &received, &tell) {
                tell(Event::Failed(err));
            }
            let _ = control(&tv.transport, TRANSPORT, "Stop", "");
        });
        Self { orders: Some(orders), worker: Some(worker) }
    }

    fn order(&self, order: Order) {
        if let Some(orders) = &self.orders {
            // It fails only after an error that was already told.
            let _ = orders.send(order);
        }
    }

    pub fn play(&self, media: Media, start: f64) {
        self.order(Order::Play(Box::new(media), start));
    }

    pub fn pause(&self, paused: bool) {
        self.order(Order::Pause(paused));
    }

    pub fn seek(&self, position: f64) {
        self.order(Order::Seek(position));
    }

    /// From 0 to 100.
    pub fn volume(&self, volume: u32) {
        self.order(Order::Volume(volume));
    }

    /// Waits until the television knows, for when the program is about to end.
    pub fn finish(mut self) {
        self.orders.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// What the worker remembers of the file that plays.
struct Playing {
    media: Media,
    server: Server,
    since: Instant,
    /// Where to go once it plays, as most do not listen before, and how many more
    /// times to ask for it, as some do not listen at first either.
    pending: Option<(f64, u32)>,
    started: bool,
    position: f64,
    duration: f64,
}

fn follow(tv: &Tv, orders: &Receiver<Order>, tell: &impl Fn(Event)) -> Result<(), String> {
    let mut playing: Option<Playing> = None;
    let mut missed = 0;
    if let Some(volume) = read_volume(tv) {
        tell(Event::Volume(volume));
    }
    loop {
        match orders.recv_timeout(POLL) {
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {}
            Ok(first) => {
                // While a slider moves only its last place matters.
                let mut waiting: Vec<Order> = std::iter::once(first).chain(orders.try_iter()).collect();
                let last = |waiting: &[Order], same: fn(&Order) -> bool| waiting.iter().rposition(same);
                let seek = last(&waiting, |order| matches!(order, Order::Seek(_)));
                let volume = last(&waiting, |order| matches!(order, Order::Volume(_)));
                for (index, order) in waiting.drain(..).enumerate() {
                    match order {
                        Order::Play(media, start) => {
                            tell(Event::State {
                                phase: Phase::Loading,
                                position: start,
                                duration: media.duration,
                            });
                            // The server of the last file goes away first.
                            drop(playing.take());
                            playing = Some(play(tv, *media, start)?);
                        }
                        Order::Pause(paused) => {
                            let (action, speed) =
                                if paused { ("Pause", "") } else { ("Play", "<Speed>1</Speed>") };
                            report(control(&tv.transport, TRANSPORT, action, speed));
                        }
                        Order::Seek(position) if Some(index) == seek => {
                            if let Some(playing) = &mut playing {
                                playing.pending = None;
                                if playing.started {
                                    report(seek_to(tv, position));
                                    playing.position = position;
                                } else {
                                    playing.pending = Some((position, TRIES));
                                }
                            }
                        }
                        Order::Volume(volume_wanted) if Some(index) == volume => {
                            if let Some(url) = &tv.volume {
                                let body = format!(
                                    "<Channel>Master</Channel><DesiredVolume>{}</DesiredVolume>",
                                    volume_wanted.min(100)
                                );
                                report(control(url, RENDERING, "SetVolume", &body));
                            }
                        }
                        Order::Seek(_) | Order::Volume(_) => {}
                    }
                }
            }
        }
        let Some(now) = &mut playing else { continue };
        let state = match control(&tv.transport, TRANSPORT, "GetTransportInfo", "") {
            Ok(answer) => http::text(&answer, "CurrentTransportState").unwrap_or_default(),
            Err(err) => {
                missed += 1;
                if missed >= MISSED {
                    return Err(err);
                }
                continue;
            }
        };
        missed = 0;
        if let Some(phase) = advance(now, &state)? {
            if matches!(phase, Phase::Playing | Phase::Paused) {
                update_position(tv, now);
            }
            if phase == Phase::Playing {
                if let Some((start, tries)) = now.pending.take() {
                    if now.position < start - ARRIVED && tries > 0 {
                        report(seek_to(tv, start));
                        now.pending = Some((start, tries - 1));
                        now.position = start;
                    }
                }
            }
            tell(Event::State { phase, position: now.position, duration: now.duration });
            if matches!(phase, Phase::Ended | Phase::Stopped) {
                playing = None;
            }
        }
    }
}

/// What a state of the television means for the file. `None` when it says nothing new.
fn advance(now: &mut Playing, state: &str) -> Result<Option<Phase>, String> {
    let waited = now.since.elapsed();
    Ok(match state {
        "PLAYING" => {
            now.started = true;
            Some(Phase::Playing)
        }
        "PAUSED_PLAYBACK" => {
            now.started = true;
            Some(Phase::Paused)
        }
        "STOPPED" | "NO_MEDIA_PRESENT" if now.started => {
            let left = now.duration - now.position;
            // An image stays, and does not end.
            let ended = now.media.kind != MediaKind::Image && left < NEAR_END;
            Some(if ended { Phase::Ended } else { Phase::Stopped })
        }
        "STOPPED" | "NO_MEDIA_PRESENT" if waited > REACH => {
            return Err(if now.server.requested() {
                "the television cannot play this file".into()
            } else {
                "the television cannot reach this computer".into()
            });
        }
        "TRANSITIONING" if now.started => None,
        _ if waited > REACH && !now.server.requested() => {
            return Err("the television cannot reach this computer".into());
        }
        _ => None,
    })
}

fn update_position(tv: &Tv, now: &mut Playing) {
    let Ok(answer) = control(&tv.transport, TRANSPORT, "GetPositionInfo", "") else { return };
    let read = |name: &str| http::text(&answer, name).as_deref().and_then(read_time);
    if let Some(position) = read("RelTime") {
        now.position = position;
    }
    if let Some(duration) = read("TrackDuration").filter(|duration| *duration > 0.0) {
        now.duration = duration;
    }
}

fn play(tv: &Tv, media: Media, start: f64) -> Result<Playing, String> {
    let mime = mime(&media.path, media.kind).ok_or("the television cannot play this file")?;
    let host = tv.transport.host;
    let local = discover::towards(host).ok_or("the television is not in this network")?;
    let server = Server::start(local, host.ip())?;
    let links = server.offer(&media.path, mime, media.subtitles.clone());
    let about = about(&media, mime, &links);
    // Some refuse a file while they play another.
    let _ = control(&tv.transport, TRANSPORT, "Stop", "");
    let link = format!("<CurrentURI>{}</CurrentURI>", escape(&links.media));
    let set = |about: &str| {
        let about = format!("{link}<CurrentURIMetaData>{}</CurrentURIMetaData>", escape(about));
        control(&tv.transport, TRANSPORT, "SetAVTransportURI", &about)
    };
    // And some do not understand the description, but do play without it.
    set(&about).or_else(|_| set(""))?;
    control(&tv.transport, TRANSPORT, "Play", "<Speed>1</Speed>").or_else(|_| {
        std::thread::sleep(POLL);
        control(&tv.transport, TRANSPORT, "Play", "<Speed>1</Speed>")
    })?;
    Ok(Playing {
        duration: media.duration,
        media,
        server,
        since: Instant::now(),
        pending: (start > ARRIVED).then_some((start, TRIES)),
        started: false,
        position: start,
    })
}

fn seek_to(tv: &Tv, position: f64) -> Result<String, String> {
    let target = write_time(position);
    let body = format!("<Unit>REL_TIME</Unit><Target>{target}</Target>");
    control(&tv.transport, TRANSPORT, "Seek", &body)
}

fn read_volume(tv: &Tv) -> Option<u32> {
    let answer = control(tv.volume.as_ref()?, RENDERING, "GetVolume", "<Channel>Master</Channel>");
    http::text(&answer.ok()?, "CurrentVolume")?.parse().ok()
}

fn report(result: Result<String, String>) {
    if let Err(err) = result {
        eprintln!("Vitral: the television did not obey: {err}");
    }
}

/// Asks a service of the television to do something.
fn control(url: &Url, service: &str, action: &str, arguments: &str) -> Result<String, String> {
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
         s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body>\
         <u:{action} xmlns:u=\"{service}\"><InstanceID>0</InstanceID>{arguments}</u:{action}>\
         </s:Body></s:Envelope>"
    );
    let headers = format!(
        "Content-Type: text/xml; charset=\"utf-8\"\r\nSOAPACTION: \"{service}#{action}\"\r\n"
    );
    match http::request(url, "POST", &headers, &body)? {
        (200, answer) => Ok(answer),
        (status, answer) => {
            let why = http::text(&answer, "errorDescription").filter(|why| !why.is_empty());
            Err(format!("the television refused: {}", why.unwrap_or_else(|| status.to_string())))
        }
    }
}

/// The type of a file, as televisions know it.
fn mime(path: &Path, kind: MediaKind) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match (kind, extension.as_str()) {
        (MediaKind::Video, "mkv") => "video/x-matroska",
        (MediaKind::Video, "mp4" | "m4v") => "video/mp4",
        (MediaKind::Video, "mov") => "video/quicktime",
        (MediaKind::Video, "avi" | "divx") => "video/x-msvideo",
        (MediaKind::Video, "webm") => "video/webm",
        (MediaKind::Video, "wmv" | "asf") => "video/x-ms-wmv",
        (MediaKind::Video, "flv") => "video/x-flv",
        (MediaKind::Video, "3gp") => "video/3gpp",
        (MediaKind::Video, "ts" | "m2ts" | "mts") => "video/vnd.dlna.mpeg-tts",
        (MediaKind::Video, _) => "video/mpeg",
        (MediaKind::Audio, "mp3") => "audio/mpeg",
        (MediaKind::Audio, "m4a" | "m4b" | "mp4") => "audio/mp4",
        (MediaKind::Audio, "aac") => "audio/aac",
        (MediaKind::Audio, "flac") => "audio/flac",
        (MediaKind::Audio, "wav") => "audio/wav",
        (MediaKind::Audio, "ogg" | "oga" | "opus") => "audio/ogg",
        (MediaKind::Audio, "wma") => "audio/x-ms-wma",
        (MediaKind::Audio, _) => "audio/mpeg",
        (MediaKind::Image, "jpg" | "jpeg") => "image/jpeg",
        (MediaKind::Image, "png") => "image/png",
        (MediaKind::Image, "gif") => "image/gif",
        (MediaKind::Image, "webp") => "image/webp",
        (MediaKind::Image, "bmp") => "image/bmp",
        _ => return None,
    })
}

/// The description of the file that goes with its address.
fn about(media: &Media, mime: &str, links: &Links) -> String {
    let class = match media.kind {
        MediaKind::Audio => "object.item.audioItem.musicTrack",
        MediaKind::Image => "object.item.imageItem.photo",
        _ => "object.item.videoItem.movie",
    };
    let size = std::fs::metadata(&media.path).map_or(0, |about| about.len());
    let duration = if media.duration > 0.0 {
        format!(" duration=\"{}.000\"", write_time(media.duration))
    } else {
        String::new()
    };
    // Each brand looks for the subtitles in its own place.
    let subtitles = links.subtitles.as_deref().map(escape).map(|link| {
        format!(
            "<res protocolInfo=\"http-get:*:text/srt:*\">{link}</res>\
             <sec:CaptionInfoEx sec:type=\"srt\">{link}</sec:CaptionInfoEx>\
             <sec:CaptionInfo sec:type=\"srt\">{link}</sec:CaptionInfo>"
        )
    });
    format!(
        "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
         xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" \
         xmlns:sec=\"http://www.sec.co.kr/\">\
         <item id=\"0\" parentID=\"-1\" restricted=\"1\"><dc:title>{}</dc:title>\
         <upnp:class>{class}</upnp:class>\
         <res protocolInfo=\"http-get:*:{mime}:{}\" size=\"{size}\"{duration}>{}</res>{}\
         </item></DIDL-Lite>",
        escape(&media.title),
        server::FEATURES,
        escape(&links.media),
        subtitles.unwrap_or_default(),
    )
}

/// As in "1:02:03".
fn write_time(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// `None` for what is not a time, such as "NOT_IMPLEMENTED".
fn read_time(text: &str) -> Option<f64> {
    let parts: Option<Vec<f64>> = text.trim().split(':').map(|part| part.parse().ok()).collect();
    let parts = parts.filter(|parts| parts.len() == 3 && parts.iter().all(|part| *part >= 0.0))?;
    Some(parts[0] * 3600.0 + parts[1] * 60.0 + parts[2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    #[test]
    fn times_go_and_come_back() {
        assert_eq!(write_time(3723.9), "1:02:03");
        assert_eq!(read_time("1:02:03"), Some(3723.0));
        assert_eq!(read_time("00:00:07.500"), Some(7.5));
        for wrong in ["NOT_IMPLEMENTED", "", "5", "1:2", "-1:00:00", "NaN:0:0"] {
            assert_eq!(read_time(wrong), None, "{wrong}");
        }
    }

    /// A television that writes down what it is told, and plays only if it takes the file.
    struct Fake {
        log: Vec<String>,
        state: &'static str,
        position: &'static str,
        takes: bool,
    }

    fn fake(takes: bool) -> (Tv, Arc<Mutex<Fake>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = listener.local_addr().unwrap();
        let state = Fake { log: Vec::new(), state: "STOPPED", position: "0:00:00", takes };
        let state = Arc::new(Mutex::new(state));
        let shared = state.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut head = String::new();
                while reader.read_line(&mut head).unwrap() > 2 {}
                let length = http::header(&head, "content-length").unwrap().parse().unwrap();
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let body = String::from_utf8(body).unwrap();
                let action = http::header(&head, "soapaction").unwrap();
                let action = action.trim_matches('"').rsplit('#').next().unwrap().to_string();
                let mut tv = shared.lock().unwrap();
                let mut answer = String::new();
                match action.as_str() {
                    "GetTransportInfo" => {
                        answer = format!("<CurrentTransportState>{}</CurrentTransportState>", tv.state);
                    }
                    "GetPositionInfo" => {
                        answer = format!(
                            "<TrackDuration>0:10:00</TrackDuration><RelTime>{}</RelTime>",
                            tv.position
                        );
                    }
                    "GetVolume" => answer = "<CurrentVolume>30</CurrentVolume>".into(),
                    "SetAVTransportURI" => {
                        let link = http::text(&body, "CurrentURI").unwrap();
                        if tv.takes {
                            let url = Url::parse(&link).unwrap();
                            let (_, text) = http::request(&url, "GET", "", "").unwrap();
                            tv.log.push(format!("took {text}"));
                        }
                    }
                    "Play" if tv.takes => tv.state = "PLAYING",
                    "Pause" => tv.state = "PAUSED_PLAYBACK",
                    "Stop" => tv.state = "STOPPED",
                    "Seek" => tv.log.push(http::text(&body, "Target").unwrap()),
                    "SetVolume" => tv.log.push(http::text(&body, "DesiredVolume").unwrap()),
                    _ => {}
                }
                if !action.starts_with("Get") {
                    tv.log.push(action);
                }
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{answer}", answer.len())
                    .unwrap();
            }
        });
        let url = |path: &str| Url { host, path: path.into() };
        let tv = Tv {
            name: "Fake".into(),
            model: String::new(),
            transport: url("/av"),
            volume: Some(url("/volume")),
        };
        (tv, state)
    }

    fn media(name: &str) -> Media {
        let path = std::env::temp_dir().join(format!("vitral-tv-{}-{name}", std::process::id()));
        std::fs::write(&path, "picture").unwrap();
        Media {
            path,
            title: "A & B".into(),
            kind: MediaKind::Video,
            duration: 600.0,
            subtitles: Some("text".into()),
        }
    }

    #[test]
    fn a_film_plays_moves_and_ends() {
        let (tv, state) = fake(true);
        let (sender, events) = mpsc::channel();
        let session = Session::new(tv, move |event| drop(sender.send(event)));
        let next = || events.recv_timeout(Duration::from_secs(5)).unwrap();
        let wait = |wanted: Phase| loop {
            match next() {
                Event::State { phase, position, .. } if phase == wanted => return position,
                Event::Failed(err) => panic!("{err}"),
                _ => {}
            }
        };
        assert_eq!(next(), Event::Volume(30));
        let film = media("film.mkv");
        session.play(film.clone(), 125.0);
        wait(Phase::Playing);
        session.pause(true);
        wait(Phase::Paused);
        for position in [200.0, 300.0, 400.0] {
            session.seek(position);
        }
        session.volume(40);
        session.pause(false);
        state.lock().unwrap().position = "0:09:55";
        assert_eq!(wait(Phase::Playing), 595.0);
        state.lock().unwrap().state = "STOPPED";
        assert_eq!(wait(Phase::Ended), 595.0);
        session.finish();
        let log = state.lock().unwrap().log.clone();
        let index = |what: &str| log.iter().position(|line| line == what).unwrap_or_else(|| panic!("{what}: {log:?}"));
        assert!(index("took picture") < index("Play"));
        assert!(index("Play") < index("0:02:05"));
        assert!(index("0:06:40") > index("Pause"));
        assert!(log.contains(&"40".to_string()));
        assert_eq!(log.last().map(String::as_str), Some("Stop"));
        std::fs::remove_file(film.path).unwrap();
    }

    #[test]
    fn the_state_tells_an_end_from_a_problem() {
        let home = "127.0.0.1".parse().unwrap();
        let playing = |started: bool, position: f64, waited: u64| Playing {
            media: media("state.mkv"),
            server: Server::start(home, home).unwrap(),
            since: Instant::now().checked_sub(Duration::from_secs(waited)).unwrap(),
            pending: None,
            started,
            position,
            duration: 600.0,
        };
        assert_eq!(advance(&mut playing(false, 0.0, 1), "STOPPED"), Ok(None));
        assert_eq!(advance(&mut playing(false, 0.0, 1), "PLAYING"), Ok(Some(Phase::Playing)));
        assert_eq!(advance(&mut playing(true, 100.0, 60), "STOPPED"), Ok(Some(Phase::Stopped)));
        assert_eq!(advance(&mut playing(true, 598.0, 60), "NO_MEDIA_PRESENT"), Ok(Some(Phase::Ended)));
        assert_eq!(advance(&mut playing(true, 10.0, 60), "TRANSITIONING"), Ok(None));
        let error = advance(&mut playing(false, 0.0, 13), "TRANSITIONING").unwrap_err();
        assert_eq!(error, "the television cannot reach this computer");
        std::fs::remove_file(media("state.mkv").path).unwrap();
    }

    #[test]
    fn a_file_is_described_for_every_brand() {
        let media = media("a.srt.mkv");
        let links = Links {
            media: "http://1.2.3.4:5/k.mkv".into(),
            subtitles: Some("http://1.2.3.4:5/k.srt".into()),
        };
        let about = about(&media, "video/x-matroska", &links);
        assert!(about.contains("<dc:title>A &amp; B</dc:title>"));
        assert!(about.contains("duration=\"0:10:00.000\">http://1.2.3.4:5/k.mkv</res>"));
        assert!(about.contains("<sec:CaptionInfoEx sec:type=\"srt\">http://1.2.3.4:5/k.srt<"));
        assert_eq!(mime(&media.path, media.kind), Some("video/x-matroska"));
        assert_eq!(mime(Path::new("a.svg"), MediaKind::Image), None);
        std::fs::remove_file(media.path).unwrap();
    }
}
