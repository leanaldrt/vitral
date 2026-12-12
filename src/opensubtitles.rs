// OpenSubtitles REST API client (search + download).
// SPDX-License-Identifier: GPL-3.0-or-later

use serde::Deserialize;
use std::path::Path;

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

#[derive(Deserialize)]
struct Attributes {
    #[serde(default)]
    language: String,
    #[serde(default)]
    download_count: i64,
    #[serde(default)]
    release: String,
    #[serde(default)]
    files: Vec<FileEntry>,
}

#[derive(Deserialize)]
struct FileEntry {
    #[serde(default)]
    file_id: i64,
    #[serde(default)]
    file_name: String,
}

#[derive(Deserialize)]
struct DownloadResponse {
    #[serde(default)]
    link: String,
}

pub fn search(api_key: &str, query: &str, language: &str) -> Result<Vec<SubtitleResult>, String> {
    if api_key.trim().is_empty() {
        return Err("missing API key".into());
    }
    let url = format!(
        "https://api.opensubtitles.com/api/v1/subtitles?query={}&languages={}&order_by=download_count&order_direction=desc&per_page=25",
        encode(query.trim()),
        encode(language.trim())
    );
    let body = curl(&[
        "-H".into(),
        format!("Api-Key: {api_key}"),
        "-H".into(),
        "User-Agent: Vitral v0.1".into(),
        "-H".into(),
        "Accept: application/json".into(),
        url,
    ])?;
    parse_search(&body)
}

pub fn parse_search(body: &str) -> Result<Vec<SubtitleResult>, String> {
    let response: SearchResponse =
        serde_json::from_str(body).map_err(|err| format!("cannot parse OpenSubtitles response: {err}"))?;
    let mut results = Vec::new();
    for item in response.data {
        let Some(file) = item.attributes.files.first() else {
            continue;
        };
        results.push(SubtitleResult {
            file_id: file.file_id,
            language: item.attributes.language,
            release: item.attributes.release,
            downloads: item.attributes.download_count,
            file_name: file.file_name.clone(),
        });
    }
    Ok(results)
}

pub fn download_link(api_key: &str, file_id: i64) -> Result<String, String> {
    if api_key.trim().is_empty() {
        return Err("missing API key".into());
    }
    let payload = format!("{{\"file_id\":{file_id},\"sub_format\":\"srt\"}}");
    let body = curl(&[
        "-X".into(),
        "POST".into(),
        "-H".into(),
        format!("Api-Key: {api_key}"),
        "-H".into(),
        "User-Agent: Vitral v0.1".into(),
        "-H".into(),
        "Accept: application/json".into(),
        "-H".into(),
        "Content-Type: application/json".into(),
        "-d".into(),
        payload,
        "https://api.opensubtitles.com/api/v1/download".into(),
    ])?;
    parse_download(&body)
}

pub fn parse_download(body: &str) -> Result<String, String> {
    let response: DownloadResponse =
        serde_json::from_str(body).map_err(|err| format!("cannot parse download response: {err}"))?;
    if response.link.is_empty() {
        return Err("OpenSubtitles returned no download link".into());
    }
    Ok(response.link)
}

pub fn download_best(
    api_key: &str,
    query: &str,
    language: &str,
    destination: &Path,
) -> Result<(String, String), String> {
    let results = search(api_key, query, language)?;
    let first = results
        .first()
        .ok_or_else(|| "no subtitles found for that language".to_string())?;
    let link = download_link(api_key, first.file_id)?;
    download_to(&link, destination)?;
    Ok((first.release.clone(), first.language.clone()))
}

pub fn download_to(link: &str, destination: &Path) -> Result<(), String> {
    let output = crate::platform::command(crate::platform::helper_program("curl"))
        .args(["-sS", "--fail", "-L", "-o"])
        .arg(destination)
        .arg(link)
        .output()
        .map_err(|err| format!("cannot run curl: {err}"))?;
    if !output.status.success() {
        return Err(format!(
            "download failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

fn curl(arguments: &[String]) -> Result<String, String> {
    let output = crate::platform::command(crate::platform::helper_program("curl"))
        .arg("-sS")
        .arg("--fail")
        .arg("-L")
        .args(arguments)
        .output()
        .map_err(|err| format!("cannot run curl: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("OpenSubtitles request failed: {}", stderr.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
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

    #[test]
    fn parses_search_results() {
        let body = r#"{
          "data": [
            {
              "attributes": {
                "language": "es",
                "download_count": 1234,
                "release": "Movie.2024.1080p",
                "files": [{"file_id": 987, "file_name": "Movie.2024.es.srt"}]
              }
            },
            {
              "attributes": {
                "language": "en",
                "download_count": 5,
                "release": "Other",
                "files": []
              }
            }
          ]
        }"#;
        let results = parse_search(body).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].file_id, 987);
        assert_eq!(results[0].language, "es");
        assert_eq!(results[0].downloads, 1234);
        assert_eq!(results[0].file_name, "Movie.2024.es.srt");
    }

    #[test]
    fn parses_download_links() {
        let body = r#"{"link":"https://dl.opensubtitles.org/abc","file_name":"movie.es.srt"}"#;
        assert_eq!(
            parse_download(body).unwrap(),
            "https://dl.opensubtitles.org/abc"
        );
        assert!(parse_download(r#"{"link":""}"#).is_err());
    }

    #[test]
    fn encodes_queries() {
        assert_eq!(encode("the office"), "the+office");
        assert_eq!(encode("café & bar"), "caf%C3%A9+%26+bar");
    }
}
