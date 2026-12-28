use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};

pub mod share;

/// A track the user unlinked or left out of the duplicates. `settle` leaves it alone, or the
/// next scan links it straight back.
const APART: i64 = 0;

/// `store::insert_batch`'s upsert spells the same numbers out.
const FROM_TAGS: i64 = 0;

const FROM_LOOKUP: i64 = 1;

const LOOKUP_MISSED: i64 = 2;

pub fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    // A table that already has the column refuses the ALTER, and that's fine.
    for column in [
        "ALTER TABLE tracks ADD COLUMN recording_id TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE tracks ADD COLUMN isrc TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE tracks ADD COLUMN recording_source INTEGER NOT NULL DEFAULT 0",
    ] {
        let _ = conn.execute(column, []);
    }

    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_tracks_recording_id
             ON tracks (recording_id) WHERE recording_id <> '';
         CREATE INDEX IF NOT EXISTS idx_tracks_isrc ON tracks (isrc) WHERE isrc <> '';
         CREATE INDEX IF NOT EXISTS idx_tracks_twin
             ON tracks (title COLLATE NOCASE, artist COLLATE NOCASE);
         CREATE TABLE IF NOT EXISTS track_links (
             track_id INTEGER PRIMARY KEY,
             group_id INTEGER NOT NULL,
             source   TEXT NOT NULL DEFAULT '',
             path     TEXT NOT NULL DEFAULT ''
         );
         CREATE INDEX IF NOT EXISTS idx_track_links_group ON track_links (group_id);",
    )
}

/// Empty unless it has a UUID's shape, so a junk tag never matches another.
pub fn recording_id(tag: &str) -> String {
    let id = tag.trim().to_ascii_lowercase();
    let shaped = id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        });

    if shaped { id } else { String::new() }
}

pub fn isrc(tag: &str) -> String {
    let code: String = tag
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();

    if code.len() == 12 && code.bytes().all(|b| b.is_ascii_alphanumeric()) {
        code
    } else {
        String::new()
    }
}

/// The tracks linked to this one, itself included, the original first: the one the user chose,
/// or else the earliest original year, a track's own year where it has none, with
/// various-artists albums last.
pub fn members(conn: &Connection, id: i64) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT t.id, CASE WHEN t.original_year > 0 THEN t.original_year ELSE t.year END AS first
           FROM track_links l JOIN tracks t ON t.id = l.track_id
          WHERE l.group_id <> ?2
            AND l.group_id = (SELECT group_id FROM track_links WHERE track_id = ?1)
          ORDER BY l.original DESC, t.album_artist = ?3, first = 0, first, t.id",
    )?;
    let ids: Vec<i64> = stmt
        .query_map(
            params![id, APART, crate::compilation::VARIOUS_ARTISTS],
            |row| row.get(0),
        )?
        .collect::<rusqlite::Result<_>>()?;

    Ok(if ids.len() < 2 { vec![id] } else { ids })
}

pub fn groups(conn: &Connection) -> rusqlite::Result<HashMap<i64, i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT l.track_id, l.group_id FROM track_links l
           JOIN tracks t ON t.id = l.track_id
          WHERE l.group_id <> ?1",
    )?;
    let pairs: Vec<(i64, i64)> = stmt
        .query_map([APART], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;

    let mut sizes: HashMap<i64, u32> = HashMap::new();
    for (_, group) in &pairs {
        *sizes.entry(*group).or_default() += 1;
    }

    Ok(pairs
        .into_iter()
        .filter(|(_, group)| sizes[group] > 1)
        .collect())
}

/// Whether the user chose this track as its group's original.
pub fn is_chosen(conn: &Connection, id: i64) -> rusqlite::Result<bool> {
    conn.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM track_links WHERE track_id = ?1 AND original = 1)",
    )?
    .query_row([id], |row| row.get(0))
}

/// Makes a track its group's original, or leaves the group to pick one by date. False where the
/// track isn't linked.
pub fn choose_original(conn: &Connection, id: i64, on: bool) -> rusqlite::Result<bool> {
    let changed = conn.execute(
        "UPDATE track_links SET original = (?2 AND track_id = ?1)
          WHERE group_id <> ?3
            AND group_id = (SELECT group_id FROM track_links WHERE track_id = ?1)",
        params![id, on, APART],
    )?;

    Ok(changed > 0)
}

pub fn is_linked(conn: &Connection, id: i64) -> rusqlite::Result<bool> {
    Ok(members(conn, id)?.len() > 1)
}

pub fn fold_counts(conn: &Connection, counts: &mut HashMap<i64, u32>) -> rusqlite::Result<()> {
    let groups = groups(conn)?;
    if groups.is_empty() {
        return Ok(());
    }

    let mut sums: HashMap<i64, u32> = HashMap::new();
    for (track, group) in &groups {
        if let Some(n) = counts.get(track) {
            *sums.entry(*group).or_default() += n;
        }
    }

    for (track, group) in &groups {
        if let Some(&sum) = sums.get(group) {
            counts.insert(*track, sum);
        }
    }

    Ok(())
}

pub fn fold_last_played(conn: &Connection, last: &mut HashMap<i64, i64>) -> rusqlite::Result<()> {
    let groups = groups(conn)?;
    if groups.is_empty() {
        return Ok(());
    }

    let mut latest: HashMap<i64, i64> = HashMap::new();
    for (track, group) in &groups {
        if let Some(&at) = last.get(track) {
            let seen = latest.entry(*group).or_insert(at);
            *seen = (*seen).max(at);
        }
    }

    for (track, group) in &groups {
        if let Some(&at) = latest.get(group) {
            last.insert(*track, at);
        }
    }

    Ok(())
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub tracks: Vec<i64>,
    pub rated: Vec<(i64, u8)>,
}

impl Change {
    fn absorb(&mut self, other: Change) {
        self.tracks.extend(other.tracks);
        self.rated.extend(other.rated);
    }
}

pub fn link(conn: &mut Connection, ids: &[i64]) -> rusqlite::Result<Change> {
    let tx = crate::store::write_transaction(conn)?;
    let change = link_in(&tx, ids)?;
    tx.commit()?;
    Ok(change)
}

fn link_in(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Change> {
    let mut ids: Vec<i64> = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    if ids.len() < 2 {
        return Ok(Change::default());
    }

    let mut group_of =
        conn.prepare_cached("SELECT group_id FROM track_links WHERE track_id = ?1")?;
    let mut merging: Vec<i64> = Vec::new();
    for &id in &ids {
        if let Some(group) = group_of
            .query_row([id], |row| row.get::<_, i64>(0))
            .optional()?
            && group != APART
        {
            merging.push(group);
        }
    }
    merging.sort_unstable();
    merging.dedup();

    let target = match merging.first() {
        Some(&group) => group,
        None => conn.query_row(
            "SELECT COALESCE(MAX(group_id), 0) + 1 FROM track_links",
            [],
            |row| row.get(0),
        )?,
    };

    // One original a group: the oldest group that has one chosen keeps it.
    let mut chosen = None;
    for group in &merging {
        chosen = conn
            .query_row(
                "SELECT track_id FROM track_links WHERE group_id = ?1 AND original = 1",
                [group],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        if chosen.is_some() {
            break;
        }
    }

    for &group in merging.iter().skip(1) {
        conn.execute(
            "UPDATE track_links SET group_id = ?2 WHERE group_id = ?1",
            params![group, target],
        )?;
    }

    let mut join = conn.prepare_cached(
        "INSERT INTO track_links (track_id, group_id, source, path)
         SELECT id, ?2, source, CASE WHEN sub = 0 THEN path ELSE path || '#' || sub END
           FROM tracks WHERE id = ?1
         ON CONFLICT (track_id) DO UPDATE SET group_id = excluded.group_id",
    )?;
    for &id in &ids {
        join.execute(params![id, target])?;
    }
    if let Some(chosen) = chosen {
        choose_original(conn, chosen, true)?;
    }

    let tracks = members(conn, ids[0])?;
    let rated = share_rating(conn, &tracks)?;
    Ok(Change { tracks, rated })
}

fn share_rating(conn: &Connection, members: &[i64]) -> rusqlite::Result<Vec<(i64, u8)>> {
    let mut read = conn.prepare_cached("SELECT rating FROM tracks WHERE id = ?1")?;
    let mut ratings = Vec::with_capacity(members.len());
    for &id in members {
        ratings.push(read.query_row([id], |row| row.get::<_, u8>(0))?);
    }

    let Some(&rating) = ratings.iter().find(|&&r| r > 0) else {
        return Ok(Vec::new());
    };

    let mut rated = Vec::new();
    for (&id, &old) in members.iter().zip(&ratings) {
        if old != rating {
            crate::store::set_rating(conn, id, rating)?;
            rated.push((id, rating));
        }
    }

    Ok(rated)
}

pub fn unlink(conn: &mut Connection, ids: &[i64]) -> rusqlite::Result<Change> {
    let tx = crate::store::write_transaction(conn)?;
    let change = unlink_in(&tx, ids)?;
    tx.commit()?;
    Ok(change)
}

fn unlink_in(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Change> {
    let mut tracks = Vec::new();

    for &id in ids {
        let group = members(conn, id)?;
        if group.len() < 2 {
            continue;
        }

        conn.execute(
            "UPDATE track_links SET group_id = ?2, original = 0 WHERE track_id = ?1",
            params![id, APART],
        )?;
        tracks.extend(group.iter().copied());

        // Dead rows count: a pruned member may come back.
        let left: Vec<i64> = group.into_iter().filter(|&m| m != id).collect();
        let rows: i64 = conn.query_row(
            "SELECT COUNT(*) FROM track_links WHERE group_id =
                 (SELECT group_id FROM track_links WHERE track_id = ?1)",
            [left[0]],
            |row| row.get(0),
        )?;
        if rows == 1 {
            conn.execute("DELETE FROM track_links WHERE track_id = ?1", [left[0]])?;
        }
    }

    tracks.sort_unstable();
    tracks.dedup();
    Ok(Change {
        tracks,
        rated: Vec::new(),
    })
}

/// The tracks kept apart from their copies.
pub fn apart(conn: &Connection) -> rusqlite::Result<HashSet<i64>> {
    let mut stmt = conn.prepare_cached("SELECT track_id FROM track_links WHERE group_id = ?1")?;

    stmt.query_map([APART], |row| row.get(0))?.collect()
}

/// Keeps a track apart from its copies, out of any group it was linked into, or lets it be
/// matched and linked again.
pub fn set_apart(conn: &mut Connection, id: i64, on: bool) -> rusqlite::Result<Change> {
    if !on {
        conn.execute(
            "DELETE FROM track_links WHERE track_id = ?1 AND group_id = ?2",
            params![id, APART],
        )?;
        return Ok(Change::default());
    }

    let tx = crate::store::write_transaction(conn)?;
    let change = unlink_in(&tx, &[id])?;
    tx.execute(
        "INSERT INTO track_links (track_id, group_id, source, path)
         SELECT id, ?2, source, CASE WHEN sub = 0 THEN path ELSE path || '#' || sub END
           FROM tracks WHERE id = ?1
         ON CONFLICT (track_id) DO UPDATE SET group_id = excluded.group_id",
        params![id, APART],
    )?;
    tx.commit()?;

    Ok(change)
}

const KEYS: [&str; 2] = ["recording_id", "isrc"];

/// The values of `column` that more than one local track shares and that aren't linked yet.
fn unlinked_sets(column: &str) -> String {
    format!(
        "SELECT t.{column} FROM tracks t
           LEFT JOIN track_links l ON l.track_id = t.id
          WHERE t.{column} <> '' AND t.source = 'local'
            AND (l.group_id IS NULL OR l.group_id <> ?1)
          GROUP BY t.{column}
         HAVING COUNT(*) > 1
            AND (COUNT(l.group_id) < COUNT(*) OR COUNT(DISTINCT l.group_id) > 1)"
    )
}

pub fn settle(conn: &mut Connection) -> rusqlite::Result<Change> {
    // Most scans have nothing to link, and the write transaction would hold the lock through
    // these reads: 44 ms on 50,000 tracks that all carry a recording id.
    let mut pending = false;
    for column in KEYS {
        pending |= conn.query_row(
            &format!("SELECT EXISTS ({})", unlinked_sets(column)),
            [APART],
            |row| row.get::<_, bool>(0),
        )?;
    }
    if !pending {
        return Ok(Change::default());
    }

    let tx = crate::store::write_transaction(conn)?;
    let mut change = Change::default();

    for column in KEYS {
        let sets: Vec<String> = {
            let mut stmt = tx.prepare(&unlinked_sets(column))?;
            stmt.query_map([APART], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };

        let mut holders = tx.prepare(&format!(
            "SELECT t.id FROM tracks t
               LEFT JOIN track_links l ON l.track_id = t.id
              WHERE t.{column} = ?1 AND t.source = 'local'
                AND (l.group_id IS NULL OR l.group_id <> ?2)"
        ))?;
        for key in sets {
            let ids: Vec<i64> = holders
                .query_map(params![key, APART], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            change.absorb(link_in(&tx, &ids)?);
        }
    }

    tx.commit()?;
    change.tracks.sort_unstable();
    change.tracks.dedup();
    Ok(change)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Unidentified {
    pub id: i64,
    pub path: String,
    pub duration_ms: u32,
}

const UNIDENTIFIED: &str = "FROM tracks t
          WHERE t.source = 'local' AND t.sub = 0
            AND t.recording_id = '' AND t.recording_source = ?1
            AND t.title <> '' AND t.duration_ms > 0
            AND EXISTS (
                SELECT 1 FROM tracks o
                 WHERE o.title = t.title COLLATE NOCASE
                   AND o.artist = t.artist COLLATE NOCASE
                   AND o.album <> t.album COLLATE NOCASE
                   AND o.source = 'local' AND o.sub = 0)";

pub fn unidentified(conn: &Connection) -> rusqlite::Result<Vec<Unidentified>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT t.id, t.path, t.duration_ms {UNIDENTIFIED} ORDER BY t.path"
    ))?;
    let rows = stmt.query_map([FROM_TAGS], |row| {
        Ok(Unidentified {
            id: row.get(0)?,
            path: row.get(1)?,
            duration_ms: row.get(2)?,
        })
    })?;

    rows.collect()
}

pub fn unidentified_count(conn: &Connection) -> rusqlite::Result<u64> {
    let mut stmt = conn.prepare_cached(&format!("SELECT COUNT(*) {UNIDENTIFIED}"))?;
    let count: i64 = stmt.query_row([FROM_TAGS], |row| row.get(0))?;

    Ok(count as u64)
}

pub fn set_found(conn: &Connection, id: i64, found: Option<&str>) -> rusqlite::Result<()> {
    let found = found.map(recording_id).filter(|id| !id.is_empty());
    let source = match found {
        Some(_) => FROM_LOOKUP,
        None => LOOKUP_MISSED,
    };
    conn.execute(
        "UPDATE tracks SET recording_id = ?2, recording_source = ?3 WHERE id = ?1",
        params![id, found.unwrap_or_default(), source],
    )?;

    Ok(())
}

pub fn reattach(conn: &Connection) -> rusqlite::Result<()> {
    use crate::store::update_if_any;

    const KEY: &str = "CASE WHEN t.sub = 0 THEN t.path ELSE t.path || '#' || t.sub END";
    const GONE: &str = "NOT EXISTS (SELECT 1 FROM tracks x WHERE x.id = track_links.track_id)";

    update_if_any(
        conn,
        "track_links, tracks t",
        &format!("UPDATE track_links SET source = t.source, path = {KEY} FROM tracks t"),
        &format!(
            "t.id = track_links.track_id
               AND (track_links.source <> t.source OR track_links.path <> {KEY})"
        ),
    )?;

    // Matching on the key alone scans every track of the source for each dangling link: 10 s
    // for 2,000 of them against 50,000 tracks. Each half adds an equality the (source, path,
    // sub) index can take, a bare path or the path before "#sub", and between them they cover
    // every match.
    let stem = "rtrim(track_links.path, '0123456789')";
    let matches = format!("t.source = track_links.source AND {KEY} = track_links.path");
    let bare = format!("{matches} AND t.path = track_links.path");
    let cue = format!("{matches} AND t.path = substr({stem}, 1, length({stem}) - 1)");

    for half in [&bare, &cue] {
        update_if_any(
            conn,
            "track_links, tracks t",
            "UPDATE OR IGNORE track_links SET track_id = t.id FROM tracks t",
            &format!("track_links.path <> '' AND {half} AND {GONE}"),
        )?;
    }
    update_if_any(
        conn,
        "track_links",
        "DELETE FROM track_links",
        &format!(
            "{GONE}
               AND (EXISTS (SELECT 1 FROM tracks t WHERE {bare})
                 OR EXISTS (SELECT 1 FROM tracks t WHERE {cue}))"
        ),
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store;

    fn library() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        conn
    }

    fn track(conn: &Connection, path: &str, album_artist: &str, year: u16) -> i64 {
        conn.execute(
            "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                                 disc_no, track_no, duration_ms, codec, bitrate, sample_rate,
                                 bit_depth, size, mtime)
             VALUES (?1, 'Yesterday', 'The Beatles', ?2, ?1, '', ?3,
                     0, 1, 125000, 'flac', 900, 44100, 16, 1, 1)",
            params![path, album_artist, year],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn tag(conn: &Connection, id: i64, column: &str, value: &str) {
        conn.execute(
            &format!("UPDATE tracks SET {column} = ?2 WHERE id = ?1"),
            params![id, value],
        )
        .unwrap();
    }

    fn rating(conn: &Connection, id: i64) -> u8 {
        conn.query_row("SELECT rating FROM tracks WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .unwrap()
    }

    const MBID: &str = "1f518811-7cf9-4bdc-a656-0958e450b9b1";

    #[test]
    fn ids_normalize_and_junk_reads_empty() {
        assert_eq!(recording_id(&format!(" {} ", MBID.to_uppercase())), MBID);
        assert_eq!(recording_id("not-an-id"), "");
        assert_eq!(isrc("gb-ayE-65-00001"), "GBAYE6500001");
        assert_eq!(isrc("GBAYE65"), "");
    }

    #[test]
    fn members_list_the_original_first() {
        let mut conn = library();
        let compilation = track(&conn, "/m/1/yesterday.flac", "Various Artists", 1965);
        let reissue = track(&conn, "/m/past/yesterday.flac", "The Beatles", 1988);
        let original = track(&conn, "/m/help/yesterday.flac", "The Beatles", 1965);
        let undated = track(&conn, "/m/x/yesterday.flac", "The Beatles", 0);

        link(&mut conn, &[compilation, reissue, original, undated]).unwrap();
        assert_eq!(
            members(&conn, reissue).unwrap(),
            vec![original, reissue, undated, compilation]
        );
        assert_eq!(members(&conn, 999).unwrap(), vec![999]);
    }

    #[test]
    fn the_original_goes_by_the_original_year_first() {
        let mut conn = library();
        let compilation = track(&conn, "/m/compilation/unity.flac", "Operation Ivy", 1991);
        let reissue = track(&conn, "/m/energy/unity.flac", "Operation Ivy", 1991);
        let remaster = track(&conn, "/m/energy-2007/unity.flac", "Operation Ivy", 2007);
        let undated = track(&conn, "/m/x/unity.flac", "Operation Ivy", 0);
        tag(&conn, compilation, "original_year", "1991");
        tag(&conn, reissue, "original_year", "1989");
        tag(&conn, remaster, "original_year", "1989");
        store::set_rating(&conn, compilation, 40).unwrap();
        store::set_rating(&conn, reissue, 80).unwrap();

        link(&mut conn, &[compilation, reissue, remaster, undated]).unwrap();
        assert_eq!(
            members(&conn, compilation).unwrap(),
            vec![reissue, remaster, compilation, undated]
        );
        assert_eq!(rating(&conn, compilation), 80, "the original's rating wins");
    }

    #[test]
    fn a_chosen_original_comes_first_until_its_unlinked_or_let_go() {
        let mut conn = library();
        let first = track(&conn, "/m/a.flac", "A", 1990);
        let second = track(&conn, "/m/b.flac", "A", 1995);
        let compilation = track(&conn, "/m/c.flac", "Various Artists", 1999);
        let lone = track(&conn, "/m/d.flac", "A", 1980);

        assert!(!choose_original(&conn, lone, true).unwrap(), "not linked");
        link(&mut conn, &[first, second, compilation]).unwrap();
        assert!(choose_original(&conn, compilation, true).unwrap());
        assert_eq!(
            members(&conn, first).unwrap(),
            vec![compilation, first, second]
        );

        // A second choice takes over from the first.
        choose_original(&conn, second, true).unwrap();
        assert!(!is_chosen(&conn, compilation).unwrap());
        assert_eq!(
            members(&conn, first).unwrap(),
            vec![second, first, compilation]
        );

        choose_original(&conn, second, false).unwrap();
        assert_eq!(
            members(&conn, first).unwrap(),
            vec![first, second, compilation]
        );

        choose_original(&conn, second, true).unwrap();
        unlink(&mut conn, &[second]).unwrap();
        assert!(!is_chosen(&conn, second).unwrap());
        link(&mut conn, &[first, second]).unwrap();
        assert_eq!(members(&conn, first).unwrap()[0], first);
    }

    #[test]
    fn a_merge_keeps_the_older_groups_chosen_original() {
        let mut conn = library();
        let ids: Vec<i64> = (0..6)
            .map(|n| track(&conn, &format!("/m/{n}.flac"), "A", 2000 - n))
            .collect();
        link(&mut conn, &ids[0..2]).unwrap();
        link(&mut conn, &ids[2..4]).unwrap();
        link(&mut conn, &ids[4..6]).unwrap();
        choose_original(&conn, ids[2], true).unwrap();
        choose_original(&conn, ids[4], true).unwrap();

        link(&mut conn, &[ids[0], ids[3], ids[5]]).unwrap();
        assert_eq!(members(&conn, ids[0]).unwrap()[0], ids[2]);
        assert!(!is_chosen(&conn, ids[4]).unwrap());
    }

    #[test]
    fn a_link_takes_the_originals_rating_or_the_copys() {
        let mut conn = library();
        let original = track(&conn, "/m/help/a.flac", "The Beatles", 1965);
        let copy = track(&conn, "/m/1/a.flac", "The Beatles", 2000);
        store::set_rating(&conn, original, 80).unwrap();
        store::set_rating(&conn, copy, 40).unwrap();

        let change = link(&mut conn, &[copy, original]).unwrap();
        assert_eq!(change.rated, vec![(copy, 80)]);
        assert_eq!(rating(&conn, copy), 80);

        let bare = track(&conn, "/m/help/b.flac", "The Beatles", 1965);
        let rated = track(&conn, "/m/1/b.flac", "The Beatles", 2000);
        store::set_rating(&conn, rated, 60).unwrap();
        link(&mut conn, &[bare, rated]).unwrap();
        assert_eq!(rating(&conn, bare), 60);
    }

    #[test]
    fn linking_into_a_group_merges_it() {
        let mut conn = library();
        let a = track(&conn, "/m/a.flac", "A", 2000);
        let b = track(&conn, "/m/b.flac", "A", 2001);
        let c = track(&conn, "/m/c.flac", "A", 2002);
        let d = track(&conn, "/m/d.flac", "A", 2003);

        link(&mut conn, &[a, b]).unwrap();
        link(&mut conn, &[c, d]).unwrap();
        let change = link(&mut conn, &[b, c]).unwrap();
        assert_eq!(change.tracks, vec![a, b, c, d]);
        assert_eq!(members(&conn, d).unwrap(), vec![a, b, c, d]);
    }

    #[test]
    fn settle_links_shared_ids_and_leaves_the_unlinked_apart() {
        let mut conn = library();
        let a = track(&conn, "/m/a.flac", "A", 2000);
        let b = track(&conn, "/m/b.flac", "A", 2001);
        let c = track(&conn, "/m/c.flac", "A", 2002);
        let other = track(&conn, "/m/other.flac", "A", 2003);
        tag(&conn, a, "recording_id", MBID);
        tag(&conn, b, "recording_id", MBID);

        tag(&conn, b, "isrc", "GBAYE6500001");
        tag(&conn, c, "isrc", "GBAYE6500001");
        tag(&conn, other, "isrc", "GBAYE6500002");

        let change = settle(&mut conn).unwrap();
        assert_eq!(change.tracks, vec![a, b, c]);
        assert_eq!(members(&conn, a).unwrap(), vec![a, b, c]);
        assert_eq!(members(&conn, other).unwrap(), vec![other]);
        assert_eq!(settle(&mut conn).unwrap(), Change::default(), "settled");

        unlink(&mut conn, &[c]).unwrap();
        assert_eq!(members(&conn, a).unwrap(), vec![a, b]);
        assert_eq!(settle(&mut conn).unwrap(), Change::default(), "c stays out");
        assert_eq!(members(&conn, c).unwrap(), vec![c]);

        link(&mut conn, &[a, c]).unwrap();
        assert_eq!(members(&conn, c).unwrap(), vec![a, b, c]);
    }

    #[test]
    fn a_track_left_out_stays_apart_until_its_put_back() {
        let mut conn = library();
        let studio = track(&conn, "/m/nimrod.flac", "Green Day", 1997);
        let copy = track(&conn, "/m/hits.flac", "Green Day", 2001);
        let live = track(&conn, "/m/bbc.flac", "Green Day", 2021);
        for id in [studio, copy, live] {
            tag(&conn, id, "recording_id", MBID);
        }

        assert_eq!(set_apart(&mut conn, live, true).unwrap(), Change::default());
        settle(&mut conn).unwrap();
        assert_eq!(members(&conn, studio).unwrap(), vec![studio, copy]);
        assert_eq!(apart(&conn).unwrap(), HashSet::from([live]));

        set_apart(&mut conn, live, false).unwrap();
        assert!(apart(&conn).unwrap().is_empty());
        settle(&mut conn).unwrap();
        assert_eq!(members(&conn, live).unwrap(), vec![studio, copy, live]);

        // Out of a group it was linked into, the rest stay linked.
        let change = set_apart(&mut conn, live, true).unwrap();
        assert_eq!(change.tracks, vec![studio, copy, live]);
        assert_eq!(members(&conn, studio).unwrap(), vec![studio, copy]);
        assert_eq!(members(&conn, live).unwrap(), vec![live]);

        // Putting back a linked track leaves its link alone.
        set_apart(&mut conn, copy, false).unwrap();
        assert_eq!(members(&conn, studio).unwrap(), vec![studio, copy]);
    }

    #[test]
    fn unlinking_one_of_two_dissolves_the_group() {
        let mut conn = library();
        let a = track(&conn, "/m/a.flac", "A", 2000);
        let b = track(&conn, "/m/b.flac", "A", 2001);
        tag(&conn, a, "recording_id", MBID);
        tag(&conn, b, "recording_id", MBID);
        settle(&mut conn).unwrap();

        let change = unlink(&mut conn, &[a]).unwrap();
        assert_eq!(change.tracks, vec![a, b]);
        assert!(!is_linked(&conn, b).unwrap());

        let c = track(&conn, "/m/c.flac", "A", 2002);
        tag(&conn, c, "recording_id", MBID);
        settle(&mut conn).unwrap();
        assert_eq!(members(&conn, b).unwrap(), vec![b, c]);
    }

    #[test]
    fn the_unidentified_count_matches_the_rows_a_lookup_would_ask_about() {
        let mut conn = library();
        let old = |conn: &Connection| unidentified(conn).unwrap().len() as u64;
        assert_eq!(unidentified_count(&conn).unwrap(), 0);

        let album = track(&conn, "/m/help/yesterday.flac", "The Beatles", 1965);
        let best_of = track(&conn, "/m/1/yesterday.flac", "The Beatles", 2000);
        let tagged = track(&conn, "/m/past/yesterday.flac", "The Beatles", 1988);
        tag(&conn, tagged, "recording_id", MBID);
        let looked_up = track(&conn, "/m/live/yesterday.flac", "The Beatles", 1990);
        set_found(&conn, looked_up, None).unwrap();
        let reissue = track(&conn, "/m/re/yesterday.flac", "The Beatles", 2009);
        let remaster = track(&conn, "/m/rm/yesterday.flac", "The Beatles", 2015);
        link(&mut conn, &[reissue, remaster]).unwrap();
        let loner = track(&conn, "/m/other.flac", "The Beatles", 1970);
        tag(&conn, loner, "title", "Something");

        assert!(old(&conn) > 0, "the seed has rows a lookup would ask about");
        assert_eq!(unidentified_count(&conn).unwrap(), old(&conn));

        tag(&conn, album, "recording_id", MBID);
        tag(&conn, best_of, "title", "Yesterday (Live)");
        assert_eq!(unidentified_count(&conn).unwrap(), old(&conn));
    }

    #[test]
    fn a_lookup_asks_only_about_files_an_id_could_link() {
        let conn = library();
        let album = track(&conn, "/m/help/yesterday.flac", "The Beatles", 1965);
        let best_of = track(&conn, "/m/1/yesterday.flac", "The Beatles", 2000);
        let tagged = track(&conn, "/m/past/yesterday.flac", "The Beatles", 1988);
        tag(&conn, tagged, "recording_id", MBID);

        let loner = track(&conn, "/m/other.flac", "The Beatles", 1970);
        conn.execute(
            "UPDATE tracks SET title = 'Something' WHERE id = ?1",
            [loner],
        )
        .unwrap();

        let ids = |conn: &Connection| -> Vec<i64> {
            unidentified(conn)
                .unwrap()
                .into_iter()
                .map(|u| u.id)
                .collect()
        };
        assert_eq!(ids(&conn), vec![best_of, album]);

        conn.execute(
            "UPDATE tracks SET title = 'YESTERDAY' WHERE id = ?1",
            [album],
        )
        .unwrap();
        assert_eq!(ids(&conn), vec![best_of, album]);
        let plan: Vec<String> = conn
            .prepare(
                "EXPLAIN QUERY PLAN SELECT 1 FROM tracks t WHERE EXISTS (
                     SELECT 1 FROM tracks o
                      WHERE o.title = t.title COLLATE NOCASE
                        AND o.artist = t.artist COLLATE NOCASE)",
            )
            .unwrap()
            .query_map([], |row| row.get(3))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert!(
            plan.iter().any(|step| step.contains("idx_tracks_twin")),
            "{plan:?}"
        );

        set_found(&conn, album, Some(MBID)).unwrap();
        set_found(&conn, best_of, None).unwrap();
        assert_eq!(ids(&conn), Vec::<i64>::new(), "a miss isn't asked twice");
    }

    #[test]
    fn a_rescan_keeps_a_looked_up_id_until_the_tags_name_one() {
        let mut conn = library();

        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("rox-links-rescan-test.flac");
        std::fs::write(&file, b"stand-in for audio").unwrap();
        let mut row = crate::scanner::read_one(&file).expect("a fallback row");
        std::fs::remove_file(&file).unwrap();
        store::insert_batch(&mut conn, std::slice::from_ref(&row)).unwrap();
        let id: i64 = conn
            .query_row("SELECT id FROM tracks", [], |r| r.get(0))
            .unwrap();
        let stored = |conn: &Connection| -> (String, i64) {
            conn.query_row(
                "SELECT recording_id, recording_source FROM tracks WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
        };

        set_found(&conn, id, Some(MBID)).unwrap();
        store::insert_batch(&mut conn, std::slice::from_ref(&row)).unwrap();
        assert_eq!(stored(&conn), (MBID.to_string(), FROM_LOOKUP));

        let tagged = "2f518811-7cf9-4bdc-a656-0958e450b9b1";
        row.recording_id = tagged.into();
        store::insert_batch(&mut conn, std::slice::from_ref(&row)).unwrap();
        assert_eq!(stored(&conn), (tagged.to_string(), FROM_TAGS));

        row.recording_id = String::new();
        set_found(&conn, id, None).unwrap();
        store::insert_batch(&mut conn, std::slice::from_ref(&row)).unwrap();
        assert_eq!(stored(&conn), (String::new(), FROM_TAGS));
    }

    #[test]
    fn counts_fold_to_the_groups_sum() {
        let mut conn = library();
        let a = track(&conn, "/m/a.flac", "A", 2000);
        let b = track(&conn, "/m/b.flac", "A", 2001);
        let loner = track(&conn, "/m/c.flac", "A", 2002);
        link(&mut conn, &[a, b]).unwrap();

        let mut counts = HashMap::from([(a, 3), (loner, 5)]);
        fold_counts(&conn, &mut counts).unwrap();
        assert_eq!(counts, HashMap::from([(a, 3), (b, 3), (loner, 5)]));

        let mut last = HashMap::from([(a, 100), (b, 250), (loner, 7)]);
        fold_last_played(&conn, &mut last).unwrap();
        assert_eq!(last, HashMap::from([(a, 250), (b, 250), (loner, 7)]));

        conn.execute(
            "INSERT INTO listens (track_id, played_at, title, artist, album, genre)
             VALUES (?1, 1, '', '', '', '')",
            [a],
        )
        .unwrap();
        let plays = store::plays_for_ids(&conn, &[b, loner]).unwrap();
        let played = crate::listens::Played { count: 1, last: 1 };
        assert_eq!(plays.get(&b), Some(&played), "a's listen counts for b");
        assert_eq!(plays.get(&loner), None);
    }

    #[test]
    fn a_link_follows_its_file_through_a_prune() {
        let mut conn = library();
        let a = track(&conn, "/m/a.flac", "A", 2000);
        let b = track(&conn, "/m/b.flac", "A", 2001);
        track(&conn, "/m/other.flac", "A", 2005);
        link(&mut conn, &[a, b]).unwrap();

        conn.execute("DELETE FROM tracks WHERE id = ?1", [b])
            .unwrap();
        assert_eq!(members(&conn, a).unwrap(), vec![a], "one live member");

        let back = track(&conn, "/m/b.flac", "A", 2001);
        assert_ne!(back, b);
        reattach(&conn).unwrap();
        assert_eq!(members(&conn, a).unwrap(), vec![a, back]);
    }

    #[test]
    fn link_writes_wait_for_a_held_lock() {
        use crate::store::lands_after_the_holder;

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("library.db");
        let mut conn = store::open(&path).unwrap();
        store::init_schema(&conn).unwrap();
        let a = track(&conn, "/m/help/yesterday.flac", "The Beatles", 1965);
        let b = track(&conn, "/m/1/yesterday.flac", "Various Artists", 2000);

        lands_after_the_holder(&path, || link(&mut conn, &[a, b]));
        assert_eq!(members(&conn, a).unwrap().len(), 2);

        lands_after_the_holder(&path, || unlink(&mut conn, &[a]));
        assert_eq!(members(&conn, a).unwrap(), vec![a]);

        // Settle reads first and only takes the lock with something to link.
        let c = track(&conn, "/m/help/help.flac", "The Beatles", 1965);
        let d = track(&conn, "/m/1/help.flac", "Various Artists", 2000);
        conn.execute(
            "UPDATE tracks SET recording_id = 'rec-help' WHERE id IN (?1, ?2)",
            [c, d],
        )
        .unwrap();
        lands_after_the_holder(&path, || settle(&mut conn));
        assert_eq!(members(&conn, c).unwrap().len(), 2);
    }
}
