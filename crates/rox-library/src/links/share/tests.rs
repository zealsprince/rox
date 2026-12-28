use super::*;
use crate::links::{link, set_apart, unlink};
use crate::store;

const MODEL: &str = "m";

fn library() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    conn
}

fn track(conn: &Connection, path: &str, genre: &str, year: u16, duration_ms: u32) -> i64 {
    conn.execute(
        "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year, original_year,
                             disc_no, track_no, duration_ms, codec, bitrate, sample_rate,
                             bit_depth, size, mtime)
         VALUES (?1, 'Yesterday', 'The Beatles', 'The Beatles', ?1, ?2, 1990, ?3,
                 0, 1, ?4, 'flac', 900, 44100, 16, 1, 1)",
        params![path, genre, year, duration_ms],
    )
    .unwrap();
    conn.last_insert_rowid()
}

fn of(conn: &Connection, id: i64) -> (String, i64, Option<f64>, bool) {
    let row = conn
        .query_row(
            "SELECT genre, original_year, bpm FROM tracks WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    let analysed = crate::embeddings::has(conn, id, MODEL).unwrap();

    (row.0, row.1, row.2, analysed)
}

fn measured(conn: &mut Connection, path: &str, id: i64) {
    store::set_measured_bpm(conn, &[(path, 0, 97.0)]).unwrap();
    crate::embeddings::upsert(conn, id, MODEL, &[1.0, 2.0]).unwrap();
}

#[test]
fn a_linked_track_borrows_what_it_lacks_and_gives_it_back() {
    let mut conn = library();
    let full = track(&conn, "/m/a.flac", "Rock", 1965, 125_000);
    let bare = track(&conn, "/m/b.flac", "", 0, 126_000);
    measured(&mut conn, "/m/a.flac", full);
    assert!(share(&mut conn).unwrap().is_empty(), "nothing is linked");

    link(&mut conn, &[full, bare]).unwrap();
    assert_eq!(share(&mut conn).unwrap(), vec![bare]);
    assert_eq!(of(&conn, bare), ("Rock".into(), 1965, Some(97.0), true));
    assert!(share(&mut conn).unwrap().is_empty(), "settled");

    unlink(&mut conn, &[bare]).unwrap();
    assert_eq!(share(&mut conn).unwrap(), vec![bare]);
    assert_eq!(of(&conn, bare), (String::new(), 0, None, false));
    assert_eq!(of(&conn, full), ("Rock".into(), 1965, Some(97.0), true));
}

#[test]
fn a_tracks_own_tags_win() {
    let mut conn = library();
    let one = track(&conn, "/m/a.flac", "Rock", 1965, 125_000);
    let two = track(&conn, "/m/b.flac", "Pop", 1966, 125_000);
    link(&mut conn, &[one, two]).unwrap();

    assert!(share(&mut conn).unwrap().is_empty());
    assert_eq!(of(&conn, two).0, "Pop");
}

#[test]
fn a_borrowed_genre_follows_its_lender() {
    let mut conn = library();
    let one = track(&conn, "/m/a.flac", "Rock", 0, 125_000);
    let two = track(&conn, "/m/b.flac", "", 0, 125_000);
    let three = track(&conn, "/m/c.flac", "", 0, 125_000);
    link(&mut conn, &[one, two, three]).unwrap();
    share(&mut conn).unwrap();

    let genre = |conn: &Connection, id: i64, genre: &str| {
        conn.execute(
            "UPDATE tracks SET genre = ?2, shared = 0 WHERE id = ?1",
            params![id, genre],
        )
        .unwrap();
    };
    genre(&conn, one, "Baroque Pop");
    assert_eq!(share(&mut conn).unwrap(), vec![two, three]);
    assert_eq!(of(&conn, three).0, "Baroque Pop");

    // With the lender's tag gone, the borrowed copies don't keep each other alive.
    genre(&conn, one, "");
    assert_eq!(share(&mut conn).unwrap(), vec![two, three]);
    assert_eq!(of(&conn, two).0, "");
}

#[test]
fn a_live_take_shares_no_measurements() {
    let mut conn = library();
    let studio = track(&conn, "/m/a.flac", "Rock", 1965, 125_000);
    let live = track(&conn, "/m/live.flac", "", 0, 190_000);
    measured(&mut conn, "/m/a.flac", studio);
    link(&mut conn, &[studio, live]).unwrap();

    share(&mut conn).unwrap();
    assert_eq!(of(&conn, live), ("Rock".into(), 1965, None, false));
    assert!(can_wait(&conn, &[studio, live]).unwrap().is_empty());
}

#[test]
fn one_of_each_recording_is_measured_first() {
    let mut conn = library();
    let one = track(&conn, "/m/a.flac", "", 0, 125_000);
    let two = track(&conn, "/m/b.flac", "", 0, 125_000);
    let alone = track(&conn, "/m/c.flac", "", 0, 125_000);
    link(&mut conn, &[one, two]).unwrap();

    assert_eq!(
        can_wait(&conn, &[one, two, alone]).unwrap(),
        HashSet::from([two])
    );
    assert!(can_wait(&conn, &[two, alone]).unwrap().is_empty());
}

#[test]
fn a_track_kept_apart_or_left_alone_gives_back_too() {
    let mut conn = library();
    let one = track(&conn, "/m/a.flac", "Rock", 0, 125_000);
    let two = track(&conn, "/m/b.flac", "", 0, 125_000);
    link(&mut conn, &[one, two]).unwrap();
    share(&mut conn).unwrap();

    set_apart(&mut conn, one, true).unwrap();
    assert_eq!(share(&mut conn).unwrap(), vec![two]);
    assert_eq!(of(&conn, two).0, "");

    set_apart(&mut conn, one, false).unwrap();
    link(&mut conn, &[one, two]).unwrap();
    share(&mut conn).unwrap();
    conn.execute("DELETE FROM tracks WHERE id = ?1", [one])
        .unwrap();
    assert_eq!(share(&mut conn).unwrap(), vec![two]);
    assert_eq!(of(&conn, two).0, "");
}

#[test]
fn a_borrowed_measurement_isnt_passed_on() {
    let mut conn = library();
    let one = track(&conn, "/m/a.flac", "", 0, 125_000);
    let two = track(&conn, "/m/b.flac", "", 0, 129_000);
    let far = track(&conn, "/m/c.flac", "", 0, 133_000);
    measured(&mut conn, "/m/a.flac", one);
    link(&mut conn, &[one, two, far]).unwrap();

    assert_eq!(share(&mut conn).unwrap(), vec![two]);
    assert!(share(&mut conn).unwrap().is_empty(), "settled");
    assert_eq!(of(&conn, far), (String::new(), 0, None, false));
}
