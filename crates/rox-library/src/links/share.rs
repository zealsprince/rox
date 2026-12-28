//! What linked tracks lend each other in the library: a genre or an original date the file's own
//! tag leaves empty, and a BPM or an acoustic analysis, so the same recording isn't measured
//! twice. Files are never written.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, params};

use super::{APART, members};
use crate::tempo::Source;

/// `shared` marks the fields a row holds from a linked track and not from its own file.
pub(crate) const SCHEMA: &str = "
     ALTER TABLE tracks ADD COLUMN shared INTEGER NOT NULL DEFAULT 0;
     CREATE INDEX idx_tracks_shared ON tracks (shared) WHERE shared <> 0;
";

const GENRE: i64 = 1;
const ORIGINAL_DATE: i64 = 2;
const BPM: i64 = 4;
const ANALYSIS: i64 = 8;

/// What a file's own tags settle again each time it's read.
pub(crate) const FROM_TAGS: i64 = GENRE | ORIGINAL_DATE;

/// Links can hold a live take or a longer mix, and neither shares a tempo or a sound.
const SAME_LENGTH_MS: i64 = 5_000;

type Date = (i64, i64, i64);

struct Row {
    id: i64,
    group: i64,
    local: bool,
    whole_file: bool,
    duration_ms: i64,
    genre: String,
    original: Date,
    bpm: Option<f64>,
    shared: i64,
}

impl Row {
    fn holds(&self, field: i64) -> bool {
        self.shared & field == 0
            && match field {
                GENRE => !self.genre.is_empty(),
                ORIGINAL_DATE => self.original.0 > 0,
                _ => false,
            }
    }

    /// Whether the two can be told to sound the same. A cue track's measurements describe the
    /// start of its image.
    fn same_length(&self, other: &Row) -> bool {
        self.whole_file
            && other.whole_file
            && self.duration_ms > 0
            && other.duration_ms > 0
            && (self.duration_ms - other.duration_ms).abs() <= SAME_LENGTH_MS
    }
}

/// Brings every group up to date and takes back what an unlinked track had borrowed. Gives the
/// tracks that changed. Takes the write lock only when there's something to write.
pub fn share(conn: &mut Connection) -> rusqlite::Result<Vec<i64>> {
    let mut changed = Vec::new();
    let strays = strays(conn)?;
    let rows = rows(conn)?;
    let writes = plan(conn, &rows)?;

    if !strays.is_empty() || !writes.is_empty() {
        let tx = crate::store::write_transaction(conn)?;

        for (id, shared) in strays {
            give_back(&tx, id, shared)?;
            changed.push(id);
        }
        for (id, write) in writes {
            write.run(&tx, id)?;
            changed.push(id);
        }

        crate::embeddings::note_write(&tx);
        tx.commit()?;
    }

    changed.extend(share_analysis(conn)?);
    changed.sort_unstable();
    changed.dedup();
    Ok(changed)
}

enum Write {
    Genre(String, i64),
    Original(Date, i64),
    Bpm(f64),
}

impl Write {
    /// Leaves alone a field a scan filled from the file since the plan was made.
    fn run(self, conn: &Connection, id: i64) -> rusqlite::Result<()> {
        match self {
            Write::Genre(genre, on) => conn
                .prepare_cached(
                    "UPDATE tracks SET genre = ?2, shared = (shared & ~?3) | ?4
                      WHERE id = ?1 AND (genre = '' OR shared & ?3)",
                )?
                .execute(params![id, genre, GENRE, on])?,

            Write::Original((year, month, day), on) => conn
                .prepare_cached(
                    "UPDATE tracks SET original_year = ?2, original_month = ?3, original_day = ?4,
                        shared = (shared & ~?5) | ?6
                      WHERE id = ?1 AND (original_year = 0 OR shared & ?5)",
                )?
                .execute(params![id, year, month, day, ORIGINAL_DATE, on])?,

            Write::Bpm(bpm) => conn
                .prepare_cached(
                    "UPDATE tracks SET bpm = ?2, bpm_source = ?3, shared = shared | ?4
                      WHERE id = ?1 AND bpm IS NULL",
                )?
                .execute(params![id, bpm, Source::Measured.code(), BPM])?,
        };

        Ok(())
    }
}

/// The linked tracks, each group in the order `members` gives: the original lends first.
fn rows(conn: &Connection) -> rusqlite::Result<Vec<Row>> {
    let mut stmt = conn.prepare_cached(
        "SELECT t.id, l.group_id, t.source = 'local', t.sub = 0, t.duration_ms, t.genre,
                t.original_year, t.original_month, t.original_day, t.bpm, t.shared
           FROM track_links l JOIN tracks t ON t.id = l.track_id
          WHERE l.group_id <> ?1
          ORDER BY l.group_id, t.id",
    )?;

    stmt.query_map([APART], |r| {
        Ok(Row {
            id: r.get(0)?,
            group: r.get(1)?,
            local: r.get(2)?,
            whole_file: r.get(3)?,
            duration_ms: r.get(4)?,
            genre: r.get(5)?,
            original: (r.get(6)?, r.get(7)?, r.get(8)?),
            bpm: r.get(9)?,
            shared: r.get(10)?,
        })
    })?
    .collect()
}

fn plan(conn: &Connection, rows: &[Row]) -> rusqlite::Result<Vec<(i64, Write)>> {
    let mut writes = Vec::new();

    for group in rows.chunk_by(|a, b| a.group == b.group) {
        let settled = |field: i64| group.iter().all(|row| row.holds(field) || !row.local);
        let empty = |field: i64| {
            group
                .iter()
                .all(|row| !row.holds(field) && row.shared & field == 0)
        };
        let idle = |field: i64| settled(field) || empty(field);
        let measured =
            group.iter().all(|row| row.bpm.is_some()) || group.iter().all(|row| row.bpm.is_none());
        if idle(GENRE) && idle(ORIGINAL_DATE) && measured {
            continue;
        }

        let order = members(conn, group[0].id)?;
        let ranked: Vec<&Row> = order
            .iter()
            .filter_map(|id| group.iter().find(|row| row.id == *id))
            .collect();
        let genre = ranked.iter().find(|row| row.holds(GENRE));
        let original = ranked.iter().find(|row| row.holds(ORIGINAL_DATE));

        for row in group.iter().filter(|row| row.local) {
            if !row.holds(GENRE) {
                let lent = genre.map_or("", |lender| lender.genre.as_str());
                if lent != row.genre {
                    let on = if lent.is_empty() { 0 } else { GENRE };
                    writes.push((row.id, Write::Genre(lent.to_string(), on)));
                }
            }

            if !row.holds(ORIGINAL_DATE) {
                let lent = original.map_or((0, 0, 0), |lender| lender.original);
                if lent != row.original {
                    let on = if lent.0 == 0 { 0 } else { ORIGINAL_DATE };
                    writes.push((row.id, Write::Original(lent, on)));
                }
            }

            if row.bpm.is_none()
                && let Some(bpm) = ranked
                    .iter()
                    // A borrowed one passed on could end up past the length limit.
                    .filter(|other| other.shared & BPM == 0 && other.same_length(row))
                    .find_map(|other| other.bpm)
            {
                writes.push((row.id, Write::Bpm(bpm)));
            }
        }
    }

    Ok(writes)
}

/// The tracks that hold something from a group they're no longer in, or that no longer has
/// anyone else.
fn strays(conn: &Connection) -> rusqlite::Result<Vec<(i64, i64)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT t.id, t.shared FROM tracks t
          WHERE t.shared <> 0
            AND NOT EXISTS (
                SELECT 1 FROM track_links l
                  JOIN track_links o ON o.group_id = l.group_id AND o.track_id <> l.track_id
                  JOIN tracks x ON x.id = o.track_id
                 WHERE l.track_id = t.id AND l.group_id <> ?1)",
    )?;

    stmt.query_map([APART], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}

fn give_back(conn: &Connection, id: i64, shared: i64) -> rusqlite::Result<()> {
    if shared & GENRE != 0 {
        conn.execute("UPDATE tracks SET genre = '' WHERE id = ?1", [id])?;
    }
    if shared & ORIGINAL_DATE != 0 {
        conn.execute(
            "UPDATE tracks SET original_year = 0, original_month = 0, original_day = 0
              WHERE id = ?1",
            [id],
        )?;
    }
    if shared & BPM != 0 {
        conn.execute(
            "UPDATE tracks SET bpm = NULL, bpm_source = NULL WHERE id = ?1 AND bpm_source = ?2",
            params![id, Source::Measured.code()],
        )?;
    }
    if shared & ANALYSIS != 0 {
        conn.execute("DELETE FROM embeddings WHERE track_id = ?1", [id])?;
    }

    conn.execute("UPDATE tracks SET shared = 0 WHERE id = ?1", [id])?;
    Ok(())
}

/// Copies the analyses linked tracks of the same length have and a track lacks. Gives the
/// tracks that got one.
fn share_analysis(conn: &mut Connection) -> rusqlite::Result<Vec<i64>> {
    let lent: Vec<(i64, i64, String)> = {
        let mut stmt = conn.prepare_cached(
            "SELECT t.id, MIN(o.id), e.model
               FROM track_links l
               JOIN tracks t ON t.id = l.track_id
               JOIN track_links k ON k.group_id = l.group_id AND k.track_id <> l.track_id
               JOIN tracks o ON o.id = k.track_id
               JOIN embeddings e ON e.track_id = o.id
              WHERE l.group_id <> ?1
                AND t.source = 'local' AND o.source = 'local'
                AND t.sub = 0 AND o.sub = 0
                AND t.duration_ms > 0 AND o.duration_ms > 0
                AND abs(t.duration_ms - o.duration_ms) <= ?2
                AND o.shared & ?3 = 0
                AND NOT EXISTS (
                    SELECT 1 FROM embeddings x WHERE x.track_id = t.id AND x.model = e.model)
              GROUP BY t.id, e.model",
        )?;
        stmt.query_map([APART, SAME_LENGTH_MS, ANALYSIS], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    if lent.is_empty() {
        return Ok(Vec::new());
    }

    let tx = crate::store::write_transaction(conn)?;
    for (to, from, model) in &lent {
        tx.prepare_cached(
            "INSERT OR IGNORE INTO embeddings (track_id, model, dim, vec)
             SELECT ?1, model, dim, vec FROM embeddings WHERE track_id = ?2 AND model = ?3",
        )?
        .execute(params![to, from, model])?;
        tx.prepare_cached("UPDATE tracks SET shared = shared | ?2 WHERE id = ?1")?
            .execute(params![to, ANALYSIS])?;
    }
    crate::embeddings::note_write(&tx);
    tx.commit()?;

    Ok(lent.into_iter().map(|(to, _, _)| to).collect())
}

/// The ones among `ids` that can wait for a linked track of the same length, also among them, to
/// be measured first. What that one gives, `share` copies.
pub fn can_wait(conn: &Connection, ids: &[i64]) -> rusqlite::Result<HashSet<i64>> {
    let asked: HashSet<i64> = ids.iter().copied().collect();
    let rows = rows(conn)?;
    let mut waiting = HashSet::new();
    let mut leaders: HashMap<i64, Vec<&Row>> = HashMap::new();

    for row in rows
        .iter()
        .filter(|row| row.local && asked.contains(&row.id))
    {
        let first = leaders.entry(row.group).or_default();
        if first.iter().any(|leader| leader.same_length(row)) {
            waiting.insert(row.id);
        } else {
            first.push(row);
        }
    }

    Ok(waiting)
}

#[cfg(test)]
mod tests;
