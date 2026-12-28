//! The lookups that found no sure match, kept in rox's lyrics folder so the next run leaves them
//! out until they're old enough to be worth asking again. One line each, a hash of what was asked
//! and when, appended as the answers come so a run that's cut short keeps them.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use rox_net::providers::TrackQuery;

/// LRCLIB fills in tracks it was asked for and didn't have, so a miss isn't for good.
pub const KEPT_DAYS: u64 = 30;

const KEPT_SECS: i64 = KEPT_DAYS as i64 * 24 * 60 * 60;

pub struct Asked {
    file: PathBuf,
    at: HashMap<u64, i64>,
}

impl Asked {
    pub fn read(dir: &Path, now: i64) -> Asked {
        Self::load(dir, now).0
    }

    /// `read` for a run that adds to it, with the lines past their age written out of the file.
    pub fn open(dir: &Path, now: i64) -> Asked {
        let (asked, whole) = Self::load(dir, now);
        if !whole && let Err(e) = asked.rewrite() {
            log::warn!("lyrics: tidying {}: {e}", asked.file.display());
        }
        asked
    }

    /// False beside it when the file holds a line that no longer counts, or was cut off in one.
    fn load(dir: &Path, now: i64) -> (Asked, bool) {
        let file = dir.join("no-match.txt");
        let text = std::fs::read_to_string(&file).unwrap_or_default();

        let mut at = HashMap::new();
        let mut whole = text.is_empty() || text.ends_with('\n');
        for line in text.lines() {
            match parse(line).filter(|(_, when)| (0..KEPT_SECS).contains(&(now - when))) {
                Some((key, when)) => {
                    at.insert(key, when);
                }
                None => whole = false,
            }
        }

        (Asked { file, at }, whole)
    }

    pub fn holds(&self, query: &TrackQuery, providers: &[String]) -> bool {
        !self.at.is_empty() && self.at.contains_key(&key(query, providers))
    }

    pub fn note(&mut self, query: &TrackQuery, providers: &[String], now: i64) {
        let key = key(query, providers);
        self.at.insert(key, now);

        if let Err(e) = self.append(key, now) {
            log::warn!("lyrics: noting a track with no match: {e}");
        }
    }

    fn append(&self, key: u64, now: i64) -> std::io::Result<()> {
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir)?;
        }

        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file)?
            .write_all(line(key, now).as_bytes())
    }

    fn rewrite(&self) -> std::io::Result<()> {
        let text: String = self.at.iter().map(|(key, at)| line(*key, *at)).collect();
        let tmp = self.file.with_extension("tmp");

        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &self.file)
    }
}

fn line(key: u64, at: i64) -> String {
    format!("{key:016x} {at}\n")
}

fn parse(line: &str) -> Option<(u64, i64)> {
    let (key, at) = line.split_once(' ')?;

    Some((u64::from_str_radix(key, 16).ok()?, at.parse().ok()?))
}

/// By what was asked and whom, so a corrected tag or a provider switched on asks again. FNV-1a,
/// which has to stay the same from one version to the next.
fn key(query: &TrackQuery, providers: &[String]) -> u64 {
    let secs = query.duration_secs.map_or(0, |secs| secs.round() as i64);
    let asked = [
        &query.artist,
        &query.title,
        &query.album,
        &secs.to_string(),
        &providers.join("\u{1e}"),
    ]
    .map(String::as_str)
    .join("\u{1f}");

    asked.bytes().fold(0xcbf29ce484222325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn query(title: &str) -> TrackQuery {
        TrackQuery {
            artist: "Artist".into(),
            title: title.into(),
            album: "Album".into(),
            duration_secs: Some(200.4),
        }
    }

    fn lrclib() -> Vec<String> {
        vec!["lrclib".into()]
    }

    #[test]
    fn a_miss_is_kept_until_its_too_old() {
        let tmp = tempfile::tempdir().unwrap();
        let mut asked = Asked::open(tmp.path(), NOW);
        asked.note(&query("One"), &lrclib(), NOW);
        asked.note(&query("Two"), &lrclib(), NOW + 60);

        let later = Asked::read(tmp.path(), NOW + KEPT_SECS - 1);
        assert!(later.holds(&query("One"), &lrclib()));
        assert!(!later.holds(&query("Three"), &lrclib()));

        let past = Asked::open(tmp.path(), NOW + KEPT_SECS);
        assert!(!past.holds(&query("One"), &lrclib()));
        assert!(past.holds(&query("Two"), &lrclib()));
        let text = std::fs::read_to_string(tmp.path().join("no-match.txt")).unwrap();
        assert_eq!(
            text.lines().count(),
            1,
            "the old line is gone from the file"
        );
    }

    #[test]
    fn new_tags_or_another_provider_ask_again() {
        let tmp = tempfile::tempdir().unwrap();
        let mut asked = Asked::open(tmp.path(), NOW);
        asked.note(&query("One"), &lrclib(), NOW);

        let mut retagged = query("One");
        retagged.album = "Another".into();
        assert!(!asked.holds(&retagged, &lrclib()));

        let more = vec!["lrclib".to_string(), "Plugin".to_string()];
        assert!(!asked.holds(&query("One"), &more));
    }

    #[test]
    fn a_line_cut_short_costs_only_itself() {
        let tmp = tempfile::tempdir().unwrap();
        let mut asked = Asked::open(tmp.path(), NOW);
        asked.note(&query("One"), &lrclib(), NOW);
        let file = tmp.path().join("no-match.txt");
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, format!("{text}00ff")).unwrap();

        let mut asked = Asked::open(tmp.path(), NOW);
        asked.note(&query("Two"), &lrclib(), NOW);

        let asked = Asked::read(tmp.path(), NOW);
        assert!(asked.holds(&query("One"), &lrclib()));
        assert!(asked.holds(&query("Two"), &lrclib()));
    }
}
