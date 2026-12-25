// Hands one file to one television, and nothing else to anybody.
// SPDX-License-Identifier: GPL-3.0-or-later

use super::http::header;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What the television is allowed to do: go to any byte of the file.
pub const FEATURES: &str =
    "DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000";

struct Shared {
    /// The only one that is answered.
    client: IpAddr,
    file: Mutex<Option<Served>>,
    requested: AtomicBool,
    closed: AtomicBool,
}

#[derive(Clone)]
struct Served {
    /// Impossible to guess, and different for each file.
    key: String,
    path: PathBuf,
    mime: &'static str,
    subtitles: Option<Arc<Vec<u8>>>,
}

pub struct Server {
    address: SocketAddr,
    shared: Arc<Shared>,
}

/// Where the television finds the file and its subtitles.
#[derive(Clone, Debug)]
pub struct Links {
    pub media: String,
    pub subtitles: Option<String>,
}

impl Server {
    /// Listens on `local`, the address of this computer that `client` can reach.
    pub fn start(local: IpAddr, client: IpAddr) -> Result<Self, String> {
        let failed = |err: std::io::Error| format!("cannot offer the file on the network: {err}");
        let listener = TcpListener::bind((local, 0)).map_err(failed)?;
        let address = listener.local_addr().map_err(failed)?;
        let shared = Arc::new(Shared {
            client,
            file: Mutex::new(None),
            requested: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        });
        let served = shared.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if served.closed.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                if stream.peer_addr().map(|peer| peer.ip()).ok() != Some(served.client) {
                    continue;
                }
                let shared = served.clone();
                std::thread::spawn(move || drop(answer(stream, &shared)));
            }
        });
        Ok(Self { address, shared })
    }

    /// Offers this file in place of the one before.
    pub fn offer(&self, path: &Path, mime: &'static str, subtitles: Option<String>) -> Links {
        let key = random_key();
        let kind = path.extension().and_then(|kind| kind.to_str()).unwrap_or("bin");
        let kind: String = kind.chars().filter(char::is_ascii_alphanumeric).collect();
        let link = |kind: &str| format!("http://{}/{key}.{kind}", self.address);
        let links = Links {
            media: link(&kind.to_lowercase()),
            subtitles: subtitles.is_some().then(|| link("srt")),
        };
        self.shared.requested.store(false, Ordering::Relaxed);
        let subtitles = subtitles.map(|text| Arc::new(text.into_bytes()));
        let served = Served { key, path: path.into(), mime, subtitles };
        *self.shared.file.lock().unwrap() = Some(served);
        links
    }

    /// Whether the television came for the file.
    pub fn requested(&self) -> bool {
        self.shared.requested.load(Ordering::Relaxed)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Relaxed);
        self.shared.file.lock().unwrap().take();
        // Wakes the thread up, which then notices.
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_secs(1));
    }
}

fn random_key() -> String {
    use std::hash::{BuildHasher, RandomState};
    // Each of them takes new random keys from the system.
    (0..2).map(|_| format!("{:016x}", RandomState::new().hash_one(0))).collect()
}

/// The first and the last byte that a `Range` header asks for, both included.
fn range(value: &str, length: u64) -> Option<(u64, u64)> {
    let (first, last) = value.trim().strip_prefix("bytes=")?.split_once('-')?;
    let end = length.checked_sub(1)?;
    let (first, last) = match (first.trim(), last.trim()) {
        ("", count) => (length.saturating_sub(count.parse().ok()?), end),
        (first, "") => (first.parse().ok()?, end),
        (first, last) => (first.parse().ok()?, last.parse::<u64>().ok()?.min(end)),
    };
    (first <= last).then_some((first, last))
}

fn answer(mut stream: TcpStream, shared: &Shared) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    // A paused television stops reading for as long as it likes.
    let mut head = String::new();
    {
        let mut reader = BufReader::new((&stream).take(16 * 1024));
        while reader.read_line(&mut head)? > 2 {}
    }
    let mut words = head.split_whitespace();
    let (method, path) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
    let served = shared.file.lock().unwrap().clone();
    let asked = path.trim_start_matches('/').rsplit_once('.');
    let found = served.filter(|served| asked.is_some_and(|(key, _)| key == served.key));
    let refuse = |stream: &mut TcpStream, status: &str| {
        write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
    };
    let Some(served) = found else { return refuse(&mut stream, "404 Not Found") };
    if method != "GET" && method != "HEAD" {
        return refuse(&mut stream, "405 Method Not Allowed");
    }

    if asked.is_some_and(|(_, kind)| kind == "srt") {
        let Some(text) = &served.subtitles else { return refuse(&mut stream, "404 Not Found") };
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/x-subrip; charset=utf-8\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n",
            text.len()
        )?;
        return if method == "GET" { stream.write_all(text) } else { Ok(()) };
    }

    shared.requested.store(true, Ordering::Relaxed);
    let Ok(mut file) = File::open(&served.path) else {
        return refuse(&mut stream, "404 Not Found");
    };
    let length = file.metadata()?.len();
    let asked = header(&head, "range");
    let part = match asked.map(|value| range(value, length)) {
        Some(None) => return refuse(&mut stream, "416 Range Not Satisfiable"),
        Some(part) => part,
        None => None,
    };
    let (first, count) = part.map_or((0, length), |(first, last)| (first, last - first + 1));
    let status = if part.is_some() { "206 Partial Content" } else { "200 OK" };
    let mut lines = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {}\r\nContent-Length: {count}\r\n\
         Accept-Ranges: bytes\r\ntransferMode.dlna.org: {}\r\n\
         contentFeatures.dlna.org: {FEATURES}\r\nConnection: close\r\n",
        served.mime,
        if served.mime.starts_with("image/") { "Interactive" } else { "Streaming" },
    );
    if part.is_some() {
        lines += &format!("Content-Range: bytes {first}-{}/{length}\r\n", first + count - 1);
    }
    if served.subtitles.is_some() {
        // How the ones of Samsung ask for them.
        lines += &format!("CaptionInfo.sec: http://{}/{}.srt\r\n", stream.local_addr()?, served.key);
    }
    lines += "\r\n";
    stream.write_all(lines.as_bytes())?;
    if method == "HEAD" {
        return Ok(());
    }
    file.seek(SeekFrom::Start(first))?;
    let mut rest = file.take(count);
    let mut part = vec![0; 256 * 1024];
    loop {
        let size = rest.read(&mut part)?;
        if size == 0 || shared.closed.load(Ordering::Relaxed) {
            return Ok(());
        }
        stream.write_all(&part[..size])?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_understood() {
        assert_eq!(range("bytes=0-", 10), Some((0, 9)));
        assert_eq!(range("bytes=2-4", 10), Some((2, 4)));
        assert_eq!(range("bytes=2-99", 10), Some((2, 9)));
        assert_eq!(range("bytes=-3", 10), Some((7, 9)));
        for wrong in ["bytes=10-", "bytes=5-2", "bytes=a-b", "lines=0-", "bytes=-0"] {
            assert_eq!(range(wrong, 10), None, "{wrong}");
        }
        assert_eq!(range("bytes=0-", 0), None);
    }

    fn ask(link: &str, method: &str, headers: &str) -> String {
        let url = super::super::http::Url::parse(link).unwrap();
        let mut stream = TcpStream::connect(url.host).unwrap();
        // It fails when the other side hangs up at once.
        let _ = write!(stream, "{method} {} HTTP/1.1\r\n{headers}\r\n", url.path);
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer
    }

    #[test]
    fn only_the_offered_file_is_served() {
        let file = std::env::temp_dir().join(format!("vitral-cast-{}.MKV", std::process::id()));
        std::fs::write(&file, "0123456789").unwrap();
        let home: IpAddr = "127.0.0.1".parse().unwrap();
        let server = Server::start(home, home).unwrap();
        let links = server.offer(&file, "video/x-matroska", Some("hola".into()));
        assert!(links.media.ends_with(".mkv") && !server.requested());

        let whole = ask(&links.media, "GET", "");
        assert!(whole.starts_with("HTTP/1.1 200") && whole.ends_with("\r\n\r\n0123456789"), "{whole}");
        assert!(whole.contains("CaptionInfo.sec: http://127.0.0.1"));
        assert!(server.requested());
        let part = ask(&links.media, "GET", "Range: bytes=3-5\r\n");
        assert!(part.starts_with("HTTP/1.1 206") && part.ends_with("\r\n\r\n345"), "{part}");
        assert!(part.contains("Content-Range: bytes 3-5/10"));
        assert!(ask(&links.media, "GET", "Range: bytes=30-\r\n").contains(" 416 "));
        assert!(ask(&links.media, "HEAD", "").ends_with("\r\n\r\n"));
        assert!(ask(&links.media, "POST", "").contains(" 405 "));
        assert!(ask(links.subtitles.as_ref().unwrap(), "GET", "").ends_with("hola"));
        let other = links.media.rsplit_once('/').unwrap().0;
        assert!(ask(&format!("{other}/../etc/passwd"), "GET", "").contains(" 404 "));

        // A new file takes the place of the last one.
        let next = server.offer(&file, "video/x-matroska", None);
        assert!(ask(&links.media, "GET", "").contains(" 404 "));
        assert!(ask(&next.media, "GET", "").contains(" 200 "));

        // Another device of the network gets nothing.
        let closed = Server::start(home, "10.9.9.9".parse().unwrap()).unwrap();
        let link = closed.offer(&file, "video/x-matroska", None).media;
        assert_eq!(ask(&link, "GET", ""), "");
        std::fs::remove_file(file).unwrap();
    }
}
