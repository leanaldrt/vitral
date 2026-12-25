// New versions of Vitral: finding them, downloading their installer and running it.
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

const LATEST: &str = "https://api.github.com/repos/leanaldrt/vitral/releases/latest";
/// An installer from anywhere else is not one of Vitral.
const DOWNLOADS: &str = "https://github.com/leanaldrt/vitral/releases/download/";
pub const PAGE: &str = "https://github.com/leanaldrt/vitral/releases/latest";
const INSTALLER: &str = "Vitral-Setup-x86_64.exe";
/// The answer of GitHub takes a few KB.
const ANSWER_LIMIT: &str = "1000000";
pub const DAY: u64 = 24 * 60 * 60;

#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    url: String,
    size: u64,
    sha256: String,
}

/// Where to ask, and what the address of an installer begins with.
fn source() -> (String, String) {
    // Tests of the whole window answer from this computer. The application that
    // people install does not listen to this.
    #[cfg(debug_assertions)]
    if let Ok(server) = std::env::var("VITRAL_TEST_UPDATES") {
        return (format!("{server}latest.json"), server);
    }
    (LATEST.into(), DOWNLOADS.into())
}

/// The version that can replace this one, if there is one.
pub fn check() -> Result<Option<Update>, String> {
    let (latest, downloads) = source();
    let output = crate::platform::curl_command()
        .args(["-q", "-sS", "--fail", "-L", "--connect-timeout", "15", "--max-time", "30"])
        .args(["--max-filesize", ANSWER_LIMIT, "-A", "Vitral"])
        .args(["-H", "Accept: application/vnd.github+json", &latest])
        .output()
        .map_err(|err| format!("cannot run curl: {err}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let answer = String::from_utf8_lossy(&output.stdout);
    newer(&answer, env!("CARGO_PKG_VERSION"), &downloads)
}

fn newer(answer: &str, current: &str, downloads: &str) -> Result<Option<Update>, String> {
    let release: serde_json::Value =
        serde_json::from_str(answer).map_err(|err| format!("unexpected answer: {err}"))?;
    let tag = release["tag_name"].as_str().ok_or("the answer has no version")?;
    let version = tag.trim_start_matches('v');
    let latest = numbers(version).ok_or_else(|| format!("unknown version: {tag}"))?;
    if Some(latest) <= numbers(current) {
        return Ok(None);
    }
    let asset = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|asset| asset["name"] == INSTALLER)
        .ok_or_else(|| format!("version {version} has no installer"))?;
    let url = asset["browser_download_url"]
        .as_str()
        .filter(|url| url.starts_with(downloads))
        .ok_or("the installer is somewhere unexpected")?;
    let sha256 = asset["digest"]
        .as_str()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .filter(|hash| hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or("the installer has no SHA-256")?;
    Ok(Some(Update {
        version: version.into(),
        url: url.into(),
        size: asset["size"].as_u64().unwrap_or(0).max(1),
        sha256: sha256.to_ascii_lowercase(),
    }))
}

/// "1.2.3" as numbers, so that 0.10 comes after 0.9.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|part| part.parse().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

fn folder() -> PathBuf {
    crate::platform::data_dir().join("updates")
}

/// Drops the installers that already ran.
pub fn clean() {
    let _ = std::fs::remove_dir_all(folder());
}

/// Returns the installer, only once its SHA-256 is right.
pub fn download(
    update: &Update,
    cancel: &Arc<AtomicBool>,
    progress: &dyn Fn(f64),
) -> Result<PathBuf, String> {
    download_to(&folder(), update, cancel, progress)
}

fn download_to(
    folder: &Path,
    update: &Update,
    cancel: &Arc<AtomicBool>,
    progress: &dyn Fn(f64),
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder).map_err(|err| err.to_string())?;
    let partial = folder.join("installer.part");
    let told = |done: f64, _: &str| progress(done);
    crate::subs::download(&update.url, update.size, &partial, cancel, 0.0, 1.0, &told)?;
    crate::subs::check_sha256_cancellable(&partial, &update.sha256, Some(cancel))
        .map_err(|_| "the installer is not the one that was published".to_string())?;
    let installer = folder.join(format!("Vitral-Setup-{}.exe", update.version));
    std::fs::rename(&partial, &installer).map_err(|err| err.to_string())?;
    Ok(installer)
}

/// Whether the installer put this copy where it is. Any other one, such as the folder
/// that a build leaves, has to be replaced by hand.
pub fn installed() -> bool {
    #[cfg(debug_assertions)]
    if std::env::var_os("VITRAL_TEST_UPDATES").is_some() {
        return true;
    }
    std::env::current_exe()
        .is_ok_and(|exe| exe.with_file_name("unins000.exe").is_file())
}

/// Starts the installer, which waits for Vitral to close. Call it just before that.
pub fn install(installer: &Path, open_again: bool) -> Result<(), String> {
    crate::platform::command(installer)
        .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"])
        .arg(if open_again { "/REOPEN=1" } else { "/REOPEN=0" })
        .spawn()
        .map(drop)
        .map_err(|err| format!("cannot start the installer: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn answer(tag: &str, url: &str, digest: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","assets":[
                {{"name":"notes.txt","browser_download_url":"{DOWNLOADS}v1/notes.txt"}},
                {{"name":"{INSTALLER}","size":3,"digest":{digest},"browser_download_url":"{url}"}}]}}"#
        )
    }

    #[test]
    fn only_a_later_version_with_a_known_installer_counts() {
        let url = format!("{DOWNLOADS}v0.10.0/{INSTALLER}");
        let digest = format!("\"sha256:{HASH}\"");
        let good = answer("v0.10.0", &url, &digest);
        let update = newer(&good, "0.9.3", DOWNLOADS).unwrap().unwrap();
        assert_eq!((update.version.as_str(), update.size), ("0.10.0", 3));
        assert_eq!(newer(&good, "0.10.0", DOWNLOADS), Ok(None));
        assert_eq!(newer(&good, "1.0.0", DOWNLOADS), Ok(None));

        for bad in [
            answer("v0.10.0", "https://invalid.test/setup.exe", &digest),
            answer("v0.10.0", &url, "null"),
            answer("v0.10.0", &url, "\"sha256:12\""),
            answer("nightly", &url, &digest),
            r#"{"tag_name":"v2.0.0","assets":[]}"#.into(),
            "<html>".into(),
        ] {
            assert!(newer(&bad, "0.9.3", DOWNLOADS).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_changed_installer_is_not_kept() {
        let dir = std::env::temp_dir().join(format!("vitral-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("served.exe");
        std::fs::write(&file, "abc").unwrap();
        let update = Update {
            version: "9.0.0".into(),
            url: format!("file:///{}", file.to_string_lossy().replace('\\', "/").trim_start_matches('/')),
            size: 3,
            sha256: HASH.into(),
        };
        let (kept, cancel) = (dir.join("kept"), Arc::new(AtomicBool::new(false)));
        let installer = download_to(&kept, &update, &cancel, &|_| ()).unwrap();
        assert_eq!(std::fs::read(&installer).unwrap(), b"abc");
        std::fs::remove_file(installer).unwrap();
        std::fs::write(&file, "abd").unwrap();
        assert!(download_to(&kept, &update, &cancel, &|_| ()).is_err());
        assert_eq!(std::fs::read_dir(&kept).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Otherwise an update would offer itself again after it is installed.
    #[test]
    fn the_installer_has_the_version_of_the_application() {
        let script = include_str!("../installer/vitral.iss");
        let version = format!("#define MyAppVersion \"{}\"", env!("CARGO_PKG_VERSION"));
        assert!(script.contains(&version), "change MyAppVersion in installer/vitral.iss");
    }
}
