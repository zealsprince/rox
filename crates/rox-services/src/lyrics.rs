use std::path::Path;

use gpui::{App, Entity};

use rox_core::settings::{LyricsSave, Settings, lyrics_dir};
use rox_library::cue::{Origin, TrackKey};
use rox_library::lyrics::{self, Lyrics, SaveError, Source, Subject};
use rox_library::text_tags::first_name;
use rox_net::providers::{LyricsCandidate, TrackQuery};
use rox_playback::IcyTitle;

use crate::catalog::Library;

#[derive(Clone, Debug, PartialEq)]
pub struct LyricsTarget {
    pub subject: Subject,
    pub query: TrackQuery,
    pub plugin: Option<PluginLyrics>,
}

/// The track's own source: a plugin, or the Subsonic server it streams from.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginLyrics {
    pub source: String,
    pub key: String,
    pub label: String,
}

impl PluginLyrics {
    pub fn ask(&self, query: &TrackQuery) -> Result<Option<LyricsCandidate>, String> {
        let found = match Origin::of(&self.source) {
            Origin::Subsonic => {
                crate::sources::lyrics(&self.source, &self.key, &query.artist, &query.title)?
            }

            _ => crate::plugins::lyrics(&self.source, &self.key)?,
        };

        let Some((text, synced)) = found else {
            return Ok(None);
        };

        Ok(Some(LyricsCandidate {
            provider: self.label.clone().into(),
            artist: query.artist.clone(),
            title: query.title.clone(),
            album: query.album.clone(),
            duration_secs: query.duration_secs,
            synced,
            text,
            confidence: 1.0,
            hint: None,
        }))
    }
}

impl LyricsTarget {
    pub fn file(&self) -> Option<&Path> {
        self.subject.file()
    }

    pub fn label(&self) -> String {
        if self.query.artist.is_empty() {
            self.query.title.clone()
        } else {
            format!("{} - {}", self.query.title, self.query.artist)
        }
    }
}

pub fn query_for(library: &Entity<Library>, key: &TrackKey, cx: &App) -> TrackQuery {
    let catalog = library.read(cx);
    let resolved = catalog.resolve_key(key);
    let duration_ms = resolved
        .as_ref()
        .and_then(|(id, _)| duration_ms_for(library, *id, cx))
        .unwrap_or(0);
    let meta = resolved.map(|(_, meta)| meta);
    let (artist, title, album) = meta
        .map(|m| (m.artist, m.title, m.album))
        .unwrap_or_default();
    TrackQuery {
        artist: first_name(&artist).to_string(),
        title,
        album,
        duration_secs: (duration_ms > 0).then(|| duration_ms as f64 / 1000.0),
    }
}

pub fn target_for(
    library: &Entity<Library>,
    key: &TrackKey,
    live: Option<&IcyTitle>,
    cx: &App,
) -> Option<LyricsTarget> {
    let mut query = query_for(library, key, cx);

    if let Some(live) = live {
        query.artist = live.artist.clone();
        query.title = live.title.clone();

        query.album = String::new();
        query.duration_secs = None;
    }

    let subject = shared_subject(library, key, cx).or_else(|| subject_for(key, live))?;
    let label = match key.origin() {
        Origin::Plugin => crate::plugins::lyrics_from(key.source.as_ref()),
        Origin::Subsonic => crate::sources::lyrics_label(key.source.as_ref()),
        Origin::Local | Origin::Radio | Origin::Unknown => None,
    };
    let plugin = label.map(|label| PluginLyrics {
        source: key.source.as_ref().to_string(),
        key: key.path.to_string_lossy().into_owned(),
        label,
    });

    Some(LyricsTarget {
        subject,
        query,
        plugin,
    })
}

fn shared_subject(library: &Entity<Library>, key: &TrackKey, cx: &App) -> Option<Subject> {
    if !key.is_local() {
        return None;
    }
    let files = library.read(cx).group_files(&key.path);
    let subjects: Vec<Subject> = files.into_iter().map(Subject::File).collect();

    sheet_holder(&subjects, &lyrics_dir())
}

/// The one of a group of linked files that holds their sheet, or is to.
pub fn sheet_holder(group: &[Subject], dir: &Path) -> Option<Subject> {
    group
        .iter()
        .find(|subject| lyrics::has_sheet_file(subject, Some(dir)))
        .or(group.first())
        .cloned()
}

pub fn subject_for(key: &TrackKey, live: Option<&IcyTitle>) -> Option<Subject> {
    if key.is_local() {
        return Some(Subject::File(key.path.clone()));
    }

    if matches!(key.origin(), Origin::Radio) {
        let live = live?;

        return Subject::song(&live.artist, &live.title);
    }

    Some(Subject::remote(&key.to_fragment()))
}

pub fn playing_shared_subject(
    library: &Entity<Library>,
    player: &crate::player::Player,
    cx: &App,
) -> Option<Subject> {
    let now = player.now_playing()?;

    shared_subject(library, &now.key, cx).or_else(|| playing_subject(player))
}

pub fn playing_subject(player: &crate::player::Player) -> Option<Subject> {
    let now = player.now_playing()?;
    let live = now.live.then(|| player.live_title()).flatten();

    subject_for(&now.key, live.as_ref())
}

/// The files linked to this one, whose sheets stand in for its own.
pub fn linked_subjects(library: &Entity<Library>, subject: &Subject, cx: &App) -> Vec<Subject> {
    subject
        .file()
        .map(|path| library.read(cx).linked_files(path))
        .unwrap_or_default()
        .into_iter()
        .map(Subject::File)
        .collect()
}

/// The sheet a subject shows, and whether it's marked as having none.
pub fn find_sheet(subject: &Subject, linked: &[Subject], dir: &Path) -> (Option<Lyrics>, bool) {
    let marked = lyrics::marked_none(subject, Some(dir));
    let own = lyrics::load(subject, Some(dir));

    let found = match (own, marked) {
        (None, false) => linked
            .iter()
            .find_map(|other| lyrics::load(other, Some(dir))),
        (own, _) => own,
    };

    (found, marked)
}

/// Saves only while the subject still has no sheet and no mark: the user can write one while a
/// lookup is out. False when it was left alone.
pub fn save_if_bare(
    subject: &Subject,
    linked: &[Subject],
    target: &Source,
    text: &str,
    dir: &Path,
) -> Result<bool, SaveError> {
    let (sheet, marked) = find_sheet(subject, linked, dir);
    if sheet.is_some() || marked {
        return Ok(false);
    }

    lyrics::save(subject, target, text, Some(dir))?;
    Ok(true)
}

pub fn ask_own(plugin: &PluginLyrics, query: &TrackQuery) -> Option<LyricsCandidate> {
    plugin.ask(query).unwrap_or_else(|e| {
        log::warn!("lyrics from {}: {e}", plugin.source);
        None
    })
}

pub fn save_target(subject: &Subject) -> Source {
    let Some(path) = subject.file() else {
        return Source::Store(lyrics::store_file(&lyrics_dir(), subject));
    };

    match Settings::load().accounts.providers.lyrics_save {
        LyricsSave::Tag => Source::Tag,
        LyricsSave::Sidecar => Source::Sidecar(lyrics::default_sidecar(path)),
        LyricsSave::Store => Source::Store(lyrics::store_file(&lyrics_dir(), subject)),
    }
}

fn duration_ms_for(library: &Entity<Library>, id: i64, cx: &App) -> Option<u32> {
    let catalog = library.read(cx);
    let projection = catalog.projection()?;
    let row = (0..projection.len() as u32)
        .find(|&row| projection.db_id[row as usize] == id && !projection.is_dead(row))?;
    Some(projection.resolve(row).duration_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn songs() -> (Subject, Subject) {
        (
            Subject::song("Artist", "Song").unwrap(),
            Subject::song("Artist", "Linked").unwrap(),
        )
    }

    #[test]
    fn a_found_sheet_saves_once_and_never_over_another() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let (song, _) = songs();
        let target = Source::Store(lyrics::store_file(dir, &song));

        assert!(save_if_bare(&song, &[], &target, "found", dir).unwrap());
        assert!(!save_if_bare(&song, &[], &target, "later", dir).unwrap());
        assert_eq!(find_sheet(&song, &[], dir).0.unwrap().text, "found");
    }

    #[test]
    fn a_mark_or_a_linked_sheet_keeps_a_found_one_out() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let (song, linked) = songs();
        let target = Source::Store(lyrics::store_file(dir, &song));

        lyrics::set_marked_none(&song, dir, true).unwrap();
        assert!(!save_if_bare(&song, &[], &target, "found", dir).unwrap());
        lyrics::set_marked_none(&song, dir, false).unwrap();

        let other = Source::Store(lyrics::store_file(dir, &linked));
        lyrics::save(&linked, &other, "theirs", Some(dir)).unwrap();
        let linked = [linked];
        assert!(!save_if_bare(&song, &linked, &target, "found", dir).unwrap());
        assert_eq!(find_sheet(&song, &linked, dir).0.unwrap().text, "theirs");
    }
}
