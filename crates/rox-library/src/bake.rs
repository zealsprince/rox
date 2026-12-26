use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::embed_tag;
use crate::lyrics;
use crate::replaygain::ReplayGain;
use crate::writer::{self, Change, Field};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Lyrics,
    Gain,
    Acoustic,
    Tempo,
}

impl Source {
    pub const ALL: [Source; 4] = [
        Source::Lyrics,
        Source::Gain,
        Source::Acoustic,
        Source::Tempo,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Source::Lyrics => "Lyrics",
            Source::Gain => "ReplayGain",
            Source::Acoustic => "Acoustic descriptions",
            Source::Tempo => "Tempo",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    Subsong,
    Format,
    Present,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Lyrics(String),
    Gain(ReplayGain),
    Acoustic { model: String, vec: Vec<f32> },
    Tempo(f32),
}

impl Value {
    fn source(&self) -> Source {
        match self {
            Value::Lyrics(_) => Source::Lyrics,
            Value::Gain(_) => Source::Gain,
            Value::Acoustic { .. } => Source::Acoustic,
            Value::Tempo(_) => Source::Tempo,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub path: PathBuf,
    pub value: Value,
    pub skip: Option<Skip>,
}

impl Candidate {
    pub fn source(&self) -> Source {
        self.value.source()
    }

    pub fn changes(&self) -> Vec<Change> {
        if self.skip.is_some() {
            return Vec::new();
        }
        match &self.value {
            Value::Lyrics(text) => vec![Change {
                field: Field::Lyrics,
                value: Some(text.clone()),
            }],
            Value::Gain(gain) => writer::replay_gain_additions(&self.path, *gain),
            Value::Acoustic { model, vec } => vec![Change {
                field: Field::Custom(embed_tag::key(model)),
                value: Some(embed_tag::encode(vec)),
            }],
            Value::Tempo(bpm) => vec![writer::tempo_change(*bpm)],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub writes: usize,
    pub skipped: usize,
}

pub fn counts(candidates: &[Candidate], source: Source) -> Counts {
    candidates
        .iter()
        .filter(|c| c.source() == source)
        .fold(Counts::default(), |counts, c| match c.skip {
            Some(_) => Counts {
                skipped: counts.skipped + 1,
                ..counts
            },
            None => Counts {
                writes: counts.writes + 1,
                ..counts
            },
        })
}

#[derive(Clone, Debug)]
pub struct Item {
    pub path: PathBuf,
    pub changes: Vec<Change>,
}

pub fn merge(candidates: &[Candidate], sources: &[Source]) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    let mut at: HashMap<&Path, usize> = HashMap::new();
    for candidate in candidates {
        if candidate.skip.is_some() || !sources.contains(&candidate.source()) {
            continue;
        }
        let index = *at.entry(candidate.path.as_path()).or_insert_with(|| {
            items.push(Item {
                path: candidate.path.clone(),
                changes: Vec::new(),
            });
            items.len() - 1
        });
        items[index].changes.extend(candidate.changes());
    }
    items
}

pub fn apply(item: &Item) -> Result<(), writer::WriteError> {
    if item.changes.is_empty() {
        return Ok(());
    }
    writer::commit(&item.path, &item.changes)
}

pub fn candidates(
    conn: &Connection,
    model: &str,
    lyrics_dir: Option<&Path>,
) -> rusqlite::Result<Vec<Candidate>> {
    let mut out = Vec::new();
    for (path, sub) in crate::store::local_paths(conn)? {
        let file = PathBuf::from(&path);

        if !has_stored_sheet(&file, lyrics_dir) {
            continue;
        }
        let Some(sheet) = lyrics::load(&lyrics::Subject::File(file.clone()), lyrics_dir) else {
            continue;
        };
        if sheet.source == lyrics::Source::Tag {
            continue;
        }
        out.push(Candidate {
            skip: refusal(&file, sub),
            path: file,
            value: Value::Lyrics(sheet.text),
        });
    }
    for (path, sub, gain) in crate::store::measured_replaygain(conn)? {
        let file = PathBuf::from(&path);
        out.push(Candidate {
            skip: refusal(&file, sub),
            path: file,
            value: Value::Gain(gain),
        });
    }
    for (path, sub, vec) in crate::embeddings::embedded(conn, model)? {
        let file = PathBuf::from(&path);
        out.push(Candidate {
            skip: refusal(&file, sub),
            path: file,
            value: Value::Acoustic {
                model: model.to_owned(),
                vec,
            },
        });
    }
    for (path, sub, bpm) in crate::store::measured_bpm(conn)? {
        let file = PathBuf::from(&path);
        out.push(Candidate {
            skip: refusal(&file, sub),
            path: file,
            value: Value::Tempo(bpm),
        });
    }
    Ok(out)
}

pub fn examine(candidate: &mut Candidate) {
    if candidate.skip.is_some() {
        return;
    }
    let present = match &candidate.value {
        Value::Lyrics(text) => {
            lyrics::tag_lyrics(&candidate.path).is_some_and(|tag| tag.trim() == text.trim())
        }

        Value::Gain(_) => false,
        Value::Acoustic { model, vec } => {
            embed_tag::read(&candidate.path, model, vec.len()).is_some()
        }

        Value::Tempo(_) => {
            crate::scanner::read_one(&candidate.path).is_some_and(|row| row.bpm.is_some())
        }
    };
    if present {
        candidate.skip = Some(Skip::Present);
    }
}

fn refusal(path: &Path, sub: u16) -> Option<Skip> {
    if !writer::writes_to_file(sub) {
        return Some(Skip::Subsong);
    }
    (!embed_tag::writable(path)).then_some(Skip::Format)
}

fn has_stored_sheet(path: &Path, lyrics_dir: Option<&Path>) -> bool {
    lyrics::sidecar_candidates(path)
        .iter()
        .any(|side| side.is_file())
        || lyrics_dir.is_some_and(|dir| {
            lyrics::store_file(dir, &lyrics::Subject::File(path.to_path_buf())).is_file()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::{ape_file, flac_file, mp3_file, musepack_file, scratch, wavpack_file};

    fn library(rows: &[(&Path, u16)]) -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::store::init_schema(&conn).unwrap();
        for (path, sub) in rows {
            conn.execute(
                "INSERT INTO tracks (path, sub, title, artist, album, genre, year, track_no,
                    duration_ms, size, mtime)
                 VALUES (?1, ?2, 'T', 'A', 'Al', 'g', 0, 1, 200000, 0, 0)",
                rusqlite::params![path.display().to_string(), *sub as i64],
            )
            .unwrap();
        }
        conn
    }

    #[test]
    fn a_measured_gain_and_a_stored_sheet_land_in_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "bake-round-trip");
        let store = dir.join("lyrics");
        let path = mp3_file(&dir, "track.mp3");
        let sheet = "[00:12.00] the first line\nthe second";
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(
            lyrics::store_file(&store, &lyrics::Subject::File(path.clone())),
            sheet,
        )
        .unwrap();

        let mut conn = library(&[(&path, 0)]);
        let gain = ReplayGain {
            track_db: Some(-7.35),
            track_peak: Some(0.987654),
            album_db: Some(-8.10),
            album_peak: None,
        };
        crate::store::set_measured_replaygain(
            &mut conn,
            &[(path.display().to_string().as_str(), gain)],
        )
        .unwrap();

        let mut found = candidates(&conn, "builtin-v1", Some(&store)).unwrap();
        assert_eq!(found.len(), 2, "a sheet and a gain, {found:?}");
        for candidate in &mut found {
            examine(candidate);
            assert_eq!(candidate.skip, None, "{candidate:?}");
        }
        assert_eq!(counts(&found, Source::Lyrics).writes, 1);
        assert_eq!(counts(&found, Source::Gain).writes, 1);

        let items = merge(&found, &Source::ALL);
        assert_eq!(items.len(), 1);
        apply(&items[0]).unwrap();

        let read = crate::scanner::read_one(&path).unwrap().replay_gain;
        assert_eq!(read.track_db, Some(-7.35));
        assert_eq!(read.track_peak, Some(0.987654));
        assert_eq!(read.album_db, Some(-8.10));
        assert_eq!(read.album_peak, None);
        let tagged = writer::read(&path)
            .unwrap()
            .into_iter()
            .find(|(field, _)| *field == Field::Lyrics)
            .map(|(_, text)| text);
        assert_eq!(tagged.as_deref(), Some(sheet));

        let mut again = candidates(&conn, "builtin-v1", Some(&store)).unwrap();
        for candidate in &mut again {
            examine(candidate);
        }
        assert_eq!(counts(&again, Source::Lyrics).writes, 0);
        assert_eq!(counts(&again, Source::Lyrics).skipped, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_with_an_ape_tag_takes_every_source() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "bake-ape-tag");
        takes_every_source(wavpack_file(&dir, "track.wv"));
        takes_every_source(ape_file(&dir, "track.ape"));
        takes_every_source(musepack_file(&dir, "track.mpc"));
    }

    fn takes_every_source(path: PathBuf) {
        let gain = ReplayGain {
            track_db: Some(-7.35),
            track_peak: Some(0.987654),
            ..Default::default()
        };
        let mut found = [
            Value::Lyrics("the first line\nthe second".into()),
            Value::Gain(gain),
            Value::Acoustic {
                model: "builtin-v1".into(),
                vec: vec![0.5, -1.25, 3.0],
            },
            Value::Tempo(127.6),
        ]
        .map(|value| Candidate {
            path: path.clone(),
            value,
            skip: refusal(&path, 0),
        });
        for candidate in &mut found {
            examine(candidate);
            assert_eq!(candidate.skip, None, "{candidate:?}");
        }

        let items = merge(&found, &Source::ALL);
        assert_eq!(items.len(), 1);
        apply(&items[0]).unwrap();

        for candidate in &mut found {
            examine(candidate);
            let kept = candidate.source() != Source::Gain;
            assert_eq!(
                candidate.skip,
                kept.then_some(Skip::Present),
                "{candidate:?}"
            );
        }
        let read = crate::scanner::read_one(&path).unwrap().replay_gain;
        assert_eq!(
            (read.track_db, read.track_peak),
            (Some(-7.35), Some(0.987654))
        );
    }

    #[test]
    fn a_tag_sourced_gain_and_an_unwritable_file_are_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "bake-refusals");
        let mp3 = mp3_file(&dir, "measured.mp3");
        let ogg = dir.join("measured.ogg");
        std::fs::write(&ogg, b"not a file the writer opens").unwrap();
        let tagged = mp3_file(&dir, "tagged.mp3");

        let mut conn = library(&[(&mp3, 0), (&ogg, 0), (&tagged, 0)]);
        let gain = ReplayGain {
            track_db: Some(-6.5),
            track_peak: Some(0.9),
            ..Default::default()
        };
        crate::store::set_measured_replaygain(
            &mut conn,
            &[
                (mp3.display().to_string().as_str(), gain),
                (ogg.display().to_string().as_str(), gain),
            ],
        )
        .unwrap();
        conn.execute(
            "UPDATE tracks SET rg_track_gain = -4.0, rg_source = 0 WHERE path = ?1",
            rusqlite::params![tagged.display().to_string()],
        )
        .unwrap();

        let found = candidates(&conn, "builtin-v1", None).unwrap();
        assert_eq!(
            counts(&found, Source::Gain),
            Counts {
                writes: 1,
                skipped: 1
            },
            "{found:?}"
        );
        assert!(
            !found.iter().any(|c| c.path == tagged),
            "a tag-sourced gain is already in the file it came from"
        );
        let refused = found.iter().find(|c| c.path == ogg).unwrap();
        assert_eq!(refused.skip, Some(Skip::Format));
        assert!(refused.changes().is_empty(), "a refusal writes nothing");
        assert_eq!(merge(&found, &Source::ALL).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_vector_already_in_the_file_and_a_cue_track_are_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "bake-vectors");
        let fresh = flac_file(&dir, "fresh.flac");
        let already = flac_file(&dir, "already.flac");
        let image = flac_file(&dir, "disc.flac");
        let vec: Vec<f32> = (0..16).map(|i| i as f32 * 0.25 - 2.0).collect();
        writer::commit_embedding(&already, "builtin-v1", &vec).unwrap();

        let conn = library(&[(&fresh, 0), (&already, 0), (&image, 1)]);
        for path in [&fresh, &already, &image] {
            let id: i64 = conn
                .query_row(
                    "SELECT id FROM tracks WHERE path = ?1",
                    rusqlite::params![path.display().to_string()],
                    |r| r.get(0),
                )
                .unwrap();
            crate::embeddings::upsert(&conn, id, "builtin-v1", &vec).unwrap();
        }

        let mut found = candidates(&conn, "builtin-v1", None).unwrap();
        assert_eq!(found.len(), 3);
        assert_eq!(
            found.iter().find(|c| c.path == image).unwrap().skip,
            Some(Skip::Subsong)
        );
        for candidate in &mut found {
            examine(candidate);
        }
        assert_eq!(
            found.iter().find(|c| c.path == already).unwrap().skip,
            Some(Skip::Present)
        );
        assert_eq!(
            counts(&found, Source::Acoustic),
            Counts {
                writes: 1,
                skipped: 2
            }
        );

        let items = merge(&found, &[Source::Acoustic]);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].path, fresh);
        apply(&items[0]).unwrap();
        assert!(embed_tag::read(&fresh, "builtin-v1", vec.len()).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_measured_tempo_lands_in_the_file_and_a_tagged_one_is_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "bake-tempo");
        let measured = mp3_file(&dir, "measured.mp3");
        let tagged = flac_file(&dir, "tagged.flac");
        let image = flac_file(&dir, "disc.flac");
        let path_of = |p: &Path| p.display().to_string();

        let mut conn = library(&[(&measured, 0), (&tagged, 0), (&image, 1)]);
        crate::store::set_measured_bpm(
            &mut conn,
            &[
                (path_of(&measured).as_str(), 0, 127.6),
                (path_of(&tagged).as_str(), 0, 90.0),
                (path_of(&image).as_str(), 1, 140.0),
            ],
        )
        .unwrap();

        writer::commit(
            &tagged,
            &[Change {
                field: Field::Unknown("BPM".into()),
                value: Some("174".into()),
            }],
        )
        .unwrap();

        let mut found = candidates(&conn, "builtin-v1", None).unwrap();
        for candidate in &mut found {
            examine(candidate);
        }
        let skip_of = |p: &Path| found.iter().find(|c| c.path == p).unwrap().skip;
        assert_eq!(skip_of(&measured), None);
        assert_eq!(skip_of(&tagged), Some(Skip::Present));
        assert_eq!(skip_of(&image), Some(Skip::Subsong));
        assert_eq!(
            counts(&found, Source::Tempo),
            Counts {
                writes: 1,
                skipped: 2
            }
        );

        let items = merge(&found, &[Source::Tempo]);
        assert_eq!(items.len(), 1);
        apply(&items[0]).unwrap();
        assert_eq!(
            crate::scanner::read_one(&measured).unwrap().bpm,
            Some(128.0)
        );
        assert_eq!(crate::scanner::read_one(&tagged).unwrap().bpm, Some(174.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unpicked_source_writes_nothing() {
        let lyrics = Candidate {
            path: PathBuf::from("/m/a.mp3"),
            value: Value::Lyrics("words".into()),
            skip: None,
        };
        let gain = Candidate {
            path: PathBuf::from("/m/a.mp3"),
            value: Value::Gain(ReplayGain {
                track_db: Some(-6.0),
                ..Default::default()
            }),
            skip: None,
        };
        let both = merge(&[lyrics.clone(), gain.clone()], &Source::ALL);
        assert_eq!(both.len(), 1, "one file, one commit");
        assert_eq!(both[0].changes.len(), 2);
        let only_gain = merge(&[lyrics, gain], &[Source::Gain]);
        assert_eq!(only_gain[0].changes.len(), 1);
    }
}
