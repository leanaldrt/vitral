// OpenSubtitles REST API client (search + download).
// SPDX-License-Identifier: GPL-3.0-or-later

use serde::Deserialize;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::process::Stdio;

const API: &str = "https://api.opensubtitles.com/api/v1";
const USER_AGENT: &str = concat!("Vitral v", env!("CARGO_PKG_VERSION"));

pub const LANGUAGES: &[(&str, &str)] = &[
    ("es", "Spanish"),
    ("en", "English"),
    ("pt-BR", "Portuguese (Brazil)"),
    ("pt-PT", "Portuguese"),
    ("fr", "French"),
    ("de", "German"),
    ("it", "Italian"),
    ("ru", "Russian"),
    ("ja", "Japanese"),
    ("zh-CN", "Chinese (Simplified)"),
    ("ar", "Arabic"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("tr", "Turkish"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct SubtitleResult {
    pub file_id: i64,
    pub language: String,
    pub release: String,
    pub downloads: i64,
    pub file_name: String,
    /// Made for this very file, so its times fit.
    pub exact: bool,
}

#[derive(Deserialize)]
struct SearchResponse {
    #[serde(default)]
    data: Vec<SearchItem>,
}

#[derive(Deserialize)]
struct SearchItem {
    attributes: Attributes,
}

/// The service sends `null` for what it does not know, hence the options.
#[derive(Deserialize)]
struct Attributes {
    language: Option<String>,
    download_count: Option<i64>,
    release: Option<String>,
    moviehash_match: Option<bool>,
    #[serde(default)]
    files: Vec<FileEntry>,
}

#[derive(Deserialize)]
struct FileEntry {
    file_id: i64,
    file_name: Option<String>,
}

#[derive(Deserialize)]
struct DownloadResponse {
    #[serde(default)]
    link: String,
}

#[derive(Deserialize)]
struct Refusal {
    message: Option<String>,
    #[serde(default)]
    errors: Vec<String>,
}

/// What to look for, read from a file name or from what the user typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub title: String,
    pub year: Option<u32>,
    /// Season and episode.
    pub episode: Option<(u32, u32)>,
}

impl Query {
    /// Release names go on with the quality and the group, which would match nothing:
    /// "The.Show.S01E02.1080p.WEB.x264-GRP" is episode 2 of season 1 of "The Show".
    pub fn parse(text: &str) -> Self {
        let spaced: String = text
            .chars()
            .map(|c| if matches!(c, '.' | '_' | '[' | ']' | '(' | ')' | '{' | '}') { ' ' } else { c })
            .collect();
        let mut query = Self::default();
        let mut title: Vec<&str> = Vec::new();
        for word in spaced.split_whitespace() {
            if let Some(episode) = episode(word) {
                query.episode = Some(episode);
                break;
            }
            if !title.is_empty() && is_release_tag(word) {
                break;
            }
            title.push(word);
        }
        // A year at the end is the release date. A title can be a year itself.
        let year = title.last().and_then(|word| word.parse().ok());
        if let Some(year) = year.filter(|year| title.len() > 1 && (1900..=2100).contains(year)) {
            title.pop();
            query.year = Some(year);
        }
        query.title = title.join(" ").trim_matches(|c: char| c == '-' || c == ' ').to_string();
        query
    }

    /// Reads what the user typed over the `suggested` text. Any word may belong
    /// to the title then, so only an episode at the end is taken apart.
    pub fn typed(text: &str, suggested: &Self) -> Self {
        let text = text.trim();
        if text == suggested.to_string() {
            return suggested.clone();
        }
        let last = text.rsplit_once(char::is_whitespace);
        let (title, episode) = match last.and_then(|(title, word)| Some((title, episode(word)?))) {
            Some((title, episode)) => (title.trim_end(), Some(episode)),
            None => (text, None),
        };
        Self {
            title: title.into(),
            year: None,
            episode,
        }
    }
}

impl std::fmt::Display for Query {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.title)?;
        if let Some(year) = self.year {
            write!(f, " {year}")?;
        }
        if let Some((season, episode)) = self.episode {
            write!(f, " S{season:02}E{episode:02}")?;
        }
        Ok(())
    }
}

/// Reads "S01E02" and "1x02".
fn episode(word: &str) -> Option<(u32, u32)> {
    let word = word.to_ascii_lowercase();
    let (season, rest) = match word.strip_prefix('s') {
        Some(rest) => rest.split_once('e')?,
        None => word.split_once('x')?,
    };
    // Two episodes in one file: the first one is enough to find it.
    let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    let (season, episode) = (season.parse().ok()?, rest[..digits].parse().ok()?);
    // "1920x1080" is a size.
    (season < 100 && episode < 1000).then_some((season, episode))
}

fn is_release_tag(word: &str) -> bool {
    const TAGS: &[&str] = &[
        "2160p", "1440p", "1080p", "1080i", "720p", "576p", "480p", "4k", "uhd", "hdr", "hdr10",
        "bluray", "blu-ray", "bdrip", "brrip", "web", "web-dl", "webrip", "hdtv", "hdrip",
        "dvdrip", "dvd", "remux", "x264", "x265", "h264", "h265", "hevc", "xvid", "av1", "10bit",
        "aac", "ac3", "dts", "remastered", "extended", "unrated", "repack", "proper", "multi",
    ];
    let word = word.to_ascii_lowercase();
    let stem = word.split('-').next().unwrap_or_default();
    TAGS.contains(&word.as_str()) || TAGS.contains(&stem)
}

/// The service's fingerprint of a video: its size plus the sum of the first and
/// last 64 KiB as 64-bit numbers. Smaller files have none.
pub fn movie_hash(path: &Path) -> Option<String> {
    const BLOCK: u64 = 64 * 1024;
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    if size < BLOCK {
        return None;
    }
    let mut hash = size;
    let mut block = vec![0; BLOCK as usize];
    for start in [0, size - BLOCK] {
        file.seek(SeekFrom::Start(start)).ok()?;
        file.read_exact(&mut block).ok()?;
        for number in block.chunks_exact(8) {
            let number = u64::from_le_bytes(number.try_into().ok()?);
            hash = hash.wrapping_add(number);
        }
    }
    Some(format!("{hash:016x}"))
}

pub struct Client {
    base: String,
    api_key: String,
}

impl Client {
    pub fn new(api_key: &str) -> Self {
        Self {
            base: API.into(),
            api_key: api_key.trim().into(),
        }
    }

    /// Subtitles made for this very file come first, then the most downloaded.
    pub fn search(
        &self,
        query: &Query,
        hash: Option<&str>,
        language: &str,
    ) -> Result<Vec<SubtitleResult>, String> {
        let mut results = parse_search(&self.request(&search_path(query, hash, language), None)?)?;
        if let Some(year) = query.year {
            // The number may belong to the title, and file names are often a year off.
            for title in [format!("{} {year}", query.title), query.title.clone()] {
                if !results.is_empty() {
                    break;
                }
                let query = Query {
                    title,
                    year: None,
                    episode: query.episode,
                };
                results = parse_search(&self.request(&search_path(&query, hash, language), None)?)?;
            }
        }
        Ok(results)
    }

    /// Fetches one subtitle file into `destination`.
    pub fn download(&self, file_id: i64, destination: &Path) -> Result<(), String> {
        let payload = format!("{{\"file_id\":{file_id},\"sub_format\":\"srt\"}}");
        let link = parse_download(&self.request("/download", Some(&payload))?)?;
        // Goes to another server, which must not see the key.
        let (status, _, body) = curl(&format!("url = {}\nlocation\n", quoted(&link)))?;
        if !(200..300).contains(&status) {
            return Err(format!("the subtitle download failed (HTTP {status})"));
        }
        if !body.windows(3).any(|bytes| bytes == b"-->") {
            return Err("OpenSubtitles sent something that is not a subtitle file".into());
        }
        std::fs::write(destination, body)
            .map_err(|err| format!("cannot write {}: {err}", destination.display()))
    }

    /// Returns the subtitle that fits best, saved in `destination`.
    pub fn download_best(
        &self,
        query: &Query,
        hash: Option<&str>,
        language: &str,
        destination: &Path,
    ) -> Result<SubtitleResult, String> {
        let results = self.search(query, hash, language)?;
        let best = results
            .into_iter()
            .next()
            .ok_or_else(|| "no subtitles found for that language".to_string())?;
        self.download(best.file_id, destination)?;
        Ok(best)
    }

    fn request(&self, path: &str, payload: Option<&str>) -> Result<Vec<u8>, String> {
        if self.api_key.is_empty() {
            return Err("missing API key".into());
        }
        let mut url = format!("{}{path}", self.base);
        for _ in 0..3 {
            let mut config = format!("url = {}\n", quoted(&url));
            let mut headers = vec![
                format!("Api-Key: {}", self.api_key),
                format!("User-Agent: {USER_AGENT}"),
                "Accept: application/json".into(),
            ];
            if let Some(payload) = payload {
                headers.push("Content-Type: application/json".into());
                config.push_str(&format!("data = {}\n", quoted(payload)));
            }
            for header in headers {
                config.push_str(&format!("header = {}\n", quoted(&header)));
            }
            let (status, redirect, body) = curl(&config)?;
            match status {
                200..=299 => return Ok(body),
                // Followed here and not by curl, which would hand the key to
                // whatever server the answer names.
                300..=399 if redirect.starts_with(&self.base) => url = redirect,
                _ => return Err(refusal(status, &body)),
            }
        }
        Err("OpenSubtitles keeps redirecting the request".into())
    }
}

/// The service redirects any request whose parameters are not in lower case and
/// alphabetical order.
fn search_path(query: &Query, hash: Option<&str>, language: &str) -> String {
    let mut parameters = vec![
        ("languages", language.trim().to_lowercase()),
        ("order_by", "download_count".into()),
        ("query", query.title.to_lowercase()),
    ];
    if let Some(hash) = hash {
        parameters.push(("moviehash", hash.into()));
    }
    if let Some((season, episode)) = query.episode {
        parameters.push(("season_number", season.to_string()));
        parameters.push(("episode_number", episode.to_string()));
    }
    if let Some(year) = query.year {
        parameters.push(("year", year.to_string()));
    }
    parameters.sort();
    let parameters: Vec<String> = parameters
        .iter()
        .map(|(name, value)| format!("{name}={}", encode(value)))
        .collect();
    format!("/subtitles?{}", parameters.join("&"))
}

fn parse_search(body: &[u8]) -> Result<Vec<SubtitleResult>, String> {
    let response: SearchResponse = serde_json::from_slice(body)
        .map_err(|err| format!("cannot read the OpenSubtitles answer: {err}"))?;
    let mut results: Vec<SubtitleResult> = response
        .data
        .into_iter()
        .filter_map(|item| {
            let attributes = item.attributes;
            let file = attributes.files.into_iter().next()?;
            Some(SubtitleResult {
                file_id: file.file_id,
                language: attributes.language.unwrap_or_default(),
                release: attributes.release.unwrap_or_default(),
                downloads: attributes.download_count.unwrap_or_default(),
                file_name: file.file_name.unwrap_or_default(),
                exact: attributes.moviehash_match.unwrap_or_default(),
            })
        })
        .collect();
    results.sort_by_key(|result| std::cmp::Reverse((result.exact, result.downloads)));
    Ok(results)
}

fn parse_download(body: &[u8]) -> Result<String, String> {
    let response: DownloadResponse = serde_json::from_slice(body)
        .map_err(|err| format!("cannot read the OpenSubtitles answer: {err}"))?;
    if response.link.is_empty() {
        return Err("OpenSubtitles returned no download link".into());
    }
    Ok(response.link)
}

/// The reason the service gives, such as a wrong key or a used up daily quota.
fn refusal(status: u16, body: &[u8]) -> String {
    let reason = serde_json::from_slice::<Refusal>(body)
        .ok()
        .and_then(|refusal| refusal.message.or_else(|| refusal.errors.into_iter().next()));
    match (status, reason) {
        (401 | 403, Some(reason)) => format!("OpenSubtitles rejected the API key: {reason}"),
        (401 | 403, None) => "OpenSubtitles rejected the API key".into(),
        (_, Some(reason)) => format!("OpenSubtitles: {reason}"),
        (429, None) => "OpenSubtitles: too many requests, try again in a moment".into(),
        (_, None) => format!("OpenSubtitles failed (HTTP {status})"),
    }
}

/// Runs curl and returns the status, where a redirect leads, and the body. The
/// request goes through its standard input: other programs can read the command
/// line of a process, and the request holds the key.
fn curl(config: &str) -> Result<(u16, String, Vec<u8>), String> {
    let mut child = crate::platform::curl_command()
        .args(["-q", "-sS", "--compressed", "--connect-timeout", "15", "--max-time", "60"])
        .args(["-w", "\n%{http_code} %{redirect_url}", "--config", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("cannot run curl: {err}"))?;
    // Dropping the pipe tells curl that the request is complete.
    let sent = child
        .stdin
        .take()
        .map_or(Ok(()), |mut stdin| stdin.write_all(config.as_bytes()));
    let output = child
        .wait_with_output()
        .map_err(|err| format!("cannot run curl: {err}"))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(format!("cannot reach OpenSubtitles: {}", reason.trim()));
    }
    sent.map_err(|err| format!("cannot run curl: {err}"))?;
    let mut body = output.stdout;
    let end = body.iter().rposition(|byte| *byte == b'\n').unwrap_or_default();
    let tail = String::from_utf8_lossy(&body[end..]).trim().to_string();
    body.truncate(end);
    let (status, redirect) = tail.split_once(' ').unwrap_or((&tail, ""));
    let status = status.parse().map_err(|_| "curl gave no answer".to_string())?;
    Ok((status, redirect.to_string(), body))
}

/// A value for curl's config file.
fn quoted(value: &str) -> String {
    let mut quoted = String::from("\"");
    for c in value.chars() {
        match c {
            '"' | '\\' => quoted.extend(['\\', c]),
            // A line break would start another option.
            '\r' | '\n' => {}
            _ => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

fn encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char)
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// Serves one canned answer per request and returns what was asked.
    fn serve(answers: Vec<(&'static str, String)>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let address = base.clone();
        let server = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for (status, body) in answers {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream);
                let (mut request, mut length) = (String::new(), 0);
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    if line.trim().is_empty() {
                        break;
                    }
                    request.push_str(&line);
                }
                let mut payload = vec![0; length];
                reader.read_exact(&mut payload).unwrap();
                request.push_str(&String::from_utf8(payload).unwrap());
                requests.push(request);
                let body = body.replace("BASE", &address);
                let (status, extra) = status.split_once('|').unwrap_or((status, ""));
                let extra = extra.replace("BASE", &address);
                write!(
                    reader.get_mut(),
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
            requests
        });
        (base, server)
    }

    fn client(base: String) -> Client {
        Client {
            base,
            api_key: "se\"cret".into(),
        }
    }

    const FOUND: &str = r#"{"data": [
        {"attributes": {"language": "es", "download_count": 1234, "release": "Popular",
          "moviehash_match": false, "files": [{"file_id": 987, "file_name": null}]}},
        {"attributes": {"language": "es", "download_count": 3, "release": null,
          "moviehash_match": true, "files": [{"file_id": 5, "file_name": "Exact.srt"}]}},
        {"attributes": {"language": "en", "download_count": 5, "release": "Empty", "files": []}}
    ]}"#;

    #[test]
    fn the_best_subtitle_is_found_and_saved() {
        let subtitle = "1\n00:00:01,000 --> 00:00:02,000\nHola\n";
        let (base, server) = serve(vec![
            ("301 Moved|Location: BASE/moved\r\n", String::new()),
            ("200 OK", FOUND.into()),
            ("200 OK", r#"{"link": "BASE/file", "remaining": 4}"#.into()),
            ("200 OK", subtitle.into()),
        ]);
        let path = std::env::temp_dir().join(format!("vitral-osub-{}.srt", std::process::id()));
        let query = Query::parse("The.Show.S01E02.1080p");
        let best = client(base).download_best(&query, Some("00ff"), "pt-BR", &path);
        let saved = std::fs::read_to_string(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(best.unwrap().file_id, 5, "the one for this very file");
        assert_eq!(saved.unwrap(), subtitle);

        let requests = server.join().unwrap();
        assert!(
            requests[0].starts_with(
                "GET /subtitles?episode_number=2&languages=pt-br&moviehash=00ff\
                 &order_by=download_count&query=the+show&season_number=1 "
            ),
            "{}",
            requests[0]
        );
        assert!(requests[1].starts_with("GET /moved "));
        assert!(requests[2].starts_with("POST /download "));
        assert!(requests[2].ends_with(r#"{"file_id":5,"sub_format":"srt"}"#));
        for request in &requests[..3] {
            assert!(request.contains("Api-Key: se\"cret\r\n"));
        }
        assert!(!requests[3].contains("Api-Key"), "the file server must not see the key");
    }

    #[test]
    fn a_wrong_year_does_not_hide_the_results() {
        let nothing = || ("200 OK", r#"{"data": []}"#.to_string());
        let (base, server) = serve(vec![nothing(), nothing(), ("200 OK", FOUND.into())]);
        let results = client(base).search(&Query::parse("Movie 2023"), None, "es").unwrap();
        assert_eq!(results.len(), 2);
        let requests = server.join().unwrap();
        assert!(requests[0].contains("year=2023"));
        // The number can be part of the title, as in "Blade Runner 2049".
        assert!(requests[1].contains("query=movie+2023 "), "{}", requests[1]);
        assert!(requests[2].contains("query=movie "), "{}", requests[2]);
        assert!(!requests[1].contains("year") && !requests[2].contains("year"));
    }

    #[test]
    fn a_refusal_says_why() {
        let (base, server) = serve(vec![
            ("403 Forbidden", r#"{"message": "You cannot consume this service"}"#.into()),
            ("406 Not Acceptable", r#"{"message": "You have downloaded your allowed 5"}"#.into()),
            ("502 Bad Gateway", "<html>".into()),
        ]);
        let client = client(base);
        let search = || client.search(&Query::parse("Movie"), None, "es").unwrap_err();
        assert!(search().contains("rejected the API key: You cannot consume"));
        let quota = client.download(1, Path::new("unused")).unwrap_err();
        assert!(quota.contains("your allowed 5"), "{quota}");
        assert!(search().contains("HTTP 502"));
        server.join().unwrap();
    }

    #[test]
    fn something_else_than_a_subtitle_is_not_saved() {
        let (base, server) = serve(vec![
            ("200 OK", r#"{"link": "BASE/file"}"#.into()),
            ("200 OK", "<html>expired</html>".into()),
        ]);
        let path = std::env::temp_dir().join(format!("vitral-bad-{}.srt", std::process::id()));
        assert!(client(base).download(1, &path).is_err());
        assert!(!path.exists());
        server.join().unwrap();
    }

    #[test]
    fn queries_come_from_release_names() {
        let parse = |text| {
            let query = Query::parse(text);
            (query.title, query.year, query.episode)
        };
        assert_eq!(parse("The.Show.S01E02.1080p.WEB.x264-GRP"), ("The Show".into(), None, Some((1, 2))));
        assert_eq!(parse("Show 3x07 Title"), ("Show".into(), None, Some((3, 7))));
        assert_eq!(parse("A_Movie_(2019)_[1080p]"), ("A Movie".into(), Some(2019), None));
        assert_eq!(parse("Blade.Runner.2049.2017.UHD"), ("Blade Runner 2049".into(), Some(2017), None));
        assert_eq!(parse("1917.2019.BluRay"), ("1917".into(), Some(2019), None));
        assert_eq!(parse("2012 Doomsday"), ("2012 Doomsday".into(), None, None));
        assert_eq!(parse("Holiday 1920x1080"), ("Holiday 1920x1080".into(), None, None));
        assert_eq!(parse("Amélie"), ("Amélie".into(), None, None));
        assert_eq!(Query::parse("the.show.s1e2.720p").to_string(), "the show S01E02");
    }

    #[test]
    fn typed_words_are_searched_as_they_are() {
        let suggested = Query::parse("The.Show.2019.1080p");
        for text in ["Charlotte's Web", "Blade Runner 2049", "The Show 2020"] {
            let query = Query::typed(text, &suggested);
            assert_eq!((query.title.as_str(), query.year, query.episode), (text, None, None));
        }
        let episode = Query::typed(" Proper Web 1x02 ", &suggested);
        assert_eq!((episode.title.as_str(), episode.episode), ("Proper Web", Some((1, 2))));
        // Left as it was offered, the text still means what the file name said.
        assert_eq!(Query::typed("The Show 2019", &suggested), suggested);
    }

    #[test]
    fn the_hash_matches_its_definition() {
        let path = std::env::temp_dir().join(format!("vitral-hash-{}.bin", std::process::id()));
        // Every number is 1 in the first block and 2 in the last.
        let mut bytes = Vec::new();
        for value in [1u64, 2] {
            for _ in 0..8192 {
                bytes.extend(value.to_le_bytes());
            }
        }
        std::fs::write(&path, &bytes).unwrap();
        let hash = movie_hash(&path);
        std::fs::write(&path, b"short").unwrap();
        let short = movie_hash(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(hash, Some(format!("{:016x}", 131_072 + 8192 * 3)));
        assert_eq!(short, None);
    }

    #[test]
    fn encodes_queries() {
        assert_eq!(encode("the office"), "the+office");
        assert_eq!(encode("café & bar"), "caf%C3%A9+%26+bar");
    }
}
