//! Linked recordings: tracks the library holds on more than one release that
//! are the same recording, such as an album cut and its copy on a
//! compilation. A group's members share one rating, one favourite, one
//! lyrics sheet and one play count.
//!
//! A group has no owner. Its members are ordered original first (see
//! [`members`]), and that order only settles a disagreement: whose rating a
//! new group takes, whose lyrics show.
//!
//! Two ways in. The user links tracks by hand, and [`settle`] links tracks
//! whose files carry the same MusicBrainz recording id or the same ISRC.
//! MusicBrainz keeps a remaster on the original's recording and gives a
//! remix, an edit or a re-recording its own, so an equal id is the same
//! recording. Nothing looser links on its own: a matching artist, title and
//! length is a suggestion the duplicates window makes.
//!
//! A file with neither id can be given one by a lookup ([`set_found`]). That
//! id lives on the row alone, never in the file, and a rescan keeps it.
//!
//! Listens stay with the track that played (ADR 11). A group's count is a
//! sum taken at read time.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};

/// The group id of a track the user unlinked. [`settle`] leaves it alone, or
/// the next scan would link it straight back.
const APART: i64 = 0;

/// Where a row's `recording_id` came from, in `recording_source`. The upsert
/// in [`crate::store::insert_batch`] spells the same numbers out.
const FROM_TAGS: i64 = 0;
/// A lookup found it. A rescan keeps it while the tags name none.
const FROM_LOOKUP: i64 = 1;
/// A lookup found nothing, so [`unidentified`] doesn't offer the file again
/// until it changes.
const LOOKUP_MISSED: i64 = 2;

/// `source` and `path` snapshot the track the way a listen does, so a link
/// outlives a prune and [`reattach`] finds the row when the file returns.
pub fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    // The baseline's way: a table that already has the column refuses the
    // ALTER, and that's fine.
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

/// A MusicBrainz id as the columns hold it: trimmed and lowercase. Empty
/// unless it has a UUID's shape, so a junk tag never matches another.
pub fn recording_id(tag: &str) -> String {
    let id = tag.trim().to_ascii_lowercase();
    let shaped = id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        });

    if shaped { id } else { String::new() }
}

/// An ISRC as the columns hold it: twelve letters and digits, uppercase,
/// with the hyphens some taggers write dropped. Empty for anything else.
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

/// The track's group, itself included, original first: a release under its
/// own artist before a compilation, then the earliest year, then the row the
/// library has held longest. Just the track when it's linked to nothing.
///
/// A member whose row was pruned isn't listed, so a group can read as one
/// track until the file returns.
pub fn members(conn: &Connection, id: i64) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT t.id FROM track_links l JOIN tracks t ON t.id = l.track_id
          WHERE l.group_id <> ?2
            AND l.group_id = (SELECT group_id FROM track_links WHERE track_id = ?1)
          ORDER BY t.album_artist = ?3, t.year = 0, t.year, t.id",
    )?;
    let ids: Vec<i64> = stmt
        .query_map(
            params![id, APART, crate::compilation::VARIOUS_ARTISTS],
            |row| row.get(0),
        )?
        .collect::<rusqlite::Result<_>>()?;

    Ok(if ids.len() < 2 { vec![id] } else { ids })
}

/// Every linked track's group, for a caller folding the whole library.
/// Groups with one live member are left out.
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

/// Whether the track shares a group with another live track.
pub fn is_linked(conn: &Connection, id: i64) -> rusqlite::Result<bool> {
    Ok(members(conn, id)?.len() > 1)
}

/// Per-track listen counts made per-recording: every member of a group
/// takes the group's sum.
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

/// Per-track last-played stamps made per-recording: every member of a group
/// takes the group's latest.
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

/// What a link or an unlink changed, for the caller to mirror.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// Every track whose group changed.
    pub tracks: Vec<i64>,
    /// Ratings the link rewrote on the rows, as (track, rating).
    pub rated: Vec<(i64, u8)>,
}

impl Change {
    fn absorb(&mut self, other: Change) {
        self.tracks.extend(other.tracks);
        self.rated.extend(other.rated);
    }
}

/// Put these tracks, and every group any of them is in, into one group.
/// Fewer than two tracks is a no-op.
///
/// The new group takes one rating: the first set one in [`members`] order,
/// so the original's wins and an unrated original takes the copy's.
/// Favourites and lyrics need nothing here, since both read through the
/// group.
pub fn link(conn: &mut Connection, ids: &[i64]) -> rusqlite::Result<Change> {
    let tx = conn.transaction()?;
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

    let tracks = members(conn, ids[0])?;
    let rated = share_rating(conn, &tracks)?;
    Ok(Change { tracks, rated })
}

/// One rating across the group, the first set one in the order given.
/// Answers the rows it rewrote.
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

/// Take these tracks out of their groups and hold them apart, so [`settle`]
/// doesn't link them back. A group left with one member dissolves, and that
/// member isn't held apart: it never asked to leave.
///
/// Ratings stay as they are. The rows each kept a copy while linked.
pub fn unlink(conn: &mut Connection, ids: &[i64]) -> rusqlite::Result<Change> {
    let tx = conn.transaction()?;
    let mut tracks = Vec::new();

    for &id in ids {
        let group = members(&tx, id)?;
        if group.len() < 2 {
            continue;
        }

        tx.execute(
            "UPDATE track_links SET group_id = ?2 WHERE track_id = ?1",
            params![id, APART],
        )?;
        tracks.extend(group.iter().copied());

        // Dead rows count: a pruned member may come back.
        let left: Vec<i64> = group.into_iter().filter(|&m| m != id).collect();
        let rows: i64 = tx.query_row(
            "SELECT COUNT(*) FROM track_links WHERE group_id =
                 (SELECT group_id FROM track_links WHERE track_id = ?1)",
            [left[0]],
            |row| row.get(0),
        )?;
        if rows == 1 {
            tx.execute("DELETE FROM track_links WHERE track_id = ?1", [left[0]])?;
        }
    }

    tx.commit()?;
    tracks.sort_unstable();
    tracks.dedup();
    Ok(Change {
        tracks,
        rated: Vec::new(),
    })
}

/// Link every set of local tracks sharing a recording id or an ISRC. Tracks
/// held apart stay out. Rides the two partial indexes, so a library with no
/// such tags answers at once.
pub fn settle(conn: &mut Connection) -> rusqlite::Result<Change> {
    let tx = conn.transaction()?;
    let mut change = Change::default();

    for column in ["recording_id", "isrc"] {
        // Only keys with a member that isn't in the key's group yet.
        let sets: Vec<String> = {
            let mut stmt = tx.prepare(&format!(
                "SELECT t.{column} FROM tracks t
                   LEFT JOIN track_links l ON l.track_id = t.id
                  WHERE t.{column} <> '' AND t.source = 'local'
                    AND (l.group_id IS NULL OR l.group_id <> ?1)
                  GROUP BY t.{column}
                 HAVING COUNT(*) > 1
                    AND (COUNT(l.group_id) < COUNT(*) OR COUNT(DISTINCT l.group_id) > 1)"
            ))?;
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

/// A file a lookup could identify.
#[derive(Debug, PartialEq, Eq)]
pub struct Unidentified {
    pub id: i64,
    pub path: String,
    pub duration_ms: u32,
}

/// Local files with no recording id that share a title and artist with a
/// track on another album, and that no lookup has missed on. Those are the
/// only files an id could link, so a lookup pass asks about nothing else.
/// Cue tracks stay out: a fingerprint covers the whole image.
///
/// Names compare under SQLite's NOCASE, which folds ASCII letters only, so
/// "Help!" finds "HELP!" and an accent or a spelling still tells two apart.
/// The twin is found through `idx_tracks_twin`, one probe a row.
pub fn unidentified(conn: &Connection) -> rusqlite::Result<Vec<Unidentified>> {
    let mut stmt = conn.prepare_cached(
        "SELECT t.id, t.path, t.duration_ms FROM tracks t
          WHERE t.source = 'local' AND t.sub = 0
            AND t.recording_id = '' AND t.recording_source = ?1
            AND t.title <> '' AND t.duration_ms > 0
            AND EXISTS (
                SELECT 1 FROM tracks o
                 WHERE o.title = t.title COLLATE NOCASE
                   AND o.artist = t.artist COLLATE NOCASE
                   AND o.album <> t.album COLLATE NOCASE
                   AND o.source = 'local' AND o.sub = 0)
          ORDER BY t.path",
    )?;
    let rows = stmt.query_map([FROM_TAGS], |row| {
        Ok(Unidentified {
            id: row.get(0)?,
            path: row.get(1)?,
            duration_ms: row.get(2)?,
        })
    })?;

    rows.collect()
}

/// How many files [`unidentified`] would list.
pub fn unidentified_count(conn: &Connection) -> rusqlite::Result<u64> {
    Ok(unidentified(conn)?.len() as u64)
}

/// Record a lookup's answer for a file: the recording id it found, or None
/// for a miss. An id that isn't one is a miss.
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

/// Point links at the rows their files came back as after a prune, by the
/// recorded source and path, and refresh the snapshot of every live one.
pub fn reattach(conn: &Connection) -> rusqlite::Result<()> {
    const KEY: &str = "CASE WHEN t.sub = 0 THEN t.path ELSE t.path || '#' || t.sub END";

    conn.execute(
        &format!(
            "UPDATE track_links SET source = t.source, path = {KEY}
               FROM tracks t
              WHERE t.id = track_links.track_id
                AND (track_links.source <> t.source OR track_links.path <> {KEY})"
        ),
        [],
    )?;

    // A returning row that already took a link keeps it, and the stale one
    // goes.
    conn.execute(
        &format!(
            "UPDATE OR IGNORE track_links SET track_id = t.id
               FROM tracks t
              WHERE track_links.path <> ''
                AND t.source = track_links.source AND {KEY} = track_links.path
                AND NOT EXISTS (SELECT 1 FROM tracks x WHERE x.id = track_links.track_id)"
        ),
        [],
    )?;
    conn.execute(
        &format!(
            "DELETE FROM track_links
              WHERE NOT EXISTS (SELECT 1 FROM tracks x WHERE x.id = track_links.track_id)
                AND EXISTS (SELECT 1 FROM tracks t
                             WHERE t.source = track_links.source AND {KEY} = track_links.path)"
        ),
        [],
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

    /// A local row with just the columns the links read.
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
        // No recording id, but b's ISRC: the two keys chain into one group.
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

        // A hand link is the user changing their mind.
        link(&mut conn, &[a, c]).unwrap();
        assert_eq!(members(&conn, c).unwrap(), vec![a, b, c]);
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

        // b never asked to leave, so a third copy still links to it.
        let c = track(&conn, "/m/c.flac", "A", 2002);
        tag(&conn, c, "recording_id", MBID);
        settle(&mut conn).unwrap();
        assert_eq!(members(&conn, b).unwrap(), vec![b, c]);
    }

    #[test]
    fn a_lookup_asks_only_about_files_an_id_could_link() {
        let conn = library();
        let album = track(&conn, "/m/help/yesterday.flac", "The Beatles", 1965);
        let best_of = track(&conn, "/m/1/yesterday.flac", "The Beatles", 2000);
        let tagged = track(&conn, "/m/past/yesterday.flac", "The Beatles", 1988);
        tag(&conn, tagged, "recording_id", MBID);
        // Its own title, so nothing to link to.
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

        // A twin spelled in another case still counts, and the probe rides
        // its index.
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
        // Not audio, so the scanner hands back its fallback row.
        let file = std::env::temp_dir().join("rox-links-rescan-test.flac");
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

        // A miss is forgotten when the file is read again.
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
        assert_eq!(plays.get(&b), Some(&1), "a's listen counts for b");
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
}
