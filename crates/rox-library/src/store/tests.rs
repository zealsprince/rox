use super::*;

/// What opening `path` the way the library does gives back.
fn opened(path: &Path) -> rusqlite::Result<()> {
    let conn = open(path)?;
    init_schema(&conn)
}

#[test]
fn garbage_and_a_cut_short_file_are_damaged() {
    let tmp = tempfile::tempdir().unwrap();

    let garbage = tmp.path().join("garbage.db");
    std::fs::write(&garbage, vec![0x5a; 64 * 1024]).unwrap();
    let err = opened(&garbage).unwrap_err();
    assert!(is_damaged(&err) && !is_busy(&err), "{err}");

    // A real library cut to a third of its pages.
    let cut = tmp.path().join("cut.db");
    let conn = open(&cut).unwrap();
    init_schema(&conn).unwrap();
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
        .unwrap();
    drop(conn);
    let len = std::fs::metadata(&cut).unwrap().len();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&cut)
        .unwrap()
        .set_len(len / 3)
        .unwrap();
    let err = opened(&cut).unwrap_err();
    assert!(is_damaged(&err), "{err}");
}

#[test]
fn an_empty_file_is_a_fresh_start() {
    let tmp = tempfile::tempdir().unwrap();
    let empty = tmp.path().join("library.db");
    std::fs::write(&empty, b"").unwrap();

    opened(&empty).unwrap();
}

#[test]
fn a_held_lock_is_never_damage() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("library.db");
    let holder = open(&path).unwrap();
    init_schema(&holder).unwrap();
    holder.execute_batch("BEGIN EXCLUSIVE;").unwrap();

    let conn = open(&path).unwrap();
    conn.busy_timeout(std::time::Duration::ZERO).unwrap();
    let err = conn.execute("DELETE FROM tracks", []).unwrap_err();

    assert!(is_busy(&err) && !is_damaged(&err), "{err}");
}

#[test]
fn a_set_aside_moves_all_three_files_and_never_clobbers() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("library.db");
    let write_all = |mark: &str| {
        for (suffix, text) in [("", "main"), ("-wal", "wal"), ("-shm", "shm")] {
            std::fs::write(sidecar(&path, suffix), format!("{mark} {text}")).unwrap();
        }
    };

    write_all("first");
    let first = set_aside(&path, "20261206-120000").unwrap();
    write_all("second");
    let second = set_aside(&path, "20261206-120000").unwrap();

    assert_ne!(first, second);
    assert!(!path.exists());
    assert!(!sidecar(&path, "-wal").exists() && !sidecar(&path, "-shm").exists());
    for (kept, mark) in [(&first, "first"), (&second, "second")] {
        for (suffix, text) in [("", "main"), ("-wal", "wal"), ("-shm", "shm")] {
            let read = std::fs::read_to_string(sidecar(kept, suffix)).unwrap();
            assert_eq!(read, format!("{mark} {text}"));
        }
    }
}

#[test]
fn a_write_against_a_held_lock_is_busy() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("library.db");
    let holder = open(&path).unwrap();
    init_schema(&holder).unwrap();
    holder.execute_batch("BEGIN EXCLUSIVE;").unwrap();

    let conn = open(&path).unwrap();
    conn.busy_timeout(std::time::Duration::ZERO).unwrap();

    // Reads go past the lock in WAL mode. Only the write waits.
    assert!(
        conn.query_row("SELECT count(*) FROM tracks", [], |_| Ok(()))
            .is_ok()
    );
    let err = conn.execute("DELETE FROM tracks", []).unwrap_err();
    assert!(is_busy(&err), "{err}");
}

fn row(path: &str, album_artist: &str, album: &str, size: u64) -> TrackRow {
    TrackRow {
        remote_url: String::new(),
        remote_live: false,
        title_sort: String::new(),
        artist_sort: String::new(),
        album_artist_sort: String::new(),
        album_sort: String::new(),
        sub: 0,
        cue: None,
        path: path.into(),
        title: String::new(),
        artist: String::new(),
        album_artist: album_artist.into(),
        album: album.into(),
        genre: String::new(),
        comment: String::new(),
        recording_id: String::new(),
        isrc: String::new(),
        month: 0,
        day: 0,
        year: 0,
        disc_no: 0,
        track_no: 0,
        duration_ms: 0,
        codec: String::new(),
        bitrate_kbps: 0,
        sample_rate_hz: 0,
        bit_depth: 0,
        rating: 0,
        replay_gain: Default::default(),
        bpm: None,
        size,
        mtime: 0,
    }
}

fn cue_row(path: &str, sub: u16, start_ms: u32, end_ms: Option<u32>) -> TrackRow {
    TrackRow {
        sub,
        track_no: sub,
        cue: Some(crate::CueSlice {
            cue_path: "/m/Album/disc.cue".into(),
            span: crate::cue::Span { start_ms, end_ms },
        }),
        ..row(path, "X", "Album", 100)
    }
}

#[test]
fn baseline_converges_an_old_database_and_stamps_the_version() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE tracks (
                id          INTEGER PRIMARY KEY,
                source      TEXT NOT NULL DEFAULT 'local',
                path        TEXT NOT NULL,
                title       TEXT NOT NULL,
                artist      TEXT NOT NULL,
                album       TEXT NOT NULL,
                genre       TEXT NOT NULL,
                year        INTEGER NOT NULL,
                track_no    INTEGER NOT NULL,
                duration_ms INTEGER NOT NULL,
                size        INTEGER NOT NULL,
                mtime       INTEGER NOT NULL,
                UNIQUE (source, path)
            );
            INSERT INTO tracks (path, title, artist, album, genre, year, track_no,
                duration_ms, size, mtime)
                VALUES ('/m/1.mp3', 'One', 'A', 'First', 'rock', 0, 1, 0, 10, 5);",
    )
    .unwrap();

    init_schema(&conn).unwrap();

    let (album_artist, added, mtime): (String, i64, i64) = conn
        .query_row(
            "SELECT album_artist, added, mtime FROM tracks WHERE path = '/m/1.mp3'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(album_artist, "", "the new album_artist column reads empty");
    assert!(added > 0, "the added backfill stamped the old row");
    assert_eq!(
        mtime, 0,
        "the old row is owed a re-read for its new tag columns"
    );
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();

    assert_eq!(version, MIGRATIONS.len() as i64);

    init_schema(&conn).unwrap();
    assert_eq!(count(&conn).unwrap(), 1);
}

#[test]
fn snapshot_paths_backfill_from_the_live_catalog() {
    let conn = Connection::open_in_memory().unwrap();

    run_ladder(&conn, &MIGRATIONS[..1]).unwrap();

    conn.execute(
        "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                track_no, duration_ms, size, mtime)
             VALUES ('/m/a/1.mp3', '', 'X', 'X', 'Album', '', 0, 1, 0, 100, 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO playlists (name, created, updated) VALUES ('Mix', 1, 1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO playlist_tracks (playlist_id, track_id, position, title, artist, album)
             VALUES (1, 1, 0, '', 'X', 'Album')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO listens (track_id, played_at, title, artist, album, genre)
             VALUES (1, 100, '', 'X', 'Album', '')",
        [],
    )
    .unwrap();

    init_schema(&conn).unwrap();

    let member: String = conn
        .query_row("SELECT path FROM playlist_tracks", [], |r| r.get(0))
        .unwrap();
    let listen: String = conn
        .query_row("SELECT path FROM listens", [], |r| r.get(0))
        .unwrap();
    assert_eq!(member, "/m/a/1.mp3");
    assert_eq!(listen, "/m/a/1.mp3");
}

#[test]
fn stream_format_step_adds_columns_and_asks_for_a_rescan() {
    let conn = Connection::open_in_memory().unwrap();

    let rung = MIGRATIONS
        .iter()
        .position(|m| m.name == "stream-format")
        .expect("the stream-format rung is part of the ladder");

    run_ladder(&conn, &MIGRATIONS[..rung]).unwrap();
    conn.execute(
        "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                track_no, duration_ms, codec, bitrate, size, mtime)
             VALUES ('/m/1.flac', 'One', 'A', 'A', 'Album', '', 0, 1, 0, 'flac', 1006, 10, 500)",
        [],
    )
    .unwrap();

    run_ladder(&conn, &MIGRATIONS[..=rung]).unwrap();

    let (rate, depth, mtime): (i64, i64, i64) = conn
        .query_row(
            "SELECT sample_rate, bit_depth, mtime FROM tracks WHERE path = '/m/1.flac'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!((rate, depth), (0, 0), "the columns default unread");
    assert_eq!(mtime, 0, "the row is owed a re-read");
}

#[test]
fn cue_reread_step_asks_only_cue_rows_for_a_re_read() {
    let conn = Connection::open_in_memory().unwrap();
    let rung = MIGRATIONS
        .iter()
        .position(|m| m.name == "cue-tags-reread")
        .expect("the cue-tags-reread rung is part of the ladder");
    run_ladder(&conn, &MIGRATIONS[..rung]).unwrap();
    for (path, sub) in [("/m/disc.wav", 1), ("/m/disc.wav", 2), ("/m/plain.wav", 0)] {
        conn.execute(
            "INSERT INTO tracks (path, sub, title, artist, album_artist, album, genre, year,
                    track_no, duration_ms, size, mtime)
                 VALUES (?1, ?2, 'One', '', '', 'Album', '', 0, 1, 0, 10, 500)",
            rusqlite::params![path, sub],
        )
        .unwrap();
    }

    run_ladder(&conn, &MIGRATIONS[..=rung]).unwrap();

    let mtimes = |path: &str| -> Vec<i64> {
        let mut stmt = conn
            .prepare("SELECT mtime FROM tracks WHERE path = ?1 ORDER BY sub")
            .unwrap();
        let rows = stmt.query_map([path], |r| r.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    };
    assert_eq!(mtimes("/m/disc.wav"), [0, 0], "the image is owed a re-read");
    assert_eq!(mtimes("/m/plain.wav"), [500], "a plain file is left alone");
}

#[test]
fn replaygain_source_step_adds_a_column_without_asking_for_a_rescan() {
    let conn = Connection::open_in_memory().unwrap();
    let rung = MIGRATIONS
        .iter()
        .position(|m| m.name == "replaygain-source")
        .expect("the replaygain-source rung is part of the ladder");
    run_ladder(&conn, &MIGRATIONS[..rung]).unwrap();
    conn.execute(
        "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                track_no, duration_ms, codec, bitrate, sample_rate, bit_depth, size, mtime,
                rg_track_gain)
             VALUES ('/m/1.flac', 'One', 'A', 'A', 'Album', '', 0, 1, 0, 'flac', 1006,
                     44100, 16, 10, 500, -7.35)",
        [],
    )
    .unwrap();

    run_ladder(&conn, &MIGRATIONS[..=rung]).unwrap();

    let (source, mtime): (Option<i64>, i64) = conn
        .query_row(
            "SELECT rg_source, mtime FROM tracks WHERE path = '/m/1.flac'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(source, None, "an existing row's gain came off its tags");
    assert_eq!(
        crate::replaygain::Source::from_code(source),
        crate::replaygain::Source::Tags
    );
    assert_eq!(mtime, 500, "no file is owed a re-read for this column");
}

#[test]
fn tempo_step_adds_the_columns_and_asks_for_a_rescan() {
    let conn = Connection::open_in_memory().unwrap();
    let rung = MIGRATIONS
        .iter()
        .position(|m| m.name == "tempo")
        .expect("the tempo rung is part of the ladder");
    run_ladder(&conn, &MIGRATIONS[..rung]).unwrap();
    conn.execute(
        "INSERT INTO tracks (path, sub, title, artist, album_artist, album, genre, year,
                track_no, duration_ms, codec, bitrate, sample_rate, bit_depth, size, mtime)
             VALUES ('/m/1.flac', 0, 'One', 'A', 'A', 'Album', '', 0, 1, 0, 'flac', 1006,
                     44100, 16, 10, 500)",
        [],
    )
    .unwrap();

    run_ladder(&conn, &MIGRATIONS[..=rung]).unwrap();

    let (bpm, source, mtime): (Option<f32>, Option<i64>, i64) = conn
        .query_row(
            "SELECT bpm, bpm_source, mtime FROM tracks WHERE path = '/m/1.flac'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(bpm, None, "the column defaults unread, not zero");
    assert_eq!(
        crate::tempo::Source::from_code(source),
        crate::tempo::Source::Tags,
        "an unset marker reads as the file's own"
    );
    assert_eq!(mtime, 0, "the row is owed a re-read");
}

#[test]
fn comment_step_adds_the_column_and_asks_for_a_rescan() {
    let conn = Connection::open_in_memory().unwrap();
    let rung = MIGRATIONS
        .iter()
        .position(|m| m.name == "comment")
        .expect("the comment rung is part of the ladder");
    run_ladder(&conn, &MIGRATIONS[..rung]).unwrap();
    conn.execute(
        "INSERT INTO tracks (path, sub, title, artist, album_artist, album, genre, year,
                track_no, duration_ms, codec, bitrate, sample_rate, bit_depth, size, mtime)
             VALUES ('/m/1.flac', 0, 'One', 'A', 'A', 'Album', '', 0, 1, 0, 'flac', 1006,
                     44100, 16, 10, 500)",
        [],
    )
    .unwrap();

    run_ladder(&conn, &MIGRATIONS[..=rung]).unwrap();

    let (comment, mtime): (String, i64) = conn
        .query_row(
            "SELECT comment, mtime FROM tracks WHERE path = '/m/1.flac'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(comment, "");
    assert_eq!(mtime, 0, "the row is owed a re-read");
}

#[test]
fn track_subsong_step_rebuilds_the_table_around_the_new_key() {
    let conn = Connection::open_in_memory().unwrap();
    let rung = MIGRATIONS
        .iter()
        .position(|m| m.name == "track-subsong")
        .expect("the track-subsong rung is part of the ladder");
    run_ladder(&conn, &MIGRATIONS[..rung]).unwrap();
    conn.execute(
        "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                disc_no, track_no, duration_ms, codec, bitrate, sample_rate, bit_depth,
                rating, added, size, mtime, rg_track_gain)
             VALUES ('/m/disc.flac', 'One', 'A', 'A', 'Album', 'rock', 1997, 1, 1, 600000,
                     'flac', 1006, 44100, 16, 60, 123, 4096, 500, -7.35)",
        [],
    )
    .unwrap();
    let before: i64 = conn
        .query_row("SELECT id FROM tracks", [], |r| r.get(0))
        .unwrap();

    run_ladder(&conn, &MIGRATIONS[..=rung]).unwrap();

    let (id, sub, rating, added, gain): (i64, i64, i64, i64, f64) = conn
        .query_row(
            "SELECT id, sub, rating, added, rg_track_gain FROM tracks",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!(id, before, "the rebuild carries ids, so every join holds");
    assert_eq!(sub, 0, "an existing row is a plain file");
    assert_eq!((rating, added), (60, 123), "app-owned columns came across");
    assert!((gain - -7.35).abs() < 1e-6, "the gains came across");

    let insert = |sub: u16| {
        conn.execute(
            "INSERT INTO tracks (path, sub, title, artist, album_artist, album, genre,
                    year, track_no, duration_ms, size, mtime)
                 VALUES ('/m/disc.flac', ?1, 'Two', 'A', 'A', 'Album', '', 1997, 2, 0, 4096, 500)",
            [sub],
        )
    };
    insert(2).expect("a second subsong of the same image");
    assert!(insert(2).is_err(), "the new key still forbids a repeat");
}

#[test]
fn cue_tracks_step_adds_the_span_table() {
    let conn = Connection::open_in_memory().unwrap();
    let rung = MIGRATIONS
        .iter()
        .position(|m| m.name == "cue-tracks")
        .expect("the cue-tracks rung is part of the ladder");
    run_ladder(&conn, &MIGRATIONS[..rung]).unwrap();
    assert!(
        conn.prepare("SELECT 1 FROM cue_tracks").is_err(),
        "the table arrives with its own rung, not before"
    );

    run_ladder(&conn, &MIGRATIONS[..=rung]).unwrap();
    conn.execute(
        "INSERT INTO tracks (id, path, sub, title, artist, album_artist, album, genre,
                year, track_no, duration_ms, size, mtime)
             VALUES (7, '/m/disc.flac', 3, 'Three', 'A', 'A', 'Album', '', 0, 3, 0, 4096, 500)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO cue_tracks (track_id, cue_path, start_ms, end_ms)
             VALUES (7, '/m/disc.cue', 620146, NULL)",
        [],
    )
    .unwrap();
    let (start, end): (i64, Option<i64>) = conn
        .query_row("SELECT start_ms, end_ms FROM cue_tracks", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((start, end), (620_146, None));
}

#[test]
fn measured_code_matches_the_sql() {
    use crate::replaygain::Source;
    assert_eq!(Source::Measured.code(), 1);
    assert_eq!(Source::Tags.code(), 0);
    assert_eq!(crate::tempo::Source::Measured.code(), 1);
    assert_eq!(crate::tempo::Source::Refused.code(), 2);
    assert_eq!(crate::tempo::Source::Tags.code(), 0);
}

#[test]
fn stats_roll_up_tracks_albums_and_bytes() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    insert_batch(
        &mut conn,
        &[
            row("/m/a/1.mp3", "X", "Album", 100),
            row("/m/a/2.mp3", "X", "Album", 200),
            row("/m/b/1.mp3", "Y", "Album", 300),
            row("/m/c/1.mp3", "Z", "", 50),
            row("/n/d/1.mp3", "W", "Other", 400),
        ],
    )
    .unwrap();

    let whole = stats(&conn).unwrap();
    assert_eq!(
        (whole.tracks, whole.albums, whole.bytes, whole.dirs),
        (5, 3, 1050, 4),
        "an empty album tag counts no album; two tracks share one folder"
    );

    let under = stats_under(&conn, Path::new("/m")).unwrap();
    assert_eq!(
        (under.tracks, under.albums, under.bytes, under.dirs),
        (4, 2, 650, 3)
    );

    let mut remote = row("sg-1", "V", "Remote", 700);
    remote.remote_url = "https://host/stream/1".into();
    upsert_source_rows(&mut conn, "subsonic:home", &[remote]).unwrap();

    let server = stats_for_source(&conn, "subsonic:home").unwrap();
    assert_eq!(
        (server.tracks, server.albums, server.bytes, server.dirs),
        (1, 1, 700, 0)
    );
}

#[test]
fn ratings_survive_a_rescan() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let track = || row("/m/a/1.mp3", "X", "Album", 100);
    insert_batch(&mut conn, &[track()]).unwrap();
    let id = id_for_path(&conn, crate::cue::LOCAL, "/m/a/1.mp3")
        .unwrap()
        .unwrap();

    set_rating(&conn, id, 75).unwrap();
    insert_batch(&mut conn, &[track()]).unwrap();

    let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
    assert_eq!(p.resolve(0).rating, 75);
}

#[test]
fn replaygain_round_trips_to_the_queue_lookup() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let rg = crate::replaygain::ReplayGain {
        track_db: Some(-7.35),
        track_peak: Some(0.98),
        album_db: Some(-8.1),
        album_peak: None,
    };
    let tagged = || {
        let mut row = row("/m/a/1.mp3", "X", "Album", 100);
        row.replay_gain = rg;
        row
    };
    insert_batch(&mut conn, &[tagged(), row("/m/a/2.mp3", "X", "Album", 100)]).unwrap();

    let meta = queue_meta_for_path(&conn, "/m/a/1.mp3").unwrap();
    assert_eq!(meta.replay_gain, rg);
    assert_eq!(meta.group, crate::hash::album_group("X", "Album"));

    let untagged = queue_meta_for_path(&conn, "/m/a/2.mp3").unwrap();
    assert_eq!(untagged.replay_gain, Default::default());
    assert_eq!(untagged.group, meta.group);

    assert_eq!(
        queue_meta_for_path(&conn, "/elsewhere/3.mp3").unwrap(),
        QueueMeta::default()
    );

    let split = replaygain_breakdown(&conn).unwrap();
    assert_eq!((split.covered(), split.total()), (1, 2));

    insert_batch(&mut conn, &[row("/m/a/1.mp3", "X", "Album", 100)]).unwrap();
    let cleared = queue_meta_for_path(&conn, "/m/a/1.mp3").unwrap();
    assert_eq!(cleared.replay_gain, Default::default());
    let split = replaygain_breakdown(&conn).unwrap();
    assert_eq!((split.covered(), split.total()), (0, 2));
}

#[test]
fn coverage_counts_an_album_only_tagging() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let mut album_only = row("/m/a/1.mp3", "X", "Album", 100);
    album_only.replay_gain = crate::replaygain::ReplayGain {
        album_db: Some(-8.1),
        ..Default::default()
    };
    insert_batch(&mut conn, &[album_only]).unwrap();
    let split = replaygain_breakdown(&conn).unwrap();
    assert_eq!((split.covered(), split.total()), (1, 1));
}

fn gain_source(conn: &Connection, path: &str) -> crate::replaygain::Source {
    let code: Option<i64> = conn
        .query_row(
            "SELECT rg_source FROM tracks WHERE path = ?1",
            [path],
            |r| r.get(0),
        )
        .unwrap();
    crate::replaygain::Source::from_code(code)
}

#[test]
fn a_rescan_without_tags_keeps_a_measured_gain() {
    use crate::replaygain::{ReplayGain, Source};
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let untagged = || row("/m/a/1.mp3", "X", "Album", 100);
    let tagged = || {
        let mut r = row("/m/a/2.mp3", "X", "Album", 100);
        r.replay_gain = ReplayGain {
            track_db: Some(-4.0),
            ..Default::default()
        };
        r
    };
    insert_batch(&mut conn, &[untagged(), tagged()]).unwrap();

    let measured = ReplayGain {
        track_db: Some(-6.5),
        track_peak: Some(0.91),
        album_db: Some(-6.0),
        album_peak: Some(0.99),
    };
    assert_eq!(
        set_measured_replaygain(&mut conn, &[("/m/a/1.mp3", measured)]).unwrap(),
        1
    );
    assert_eq!(
        queue_meta_for_path(&conn, "/m/a/1.mp3")
            .unwrap()
            .replay_gain,
        measured
    );
    assert_eq!(gain_source(&conn, "/m/a/1.mp3"), Source::Measured);

    insert_batch(
        &mut conn,
        &[untagged(), row("/m/a/2.mp3", "X", "Album", 100)],
    )
    .unwrap();
    assert_eq!(
        queue_meta_for_path(&conn, "/m/a/1.mp3")
            .unwrap()
            .replay_gain,
        measured,
        "a measurement is rox's own, not the file's to clear"
    );
    assert_eq!(gain_source(&conn, "/m/a/1.mp3"), Source::Measured);
    assert_eq!(
        queue_meta_for_path(&conn, "/m/a/2.mp3")
            .unwrap()
            .replay_gain,
        ReplayGain::default(),
        "a tag-sourced gain still clears when the tags go"
    );
}

#[test]
fn tags_overwrite_a_measured_gain() {
    use crate::replaygain::{ReplayGain, Source};
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    insert_batch(&mut conn, &[row("/m/a/1.mp3", "X", "Album", 100)]).unwrap();
    set_measured_replaygain(
        &mut conn,
        &[(
            "/m/a/1.mp3",
            ReplayGain {
                track_db: Some(-6.5),
                track_peak: Some(0.91),
                album_db: Some(-6.0),
                album_peak: Some(0.99),
            },
        )],
    )
    .unwrap();

    let from_tags = ReplayGain {
        track_db: Some(-8.25),
        track_peak: Some(1.01),
        ..Default::default()
    };
    let mut rescanned = row("/m/a/1.mp3", "X", "Album", 100);
    rescanned.replay_gain = from_tags;
    insert_batch(&mut conn, &[rescanned]).unwrap();

    assert_eq!(
        queue_meta_for_path(&conn, "/m/a/1.mp3")
            .unwrap()
            .replay_gain,
        from_tags,
        "tags win outright, measured leftovers included"
    );
    assert_eq!(gain_source(&conn, "/m/a/1.mp3"), Source::Tags);

    assert_eq!(
        set_measured_replaygain(
            &mut conn,
            &[(
                "/m/a/1.mp3",
                ReplayGain {
                    track_db: Some(-3.0),
                    ..Default::default()
                }
            )]
        )
        .unwrap(),
        0,
        "a row the tags reached first is left to them"
    );
    assert_eq!(
        queue_meta_for_path(&conn, "/m/a/1.mp3")
            .unwrap()
            .replay_gain,
        from_tags
    );
}

#[test]
fn albums_missing_replaygain_groups_the_work_by_album() {
    use crate::replaygain::ReplayGain;
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let track = |path: &str, album: &str, no: u16| {
        let mut r = row(path, "X", album, 100);
        r.track_no = no;
        r
    };
    let tagged = |path: &str, album: &str, no: u16| {
        let mut r = track(path, album, no);
        r.replay_gain = ReplayGain {
            track_db: Some(-7.0),
            ..Default::default()
        };
        r
    };
    insert_batch(
        &mut conn,
        &[
            track("/m/a/2.mp3", "Album", 2),
            tagged("/m/a/1.mp3", "Album", 1),
            track("/m/a/3.mp3", "Album", 3),
            tagged("/m/b/1.mp3", "Done", 1),
            track("/m/c/1.mp3", "", 0),
            track("/m/c/2.mp3", "", 0),
        ],
    )
    .unwrap();

    let work = albums_missing_replaygain(&conn).unwrap();
    assert_eq!(work.len(), 3, "one album plus the two loose files");
    let album = work
        .iter()
        .find(|a| a.album == "Album")
        .expect("the part-tagged album is work");
    assert_eq!(album.group, crate::hash::album_group("X", "Album"));
    assert_eq!(
        album.paths,
        ["/m/a/2.mp3", "/m/a/3.mp3"],
        "the tagged track is not work, and the rest come in track order"
    );
    assert_eq!(
        album.total, 3,
        "the album is bigger than the work, so no album gain to measure"
    );
    assert!(!work.iter().any(|a| a.album == "Done"));
    for entry in work.iter().filter(|a| a.album.is_empty()) {
        assert_eq!(entry.group, None);
        assert_eq!(entry.paths.len(), 1);
        assert_eq!(entry.total, 1, "an untagged file is an album of one");
    }

    let measured = ReplayGain {
        track_db: Some(-5.0),
        ..Default::default()
    };
    assert_eq!(
        set_measured_replaygain(
            &mut conn,
            &[("/m/a/2.mp3", measured), ("/m/a/3.mp3", measured)]
        )
        .unwrap(),
        2
    );
    let work = albums_missing_replaygain(&conn).unwrap();
    assert!(!work.iter().any(|a| a.album == "Album"));
}

#[test]
fn a_grown_album_loses_its_measurements() {
    use crate::replaygain::{ReplayGain, Source};
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let track = |path: &str, no: u16| {
        let mut r = row(path, "X", "Album", 100);
        r.track_no = no;
        r
    };
    insert_batch(&mut conn, &[track("/m/a/1.mp3", 1), track("/m/a/2.mp3", 2)]).unwrap();
    let measured = ReplayGain {
        track_db: Some(-6.5),
        track_peak: Some(0.91),
        album_db: Some(-6.0),
        album_peak: Some(0.99),
    };
    set_measured_replaygain(
        &mut conn,
        &[("/m/a/1.mp3", measured), ("/m/a/2.mp3", measured)],
    )
    .unwrap();
    assert!(albums_missing_replaygain(&conn).unwrap().is_empty());

    insert_batch(&mut conn, &[track("/m/a/3.mp3", 3)]).unwrap();

    let work = albums_missing_replaygain(&conn).unwrap();
    assert_eq!(work.len(), 1);
    assert_eq!(
        work[0].paths,
        ["/m/a/1.mp3", "/m/a/2.mp3", "/m/a/3.mp3"],
        "the whole album is work again, not just the new file"
    );
    assert_eq!(
        work[0].total, 3,
        "and the work covers it, so the next pass earns an album gain"
    );
    assert_eq!(
        queue_meta_for_path(&conn, "/m/a/1.mp3")
            .unwrap()
            .replay_gain,
        ReplayGain::default()
    );
    assert_eq!(gain_source(&conn, "/m/a/1.mp3"), Source::Tags);

    set_measured_replaygain(
        &mut conn,
        &[
            ("/m/a/1.mp3", measured),
            ("/m/a/2.mp3", measured),
            ("/m/a/3.mp3", measured),
        ],
    )
    .unwrap();
    insert_batch(&mut conn, &[track("/m/a/1.mp3", 1), track("/m/a/3.mp3", 3)]).unwrap();
    assert!(albums_missing_replaygain(&conn).unwrap().is_empty());
}

#[test]
fn a_grown_album_keeps_its_tagged_gains() {
    use crate::replaygain::{ReplayGain, Source};
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let tagged = ReplayGain {
        track_db: Some(-7.0),
        track_peak: Some(0.98),
        album_db: Some(-7.5),
        album_peak: Some(1.0),
    };
    let track = |path: &str, no: u16, gain: ReplayGain| {
        let mut r = row(path, "X", "Album", 100);
        r.track_no = no;
        r.replay_gain = gain;
        r
    };
    insert_batch(
        &mut conn,
        &[
            track("/m/a/1.mp3", 1, tagged),
            track("/m/a/2.mp3", 2, tagged),
            row("/m/b/1.mp3", "Y", "Other", 100),
        ],
    )
    .unwrap();
    set_measured_replaygain(
        &mut conn,
        &[(
            "/m/b/1.mp3",
            ReplayGain {
                track_db: Some(-5.0),
                ..Default::default()
            },
        )],
    )
    .unwrap();

    insert_batch(&mut conn, &[track("/m/a/3.mp3", 3, ReplayGain::default())]).unwrap();

    for path in ["/m/a/1.mp3", "/m/a/2.mp3"] {
        assert_eq!(
            queue_meta_for_path(&conn, path).unwrap().replay_gain,
            tagged,
            "a tag-sourced gain is the file's, not the pass's to clear"
        );
        assert_eq!(gain_source(&conn, path), Source::Tags);
    }
    let work = albums_missing_replaygain(&conn).unwrap();
    assert_eq!(
        work.iter().map(|a| a.paths.len()).sum::<usize>(),
        1,
        "only the new file is work"
    );
    assert_eq!(work[0].paths, ["/m/a/3.mp3"]);
}

#[test]
fn coverage_splits_tagged_from_measured() {
    use crate::replaygain::ReplayGain;
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let mut from_tags = row("/m/a/1.mp3", "X", "Album", 100);
    from_tags.replay_gain = ReplayGain {
        track_db: Some(-7.0),
        ..Default::default()
    };
    insert_batch(
        &mut conn,
        &[
            from_tags,
            row("/m/a/2.mp3", "X", "Album", 100),
            row("/m/a/3.mp3", "X", "Album", 100),
        ],
    )
    .unwrap();
    assert_eq!(
        replaygain_breakdown(&conn).unwrap(),
        GainCoverage {
            tagged: 1,
            measured: 0,
            missing: 2
        }
    );

    set_measured_replaygain(
        &mut conn,
        &[(
            "/m/a/2.mp3",
            ReplayGain {
                track_db: Some(-5.0),
                ..Default::default()
            },
        )],
    )
    .unwrap();
    let split = replaygain_breakdown(&conn).unwrap();
    assert_eq!(
        split,
        GainCoverage {
            tagged: 1,
            measured: 1,
            missing: 1
        }
    );

    assert_eq!((split.covered(), split.total()), (2, 3));
}

#[test]
fn tag_and_estimate_take_turns_on_the_tempo_column() {
    use crate::tempo::Source;
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let untagged = || row("/m/a/1.mp3", "X", "Album", 100);
    let tagged = || {
        let mut r = row("/m/a/2.mp3", "X", "Album", 100);
        r.bpm = Some(174.0);
        r
    };
    insert_batch(&mut conn, &[untagged(), tagged()]).unwrap();
    assert_eq!(stored_bpm(&conn, "/m/a/1.mp3"), (None, Source::Tags));
    assert_eq!(
        stored_bpm(&conn, "/m/a/2.mp3"),
        (Some(174.0), Source::Tags),
        "a tempo the file carried is the file's"
    );

    assert_eq!(
        set_measured_bpm(
            &mut conn,
            &[("/m/a/1.mp3", 0, 128.5), ("/m/a/2.mp3", 0, 92.0)]
        )
        .unwrap(),
        1
    );
    assert_eq!(
        stored_bpm(&conn, "/m/a/1.mp3"),
        (Some(128.5), Source::Measured)
    );
    assert_eq!(
        stored_bpm(&conn, "/m/a/2.mp3"),
        (Some(174.0), Source::Tags),
        "an estimate never overwrites what the file itself claims"
    );
    assert_eq!(
        bpm_breakdown(&conn).unwrap(),
        BpmCoverage {
            tagged: 1,
            measured: 1,
            refused: 0,
            missing: 0
        }
    );

    let mut grew_a_tag = row("/m/a/3.mp3", "X", "Album", 100);
    grew_a_tag.bpm = Some(96.0);
    insert_batch(
        &mut conn,
        &[untagged(), row("/m/a/2.mp3", "X", "Album", 100), grew_a_tag],
    )
    .unwrap();
    assert_eq!(
        stored_bpm(&conn, "/m/a/1.mp3"),
        (Some(128.5), Source::Measured),
        "nothing arrived to replace the estimate, so it stands"
    );
    assert_eq!(
        stored_bpm(&conn, "/m/a/2.mp3"),
        (None, Source::Tags),
        "a tag-sourced tempo goes when the file stops claiming it"
    );
    assert_eq!(stored_bpm(&conn, "/m/a/3.mp3"), (Some(96.0), Source::Tags));

    let mut retagged = untagged();
    retagged.bpm = Some(64.0);
    insert_batch(&mut conn, &[retagged]).unwrap();
    assert_eq!(stored_bpm(&conn, "/m/a/1.mp3"), (Some(64.0), Source::Tags));

    let split = bpm_breakdown(&conn).unwrap();
    assert_eq!((split.covered(), split.total()), (2, 3));
}

fn stored_bpm(conn: &Connection, path: &str) -> (Option<f32>, crate::tempo::Source) {
    conn.query_row(
        "SELECT bpm, bpm_source FROM tracks WHERE path = ?1",
        [path],
        |r| {
            Ok((
                r.get::<_, Option<f32>>(0)?,
                crate::tempo::Source::from_code(r.get(1)?),
            ))
        },
    )
    .unwrap()
}

#[test]
fn bpm_missing_lists_what_has_no_tempo_yet() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let timed = |path: &str, ms: u32| {
        let mut r = row(path, "X", "Album", 100);
        r.duration_ms = ms;
        r
    };
    let mut has_a_tag = timed("/m/a/2.mp3", 200_000);
    has_a_tag.bpm = Some(120.0);
    let mut disc = cue_row("/m/a/disc.flac", 1, 0, Some(180_000));
    disc.duration_ms = 180_000;
    insert_batch(
        &mut conn,
        &[
            timed("/m/a/1.mp3", 200_000),
            has_a_tag,
            timed("/m/a/3.mp3", 0),
            disc,
        ],
    )
    .unwrap();

    let work = bpm_missing(&conn, false).unwrap();
    assert_eq!(
        work.iter().map(|w| w.path.as_str()).collect::<Vec<_>>(),
        ["/m/a/1.mp3", "/m/a/disc.flac"]
    );
    assert_eq!(work[0].duration_ms, 200_000);
    assert_eq!(work[0].sub, 0);
    assert_eq!(work[1].sub, 1, "a cue subsong is measured like anything");
    assert_eq!(
        work[0].id,
        id_for_path(&conn, crate::cue::LOCAL, "/m/a/1.mp3")
            .unwrap()
            .unwrap()
    );

    set_measured_bpm(
        &mut conn,
        &[("/m/a/1.mp3", 0, 128.0), ("/m/a/disc.flac", 1, 174.0)],
    )
    .unwrap();
    assert!(bpm_missing(&conn, false).unwrap().is_empty());

    assert_eq!(clear_measured_bpm(&conn).unwrap(), 2);
    let again = bpm_missing(&conn, false).unwrap();
    assert_eq!(
        again.iter().map(|w| w.path.as_str()).collect::<Vec<_>>(),
        ["/m/a/1.mp3", "/m/a/disc.flac"]
    );
    assert_eq!(
        stored_bpm(&conn, "/m/a/2.mp3"),
        (Some(120.0), crate::tempo::Source::Tags),
        "a tag-sourced tempo survives the clear"
    );

    assert_eq!(clear_measured_bpm(&conn).unwrap(), 0);
}

fn tempo(conn: &Connection, path: &str, sub: u16) -> Option<f32> {
    tempo_for_key(conn, "local", path, sub).unwrap()
}

#[test]
fn the_playing_tempo_is_a_tag_or_a_measure_rox_can_stand_behind() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let mut tagged = row("/m/a/tagged.mp3", "X", "Album", 100);
    tagged.bpm = Some(128.0);
    let mut first = cue_row("/m/a/disc.flac", 1, 0, Some(180_000));
    first.duration_ms = 180_000;
    let mut second = cue_row("/m/a/disc.flac", 2, 180_000, None);
    second.duration_ms = 200_000;
    insert_batch(
        &mut conn,
        &[
            tagged,
            row("/m/a/plain.mp3", "X", "Album", 100),
            row("/m/a/beatless.mp3", "X", "Album", 100),
            first,
            second,
        ],
    )
    .unwrap();

    assert_eq!(tempo(&conn, "/m/a/tagged.mp3", 0), Some(128.0));
    assert_eq!(tempo(&conn, "/m/a/plain.mp3", 0), None, "nothing known yet");
    assert_eq!(
        tempo(&conn, "/m/a/nowhere.mp3", 0),
        None,
        "not in the library"
    );
    assert_eq!(
        tempo_for_key(&conn, "a-plugin", "/m/a/tagged.mp3", 0).unwrap(),
        None,
        "a row of another source never answers for a file"
    );

    set_measured_bpm(
        &mut conn,
        &[
            ("/m/a/plain.mp3", 0, 92.5),
            ("/m/a/disc.flac", 1, 140.0),
            ("/m/a/disc.flac", 2, 174.0),
        ],
    )
    .unwrap();
    set_refused_bpm(&mut conn, &[("/m/a/beatless.mp3", 0)]).unwrap();

    assert_eq!(tempo(&conn, "/m/a/plain.mp3", 0), Some(92.5));
    assert_eq!(tempo(&conn, "/m/a/beatless.mp3", 0), None);
    assert_eq!(
        tempo(&conn, "/m/a/disc.flac", 1),
        Some(140.0),
        "the first subsong starts where the measure was taken"
    );
    assert_eq!(
        tempo(&conn, "/m/a/disc.flac", 2),
        None,
        "a later one was measured from the image's top"
    );
}

#[test]
fn a_refused_tempo_stays_off_the_list_until_asked_for() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let timed = |path: &str| {
        let mut r = row(path, "X", "Album", 100);
        r.duration_ms = 200_000;
        r
    };
    insert_batch(&mut conn, &[timed("/m/a/1.mp3"), timed("/m/a/2.mp3")]).unwrap();
    assert_eq!(set_refused_bpm(&mut conn, &[("/m/a/1.mp3", 0)]).unwrap(), 1);
    assert_eq!(
        stored_bpm(&conn, "/m/a/1.mp3"),
        (None, crate::tempo::Source::Refused)
    );

    let paths =
        |work: Vec<BpmToMeasure>| -> Vec<String> { work.into_iter().map(|w| w.path).collect() };
    assert_eq!(paths(bpm_missing(&conn, false).unwrap()), ["/m/a/2.mp3"]);
    assert_eq!(
        paths(bpm_missing(&conn, true).unwrap()),
        ["/m/a/1.mp3", "/m/a/2.mp3"]
    );
    let split = bpm_breakdown(&conn).unwrap();
    assert_eq!((split.refused, split.missing), (1, 1));

    insert_batch(&mut conn, &[timed("/m/a/1.mp3")]).unwrap();
    assert_eq!(
        stored_bpm(&conn, "/m/a/1.mp3"),
        (None, crate::tempo::Source::Refused)
    );
    let mut tagged = timed("/m/a/1.mp3");
    tagged.bpm = Some(96.0);
    insert_batch(&mut conn, &[tagged]).unwrap();
    assert_eq!(
        stored_bpm(&conn, "/m/a/1.mp3"),
        (Some(96.0), crate::tempo::Source::Tags)
    );

    assert_eq!(set_refused_bpm(&mut conn, &[("/m/a/1.mp3", 0)]).unwrap(), 0);

    set_refused_bpm(&mut conn, &[("/m/a/2.mp3", 0)]).unwrap();
    assert_eq!(clear_measured_bpm(&conn).unwrap(), 1);
    assert_eq!(paths(bpm_missing(&conn, false).unwrap()), ["/m/a/2.mp3"]);
}

#[test]
fn extension_breakdown_buckets_by_lowered_suffix() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    insert_batch(
        &mut conn,
        &[
            row("/m/a/1.mp3", "X", "Album", 100),
            row("/m/a/2.MP3", "X", "Album", 100),
            row("/m/a/3.flac", "X", "Album", 100),
            row("/m/a/4.wav", "X", "Album", 100),
            row("/m/a/nameless", "X", "Album", 100),
            row("/m/a.b/5", "X", "Album", 100),
        ],
    )
    .unwrap();

    let split: HashMap<String, u64> = extension_breakdown(&conn).unwrap().into_iter().collect();
    assert_eq!(split.get("mp3"), Some(&2), "casing folds into one bucket");
    assert_eq!(split.get("flac"), Some(&1));
    assert_eq!(split.get("wav"), Some(&1));
    assert_eq!(
        split.get(""),
        Some(&2),
        "a bare name and a dotted folder both read as no extension"
    );
    assert_eq!(split.values().sum::<u64>(), 6, "every row counted once");

    let unwritable = unwritable_ids(&conn, 100).unwrap();
    let mut paths = paths_for(&conn, &unwritable).unwrap();
    paths.sort();
    assert_eq!(paths, ["/m/a.b/5", "/m/a/4.wav", "/m/a/nameless"]);
    assert_eq!(
        unwritable_ids(&conn, 2).unwrap().len(),
        2,
        "the cap is honoured, since a pinned id list is matched row by row"
    );
}

#[test]
fn writable_extensions_match_the_writer() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = crate::writer::scratch(&tmp, "store-writable-extensions");
    for ext in WRITABLE_EXTENSIONS {
        let path = match *ext {
            "mp3" => crate::writer::mp3_file(&dir, &format!("track.{ext}")),
            "flac" => crate::writer::flac_file(&dir, &format!("track.{ext}")),
            "opus" => crate::writer::opus_file(&dir, &format!("track.{ext}")),
            _ => crate::writer::m4a_file(&dir, &format!("track.{ext}")),
        };
        assert!(
            crate::writer::supported(&path),
            "the writer no longer takes {ext}, which this list still claims"
        );
        assert!(
            extension_writable(ext),
            "{ext} has to answer its own membership"
        );
    }

    assert!(!extension_writable("wav"));
    assert!(!extension_writable("ogg"));
    assert!(!extension_writable(""));
    assert!(
        !extension_writable("MP3"),
        "the breakdown lowers before it asks"
    );
}

#[test]
fn added_stamps_once_and_survives_a_rescan() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let track = || row("/m/a/1.mp3", "X", "Album", 100);
    insert_batch(&mut conn, &[track()]).unwrap();
    let id = id_for_path(&conn, crate::cue::LOCAL, "/m/a/1.mp3")
        .unwrap()
        .unwrap();

    let added: i64 = conn
        .query_row("SELECT added FROM tracks WHERE id = ?1", [id], |r| r.get(0))
        .unwrap();
    assert!(added > 0, "a first insert stamps the scan time");

    conn.execute("UPDATE tracks SET added = 123 WHERE id = ?1", [id])
        .unwrap();
    insert_batch(&mut conn, &[track()]).unwrap();
    let after: i64 = conn
        .query_row("SELECT added FROM tracks WHERE id = ?1", [id], |r| r.get(0))
        .unwrap();
    assert_eq!(after, 123, "a rescan keeps the first-seen scan time");

    let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
    assert_eq!(p.resolve(0).added, 123, "the projection carries it through");
}

#[test]
fn prune_removes_only_missing_rows_under_root() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    insert_batch(
        &mut conn,
        &[
            row("/m/a/1.mp3", "X", "Album", 100),
            row("/m/a/2.mp3", "X", "Album", 200),
            row("/m/b/1.mp3", "Y", "Album", 300),
            row("/n/d/1.mp3", "W", "Other", 400),
        ],
    )
    .unwrap();

    let present = walk_list(["/m/a/1.mp3"]);
    let removed = prune_missing(&mut conn, Path::new("/m"), &present).unwrap();
    assert_eq!(removed, 2);

    let mut paths: Vec<String> = local_files(&conn).unwrap().into_keys().collect();
    paths.sort();
    assert_eq!(paths, ["/m/a/1.mp3", "/n/d/1.mp3"]);

    let present = walk_list(["/m/a/1.mp3", "/n/d/1.mp3"]);
    assert_eq!(
        prune_missing(&mut conn, Path::new("/m"), &present).unwrap(),
        0
    );
}

fn walk_list<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    out.sort_unstable_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
    out
}

#[test]
fn prune_search_matches_the_old_set() {
    let paths = [
        "/m/a.mp3",
        "/m/a/b.mp3",
        "/m/a/c.mp3",
        "/m/a b.mp3",
        "/m/a-b.mp3",
        "/m/b.mp3",
        "/m/z/y/x.mp3",
    ];
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let rows: Vec<crate::TrackRow> = paths
        .iter()
        .enumerate()
        .map(|(i, p)| row(p, "X", "Album", 100 + i as u64))
        .collect();
    insert_batch(&mut conn, &rows).unwrap();

    let found: Vec<&str> = paths
        .iter()
        .copied()
        .filter(|p| *p != "/m/a/b.mp3" && *p != "/m/b.mp3")
        .collect();

    let present = walk_list(found.iter().copied());
    let set: std::collections::HashSet<String> = found.iter().map(|p| p.to_string()).collect();
    let stored: Vec<String> = local_files(&conn).unwrap().into_keys().collect();
    for path in &stored {
        assert_eq!(
            walked(&present, path),
            set.contains(path),
            "the search and the set disagree about {path}"
        );
    }

    let removed = prune_missing(&mut conn, Path::new("/m"), &present).unwrap();
    assert_eq!(removed, 2);
    let mut left: Vec<String> = local_files(&conn).unwrap().into_keys().collect();
    left.sort();
    let mut want: Vec<String> = found.iter().map(|p| p.to_string()).collect();
    want.sort();
    assert_eq!(left, want);
}

#[test]
fn remove_subtree_drops_a_file_or_a_whole_folder() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    insert_batch(
        &mut conn,
        &[
            row("/m/Artist/Album/1.mp3", "Artist", "Album", 100),
            row("/m/Artist/Album/2.mp3", "Artist", "Album", 200),
            row("/m/Artist/Live/1.mp3", "Artist", "Live", 300),
            row("/m/Artist/Album Two/1.mp3", "Artist", "Album Two", 400),
        ],
    )
    .unwrap();

    assert_eq!(
        remove_subtree(&conn, Path::new("/m/Artist/Album/2.mp3")).unwrap(),
        1
    );
    assert_eq!(count(&conn).unwrap(), 3);

    assert_eq!(
        remove_subtree(&conn, Path::new("/m/Artist/Album")).unwrap(),
        1
    );
    let mut paths: Vec<String> = local_files(&conn).unwrap().into_keys().collect();
    paths.sort();
    assert_eq!(paths, ["/m/Artist/Album Two/1.mp3", "/m/Artist/Live/1.mp3"]);
}

#[test]
fn rename_within_moves_the_subtree_and_keeps_ids() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    insert_batch(
        &mut conn,
        &[
            row("/m/Artist/Album/1.mp3", "Artist", "Album", 100),
            row("/m/Artist/Album/2.mp3", "Artist", "Album", 200),
            row("/m/Artist/Album Two/1.mp3", "Artist", "Album Two", 400),
        ],
    )
    .unwrap();

    let file_id = id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Album/1.mp3")
        .unwrap()
        .unwrap();
    assert_eq!(
        rename_within(
            &mut conn,
            Path::new("/m/Artist/Album/1.mp3"),
            Path::new("/m/Artist/Album/one.mp3"),
        )
        .unwrap(),
        1
    );
    assert!(
        id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Album/1.mp3")
            .unwrap()
            .is_none()
    );
    assert_eq!(
        id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Album/one.mp3").unwrap(),
        Some(file_id),
        "a renamed file keeps its id"
    );

    let sibling_id = id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Album Two/1.mp3")
        .unwrap()
        .unwrap();
    let two_id = id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Album/2.mp3")
        .unwrap()
        .unwrap();
    assert_eq!(
        rename_within(
            &mut conn,
            Path::new("/m/Artist/Album"),
            Path::new("/m/Artist/Record")
        )
        .unwrap(),
        2
    );
    assert_eq!(
        id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Record/one.mp3").unwrap(),
        Some(file_id)
    );
    assert_eq!(
        id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Record/2.mp3").unwrap(),
        Some(two_id)
    );
    assert_eq!(
        id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Album Two/1.mp3").unwrap(),
        Some(sibling_id),
        "a name-prefix sibling folder is not swept up"
    );
}

#[test]
fn a_renamed_folder_keeps_its_ratings_and_added_stamps() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    insert_batch(
        &mut conn,
        &[
            row("/m/Artist/Album/1.mp3", "Artist", "Album", 100),
            row("/m/Artist/Album/2.mp3", "Artist", "Album", 200),
        ],
    )
    .unwrap();
    let one = id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Album/1.mp3")
        .unwrap()
        .unwrap();
    set_rating(&conn, one, 9).unwrap();
    let added: i64 = conn
        .query_row("SELECT added FROM tracks WHERE id = ?1", [one], |r| {
            r.get(0)
        })
        .unwrap();

    rename_within(
        &mut conn,
        Path::new("/m/Artist/Album"),
        Path::new("/m/Boards/Geogaddi"),
    )
    .unwrap();

    let moved = id_for_path(&conn, crate::cue::LOCAL, "/m/Boards/Geogaddi/1.mp3")
        .unwrap()
        .unwrap();
    assert_eq!(moved, one, "the row is the same row");
    let (rating, stamp): (u8, i64) = conn
        .query_row(
            "SELECT rating, added FROM tracks WHERE id = ?1",
            [one],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(rating, 9, "the db-only rating rode along");
    assert_eq!(stamp, added, "and so did the added stamp");
}

#[test]
fn cue_rows_share_an_image_and_carry_their_spans() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let image = "/m/Album/disc.flac";
    insert_batch(
        &mut conn,
        &[
            cue_row(image, 1, 0, Some(180_000)),
            cue_row(image, 2, 180_000, Some(400_000)),
            cue_row(image, 3, 400_000, None),
            row("/m/Album/loose.mp3", "X", "Album", 100),
        ],
    )
    .unwrap();
    assert_eq!(count(&conn).unwrap(), 4);

    let second = queue_meta_for_key(&conn, crate::cue::LOCAL, image, 2).unwrap();
    assert_eq!(
        second.span,
        Some(crate::cue::Span {
            start_ms: 180_000,
            end_ms: Some(400_000)
        })
    );
    assert_eq!(second.group, crate::hash::album_group("X", "Album"));
    let last = queue_meta_for_key(&conn, crate::cue::LOCAL, image, 3).unwrap();
    assert_eq!(
        last.span,
        Some(crate::cue::Span {
            start_ms: 400_000,
            end_ms: None
        }),
        "the last track runs to the file's own end"
    );

    assert_eq!(
        queue_meta_for_key(&conn, crate::cue::LOCAL, "/m/Album/loose.mp3", 0)
            .unwrap()
            .span,
        None
    );

    assert_eq!(
        queue_meta_for_path(&conn, image).unwrap(),
        QueueMeta::default()
    );

    assert_eq!(cue_subs(&conn).unwrap().get(image), Some(&vec![1, 2, 3]));
    assert_eq!(cue_spans(&conn).unwrap().len(), 3);
}

#[test]
fn retain_subs_prunes_the_rows_and_their_spans() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let image = "/m/Album/disc.flac";
    let all = || {
        vec![
            cue_row(image, 1, 0, Some(180_000)),
            cue_row(image, 2, 180_000, Some(400_000)),
            cue_row(image, 3, 400_000, None),
        ]
    };
    insert_batch(&mut conn, &all()).unwrap();

    assert_eq!(retain_subs(&conn, image, &[1, 2]).unwrap(), 1);
    assert_eq!(count(&conn).unwrap(), 2);
    assert_eq!(
        cue_spans(&conn).unwrap().len(),
        2,
        "the dead track's span went with it"
    );

    insert_batch(&mut conn, &[row(image, "X", "Album", 100)]).unwrap();
    assert_eq!(retain_subs(&conn, image, &[0]).unwrap(), 2);
    assert_eq!(count(&conn).unwrap(), 1);
    assert!(
        cue_spans(&conn).unwrap().is_empty(),
        "no span outlives its track, or a reused rowid would inherit it"
    );

    insert_batch(&mut conn, &[cue_row(image, 0, 5_000, Some(9_000))]).unwrap();
    assert_eq!(cue_spans(&conn).unwrap().len(), 1);
    insert_batch(&mut conn, &[row(image, "X", "Album", 100)]).unwrap();
    assert!(cue_spans(&conn).unwrap().is_empty());
}

#[test]
fn removing_an_image_takes_all_its_subsongs() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let image = "/m/Album/disc.flac";
    insert_batch(
        &mut conn,
        &[
            cue_row(image, 1, 0, Some(180_000)),
            cue_row(image, 2, 180_000, None),
            row("/m/Album/loose.mp3", "X", "Album", 100),
        ],
    )
    .unwrap();

    assert_eq!(remove_subtree(&conn, Path::new(image)).unwrap(), 2);
    assert_eq!(count(&conn).unwrap(), 1);
    assert!(cue_spans(&conn).unwrap().is_empty());
}

#[test]
fn the_projection_carries_subs_dense_and_spans_sparse() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let image = "/m/Album/disc.flac";
    insert_batch(
        &mut conn,
        &[
            row("/m/Album/loose.mp3", "X", "Album", 100),
            cue_row(image, 1, 0, Some(180_000)),
            cue_row(image, 2, 180_000, None),
        ],
    )
    .unwrap();

    let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
    assert_eq!(p.sub, [0, 1, 2]);
    assert_eq!(p.resolve(2).sub, 2);
    assert_eq!(p.spans.len(), 2, "only the cue rows hold a span");
    assert_eq!(p.span(0), None, "a plain file is not in the map");
    assert_eq!(
        p.span(1),
        Some(crate::cue::Span {
            start_ms: 0,
            end_ms: Some(180_000)
        })
    );
}

#[test]
fn apply_changes_moves_only_named_columns() {
    use crate::writer::{Change, Field};
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let mut before = row("/m/a/1.mp3", "X", "Album", 100);
    before.title = "Before".into();
    before.artist = "Someone".into();
    before.year = 1999;
    insert_batch(&mut conn, &[before]).unwrap();
    let id = id_for_path(&conn, crate::cue::LOCAL, "/m/a/1.mp3")
        .unwrap()
        .unwrap();

    apply_changes(
        &conn,
        id,
        &[
            Change {
                field: Field::Title,
                value: Some("After".into()),
            },
            Change {
                field: Field::Year,
                value: Some("01.05.2020".into()),
            },
            Change {
                field: Field::TrackNo,
                value: Some("5/12".into()),
            },
            Change {
                field: Field::AlbumArtist,
                value: None,
            },
            Change {
                field: Field::Composer,
                value: Some("no column".into()),
            },
        ],
    )
    .unwrap();

    let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
    let v = p.resolve(0);
    assert_eq!(v.title, "After");
    assert_eq!(v.year, 2020, "a day-first date lands as its year");
    assert_eq!(v.track_no, 5, "a track fraction lands as its number");
    assert_eq!(
        v.album_artist, "Someone",
        "a cleared album artist falls back to the artist"
    );
    assert_eq!(
        (v.artist, v.album),
        ("Someone", "Album"),
        "untouched columns hold"
    );
}

#[test]
fn apply_changes_lands_a_comment_without_a_rescan() {
    use crate::writer::{Change, Field};
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let mut before = row("/m/a/1.mp3", "X", "Album", 100);
    before.comment = "P_chill".into();
    insert_batch(&mut conn, &[before]).unwrap();
    let id = id_for_path(&conn, crate::cue::LOCAL, "/m/a/1.mp3")
        .unwrap()
        .unwrap();

    let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
    assert_eq!(p.resolve(0).comment, "P_chill", "the insert carries it");

    apply_changes(
        &conn,
        id,
        &[Change {
            field: Field::Comment,
            value: Some("  P_dnb, P_chill \n".into()),
        }],
    )
    .unwrap();
    let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
    assert_eq!(
        p.resolve(0).comment,
        "P_dnb, P_chill",
        "trimmed like a scan"
    );

    apply_changes(
        &conn,
        id,
        &[Change {
            field: Field::Comment,
            value: None,
        }],
    )
    .unwrap();
    let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
    assert_eq!(p.resolve(0).comment, "");
}

#[test]
fn clearing_the_album_artist_takes_its_sort_name_too() {
    use crate::writer::{Change, Field};
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let mut before = row("/m/a/1.mp3", "Various Artists", "Album", 100);
    before.artist = "Kenshi Yonezu".into();
    before.artist_sort = "Yonezu, Kenshi".into();
    before.album_artist_sort = "Various Artists".into();
    insert_batch(&mut conn, &[before]).unwrap();
    let id = id_for_path(&conn, crate::cue::LOCAL, "/m/a/1.mp3")
        .unwrap()
        .unwrap();

    apply_changes(
        &conn,
        id,
        &[Change {
            field: Field::AlbumArtist,
            value: None,
        }],
    )
    .unwrap();

    let (album_artist, sort): (String, String) = conn
        .query_row(
            "SELECT album_artist, album_artist_sort FROM tracks WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(album_artist, "Kenshi Yonezu");
    assert_eq!(sort, "Yonezu, Kenshi");
}

#[test]
fn the_storage_breakdown_accounts_for_every_page() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();

    let rows: Vec<TrackRow> = (0..200)
        .map(|i| row(&format!("/m/{i}.mp3"), "A", "Album", 100))
        .collect();
    insert_batch(&mut conn, &rows).unwrap();
    let ids = all_ids(&conn).unwrap();
    for id in &ids {
        crate::embeddings::upsert(&conn, *id, "m", &vec![0.5; 512]).unwrap();
    }
    let list = crate::playlists::create(&conn, "Mix", 1).unwrap();
    crate::playlists::add(&mut conn, list, &ids, 1).unwrap();
    for id in &ids {
        crate::listens::append(
            &conn,
            &crate::listens::Listen {
                track_id: *id,
                played_at: 1,
                title: "T".into(),
                artist: "A".into(),
                album: "Album".into(),
                genre: "g".into(),
                path: format!("/m/{id}.mp3"),
            },
        )
        .unwrap();
    }
    crate::genre_meta::set_alias(&conn, "Rock", "rock").unwrap();

    let page_size: u64 = conn
        .pragma_query_value(None, "page_size", |r| r.get::<_, i64>(0))
        .unwrap() as u64;
    let file = |conn: &Connection| -> u64 {
        conn.pragma_query_value(None, "page_count", |r| r.get::<_, i64>(0))
            .unwrap() as u64
            * page_size
    };

    let used = storage_breakdown(&conn).unwrap();
    assert_eq!(used.total(), file(&conn), "every page lands in some bucket");
    assert_eq!(used.free, 0, "a database nothing has deleted from");
    assert!(
        used.acoustic > used.catalog,
        "512 floats a track outweighs the tags, got {} against {}",
        used.acoustic,
        used.catalog
    );
    for (name, bytes) in [
        ("catalog", used.catalog),
        ("playlists", used.playlists),
        ("history", used.history),
        ("genres", used.genres),
    ] {
        assert!(bytes > 0, "{name} holds rows and so holds pages");
    }

    let index: i64 = conn
        .query_row(
            "SELECT SUM(pgsize) FROM dbstat('main', 1)
                 WHERE name = 'sqlite_autoindex_tracks_1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(index > 0, "the unique index over tracks holds pages");
    assert!(used.catalog > index as u64);

    let before = file(&conn);
    conn.execute("DELETE FROM embeddings", []).unwrap();
    let after = storage_breakdown(&conn).unwrap();
    assert_eq!(after.total(), before, "the file kept every page");
    assert!(after.acoustic < used.acoustic / 2);
    assert!(
        after.free > used.acoustic / 2,
        "the vectors' pages are free"
    );
}

#[test]
fn a_remote_row_and_a_local_one_can_share_a_path() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();

    insert_batch(&mut conn, &[row("/m/a/1.mp3", "A", "Album", 10)]).unwrap();

    let mut remote = row("/m/a/1.mp3", "A", "Album", 0);
    remote.remote_url = "https://host/stream/1".into();
    upsert_source_rows(&mut conn, "subsonic:home", &[remote]).unwrap();

    let rows: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tracks WHERE path = '/m/a/1.mp3'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(rows, 2, "one row per source");

    assert_eq!(
        sources(&conn).unwrap(),
        vec![("local".to_string(), 1), ("subsonic:home".to_string(), 1)]
    );
}

#[test]
fn prune_source_only_touches_its_own_rows() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();

    insert_batch(&mut conn, &[row("/m/a/1.mp3", "A", "Album", 10)]).unwrap();
    upsert_source_rows(
        &mut conn,
        "subsonic:home",
        &[
            row("keep-1", "A", "Album", 0),
            row("drop-1", "A", "Album", 0),
        ],
    )
    .unwrap();
    upsert_source_rows(&mut conn, "radio", &[row("station-1", "A", "Album", 0)]).unwrap();

    let keep = std::collections::HashSet::from(["keep-1".to_string()]);
    assert_eq!(prune_source(&mut conn, "subsonic:home", &keep).unwrap(), 1);

    assert_eq!(
        sources(&conn).unwrap(),
        vec![
            ("local".to_string(), 1),
            ("radio".to_string(), 1),
            ("subsonic:home".to_string(), 1),
        ]
    );
}

#[test]
fn locators_for_answers_per_row() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();

    insert_batch(&mut conn, &[row("/m/a/1.mp3", "A", "Album", 10)]).unwrap();

    let mut station = row("/m/a/1.mp3", "A", "Album", 0);
    station.remote_url = "https://host/stream/1".into();
    station.remote_live = true;
    upsert_source_rows(&mut conn, "radio", &[station]).unwrap();

    let local_id = id_for_path(&conn, crate::cue::LOCAL, "/m/a/1.mp3")
        .unwrap()
        .unwrap();
    let remote_id = id_for_path(&conn, "radio", "/m/a/1.mp3").unwrap().unwrap();
    assert_ne!(local_id, remote_id);

    let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
    let source_of = |id: i64| {
        let row = p.db_id.iter().position(|&d| d == id).unwrap();
        p.resolve(row as u32).source.to_string()
    };
    assert_eq!(source_of(local_id), "local");
    assert_eq!(source_of(remote_id), "radio");

    let locators = locators_for(&conn, &[local_id, remote_id]).unwrap();
    assert_eq!(
        locators[0],
        crate::locator::Locator::Local(PathBuf::from("/m/a/1.mp3"))
    );
    assert_eq!(
        locators[1],
        crate::locator::Locator::Remote(crate::locator::Remote {
            url: "https://host/stream/1".into(),
            headers: Vec::new(),
            hint: String::new(),
            live: true,
        })
    );

    assert_eq!(
        &*key_for_id(&conn, remote_id).unwrap().unwrap().source,
        "radio"
    );
}

#[test]
fn locators_for_answers_a_plugin_row_by_its_key() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();

    let mut served = row("tr-7", "A", "Album", 0);
    served.remote_url = "https://srv/rest/stream.view?id=tr-7".into();
    upsert_source_rows(&mut conn, "subsonic:home", &[served]).unwrap();

    let mut station = row("jazz", "A", "Album", 0);
    station.remote_url = "https://host/jazz".into();
    station.remote_live = true;
    upsert_source_rows(&mut conn, "radio", &[station]).unwrap();

    let mut stream = row("album/a.flac", "A", "Album", 0);
    stream.remote_live = true;
    upsert_source_rows(&mut conn, "plugin:demo", &[stream]).unwrap();

    let id = |source: &str, path: &str| id_for_path(&conn, source, path).unwrap().unwrap();
    let ids = [
        id("subsonic:home", "tr-7"),
        id("radio", "jazz"),
        id("plugin:demo", "album/a.flac"),
    ];

    let locators = locators_for(&conn, &ids).unwrap();
    assert_eq!(
        locators[0],
        crate::locator::Locator::Remote(crate::locator::Remote {
            url: "https://srv/rest/stream.view?id=tr-7".into(),
            headers: Vec::new(),
            hint: String::new(),
            live: false,
        })
    );
    assert_eq!(
        locators[1],
        crate::locator::Locator::Remote(crate::locator::Remote {
            url: "https://host/jazz".into(),
            headers: Vec::new(),
            hint: String::new(),
            live: true,
        })
    );
    assert_eq!(
        locators[2],
        crate::locator::Locator::Plugin(crate::locator::PluginStream {
            source: "plugin:demo".into(),
            key: "album/a.flac".into(),
            live: true,
            duration_ms: None,
        })
    );
}

#[test]
fn keys_for_ids_reads_in_chunks_the_size_of_the_variable_limit() {
    use rusqlite::limits::Limit;

    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    for n in 1..=7 {
        conn.execute(
            "INSERT INTO tracks (id, path, title, artist, album, genre, year, track_no,
                                 duration_ms, size, mtime)
             VALUES (?1, ?2, '', '', '', '', 0, 0, 0, 0, 0)",
            rusqlite::params![n, format!("/m/{n}.flac")],
        )
        .unwrap();
    }

    // Three ids per statement, so seven ids, a repeat and a missing one take three chunks.
    conn.set_limit(Limit::SQLITE_LIMIT_VARIABLE_NUMBER, 3)
        .unwrap();
    let keys = keys_for_ids(&conn, &[7, 1, 2, 3, 4, 5, 6, 1, 99]).unwrap();

    assert_eq!(keys.len(), 7);
    assert_eq!(keys[&5].path, PathBuf::from("/m/5.flac"));
    assert!(!keys.contains_key(&99));
}

#[test]
fn the_last_v1_version_is_where_1_36_4_left_the_ladder() {
    let step = &super::schema::MIGRATIONS[LAST_V1_VERSION as usize - 1];
    assert_eq!(step.name, "linked-recordings");
    assert!(latest_version() >= LAST_V1_VERSION);
}
