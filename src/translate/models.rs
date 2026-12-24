// The translation models of Firefox: which files they need and where they are kept.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::subs::{check_sha256_cancellable, download};
use fxtranslate::cache::zstd_decode;
use fxtranslate::engine::Engine;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Mozilla's file server for these models, which are MPL-2.0. The list pins each file
/// by its SHA-256, so another file is never used.
const SERVER: &str =
    "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models-v2/";
const FILES: &str = include_str!("models.tsv");

/// Every model translates from or to English, so other pairs go through it.
const HUB: &str = "en";

pub type Pair = (&'static str, &'static str);

struct File {
    role: &'static str,
    location: &'static str,
    packed: u64,
    sha256: &'static str,
    unpacked: u64,
}

fn files(pair: Pair) -> Vec<File> {
    FILES.lines().filter_map(parse).filter(|(of, _)| *of == pair).map(|(_, file)| file).collect()
}

fn parse(row: &'static str) -> Option<(Pair, File)> {
    let fields: Vec<&str> = row.split('\t').collect();
    let [from, to, role, location, packed, sha256, unpacked] = fields[..] else {
        return None;
    };
    let (packed, unpacked) = (packed.parse().ok()?, unpacked.parse().ok()?);
    Some(((from, to), File { role, location, packed, sha256, unpacked }))
}

/// The models that lead from one language to another, in order.
pub fn route(from: &str, to: &str) -> Result<Vec<Pair>, String> {
    let find = |from: &str, to: &str| {
        FILES
            .lines()
            .filter_map(parse)
            .map(|(pair, _)| pair)
            .find(|pair| *pair == (from, to))
            .ok_or_else(|| format!("no translation model for {from} → {to}"))
    };
    if from == to {
        return Err("the subtitles are already in that language".into());
    }
    if from == HUB || to == HUB {
        return Ok(vec![find(from, to)?]);
    }
    Ok(vec![find(from, HUB)?, find(HUB, to)?])
}

fn path(pair: Pair, file: &File) -> PathBuf {
    crate::platform::data_dir()
        .join("translation")
        .join(format!("{}-{}", pair.0, pair.1))
        .join(file.role)
}

/// The files of a route that are not on this PC. A file takes its name only after its
/// check, so one with the right size is whole.
fn missing(route: &[Pair]) -> Vec<(PathBuf, File)> {
    route
        .iter()
        .flat_map(|pair| files(*pair).into_iter().map(|file| (path(*pair, &file), file)))
        .filter(|(path, file)| fs::metadata(path).map_or(true, |data| data.len() != file.unpacked))
        .collect()
}

pub fn ready(route: &[Pair]) -> bool {
    missing(route).is_empty()
}

/// Downloads what the route still needs.
pub fn fetch(
    route: &[Pair],
    cancel: &Arc<AtomicBool>,
    progress: &dyn Fn(f64),
) -> Result<(), String> {
    let missing = missing(route);
    let total: u64 = missing.iter().map(|(_, file)| file.packed).sum();
    let mut done = 0;
    for (path, file) in &missing {
        let from = done as f64 / total as f64;
        done += file.packed;
        let to = done as f64 / total as f64;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|err| format!("cannot create {}: {err}", dir.display()))?;
        }
        let packed = path.with_extension("part");
        let url = format!("{SERVER}{}", file.location);
        download(&url, file.packed, &packed, cancel, from, to, &|done, _| progress(done))?;
        check_sha256_cancellable(&packed, file.sha256, Some(cancel))?;
        let result = unpack(&packed, path);
        let _ = fs::remove_file(&packed);
        result?;
    }
    Ok(())
}

fn unpack(packed: &std::path::Path, path: &std::path::Path) -> Result<(), String> {
    let failed = |err: String| format!("cannot write {}: {err}", path.display());
    let bytes = fs::read(packed).map_err(|err| failed(err.to_string()))?;
    let bytes = zstd_decode(&bytes).map_err(failed)?;
    let whole = path.with_extension("new");
    fs::write(&whole, bytes)
        .and_then(|()| fs::rename(&whole, path))
        .map_err(|err| failed(err.to_string()))
}

pub fn load(pair: Pair) -> Result<Engine, String> {
    let named = |role: &str| {
        files(pair).iter().find(|file| file.role == role).map(|file| path(pair, file))
    };
    // Chinese and Japanese have a vocabulary for each side; the others share one.
    let shared = named("vocab");
    let source = named("srcvocab").or_else(|| shared.clone());
    let target = named("trgvocab").or(shared);
    let (Some(model), Some(source), Some(target), Some(shortlist)) =
        (named("model"), source, target, named("lex"))
    else {
        return Err(format!("no translation model for {} → {}", pair.0, pair.1));
    };
    let failed = |err: String| format!("cannot load the translation model: {err}");
    let shortlist = fs::read(shortlist).map_err(|err| failed(err.to_string()))?;
    let engine = Engine::load_mmapped(model, source, target).map_err(failed)?;
    Ok(engine.with_shortlist_bytes(&shortlist))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_languages_go_through_english() {
        assert_eq!(route("en", "es").unwrap(), [("en", "es")]);
        assert_eq!(route("ja", "es").unwrap(), [("ja", "en"), ("en", "es")]);
        assert_eq!(route("ja", "en").unwrap(), [("ja", "en")]);
        assert!(route("es", "es").unwrap_err().contains("already in that language"));
        assert!(route("tlh", "es").unwrap_err().contains("tlh → en"));
    }

    #[test]
    fn every_model_of_the_list_is_complete() {
        let rows = FILES.lines().filter(|row| !row.starts_with('#')).count();
        let parsed: Vec<_> = FILES.lines().filter_map(parse).collect();
        assert_eq!(parsed.len(), rows);
        for (pair, file) in &parsed {
            assert_eq!(file.sha256.len(), 64, "{pair:?}");
            let roles: Vec<_> = files(*pair).iter().map(|file| file.role).collect();
            let shared = roles == ["lex", "model", "vocab"];
            assert!(shared || roles == ["lex", "model", "srcvocab", "trgvocab"], "{pair:?} {roles:?}");
        }
    }

    #[test]
    fn the_fast_kernel_is_built() {
        assert!(["avx2", "ssse3"].contains(&fxtranslate::gemm::backend()));
    }
}
