// The little of HTTP and XML that talking to a television of the same network takes.
// SPDX-License-Identifier: GPL-3.0-or-later

use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(4);
/// More than any answer of a television takes.
const MAX_ANSWER: u64 = 1 << 20;

/// An address such as `http://192.168.1.20:8080/description.xml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub host: SocketAddr,
    pub path: String,
}

impl Url {
    /// Only plain HTTP to an IP address, which is what these devices use.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let scheme = text.get(..7).filter(|start| start.eq_ignore_ascii_case("http://"))?;
        let rest = &text[scheme.len()..];
        let (host, path) = match rest.find('/') {
            Some(at) => rest.split_at(at),
            None => (rest, "/"),
        };
        let host = host.parse().or_else(|_| host.parse().map(|ip: IpAddr| SocketAddr::new(ip, 80)));
        let safe = path.chars().all(|c| !c.is_whitespace() && !c.is_control());
        Some(Self { host: host.ok()?, path: path.into() }).filter(|_| safe)
    }

    /// Where `link` leads from here. Never to another device.
    pub fn join(&self, link: &str) -> Option<Self> {
        let link = link.trim();
        if link.contains("://") {
            return Self::parse(link).filter(|url| url.host.ip() == self.host.ip());
        }
        let path = if link.starts_with('/') {
            link.to_string()
        } else {
            let folder = self.path.rfind('/').map_or("/", |at| &self.path[..=at]);
            format!("{folder}{link}")
        };
        Self::parse(&format!("http://{}{path}", self.host))
    }
}

/// Sends a request and returns the status and the body.
pub fn request(url: &Url, method: &str, headers: &str, body: &str) -> Result<(u16, String), String> {
    let failed = |err: std::io::Error| {
        eprintln!("Vitral: no answer from {}: {err}", url.host);
        String::from("the television does not answer")
    };
    let mut stream = TcpStream::connect_timeout(&url.host, TIMEOUT).map_err(failed)?;
    stream.set_read_timeout(Some(TIMEOUT)).map_err(failed)?;
    stream.set_write_timeout(Some(TIMEOUT)).map_err(failed)?;
    let request = format!(
        "{method} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nUser-Agent: UPnP/1.0\r\n\
         {headers}Content-Length: {}\r\n\r\n{body}",
        url.path,
        url.host,
        body.len()
    );
    stream.write_all(request.as_bytes()).map_err(failed)?;
    let mut answer = Vec::new();
    let mut part = [0; 8192];
    // Some keep the connection open after the last byte.
    while !complete(&answer) {
        match stream.read(&mut part) {
            Ok(0) => break,
            Ok(count) => answer.extend_from_slice(&part[..count]),
            Err(err) if answer.is_empty() => return Err(failed(err)),
            Err(_) => break,
        }
        if answer.len() as u64 > MAX_ANSWER {
            return Err("the television answers too much".into());
        }
    }
    read_answer(&answer).ok_or_else(|| "the television gives a strange answer".into())
}

fn split(answer: &[u8]) -> Option<(String, &[u8])> {
    let at = answer.windows(4).position(|end| end == b"\r\n\r\n")?;
    Some((String::from_utf8_lossy(&answer[..at]).into_owned(), &answer[at + 4..]))
}

/// The value of a header, whatever the case of its name.
pub fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

fn chunked(head: &str) -> bool {
    header(head, "transfer-encoding").is_some_and(|kind| kind.to_lowercase().contains("chunked"))
}

fn complete(answer: &[u8]) -> bool {
    let Some((head, body)) = split(answer) else { return false };
    if chunked(&head) {
        return body.ends_with(b"0\r\n\r\n");
    }
    let length = header(&head, "content-length").and_then(|length| length.parse::<usize>().ok());
    length.is_some_and(|length| body.len() >= length)
}

fn read_answer(answer: &[u8]) -> Option<(u16, String)> {
    let (head, body) = split(answer)?;
    let status = head.split_whitespace().nth(1)?.parse().ok()?;
    let body = if chunked(&head) { join_chunks(body) } else { body.to_vec() };
    Some((status, String::from_utf8_lossy(&body).into_owned()))
}

fn join_chunks(mut body: &[u8]) -> Vec<u8> {
    let mut whole = Vec::new();
    while let Some(at) = body.windows(2).position(|end| end == b"\r\n") {
        let size = String::from_utf8_lossy(&body[..at]);
        let size = size.split(';').next().unwrap_or_default().trim();
        let Ok(size) = usize::from_str_radix(size, 16) else { break };
        let start = at + 2;
        let end = start.saturating_add(size).min(body.len());
        whole.extend_from_slice(&body[start..end]);
        if size == 0 || end + 2 > body.len() {
            break;
        }
        body = &body[end + 2..];
    }
    whole
}

/// What is inside every `name` element, whatever its prefix.
pub fn elements<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    let mut found = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('>') else { break };
        let tag = &rest[..end];
        let full = tag.split([' ', '\t', '\r', '\n', '/']).next().unwrap_or_default();
        if tag.starts_with('/') || full.rsplit(':').next() != Some(name) {
            continue;
        }
        rest = &rest[end + 1..];
        if tag.ends_with('/') {
            found.push("");
        } else if let Some(close) = rest.find(&format!("</{full}>")) {
            found.push(&rest[..close]);
            rest = &rest[close..];
        }
    }
    found
}

/// The text of the first `name` element.
pub fn text(xml: &str, name: &str) -> Option<String> {
    let text = elements(xml, name).first()?.trim();
    Some(
        text.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&#39;", "'")
            .replace("&amp;", "&"),
    )
}

pub fn escape(text: &str) -> String {
    text.chars()
        // XML has no way to write most of them.
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            '\'' => "&apos;".into(),
            other => other.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_stay_in_the_same_device() {
        let base = Url::parse("http://192.168.1.9:7676/dmr/desc.xml").unwrap();
        let join = |link: &str| base.join(link).map(|url| format!("{}{}", url.host, url.path));
        assert_eq!(join("/control/av").as_deref(), Some("192.168.1.9:7676/control/av"));
        assert_eq!(join("control").as_deref(), Some("192.168.1.9:7676/dmr/control"));
        assert_eq!(join("http://192.168.1.9:80/x").as_deref(), Some("192.168.1.9:80/x"));
        assert_eq!(join("http://10.0.0.1/x"), None);
        assert_eq!(join("/x HTTP/1.1\r\nEvil: 1"), None);
        assert_eq!(Url::parse("http://192.168.1.9").unwrap().path, "/");
        for wrong in ["https://192.168.1.9/", "http://tv.example/", "file:///etc", "", "héé"] {
            assert_eq!(Url::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn answers_are_read_whole_or_in_chunks() {
        let plain = b"HTTP/1.1 200 OK\r\ncontent-length: 4\r\n\r\nhola";
        assert!(complete(plain) && !complete(&plain[..plain.len() - 1]));
        assert_eq!(read_answer(plain), Some((200, "hola".into())));
        let parts = b"HTTP/1.1 500 Error\r\nTransfer-Encoding: Chunked\r\n\r\n2\r\nho\r\n2;x\r\nla\r\n0\r\n\r\n";
        assert!(complete(parts));
        assert_eq!(read_answer(parts), Some((500, "hola".into())));
        assert_eq!(join_chunks(b"ffffffffffffffff\r\nab"), b"ab");
        assert_eq!(read_answer(b"nonsense"), None);
    }

    #[test]
    fn elements_are_found_with_any_prefix() {
        let xml = "<?xml version=\"1.0\"?><s:Body><u:Vol xmlns:u=\"a\">7</u:Vol><Name> A &amp; B </Name><Empty/><Name>C</Name></s:Body>";
        assert_eq!(text(xml, "Vol").as_deref(), Some("7"));
        assert_eq!(text(xml, "Name").as_deref(), Some("A & B"));
        assert_eq!(elements(xml, "Name").len(), 2);
        assert_eq!(text(xml, "Empty").as_deref(), Some(""));
        assert_eq!(text(xml, "Nothing"), None);
        assert_eq!(text("<broken", "broken"), None);
        assert_eq!(escape("a<b> & \"c\"\u{1}"), "a&lt;b&gt; &amp; &quot;c&quot;");
    }
}
