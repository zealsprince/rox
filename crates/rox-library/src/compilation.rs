use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, params};

use crate::text_tags::{list_parts, paired};

pub const VARIOUS_ARTISTS: &str = "Various Artists";

struct Member {
    id: i64,
    artist: String,
    artist_sort: String,
    album_artist: String,
    settled: bool,
    /// The file's own compilation tag, None when it has none.
    flag: Option<bool>,
}

impl Member {
    fn borrowed(&self) -> bool {
        self.settled || self.album_artist == self.artist
    }
}

fn is_compilation(album: &str, members: &[Member]) -> bool {
    if album.is_empty() || !members.iter().all(Member::borrowed) {
        return false;
    }

    // A tag beats the guess both ways. Yes wins over no, since forcing an album together is
    // what the tag asks and no guess is involved.
    if members.iter().any(|m| m.flag == Some(true)) {
        return true;
    }

    if members.iter().any(|m| m.flag == Some(false)) {
        return false;
    }

    let mut artists: Vec<String> = members
        .iter()
        .map(|m| m.artist.to_lowercase())
        .filter(|a| !a.is_empty())
        .collect();
    artists.sort();
    artists.dedup();
    if artists.len() < 2 {
        return false;
    }

    shared(&artists).is_none()
}

/// The first name every one of these folded credits holds.
fn shared(credit: &[String]) -> Option<&str> {
    credit
        .iter()
        .flat_map(|one| list_parts(one))
        .find(|name| credit.iter().all(|credit| credits(credit, name)))
}

/// What the tracks of a folder's album that name no album artist go under, where some track is
/// by several artists: the artist every track shares, or each track's own first. Under its
/// whole list a track with a guest would leave the album. `None` where the tracks name the same
/// artists, so the album is by all of them.
fn led_by(album: &str, members: &[Member]) -> Option<Vec<(String, String)>> {
    if album.is_empty()
        || !members.iter().any(|m| m.artist.contains(';'))
        || !members.iter().all(Member::borrowed)
        || members.iter().all(|m| m.artist == members[0].artist)
    {
        return None;
    }

    let credit: Vec<String> = members
        .iter()
        .map(|m| m.artist.to_lowercase())
        .filter(|a| !a.is_empty())
        .collect();
    let shared = shared(&credit);

    Some(
        members
            .iter()
            .map(|m| {
                if !m.artist.contains(';') {
                    return (m.artist.clone(), m.artist_sort.clone());
                }

                let names = paired(&m.artist, &m.artist_sort);
                let lead = names
                    .iter()
                    .find(|(name, _)| shared.is_some_and(|shared| name.to_lowercase() == shared))
                    .or(names.first());

                match lead {
                    Some((name, sort)) => (name.to_string(), sort.to_string()),
                    None => (m.artist.clone(), m.artist_sort.clone()),
                }
            })
            .collect(),
    )
}

fn credits(credit: &str, name: &str) -> bool {
    credit.match_indices(name).any(|(at, _)| {
        let before = credit[..at].chars().next_back();
        let after = credit[at + name.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

fn folder(path: &str) -> &str {
    &path[..path.rfind(['/', '\\']).map_or(0, |at| at + 1)]
}

fn settle(conn: &Connection, rows: Vec<(String, String, Member)>) -> rusqlite::Result<usize> {
    let mut groups: HashMap<(String, String), Vec<Member>> = HashMap::new();
    for (folder, album, member) in rows {
        groups.entry((folder, album)).or_default().push(member);
    }

    let mut join = conn.prepare_cached(
        "UPDATE tracks SET album_artist = ?2, album_artist_sort = '', album_artist_settled = 1
          WHERE id = ?1",
    )?;

    let mut release = conn.prepare_cached(
        "UPDATE tracks SET album_artist = artist, album_artist_sort = artist_sort,
                album_artist_settled = 0
          WHERE id = ?1",
    )?;

    let mut lead = conn.prepare_cached(
        "UPDATE tracks SET album_artist = ?2, album_artist_sort = ?3, album_artist_settled = 1
          WHERE id = ?1",
    )?;

    let mut changed = 0;
    for ((_, album), members) in &groups {
        if is_compilation(album, members) {
            let joined = |m: &Member| m.settled && m.album_artist == VARIOUS_ARTISTS;
            for member in members.iter().filter(|m| !joined(m)) {
                changed += join.execute(params![member.id, VARIOUS_ARTISTS])?;
            }
        } else if let Some(leads) = led_by(album, members) {
            for (member, (name, sort)) in members.iter().zip(leads) {
                if member.album_artist == name {
                    continue;
                }
                changed += match name == member.artist {
                    true => release.execute(params![member.id])?,
                    false => lead.execute(params![member.id, name, sort])?,
                };
            }
        } else {
            for member in members.iter().filter(|m| m.settled) {
                changed += release.execute(params![member.id])?;
            }
        }
    }
    Ok(changed)
}

const SELECT: &str = "SELECT id, path, album, artist, album_artist, album_artist_settled,
                               compilation, artist_sort
                        FROM tracks WHERE source = 'local'";

fn read_row(row: &rusqlite::Row) -> rusqlite::Result<(String, String, Member)> {
    let path: String = row.get(1)?;
    Ok((
        folder(&path).to_owned(),
        row.get(2)?,
        Member {
            id: row.get(0)?,
            artist: row.get(3)?,
            album_artist: row.get(4)?,
            settled: row.get(5)?,
            flag: row.get(6)?,
            artist_sort: row.get(7)?,
        },
    ))
}

#[cfg(test)]
pub(crate) fn settle_all(conn: &Connection) -> rusqlite::Result<usize> {
    let rows = conn
        .prepare(SELECT)?
        .query_map([], read_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    settle(conn, rows)
}

pub fn settle_folders<'a>(
    conn: &mut Connection,
    dirs: impl IntoIterator<Item = &'a Path>,
) -> rusqlite::Result<usize> {
    let tx = crate::store::write_transaction(conn)?;
    let mut changed = 0;
    {
        let mut stmt = tx.prepare_cached(&format!("{SELECT} AND path >= ?1 AND path < ?2"))?;
        for dir in dirs {
            let (lo, hi) = crate::store::path_range(dir);
            let rows = stmt
                .query_map(params![lo, hi], read_row)?
                .filter(|row| row.as_ref().map_or(true, |(folder, _, _)| *folder == lo))
                .collect::<rusqlite::Result<Vec<_>>>()?;
            changed += settle(&tx, rows)?;
        }
    }
    tx.commit()?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TrackRow, native, store};
    use std::path::PathBuf;

    fn track(path: &str, artist: &str, album_artist: &str, album: &str) -> TrackRow {
        TrackRow {
            remote_url: String::new(),
            remote_live: false,
            path: native(path),
            sub: 0,
            cue: None,
            title: "Song".into(),
            artist: artist.into(),
            album_artist: album_artist.into(),
            album: album.into(),
            title_sort: String::new(),
            artist_sort: String::new(),
            album_artist_sort: artist.into(),
            album_sort: String::new(),
            genre: String::new(),
            comment: String::new(),
            composer: String::new(),
            recording_id: String::new(),
            isrc: String::new(),
            month: 0,
            day: 0,
            year: 2009,
            disc_no: 1,
            track_no: 1,
            duration_ms: 200_000,
            codec: "flac".into(),
            bitrate_kbps: 0,
            sample_rate_hz: 44100,
            bit_depth: 16,
            rating: 0,
            replay_gain: Default::default(),
            bpm: None,
            size: 0,
            mtime: 0,
            ..Default::default()
        }
    }

    fn dir_at(path: &str) -> PathBuf {
        PathBuf::from(native(path))
    }

    fn borrowed(path: &str, artist: &str, album: &str) -> TrackRow {
        track(path, artist, artist, album)
    }

    fn library(rows: &[TrackRow]) -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, rows).unwrap();
        conn
    }

    fn album_artists(conn: &Connection) -> Vec<(String, String, String)> {
        let mut stmt = conn
            .prepare("SELECT path, album_artist, album_artist_sort FROM tracks ORDER BY path")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    fn distinct_albums(conn: &Connection) -> i64 {
        conn.query_row(
            "SELECT COUNT(DISTINCT album_artist || char(31) || album) FROM tracks",
            [],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn soundtrack() -> Vec<TrackRow> {
        let dir = "/m/Miley Cyrus - Hannah Montana The Movie (2009)";
        let artists = [
            "Hannah Montana",
            "Steve Rushton",
            "Miley Cyrus",
            "Hannah Montana",
            "Rascal Flatts",
            "Miley and Billy Ray Cyrus",
            "Billy Ray Cyrus",
            "Taylor Swift",
            "Hannah Montana",
            "Miley Cyrus",
        ];
        artists
            .iter()
            .enumerate()
            .map(|(i, artist)| {
                borrowed(
                    &format!("{dir}/{:02}.flac", i + 1),
                    artist,
                    "Hannah Montana The Movie",
                )
            })
            .collect()
    }

    #[test]
    fn a_folder_of_credited_artists_settles_into_one_album() {
        let rows = soundtrack();
        let mut conn = library(&rows);
        assert_eq!(distinct_albums(&conn), 7);

        let dir = Path::new(&rows[0].path).parent().unwrap();
        assert_eq!(settle_folders(&mut conn, [dir]).unwrap(), rows.len());

        assert_eq!(distinct_albums(&conn), 1);
        for (_, album_artist, sort) in album_artists(&conn) {
            assert_eq!(album_artist, VARIOUS_ARTISTS);
            assert_eq!(sort, "");
        }
    }

    #[test]
    fn self_titled_records_in_their_own_folders_stay_apart() {
        let mut conn = library(&[
            borrowed("/m/Weezer/Weezer/01.flac", "Weezer", "Weezer"),
            borrowed("/m/Weezer/Weezer/02.flac", "Weezer", "Weezer"),
            borrowed(
                "/m/Peter Gabriel/Peter Gabriel/01.flac",
                "Peter Gabriel",
                "Peter Gabriel",
            ),
            borrowed(
                "/m/Peter Gabriel/Peter Gabriel/02.flac",
                "Peter Gabriel",
                "Peter Gabriel",
            ),
            borrowed("/m/Greatest Hits/A/01.flac", "Queen", "Greatest Hits"),
            borrowed("/m/Greatest Hits/B/01.flac", "ABBA", "Greatest Hits"),
        ]);

        assert_eq!(settle_all(&conn).unwrap(), 0);
        let dirs = [
            dir_at("/m/Weezer/Weezer"),
            dir_at("/m/Peter Gabriel/Peter Gabriel"),
            dir_at("/m/Greatest Hits/A"),
            dir_at("/m/Greatest Hits/B"),
        ];
        assert_eq!(
            settle_folders(&mut conn, dirs.iter().map(PathBuf::as_path)).unwrap(),
            0
        );
        assert_eq!(distinct_albums(&conn), 4);
    }

    #[test]
    fn a_tagged_album_artist_keeps_the_album_as_tagged() {
        let mut conn = library(&[
            track("/m/ost/01.flac", "Hannah Montana", "Disney", "The Movie"),
            borrowed("/m/ost/02.flac", "Miley Cyrus", "The Movie"),
        ]);

        assert_eq!(
            settle_folders(&mut conn, [dir_at("/m/ost").as_path()]).unwrap(),
            0
        );
        let stored: Vec<String> = album_artists(&conn).into_iter().map(|r| r.1).collect();
        assert_eq!(stored, ["Disney", "Miley Cyrus"]);
    }

    #[test]
    fn one_artist_in_any_case_is_still_one_artist() {
        let mut conn = library(&[
            borrowed("/m/abba/01.flac", "ABBA", "Gold"),
            borrowed("/m/abba/02.flac", "Abba", "Gold"),
        ]);

        assert_eq!(
            settle_folders(&mut conn, [dir_at("/m/abba").as_path()]).unwrap(),
            0
        );
    }

    #[test]
    fn a_reread_track_rejoins_its_settled_album() {
        let rows = soundtrack();
        let mut conn = library(&rows);
        let dir = Path::new(&rows[0].path).parent().unwrap();
        settle_folders(&mut conn, [dir]).unwrap();

        store::insert_batch(&mut conn, &rows[2..3]).unwrap();
        assert_eq!(distinct_albums(&conn), 2);

        assert_eq!(settle_folders(&mut conn, [dir]).unwrap(), 1);
        assert_eq!(distinct_albums(&conn), 1);
    }

    #[test]
    fn a_record_with_guests_is_not_a_compilation() {
        let mut conn = library(&[
            borrowed("/m/a/01.flac", "Artist A", "Record"),
            borrowed("/m/a/02.flac", "Artist A feat. B", "Record"),
            borrowed("/m/a/03.flac", "artist a & C", "Record"),
            borrowed("/m/a/04.flac", "", "Record"),
        ]);

        assert_eq!(
            settle_folders(&mut conn, [dir_at("/m/a").as_path()]).unwrap(),
            0
        );
    }

    #[test]
    fn a_name_inside_another_word_is_not_a_shared_artist() {
        assert!(credits("artist a feat. b", "artist a"));
        assert!(credits("b & air", "air"));
        assert!(!credits("fair weather", "air"));
        assert!(!credits("airborne", "air"));

        let mut conn = library(&[
            borrowed("/m/mix/01.flac", "Air", "Mix"),
            borrowed("/m/mix/02.flac", "Fair Weather", "Mix"),
        ]);
        assert_eq!(
            settle_folders(&mut conn, [dir_at("/m/mix").as_path()]).unwrap(),
            2
        );
    }

    #[test]
    fn a_folder_that_stops_qualifying_hands_its_rows_their_artists_back() {
        let rows = vec![
            borrowed("/m/a/01.flac", "Artist A", "Record"),
            borrowed("/m/a/02.flac", "Other B", "Record"),
            borrowed("/m/a/03.flac", "Artist A", "Record"),
        ];
        let mut conn = library(&rows);
        let dir = dir_at("/m/a");
        let dir = dir.as_path();
        assert_eq!(settle_folders(&mut conn, [dir]).unwrap(), 3);

        store::insert_batch(&mut conn, &[borrowed("/m/a/02.flac", "Artist A", "Record")]).unwrap();
        assert_eq!(settle_folders(&mut conn, [dir]).unwrap(), 2);

        let stored = album_artists(&conn);
        assert!(
            stored
                .iter()
                .all(|(_, album_artist, _)| album_artist == "Artist A")
        );

        assert_eq!(stored[0].2, "");
        assert_eq!(stored[2].2, "");
    }

    #[test]
    fn an_album_artist_tagged_on_one_file_releases_the_rest() {
        let rows = soundtrack();
        let mut conn = library(&rows);
        let dir = Path::new(&rows[0].path).parent().unwrap();
        settle_folders(&mut conn, [dir]).unwrap();

        let mut tagged = soundtrack().swap_remove(0);
        tagged.album_artist = "Disney".into();
        store::insert_batch(&mut conn, &[tagged]).unwrap();
        settle_folders(&mut conn, [dir]).unwrap();

        let stored: Vec<String> = album_artists(&conn).into_iter().map(|r| r.1).collect();
        assert_eq!(stored[0], "Disney");
        for (row, album_artist) in rows.iter().zip(&stored).skip(1) {
            assert_eq!(*album_artist, row.artist);
        }
    }

    #[test]
    fn a_tag_edit_to_the_album_artist_is_never_released() {
        let rows = soundtrack();
        let mut conn = library(&rows);
        let dir = Path::new(&rows[0].path).parent().unwrap();
        settle_folders(&mut conn, [dir]).unwrap();

        let ids: Vec<i64> = conn
            .prepare("SELECT id FROM tracks ORDER BY path")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        for id in &ids {
            store::apply_changes(
                &conn,
                *id,
                &[crate::writer::Change {
                    field: crate::writer::Field::AlbumArtist,
                    value: Some(VARIOUS_ARTISTS.into()),
                }],
            )
            .unwrap();
        }

        conn.execute("UPDATE tracks SET artist = 'Miley Cyrus'", [])
            .unwrap();
        assert_eq!(settle_folders(&mut conn, [dir]).unwrap(), 0);
        assert_eq!(distinct_albums(&conn), 1);
    }

    #[test]
    fn a_folder_settle_leaves_its_subfolders_alone() {
        let mut conn = library(&[
            borrowed("/m/mix/01.flac", "Queen", "Mix"),
            borrowed("/m/mix/cd2/01.flac", "ABBA", "Mix"),
            borrowed("/m/mix/cd2/02.flac", "Blur", "Mix"),
        ]);

        assert_eq!(
            settle_folders(&mut conn, [dir_at("/m/mix").as_path()]).unwrap(),
            0
        );
        assert_eq!(settle_all(&conn).unwrap(), 2);
    }

    fn flagged(path: &str, artist: &str, album: &str, flag: bool) -> TrackRow {
        TrackRow {
            compilation: Some(flag),
            ..borrowed(path, artist, album)
        }
    }

    #[test]
    fn a_file_flagged_as_a_compilation_joins_its_album_without_a_guess() {
        // One artist throughout, which the guess alone never joins.
        let mut conn = library(&[
            flagged("/m/best/01.flac", "Queen", "Greatest Hits", true),
            borrowed("/m/best/02.flac", "Queen", "Greatest Hits"),
        ]);

        assert_eq!(
            settle_folders(&mut conn, [dir_at("/m/best").as_path()]).unwrap(),
            2
        );
        for (_, album_artist, _) in album_artists(&conn) {
            assert_eq!(album_artist, VARIOUS_ARTISTS);
        }
    }

    #[test]
    fn a_file_flagged_as_no_compilation_is_never_guessed_into_one() {
        let mut rows = soundtrack();
        rows[3].compilation = Some(false);
        let mut conn = library(&rows);

        let dir = Path::new(&rows[0].path).parent().unwrap();
        assert_eq!(settle_folders(&mut conn, [dir]).unwrap(), 0);
        assert_eq!(distinct_albums(&conn), 7);
    }

    #[test]
    fn a_yes_flag_beats_a_no_flag_in_the_same_album() {
        let mut rows = soundtrack();
        rows[0].compilation = Some(true);
        rows[1].compilation = Some(false);
        let mut conn = library(&rows);

        let dir = Path::new(&rows[0].path).parent().unwrap();
        assert_eq!(settle_folders(&mut conn, [dir]).unwrap(), rows.len());
        assert_eq!(distinct_albums(&conn), 1);
    }

    #[test]
    fn a_flag_never_overrides_a_tagged_album_artist() {
        let mut conn = library(&[
            TrackRow {
                compilation: Some(true),
                ..track("/m/ost/01.flac", "Hannah Montana", "Disney", "The Movie")
            },
            flagged("/m/ost/02.flac", "Miley Cyrus", "The Movie", true),
        ]);

        assert_eq!(
            settle_folders(&mut conn, [dir_at("/m/ost").as_path()]).unwrap(),
            0
        );
    }

    #[test]
    fn a_guest_on_one_track_keeps_the_album_under_the_artist_every_track_shares() {
        let conn = library(&[
            borrowed("/m/a/1.flac", "Bladee", "Eversince"),
            borrowed("/m/a/2.flac", "Bladee; Ecco2k", "Eversince"),
            borrowed("/m/a/3.flac", "Ecco2k; Bladee", "Eversince"),
        ]);
        settle_all(&conn).unwrap();

        let under = |conn: &Connection| -> Vec<String> {
            album_artists(conn).into_iter().map(|row| row.1).collect()
        };
        assert_eq!(under(&conn), ["Bladee"; 3]);
        assert_eq!(settle_all(&conn).unwrap(), 0, "a second pass finds it done");

        // With the same artists on every track, the album is by all of them.
        conn.execute_batch(
            "UPDATE tracks SET artist = 'Bladee; Ecco2k';
             UPDATE tracks SET album_artist = artist WHERE NOT album_artist_settled;",
        )
        .unwrap();
        settle_all(&conn).unwrap();
        assert_eq!(under(&conn), ["Bladee; Ecco2k"; 3]);
        assert_eq!(settle_all(&conn).unwrap(), 0);
    }

    #[test]
    fn tracks_led_by_one_artist_with_other_guests_are_no_compilation() {
        let conn = library(&[
            borrowed("/m/a/1.flac", "Ann; Bo", "Record"),
            borrowed("/m/a/2.flac", "Ann; Cy", "Record"),
            track("/m/b/1.flac", "Ann; Bo", "Ann; Bo", "Tagged"),
            track("/m/b/2.flac", "Ann", "Ann; Bo", "Tagged"),
        ]);
        settle_all(&conn).unwrap();

        let under: Vec<String> = album_artists(&conn).into_iter().map(|row| row.1).collect();
        assert_eq!(
            under,
            ["Ann", "Ann", "Ann; Bo", "Ann; Bo"],
            "an album artist from the tags stands"
        );
    }
}
