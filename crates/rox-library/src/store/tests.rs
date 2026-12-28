use super::*;
use crate::native;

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
        composer: String::new(),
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
        ..Default::default()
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
            row(&native("/m/a/1.mp3"), "X", "Album", 100),
            row(&native("/m/a/2.mp3"), "X", "Album", 200),
            row(&native("/m/b/1.mp3"), "Y", "Album", 300),
            row(&native("/m/c/1.mp3"), "Z", "", 50),
            row(&native("/n/d/1.mp3"), "W", "Other", 400),
        ],
    )
    .unwrap();

    let whole = stats(&conn).unwrap();
    assert_eq!(
        (whole.tracks, whole.albums, whole.bytes, whole.dirs),
        (5, 3, 1050, 4),
        "an empty album tag counts no album; two tracks share one folder"
    );

    let under = stats_under(&conn, Path::new(&native("/m"))).unwrap();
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
fn a_cue_images_bytes_count_once_however_many_tracks_it_holds() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();

    let image = native("/m/live/set.flac");
    let slice = |sub: u16| TrackRow {
        sub,
        ..row(&image, "X", "Live", 9_000)
    };
    insert_batch(
        &mut conn,
        &[
            slice(1),
            slice(2),
            slice(3),
            row(&native("/m/a/1.mp3"), "Y", "Album", 100),
        ],
    )
    .unwrap();

    let whole = stats(&conn).unwrap();
    assert_eq!((whole.tracks, whole.bytes), (4, 9_100));

    let under = stats_under(&conn, Path::new(&native("/m/live"))).unwrap();
    assert_eq!((under.tracks, under.bytes), (3, 9_000));
}

#[test]
fn file_sizes_gives_every_cue_track_the_whole_file() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let sheet = |sub| TrackRow {
        size: 900,
        ..cue_row("/m/b/sheet.flac", sub, 0, None)
    };
    insert_batch(
        &mut conn,
        &[row("/m/a/1.mp3", "X", "Album", 100), sheet(1), sheet(2)],
    )
    .unwrap();

    let mut sizes: Vec<u64> = file_sizes(&conn).unwrap().into_values().collect();
    sizes.sort();
    assert_eq!(sizes, [100, 900, 900]);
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

#[test]
fn replaygain_coverage_counts_only_what_the_pass_measures() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    insert_batch(
        &mut conn,
        &[
            row("/m/a/1.mp3", "X", "Album", 100),
            cue_row("/m/Album/disc.flac", 1, 0, Some(180_000)),
            cue_row("/m/Album/disc.flac", 2, 180_000, None),
        ],
    )
    .unwrap();
    let mut stream = row("https://host/jazz", "A", "Album", 0);
    stream.remote_url = "https://host/jazz".into();
    stream.remote_live = true;
    upsert_source_rows(&mut conn, "radio", &[stream]).unwrap();

    assert_eq!(
        replaygain_breakdown(&conn).unwrap(),
        GainCoverage {
            tagged: 0,
            measured: 0,
            missing: 1
        },
        "only the local whole file is one the pass can fill; cue subsongs and streams are not"
    );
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
            "wv" => crate::writer::wavpack_file(&dir, &format!("track.{ext}")),
            "ape" => crate::writer::ape_file(&dir, &format!("track.{ext}")),
            "mpc" => crate::writer::musepack_file(&dir, &format!("track.{ext}")),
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
            row(&native("/m/a/1.mp3"), "X", "Album", 100),
            row(&native("/m/a/2.mp3"), "X", "Album", 200),
            row(&native("/m/b/1.mp3"), "Y", "Album", 300),
            row(&native("/n/d/1.mp3"), "W", "Other", 400),
        ],
    )
    .unwrap();

    let present = walk_list(["/m/a/1.mp3"]);
    let removed = prune_missing(&mut conn, Path::new(&native("/m")), &present).unwrap();
    assert_eq!(removed, 2);

    let mut paths: Vec<String> = local_files(&conn).unwrap().into_keys().collect();
    paths.sort();
    assert_eq!(paths, [native("/m/a/1.mp3"), native("/n/d/1.mp3")]);

    let present = walk_list(["/m/a/1.mp3", "/n/d/1.mp3"]);
    assert_eq!(
        prune_missing(&mut conn, Path::new(&native("/m")), &present).unwrap(),
        0
    );
}

fn walk_list<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = paths
        .into_iter()
        .map(|path| PathBuf::from(native(path)))
        .collect();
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
    ]
    .map(native);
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
        .map(String::as_str)
        .filter(|p| *p != native("/m/a/b.mp3") && *p != native("/m/b.mp3"))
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

    let removed = prune_missing(&mut conn, Path::new(&native("/m")), &present).unwrap();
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
            row(&native("/m/Artist/Album/1.mp3"), "Artist", "Album", 100),
            row(&native("/m/Artist/Album/2.mp3"), "Artist", "Album", 200),
            row(&native("/m/Artist/Live/1.mp3"), "Artist", "Live", 300),
            row(
                &native("/m/Artist/Album Two/1.mp3"),
                "Artist",
                "Album Two",
                400,
            ),
        ],
    )
    .unwrap();

    assert_eq!(
        remove_subtree(&conn, Path::new(&native("/m/Artist/Album/2.mp3"))).unwrap(),
        1
    );
    assert_eq!(count(&conn).unwrap(), 3);

    assert_eq!(
        remove_subtree(&conn, Path::new(&native("/m/Artist/Album"))).unwrap(),
        1
    );
    let mut paths: Vec<String> = local_files(&conn).unwrap().into_keys().collect();
    paths.sort();
    assert_eq!(
        paths,
        [
            native("/m/Artist/Album Two/1.mp3"),
            native("/m/Artist/Live/1.mp3")
        ]
    );
}

#[test]
fn rename_within_moves_the_subtree_and_keeps_ids() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    insert_batch(
        &mut conn,
        &[
            row(&native("/m/Artist/Album/1.mp3"), "Artist", "Album", 100),
            row(&native("/m/Artist/Album/2.mp3"), "Artist", "Album", 200),
            row(
                &native("/m/Artist/Album Two/1.mp3"),
                "Artist",
                "Album Two",
                400,
            ),
        ],
    )
    .unwrap();

    let file_id = id_for_path(&conn, crate::cue::LOCAL, &native("/m/Artist/Album/1.mp3"))
        .unwrap()
        .unwrap();
    assert_eq!(
        rename_within(
            &mut conn,
            Path::new(&native("/m/Artist/Album/1.mp3")),
            Path::new(&native("/m/Artist/Album/one.mp3")),
        )
        .unwrap(),
        1
    );
    assert!(
        id_for_path(&conn, crate::cue::LOCAL, &native("/m/Artist/Album/1.mp3"))
            .unwrap()
            .is_none()
    );
    assert_eq!(
        id_for_path(&conn, crate::cue::LOCAL, &native("/m/Artist/Album/one.mp3")).unwrap(),
        Some(file_id),
        "a renamed file keeps its id"
    );

    let sibling_id = id_for_path(
        &conn,
        crate::cue::LOCAL,
        &native("/m/Artist/Album Two/1.mp3"),
    )
    .unwrap()
    .unwrap();
    let two_id = id_for_path(&conn, crate::cue::LOCAL, &native("/m/Artist/Album/2.mp3"))
        .unwrap()
        .unwrap();
    assert_eq!(
        rename_within(
            &mut conn,
            Path::new(&native("/m/Artist/Album")),
            Path::new(&native("/m/Artist/Record"))
        )
        .unwrap(),
        2
    );
    assert_eq!(
        id_for_path(
            &conn,
            crate::cue::LOCAL,
            &native("/m/Artist/Record/one.mp3")
        )
        .unwrap(),
        Some(file_id)
    );
    assert_eq!(
        id_for_path(&conn, crate::cue::LOCAL, &native("/m/Artist/Record/2.mp3")).unwrap(),
        Some(two_id)
    );
    assert_eq!(
        id_for_path(
            &conn,
            crate::cue::LOCAL,
            &native("/m/Artist/Album Two/1.mp3")
        )
        .unwrap(),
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
            row(&native("/m/Artist/Album/1.mp3"), "Artist", "Album", 100),
            row(&native("/m/Artist/Album/2.mp3"), "Artist", "Album", 200),
        ],
    )
    .unwrap();
    let one = id_for_path(&conn, crate::cue::LOCAL, &native("/m/Artist/Album/1.mp3"))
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
        Path::new(&native("/m/Artist/Album")),
        Path::new(&native("/m/Boards/Geogaddi")),
    )
    .unwrap();

    let moved = id_for_path(
        &conn,
        crate::cue::LOCAL,
        &native("/m/Boards/Geogaddi/1.mp3"),
    )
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
            Change {
                field: Field::OriginalDate,
                value: Some("1977-05-25".into()),
            },
        ],
    )
    .unwrap();

    let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
    let v = p.resolve(0);
    assert_eq!(v.title, "After");
    assert_eq!(v.year, 2020, "a day-first date lands as its year");
    assert_eq!(
        v.original_date,
        crate::year::Date {
            year: 1977,
            month: 5,
            day: 25
        },
        "the original date lands whole beside the year"
    );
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
fn the_baseline_builds_what_1_36_4_left_at_step_31() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();
    run_ladder(&conn, &super::schema::MIGRATIONS[..1]).unwrap();

    assert_eq!(schema_of(&conn), schema_1_36_4());
}

/// The schema at 32: what 1.36.4 left plus the composer column, spelled out so an edit to the
/// step fails here.
fn schema_32() -> serde_json::Value {
    let mut schema = schema_1_36_4();
    schema["user_version"] = 32.into();

    let master = schema["master"].as_array_mut().unwrap();
    let tracks = master
        .iter_mut()
        .find(|row| row[0] == "table" && row[1] == "tracks")
        .unwrap();
    // SQLite writes an added column after the last one, ahead of the table's UNIQUE.
    let last = "recording_source INTEGER NOT NULL DEFAULT 0";
    let sql = tracks[3].as_str().unwrap();
    assert_eq!(sql.matches(last).count(), 1);
    tracks[3] = sql
        .replace(last, &format!("{last}, composer TEXT NOT NULL DEFAULT ''"))
        .into();

    let columns = schema["tables"]["tracks"].as_array_mut().unwrap();
    let next = columns.len();
    columns.push(serde_json::json!([next, "composer", "TEXT", 1, "''", 0, 0]));
    schema
}

/// The schema at 33: 32 plus the table of what a source's service counts for its tracks.
fn schema_33() -> serde_json::Value {
    use serde_json::json;

    let mut schema = schema_32();
    schema["user_version"] = 33.into();

    let sql = "CREATE TABLE source_plays (
            source      TEXT NOT NULL,
            path        TEXT NOT NULL,
            plays       INTEGER,
            last_played INTEGER,
            PRIMARY KEY (source, path)
        )";
    let index = "sqlite_autoindex_source_plays_1";
    let master = schema["master"].as_array_mut().unwrap();
    master.push(json!(["table", "source_plays", "source_plays", sql]));
    master.push(json!(["index", index, "source_plays", null]));

    schema["tables"]["source_plays"] = json!([
        [0, "source", "TEXT", 1, null, 1, 0],
        [1, "path", "TEXT", 1, null, 2, 0],
        [2, "plays", "INTEGER", 0, null, 0, 0],
        [3, "last_played", "INTEGER", 0, null, 0, 0],
    ]);
    schema["indexes"][index] = json!([
        [0, 0, "source", 0, "BINARY", 1],
        [1, 1, "path", 0, "BINARY", 1],
        [2, -1, null, 0, "BINARY", 0],
    ]);
    schema["foreign_keys"]["source_plays"] = json!([]);
    schema
}

/// The schema at 34: 33 with `playlists` and `playlist_tracks` rebuilt with AUTOINCREMENT, and
/// `playlists` holding the columns that tie a playlist to a source's service. The rebuilt tables
/// go to the end of sqlite_master, after the sequence table the first of them makes.
fn schema_34() -> serde_json::Value {
    use serde_json::json;

    let mut schema = schema_33();
    schema["user_version"] = 34.into();

    let master = schema["master"].as_array_mut().unwrap();
    let rebuilt = ["playlists", "playlist_tracks", "playlist_tracks_list"];
    let before = master.len();
    master.retain(|row| !rebuilt.contains(&row[1].as_str().unwrap()));
    assert_eq!(master.len(), before - 3);

    let playlists = "CREATE TABLE \"playlists\" (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            name       TEXT NOT NULL,
            created    INTEGER NOT NULL,
            updated    INTEGER NOT NULL,
            favourite  INTEGER NOT NULL DEFAULT 0,
            kind       INTEGER NOT NULL DEFAULT 0,
            definition TEXT,
            source     TEXT,
            remote     TEXT,
            token      TEXT NOT NULL DEFAULT '',
            whole      INTEGER NOT NULL DEFAULT 0,
            unsent     INTEGER NOT NULL DEFAULT 0
        )";
    let members = "CREATE TABLE \"playlist_tracks\" (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            playlist_id INTEGER NOT NULL,
            track_id    INTEGER NOT NULL,
            position    INTEGER NOT NULL,
            title       TEXT NOT NULL,
            artist      TEXT NOT NULL,
            album       TEXT NOT NULL,
            path        TEXT NOT NULL DEFAULT '',
            source      TEXT NOT NULL DEFAULT 'local'
        )";
    let remote = "CREATE UNIQUE INDEX playlists_remote ON playlists (source, remote) \
                  WHERE remote IS NOT NULL";
    let list = "CREATE INDEX playlist_tracks_list ON playlist_tracks (playlist_id, position)";
    master.push(json!(["table", "playlists", "playlists", playlists]));
    master.push(json!([
        "table",
        "sqlite_sequence",
        "sqlite_sequence",
        "CREATE TABLE sqlite_sequence(name,seq)"
    ]));
    master.push(json!(["index", "playlists_remote", "playlists", remote]));
    master.push(json!([
        "table",
        "playlist_tracks",
        "playlist_tracks",
        members
    ]));
    master.push(json!([
        "index",
        "playlist_tracks_list",
        "playlist_tracks",
        list
    ]));

    // The columns as 33 had them, in the same order, so every reader's SELECT still holds.
    let columns = schema["tables"]["playlists"].as_array_mut().unwrap();
    let next = columns.len();
    columns.push(json!([next, "source", "TEXT", 0, null, 0, 0]));
    columns.push(json!([next + 1, "remote", "TEXT", 0, null, 0, 0]));
    columns.push(json!([next + 2, "token", "TEXT", 1, "''", 0, 0]));
    columns.push(json!([next + 3, "whole", "INTEGER", 1, "0", 0, 0]));
    columns.push(json!([next + 4, "unsent", "INTEGER", 1, "0", 0, 0]));

    schema["tables"]["sqlite_sequence"] = json!([
        [0, "name", "", 0, null, 0, 0],
        [1, "seq", "", 0, null, 0, 0],
    ]);
    schema["foreign_keys"]["sqlite_sequence"] = json!([]);

    schema["indexes"]["playlists_remote"] = json!([
        [0, next, "source", 0, "BINARY", 1],
        [1, next + 1, "remote", 0, "BINARY", 1],
        [2, -1, null, 0, "BINARY", 0],
    ]);
    schema
}

/// The schema at 35: 34 plus the table of where long tracks were left.
fn schema_35() -> serde_json::Value {
    use serde_json::json;

    let mut schema = schema_34();
    schema["user_version"] = 35.into();

    let sql = "CREATE TABLE resume_points (
            track_id    INTEGER PRIMARY KEY,
            position_ms INTEGER NOT NULL,
            duration_ms INTEGER NOT NULL,
            updated     INTEGER NOT NULL
        )";
    let master = schema["master"].as_array_mut().unwrap();
    master.push(json!(["table", "resume_points", "resume_points", sql]));

    schema["tables"]["resume_points"] = json!([
        [0, "track_id", "INTEGER", 0, null, 1, 0],
        [1, "position_ms", "INTEGER", 1, null, 0, 0],
        [2, "duration_ms", "INTEGER", 1, null, 0, 0],
        [3, "updated", "INTEGER", 1, null, 0, 0],
    ]);
    schema["foreign_keys"]["resume_points"] = json!([]);
    schema
}

/// The schema at 36: 35 plus the time listened by the hour, and the stamp of when it began.
fn schema_36() -> serde_json::Value {
    use serde_json::json;

    let mut schema = schema_35();
    schema["user_version"] = 36.into();

    let hourly = "CREATE TABLE listen_time_hourly (
            id           INTEGER PRIMARY KEY,
            hour         INTEGER NOT NULL,
            track_id     INTEGER NOT NULL,
            source       TEXT NOT NULL,
            path         TEXT NOT NULL,
            title        TEXT NOT NULL,
            artist       TEXT NOT NULL,
            album        TEXT NOT NULL,
            genre        TEXT NOT NULL,
            context      TEXT NOT NULL DEFAULT '',
            context_id   TEXT NOT NULL DEFAULT '',
            context_name TEXT NOT NULL DEFAULT '',
            ms           INTEGER NOT NULL
        )";
    let by_hour = "CREATE INDEX listen_time_hourly_hour ON listen_time_hourly (hour, track_id)";
    let since = "CREATE TABLE listen_time_since (began INTEGER NOT NULL)";
    let master = schema["master"].as_array_mut().unwrap();
    master.push(json!([
        "table",
        "listen_time_hourly",
        "listen_time_hourly",
        hourly
    ]));
    master.push(json!([
        "index",
        "listen_time_hourly_hour",
        "listen_time_hourly",
        by_hour
    ]));
    master.push(json!([
        "table",
        "listen_time_since",
        "listen_time_since",
        since
    ]));

    schema["tables"]["listen_time_hourly"] = json!([
        [0, "id", "INTEGER", 0, null, 1, 0],
        [1, "hour", "INTEGER", 1, null, 0, 0],
        [2, "track_id", "INTEGER", 1, null, 0, 0],
        [3, "source", "TEXT", 1, null, 0, 0],
        [4, "path", "TEXT", 1, null, 0, 0],
        [5, "title", "TEXT", 1, null, 0, 0],
        [6, "artist", "TEXT", 1, null, 0, 0],
        [7, "album", "TEXT", 1, null, 0, 0],
        [8, "genre", "TEXT", 1, null, 0, 0],
        [9, "context", "TEXT", 1, "''", 0, 0],
        [10, "context_id", "TEXT", 1, "''", 0, 0],
        [11, "context_name", "TEXT", 1, "''", 0, 0],
        [12, "ms", "INTEGER", 1, null, 0, 0],
    ]);
    schema["tables"]["listen_time_since"] = json!([[0, "began", "INTEGER", 1, null, 0, 0]]);
    schema["foreign_keys"]["listen_time_hourly"] = json!([]);
    schema["foreign_keys"]["listen_time_since"] = json!([]);

    schema["indexes"]["listen_time_hourly_hour"] = json!([
        [0, 1, "hour", 0, "BINARY", 1],
        [1, 2, "track_id", 0, "BINARY", 1],
        [2, -1, null, 0, "BINARY", 0],
    ]);
    schema
}

/// The columns step 37 adds to `tracks`, as SQLite records them: name, type, NOT NULL, default.
const MORE_TAGS_COLUMNS: &[(&str, &str, i64, Option<&str>)] = &[
    ("original_year", "INTEGER", 1, Some("0")),
    ("original_month", "INTEGER", 1, Some("0")),
    ("original_day", "INTEGER", 1, Some("0")),
    ("compilation", "INTEGER", 0, None),
    ("movement_no", "INTEGER", 1, Some("0")),
    ("release_type", "TEXT", 1, Some("''")),
    ("release_status", "TEXT", 1, Some("''")),
    ("label", "TEXT", 1, Some("''")),
    ("media", "TEXT", 1, Some("''")),
    ("release_country", "TEXT", 1, Some("''")),
    ("catalog_number", "TEXT", 1, Some("''")),
    ("barcode", "TEXT", 1, Some("''")),
    ("asin", "TEXT", 1, Some("''")),
    ("disc_subtitle", "TEXT", 1, Some("''")),
    ("work", "TEXT", 1, Some("''")),
    ("movement", "TEXT", 1, Some("''")),
    ("grouping", "TEXT", 1, Some("''")),
    ("conductor", "TEXT", 1, Some("''")),
    ("lyricist", "TEXT", 1, Some("''")),
    ("arranger", "TEXT", 1, Some("''")),
    ("remixer", "TEXT", 1, Some("''")),
    ("composer_sort", "TEXT", 1, Some("''")),
    ("mb_release_id", "TEXT", 1, Some("''")),
    ("mb_release_group_id", "TEXT", 1, Some("''")),
    ("mb_artist_id", "TEXT", 1, Some("''")),
    ("mb_album_artist_id", "TEXT", 1, Some("''")),
    ("mb_disc_id", "TEXT", 1, Some("''")),
];

/// The schema at 37: 36 plus the original date, the compilation flag, the movement number and
/// the text tags, spelled out so an edit to the step fails here.
fn schema_37() -> serde_json::Value {
    let mut schema = schema_36();
    schema["user_version"] = 37.into();

    let master = schema["master"].as_array_mut().unwrap();
    let tracks = master
        .iter_mut()
        .find(|row| row[0] == "table" && row[1] == "tracks")
        .unwrap();
    let last = "composer TEXT NOT NULL DEFAULT ''";
    let sql = tracks[3].as_str().unwrap();
    assert_eq!(sql.matches(last).count(), 1);

    let added: Vec<String> = MORE_TAGS_COLUMNS
        .iter()
        .map(
            |(name, kind, not_null, default)| match (not_null, default) {
                (1, Some(default)) => format!("{name} {kind} NOT NULL DEFAULT {default}"),
                _ => format!("{name} {kind}"),
            },
        )
        .collect();
    tracks[3] = sql
        .replace(last, &format!("{last}, {}", added.join(", ")))
        .into();

    let columns = schema["tables"]["tracks"].as_array_mut().unwrap();
    for (name, kind, not_null, default) in MORE_TAGS_COLUMNS {
        let next = columns.len();
        columns.push(serde_json::json!([
            next, name, kind, not_null, default, 0, 0
        ]));
    }
    schema
}

/// The schema at 38: 37 plus the playlist folders and which playlist is in which.
fn schema_38() -> serde_json::Value {
    use serde_json::json;

    let mut schema = schema_37();
    schema["user_version"] = 38.into();

    let folders = "CREATE TABLE playlist_folders (
            id      INTEGER PRIMARY KEY AUTOINCREMENT,
            name    TEXT NOT NULL,
            parent  INTEGER,
            created INTEGER NOT NULL
        )";
    let places = "CREATE TABLE playlist_places (
            playlist_id INTEGER PRIMARY KEY,
            folder_id   INTEGER NOT NULL
        )";
    let master = schema["master"].as_array_mut().unwrap();
    master.push(json!([
        "table",
        "playlist_folders",
        "playlist_folders",
        folders
    ]));
    master.push(json!([
        "table",
        "playlist_places",
        "playlist_places",
        places
    ]));

    schema["tables"]["playlist_folders"] = json!([
        [0, "id", "INTEGER", 0, null, 1, 0],
        [1, "name", "TEXT", 1, null, 0, 0],
        [2, "parent", "INTEGER", 0, null, 0, 0],
        [3, "created", "INTEGER", 1, null, 0, 0],
    ]);
    schema["tables"]["playlist_places"] = json!([
        [0, "playlist_id", "INTEGER", 0, null, 1, 0],
        [1, "folder_id", "INTEGER", 1, null, 0, 0],
    ]);
    schema["foreign_keys"]["playlist_folders"] = json!([]);
    schema["foreign_keys"]["playlist_places"] = json!([]);
    schema
}

/// The schema at 39: 38 plus which track of a link group the user chose as the original.
fn schema_39() -> serde_json::Value {
    let mut schema = schema_38();
    schema["user_version"] = 39.into();

    let master = schema["master"].as_array_mut().unwrap();
    let links = master
        .iter_mut()
        .find(|row| row[0] == "table" && row[1] == "track_links")
        .unwrap();
    let sql = links[3].as_str().unwrap();
    let body = sql.strip_suffix(')').unwrap();
    links[3] = format!("{body}, original INTEGER NOT NULL DEFAULT 0)").into();

    let columns = schema["tables"]["track_links"].as_array_mut().unwrap();
    let next = columns.len();
    columns.push(serde_json::json!([
        next, "original", "INTEGER", 1, "0", 0, 0
    ]));
    schema
}

/// The schema at 40: 39 plus the tags rox keeps no field for, one row a name.
fn schema_40() -> serde_json::Value {
    use serde_json::json;

    let mut schema = schema_39();
    schema["user_version"] = 40.into();

    let sql = "CREATE TABLE custom_tags (
         track_id INTEGER NOT NULL,
         name     TEXT NOT NULL COLLATE NOCASE,
         value    TEXT NOT NULL,
         PRIMARY KEY (track_id, name)
     ) WITHOUT ROWID";
    let trigger = "CREATE TRIGGER custom_tags_follow AFTER DELETE ON tracks BEGIN
         DELETE FROM custom_tags WHERE track_id = OLD.id;
     END";

    let master = schema["master"].as_array_mut().unwrap();
    master.push(json!(["table", "custom_tags", "custom_tags", sql]));
    master.push(json!(["trigger", "custom_tags_follow", "tracks", trigger]));

    schema["tables"]["custom_tags"] = json!([
        [0, "track_id", "INTEGER", 1, null, 1, 0],
        [1, "name", "TEXT", 1, null, 2, 0],
        [2, "value", "TEXT", 1, null, 0, 0],
    ]);
    schema["foreign_keys"]["custom_tags"] = json!([]);
    schema
}

/// The schema at 41: that of 40. The step only asks for a reread.
fn schema_41() -> serde_json::Value {
    let mut schema = schema_40();
    schema["user_version"] = 41.into();
    schema
}

/// The schema at 42: 41 plus what each track has for lyrics.
fn schema_42() -> serde_json::Value {
    let mut schema = schema_41();
    schema["user_version"] = 42.into();

    let master = schema["master"].as_array_mut().unwrap();
    let tracks = master
        .iter_mut()
        .find(|row| row[0] == "table" && row[1] == "tracks")
        .unwrap();
    let last = "mb_disc_id TEXT NOT NULL DEFAULT ''";
    let sql = tracks[3].as_str().unwrap();
    assert_eq!(sql.matches(last).count(), 1);
    tracks[3] = sql
        .replace(last, &format!("{last}, lyrics INTEGER NOT NULL DEFAULT 0"))
        .into();

    let columns = schema["tables"]["tracks"].as_array_mut().unwrap();
    let next = columns.len();
    columns.push(serde_json::json!([next, "lyrics", "INTEGER", 1, "0", 0, 0]));
    schema
}

/// The schema at 43: 42 plus the day each track came in.
fn schema_43() -> serde_json::Value {
    let mut schema = schema_42();
    schema["user_version"] = 43.into();

    let master = schema["master"].as_array_mut().unwrap();
    let tracks = master
        .iter_mut()
        .find(|row| row[0] == "table" && row[1] == "tracks")
        .unwrap();
    let last = "lyrics INTEGER NOT NULL DEFAULT 0";
    let sql = tracks[3].as_str().unwrap();
    assert_eq!(sql.matches(last).count(), 1);
    tracks[3] = sql
        .replace(last, &format!("{last}, intake INTEGER NOT NULL DEFAULT 0"))
        .into();

    let columns = schema["tables"]["tracks"].as_array_mut().unwrap();
    let next = columns.len();
    columns.push(serde_json::json!([next, "intake", "INTEGER", 1, "0", 0, 0]));
    schema
}

/// The schema at 44: that of 43. The step only asks for a reread.
fn schema_44() -> serde_json::Value {
    let mut schema = schema_43();
    schema["user_version"] = 44.into();
    schema
}

/// The schema at 45: 44 plus the fields each track holds from a linked one.
fn schema_45() -> serde_json::Value {
    let mut schema = schema_44();
    schema["user_version"] = 45.into();

    let master = schema["master"].as_array_mut().unwrap();
    let tracks = master
        .iter_mut()
        .find(|row| row[0] == "table" && row[1] == "tracks")
        .unwrap();
    let last = "intake INTEGER NOT NULL DEFAULT 0";
    let sql = tracks[3].as_str().unwrap();
    assert_eq!(sql.matches(last).count(), 1);
    tracks[3] = sql
        .replace(last, &format!("{last}, shared INTEGER NOT NULL DEFAULT 0"))
        .into();

    let by_shared = "CREATE INDEX idx_tracks_shared ON tracks (shared) WHERE shared <> 0";
    master.push(serde_json::json!([
        "index",
        "idx_tracks_shared",
        "tracks",
        by_shared
    ]));

    let columns = schema["tables"]["tracks"].as_array_mut().unwrap();
    let next = columns.len();
    columns.push(serde_json::json!([next, "shared", "INTEGER", 1, "0", 0, 0]));
    schema["indexes"]["idx_tracks_shared"] = serde_json::json!([
        [0, next, "shared", 0, "BINARY", 1],
        [1, -1, null, 0, "BINARY", 0],
    ]);
    schema
}

/// The schema at 46: that of 45. The step only asks for a reread.
fn schema_46() -> serde_json::Value {
    let mut schema = schema_45();
    schema["user_version"] = 46.into();
    schema
}

#[test]
fn every_text_tag_has_a_column_the_ladder_made() {
    let names: Vec<&str> = MORE_TAGS_COLUMNS.iter().map(|(name, ..)| *name).collect();
    for tag in crate::text_tags::TextTag::ALL {
        assert!(names.contains(&tag.column()), "{tag:?} has no column");
    }
}

#[test]
fn the_more_tags_step_owes_local_files_a_reread() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();
    run_ladder(&conn, &super::schema::MIGRATIONS[..6]).unwrap();
    assert_eq!(schema_of(&conn), schema_36());
    conn.execute(
        "INSERT INTO tracks (source, path, title, artist, album_artist, album, genre, year,
                             track_no, duration_ms, size, mtime)
         VALUES ('local', '/m/a.flac', 'L', 'A', 'A', 'B', '', 0, 0, 0, 10, 500),
                ('plugin:demo', 'p', 'P', 'A', 'A', 'B', '', 0, 0, 0, 0, 600)",
        [],
    )
    .unwrap();

    init_schema(&conn).unwrap();

    assert_eq!(schema_of(&conn), schema_46());
    let rows: Vec<(String, i64, i64, Option<bool>, String)> = conn
        .prepare(
            "SELECT source, mtime, original_year, compilation, label
               FROM tracks ORDER BY source",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        rows,
        [
            ("local".into(), -500, 0, None, String::new()),
            ("plugin:demo".into(), 600, 0, None, String::new()),
        ],
        "the local file is owed a re-read for its tags"
    );
}

#[test]
fn the_further_tags_land_on_insert_and_follow_a_rescan() {
    use crate::text_tags::TextTag;

    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let stored = |conn: &Connection| -> (i64, i64, i64, Option<bool>, i64, String, String) {
        conn.query_row(
            "SELECT original_year, original_month, original_day, compilation, movement_no,
                    label, mb_disc_id
               FROM tracks",
            [],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .unwrap()
    };

    let mut scanned = row("/m/a.flac", "A", "B", 10);
    scanned.original_date = crate::year::Date {
        year: 1995,
        month: 10,
        day: 1,
    };
    scanned.compilation = Some(true);
    scanned.movement_no = 3;
    scanned.text_tags.set(TextTag::Label, "First");
    scanned.text_tags.set(TextTag::DiscId, "disc-id");
    insert_batch(&mut conn, std::slice::from_ref(&scanned)).unwrap();
    assert_eq!(
        stored(&conn),
        (1995, 10, 1, Some(true), 3, "First".into(), "disc-id".into())
    );

    scanned.original_date = Default::default();
    scanned.compilation = None;
    scanned.movement_no = 0;
    scanned.text_tags.set(TextTag::Label, "Second");
    scanned.text_tags.set(TextTag::DiscId, "");
    insert_batch(&mut conn, &[scanned]).unwrap();
    assert_eq!(
        stored(&conn),
        (0, 0, 0, None, 0, "Second".into(), String::new()),
        "a rescan replaces every one, a gone tag included"
    );
}

#[test]
fn the_listen_time_step_stamps_when_it_ran_and_keeps_every_listen() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();
    run_ladder(&conn, &super::schema::MIGRATIONS[..5]).unwrap();
    conn.execute(
        "INSERT INTO listens (track_id, played_at, title, artist, album, genre, path, origin)
         VALUES (1, 100, 'A', 'B', 'C', '', '/m/a.flac', ''),
                (2, 200, 'D', 'E', 'F', '', '', 'lastfm')",
        [],
    )
    .unwrap();

    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
    };
    let before = now();
    init_schema(&conn).unwrap();
    let after = now();

    assert_eq!(schema_of(&conn), schema_46());
    let began = crate::listen_time::began(&conn).unwrap();
    assert!(
        (before..=after).contains(&began),
        "{began} not in {before}..={after}"
    );

    let rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM listen_time_hourly", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 0, "unmeasured history is derived, never copied in");
    let listens: i64 = conn
        .query_row("SELECT COUNT(*) FROM listens", [], |r| r.get(0))
        .unwrap();
    assert_eq!(listens, 2);
}

#[test]
fn a_fresh_library_ends_at_the_latest_with_every_step_run() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();
    init_schema(&conn).unwrap();

    assert_eq!(latest_version(), 46);
    assert_eq!(LAST_V1_VERSION, 31);
    assert_eq!(schema_of(&conn), schema_46());
}

#[test]
fn the_intake_step_dates_each_track_and_changes_nothing_else() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();
    let steps = super::schema::MIGRATIONS;
    let before = steps.iter().position(|step| step.name == "intake").unwrap();
    run_ladder(&conn, &steps[..before]).unwrap();
    assert_eq!(schema_of(&conn), schema_42());

    let ahead = 9_000_000_000i64;
    let tracks = [
        ("local", "older-file", 500, 900, 500),
        ("local", "older-scan", 900, 500, 500),
        ("local", "owed-a-reread", -400, 900, 400),
        ("local", "no-file-date", 0, 900, 900),
        ("local", "file-ahead", ahead, 900, 900),
        ("local", "scan-ahead", 700, ahead, 700),
        ("local", "neither", 0, 0, 0),
        ("plugin:demo", "picked", 300, 900, 900),
    ];
    for (source, path, mtime, added, _) in tracks {
        conn.execute(
            "INSERT INTO tracks (source, path, title, artist, album_artist, album, genre, year,
                                 track_no, duration_ms, size, mtime, added)
             VALUES (?1, ?2, 'T', 'A', 'A', 'B', '', 0, 0, 0, 1, ?3, ?4)",
            rusqlite::params![source, path, mtime, added],
        )
        .unwrap();
    }

    run_ladder(&conn, &steps[..=before]).unwrap();

    let read: Vec<(String, i64, i64, i64)> = conn
        .prepare("SELECT path, mtime, added, intake FROM tracks ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let expected = tracks.map(|(_, path, mtime, added, date)| (path.into(), mtime, added, date));
    assert_eq!(read, expected);
}

/// A step that dies halfway, as a full drive or a kill would leave it.
#[test]
fn an_intake_step_that_stops_leaves_the_library_as_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();
    let steps = super::schema::MIGRATIONS;
    let before = steps.iter().position(|step| step.name == "intake").unwrap();
    run_ladder(&conn, &steps[..before]).unwrap();
    for n in 0..500 {
        test_track(&conn, &format!("/m/{n}.flac"));
    }

    // The trigger fails the step's update after hundreds of rows have been written.
    conn.execute_batch(
        "CREATE TRIGGER stop BEFORE UPDATE ON tracks WHEN OLD.id = 400
         BEGIN SELECT RAISE(ABORT, 'no room'); END",
    )
    .unwrap();
    assert!(run_ladder(&conn, &steps[..13]).is_err());
    conn.execute_batch("DROP TRIGGER stop").unwrap();

    assert_eq!(schema_of(&conn), schema_42());
    assert_eq!(count(&conn).unwrap(), 500);

    init_schema(&conn).unwrap();
    assert_eq!(schema_of(&conn), schema_46());
}

#[test]
fn the_steps_through_more_tags_leave_the_schema_at_37() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();
    run_ladder(&conn, &super::schema::MIGRATIONS[..7]).unwrap();

    assert_eq!(schema_of(&conn), schema_37());
}

#[test]
fn the_folders_step_leaves_every_playlist_at_the_top_level_and_rereads_nothing() {
    use crate::playlist_folders::{self, Item};

    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();
    run_ladder(&conn, &super::schema::MIGRATIONS[..7]).unwrap();
    conn.execute(
        "INSERT INTO tracks (source, path, title, artist, album_artist, album, genre, year,
                             track_no, duration_ms, size, mtime)
         VALUES ('local', '/m/a.flac', 'L', 'A', 'A', 'B', '', 0, 0, 0, 10, 500)",
        [],
    )
    .unwrap();
    let rain = crate::playlists::create(&conn, "Rain", 1).unwrap();
    let smart =
        crate::playlists::create_smart(&conn, "Smart", &crate::playlists::SmartDef::default(), 2)
            .unwrap();
    let listed = |conn: &Connection| -> Vec<i64> {
        let lists = crate::playlists::list(conn).unwrap();
        lists.iter().map(|list| list.id).collect()
    };
    let before = listed(&conn);

    // Stops there: the custom tags step does owe a reread.
    run_ladder(&conn, &super::schema::MIGRATIONS[..8]).unwrap();

    assert_eq!(schema_of(&conn), schema_38());
    assert_eq!(listed(&conn), before);
    let folders = playlist_folders::load(&conn).unwrap();
    assert!(folders.is_empty());
    for id in [rain, smart] {
        assert_eq!(folders.place(Item::Playlist(id)), None);
    }
    let mtime: i64 = conn
        .query_row("SELECT mtime FROM tracks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mtime, 500);
}

#[test]
fn the_folders_step_keeps_the_folders_a_library_at_37_already_has() {
    use crate::playlist_folders::{self, Item};

    let tmp = tempfile::tempdir().unwrap();
    let mut conn = Connection::open(tmp.path().join("library.db")).unwrap();
    run_ladder(&conn, &super::schema::MIGRATIONS[..7]).unwrap();
    conn.execute_batch(playlist_folders::SCHEMA).unwrap();
    let mood = playlist_folders::create(&conn, "Mood", None, 1).unwrap();
    let rain = crate::playlists::create(&conn, "Rain", 1).unwrap();
    playlist_folders::file(&mut conn, Item::Playlist(rain), Some(mood)).unwrap();

    init_schema(&conn).unwrap();

    assert_eq!(schema_of(&conn), schema_46());
    let folders = playlist_folders::load(&conn).unwrap();
    assert_eq!(folders.playlist_path(rain, "Rain"), "Mood / Rain");
}

#[test]
fn the_steps_through_playlists_leave_the_schema_at_34() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();
    run_ladder(&conn, &super::schema::MIGRATIONS[..4]).unwrap();

    assert_eq!(schema_of(&conn), schema_34());
}

#[test]
fn the_steps_through_source_plays_leave_the_schema_at_33() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();
    run_ladder(&conn, &super::schema::MIGRATIONS[..3]).unwrap();

    assert_eq!(schema_of(&conn), schema_33());
}

#[test]
fn the_playlists_step_keeps_every_playlist_and_member_and_never_hands_out_their_ids_again() {
    let tmp = tempfile::tempdir().unwrap();
    let mut conn = Connection::open(tmp.path().join("library.db")).unwrap();
    run_ladder(&conn, &super::schema::MIGRATIONS[..3]).unwrap();

    // Rox's own playlist, a smart one, the favourites and one at the top of the ids, as 33
    // holds them.
    conn.execute_batch(
        "INSERT INTO tracks (id, path, title, artist, album, genre, year, track_no,
                             duration_ms, size, mtime)
         VALUES (1, '/m/a.flac', 'A', '', '', '', 0, 0, 0, 0, 0),
                (2, '/m/b.flac', 'B', '', '', '', 0, 0, 0, 0, 0);
         INSERT INTO playlists (id, name, created, updated, favourite, kind, definition)
         VALUES (3, 'Mine', 1, 2, 0, 0, NULL),
                (5, 'Loud', 1, 2, 0, 1, '{\"query\":\"loud\"}'),
                (7, 'Favourites', 1, 2, 1, 0, NULL),
                (8, 'Top', 1, 2, 0, 0, NULL);
         INSERT INTO playlist_tracks
                (id, playlist_id, track_id, position, title, artist, album, path, source)
         VALUES (10, 3, 1, 0, 'A', '', '', '/m/a.flac', 'local'),
                (11, 3, 2, 1, 'B', '', '', '/m/b.flac', 'local'),
                (12, 7, 1, 0, 'A', '', '', '/m/a.flac', 'local'),
                (13, 8, 2, 0, 'B', '', '', '/m/b.flac', 'local');",
    )
    .unwrap();

    let dump = |conn: &Connection, sql: &str| -> Vec<Vec<String>> {
        let mut stmt = conn.prepare(sql).unwrap();
        let width = stmt.column_count();
        stmt.query_map([], |row| {
            (0..width)
                .map(|i| {
                    row.get::<_, rusqlite::types::Value>(i)
                        .map(|value| format!("{value:?}"))
                })
                .collect()
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    };
    let playlists_sql = "SELECT id, name, created, updated, favourite, kind, definition
                           FROM playlists ORDER BY id";
    let members_sql = "SELECT * FROM playlist_tracks ORDER BY id";
    let playlists_before = dump(&conn, playlists_sql);
    let members_before = dump(&conn, members_sql);

    init_schema(&conn).unwrap();

    assert_eq!(schema_of(&conn), schema_46());
    assert_eq!(dump(&conn, playlists_sql), playlists_before);
    assert_eq!(dump(&conn, members_sql), members_before);

    let marks: Vec<Vec<String>> = dump(
        &conn,
        "SELECT DISTINCT source, remote, token, whole, unsent FROM playlists",
    );
    assert_eq!(
        marks,
        [["Null", "Null", "Text(\"\")", "Integer(0)", "Integer(0)"]],
        "every playlist is still rox's own"
    );

    assert_eq!(crate::playlists::favourites_id(&conn).unwrap(), Some(7));
    assert_eq!(crate::playlists::favourite_track_ids(&conn).unwrap(), [1]);
    let smart = crate::playlists::definition(&conn, 5).unwrap().unwrap();
    assert_eq!(smart.query, "loud");
    assert_eq!(crate::playlists::ids(&conn, 3).unwrap(), [1, 2]);

    // The top playlist and member go, and the next ones made take ids past them.
    crate::playlists::delete(&mut conn, 8).unwrap();
    crate::playlists::remove_members(&mut conn, &[11], 3).unwrap();
    let made = crate::playlists::create(&conn, "Next", 4).unwrap();
    let added = crate::playlists::add(&mut conn, 3, &[2], 4).unwrap();
    assert_eq!(made, 9);
    assert_eq!(added, [14]);
}

#[test]
fn the_composer_step_alone_leaves_the_schema_at_32() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();
    run_ladder(&conn, &super::schema::MIGRATIONS[..2]).unwrap();

    assert_eq!(schema_of(&conn), schema_32());
}

#[test]
fn a_library_1_36_4_left_runs_only_the_steps_after_it() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();

    // What 1.36.4 leaves: its own schema at 31, a local file and a plugin row in it.
    conn.execute_batch(SCHEMA_1_36_4).unwrap();
    conn.pragma_update(None, "user_version", 31).unwrap();
    conn.execute(
        "INSERT INTO tracks (source, path, title, artist, album_artist, album, genre, year,
                             track_no, duration_ms, size, mtime)
         VALUES ('local', '/m/a.flac', 'L', 'A', 'A', 'B', '', 0, 0, 0, 10, 500),
                ('plugin:demo', 'p', 'P', 'A', 'A', 'B', '', 0, 0, 0, 0, 600)",
        [],
    )
    .unwrap();

    // The baseline would fail on its first CREATE TABLE, so a clean run means it was skipped.
    init_schema(&conn).unwrap();

    assert_eq!(schema_of(&conn), schema_46());
    let rows: Vec<(String, i64, String)> = conn
        .prepare("SELECT source, mtime, composer FROM tracks ORDER BY source")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        rows,
        [
            ("local".into(), -500, String::new()),
            ("plugin:demo".into(), 600, String::new()),
        ],
        "the local file is owed a re-read for its composer"
    );
}

#[test]
fn a_library_at_the_latest_step_runs_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();
    init_schema(&conn).unwrap();
    conn.execute(
        "INSERT INTO tracks (source, path, title, artist, album_artist, album, genre, year,
                             track_no, duration_ms, size, mtime)
         VALUES ('local', '/m/a.flac', 'L', 'A', 'A', 'B', '', 0, 0, 0, 10, 500)",
        [],
    )
    .unwrap();

    init_schema(&conn).unwrap();

    let mtime: i64 = conn
        .query_row("SELECT mtime FROM tracks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mtime, 500, "no step ran, so nothing was owed a re-read");
    assert_eq!(schema_of(&conn), schema_46());
}

#[test]
fn a_library_below_step_31_is_refused_and_left_as_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();
    conn.execute_batch("CREATE TABLE tracks (id INTEGER PRIMARY KEY); PRAGMA user_version = 30;")
        .unwrap();
    let before = schema_of(&conn);

    assert!(init_schema(&conn).is_err());
    assert_eq!(schema_of(&conn), before);
}

/// What the fixture records of a schema: sqlite_master in creation order, every column, every
/// index's columns and every foreign key, with the version.
fn schema_of(conn: &Connection) -> serde_json::Value {
    use rusqlite::types::ValueRef;
    use serde_json::{Map, Value, json};

    fn rows(conn: &Connection, sql: &str) -> Vec<Value> {
        let mut stmt = conn.prepare(sql).unwrap();
        let width = stmt.column_count();
        let cell = |value: ValueRef| match value {
            ValueRef::Null => Value::Null,
            ValueRef::Integer(n) => json!(n),
            ValueRef::Real(n) => json!(n),
            ValueRef::Text(text) => json!(String::from_utf8_lossy(text)),
            ValueRef::Blob(_) => panic!("no schema pragma returns a blob"),
        };

        stmt.query_map([], |row| {
            let cells = (0..width).map(|i| row.get_ref(i).map(cell));
            cells
                .collect::<rusqlite::Result<Vec<_>>>()
                .map(Value::Array)
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    }

    let master = rows(
        conn,
        "SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY rowid",
    );
    let each = |kind: &str, pragma: &str| {
        let names = master.iter().filter(|row| row[0] == kind);
        let names = names.map(|row| row[1].as_str().unwrap().to_string());
        let pairs = names.map(|name| {
            let found = rows(conn, &format!("PRAGMA {pragma}(\"{name}\")"));
            (name, Value::Array(found))
        });
        Value::Object(pairs.collect::<Map<_, _>>())
    };
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();

    json!({
        "user_version": version,
        "master": master,
        "tables": each("table", "table_xinfo"),
        "indexes": each("index", "index_xinfo"),
        "foreign_keys": each("table", "foreign_key_list"),
    })
}

fn schema_1_36_4() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/library-1.36.4-schema.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn a_rescan_step_leaves_a_plugin_picks_age_and_the_pick_survives_expiry() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    conn.execute(
        "INSERT INTO tracks (source, path, title, artist, album_artist, album, genre, year,
                             track_no, duration_ms, size, mtime)
         VALUES ('plugin:demo', 'picked', 'P', 'A', 'A', 'B', '', 0, 0, 0, 0, ?1),
                ('local', '/m/a.flac', 'L', 'A', 'A', 'B', '', 0, 0, 0, 10, ?1)",
        [now],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO source_members (source, collection, path, position)
         VALUES ('plugin:demo', ?1, 'picked', 0)",
        [crate::members::PICKED],
    )
    .unwrap();

    // Every step this build has, already run, then one more that owes a rescan.
    let mut ladder: Vec<crate::migrate::Migration> = (0..latest_version() - LAST_V1_VERSION + 1)
        .map(|_| crate::migrate::Migration {
            name: "already-run",
            up: |_| Ok(()),
            rescan: false,
        })
        .collect();
    ladder.push(crate::migrate::Migration {
        name: "owes-a-rescan",
        up: |_| Ok(()),
        rescan: true,
    });
    run_ladder(&conn, &ladder).unwrap();

    let mtime = |source: &str| -> i64 {
        conn.query_row(
            "SELECT mtime FROM tracks WHERE source = ?1",
            [source],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(
        mtime("local"),
        -now,
        "the local file is owed a re-read and keeps its date"
    );
    assert_eq!(mtime("plugin:demo"), now, "the pick keeps its age");

    let cutoff = now - crate::members::PICK_KEEP_SECS;
    let expired =
        crate::members::expire_picks(&mut conn, cutoff, &std::collections::HashSet::new());
    assert_eq!(expired.unwrap(), 0);
}

#[test]
fn the_composer_lands_on_insert_follows_a_rescan_and_takes_an_edit() {
    use crate::writer::{Change, Field};

    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let composer = |conn: &Connection| -> (i64, String) {
        conn.query_row("SELECT id, composer FROM tracks", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap()
    };

    let mut scanned = row("/m/a.flac", "A", "Album", 10);
    scanned.composer = "First".into();
    insert_batch(&mut conn, std::slice::from_ref(&scanned)).unwrap();
    let (id, first) = composer(&conn);
    assert_eq!(first, "First");

    scanned.composer = "Second".into();
    insert_batch(&mut conn, &[scanned]).unwrap();
    assert_eq!(composer(&conn).1, "Second", "a rescan replaces it");

    let edit = |field: Field, value: &str| Change {
        field,
        value: Some(value.into()),
    };
    apply_changes(&conn, id, &[edit(Field::Composer, "Edited")]).unwrap();
    assert_eq!(composer(&conn).1, "Edited");

    apply_changes(&conn, id, &[edit(Field::Composer, " Trimmed ")]).unwrap();
    assert_eq!(composer(&conn).1, "Trimmed");

    // A custom SONGWRITER is a tag of its own. The scanner never reads it as the composer.
    apply_changes(
        &conn,
        id,
        &[edit(Field::Custom("SONGWRITER".into()), "Writer")],
    )
    .unwrap();
    assert_eq!(composer(&conn).1, "Trimmed");

    let stored = crate::track_row::by_ids(&conn, &[id]).unwrap();
    assert_eq!(stored[&id].composer, "Trimmed");
}

#[test]
fn a_deferred_read_then_write_fails_at_once_against_a_held_lock() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("library.db");
    let mut conn = open(&path).unwrap();
    init_schema(&conn).unwrap();
    let holder = open(&path).unwrap();

    // The shape every write_transaction caller had: read first, write second.
    let tx = conn.transaction().unwrap();
    tx.query_row("SELECT count(*) FROM tracks", [], |_| Ok(()))
        .unwrap();
    holder.execute_batch("BEGIN IMMEDIATE").unwrap();

    // The busy handler never runs for the upgrade: no wait, however long the timeout.
    let started = std::time::Instant::now();
    let err = tx.execute("DELETE FROM tracks", []).unwrap_err();
    assert!(is_busy(&err), "{err}");
    assert!(
        started.elapsed() < BUSY_WAIT / 2,
        "it failed without waiting"
    );

    drop(tx);
    holder.execute_batch("COMMIT").unwrap();
}

#[test]
fn maintenance_writes_wait_for_a_held_lock() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("library.db");
    let mut conn = open(&path).unwrap();
    init_schema(&conn).unwrap();
    let kept = test_track(&conn, "/m/a/kept.flac");
    test_track(&conn, "/m/a/gone.flac");

    let keep: std::collections::HashSet<String> = ["/m/a/kept.flac".to_string()].into();
    let gone = lands_after_the_holder(&path, || prune_source(&mut conn, "local", &keep));
    assert_eq!(gone, 1);

    lands_after_the_holder(&path, || {
        crate::compilation::settle_folders(&mut conn, [Path::new("/m/a")])
    });
    lands_after_the_holder(&path, || {
        crate::members::expire_picks(&mut conn, 0, &std::collections::HashSet::new())
    });
    lands_after_the_holder(&path, || crate::unknown::adopt(&mut conn, kept, kept));
}

#[test]
fn a_scan_batch_waits_for_a_held_lock_once_a_measured_gain_exists() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("library.db");
    let mut conn = open(&path).unwrap();
    init_schema(&conn).unwrap();
    let measured = test_track(&conn, "/m/a/measured.flac");
    conn.execute(
        "UPDATE tracks SET rg_source = ?2 WHERE id = ?1",
        rusqlite::params![measured, crate::replaygain::Source::Measured.code()],
    )
    .unwrap();

    // An album row with no gain of its own makes the batch ask whether it's new before inserting.
    let batch = [row("/m/b/new.flac", "Muse", "Absolution", 1)];
    lands_after_the_holder(&path, || insert_batch(&mut conn, &batch));
    assert!(
        id_for_path(&conn, "local", "/m/b/new.flac")
            .unwrap()
            .is_some()
    );
}

#[test]
fn the_busy_poll_gives_up_after_the_promised_wait() {
    let started = std::time::Instant::now();
    let mut retries = 0;
    while poll_busy(retries) {
        retries += 1;
    }

    let waited = started.elapsed();
    assert!(
        waited >= BUSY_WAIT && waited < BUSY_WAIT + BUSY_WAIT / 5,
        "gave up after {waited:?}"
    );
}

#[test]
fn every_library_connection_polls_instead_of_backing_off() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = open(&tmp.path().join("library.db")).unwrap();

    // SQLite reports the timeout as zero once a custom handler replaces its own.
    let timeout: i64 = conn
        .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
        .unwrap();
    assert_eq!(timeout, 0);
}

#[test]
fn a_write_behind_a_lock_that_never_goes_gives_up_busy() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("library.db");
    let holder = open(&path).unwrap();
    init_schema(&holder).unwrap();
    holder.execute_batch("BEGIN IMMEDIATE").unwrap();

    let conn = open(&path).unwrap();
    let started = std::time::Instant::now();
    let err = conn.execute("DELETE FROM tracks", []).unwrap_err();

    // Sleeps never end early, so the poll can't give up before the full wait.
    assert!(is_busy(&err), "{err}");
    let waited = started.elapsed();
    assert!(
        waited >= BUSY_WAIT && waited < BUSY_WAIT * 2,
        "gave up after {waited:?}"
    );
}

fn listen(conn: &Connection, track_id: i64, path: &str, tags: [&str; 3]) -> i64 {
    conn.execute(
        "INSERT INTO listens (track_id, played_at, title, artist, album, genre, path, source)
         VALUES (?1, 1, ?2, ?3, ?4, '', ?5, 'local')",
        rusqlite::params![track_id, tags[0], tags[1], tags[2], path],
    )
    .unwrap();
    conn.last_insert_rowid()
}

fn member(conn: &Connection, list: i64, track_id: i64, path: &str) -> i64 {
    conn.execute(
        "INSERT INTO playlist_tracks (playlist_id, track_id, position, title, artist, album, path,
                                      source)
         VALUES (?1, ?2, 9, 'Gone', 'Nobody', 'Nothing', ?3, 'local')",
        rusqlite::params![list, track_id, path],
    )
    .unwrap();
    conn.last_insert_rowid()
}

fn link_row(conn: &Connection, track_id: i64, group: i64, path: &str) {
    conn.execute(
        "INSERT INTO track_links (track_id, group_id, source, path) VALUES (?1, ?2, 'local', ?3)",
        rusqlite::params![track_id, group, path],
    )
    .unwrap();
}

fn bookmark(conn: &Connection, track_id: i64, path: &str) -> i64 {
    conn.execute(
        "INSERT INTO bookmarks (track_id, position_ms, created, path) VALUES (?1, 0, 1, ?2)",
        rusqlite::params![track_id, path],
    )
    .unwrap();
    conn.last_insert_rowid()
}

#[test]
fn the_end_of_scan_relinks_take_no_write_lock_when_nothing_moved() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("library.db");
    let mut conn = open(&path).unwrap();
    init_schema(&conn).unwrap();
    let kept = test_track(&conn, "/m/a.flac");
    let list = crate::playlists::create(&conn, "a", 1).unwrap();
    crate::playlists::add(&mut conn, list, &[kept], 1).unwrap();
    listen(
        &conn,
        kept,
        "/m/a.flac",
        ["Yesterday", "The Beatles", "Help!"],
    );

    // Rows whose file is gone for good keep every dangling check running, each finding nothing.
    listen(&conn, 999, "/m/gone.flac", ["Gone", "Nobody", "Nothing"]);
    member(&conn, list, 999, "/m/gone.flac");
    link_row(&conn, kept, 7, "/m/a.flac");
    link_row(&conn, 999, 7, "/m/gone.flac");
    bookmark(&conn, kept, "/m/a.flac");
    bookmark(&conn, 999, "/m/gone.flac");

    // A recording id nobody else shares gives settle something to read and nothing to link.
    conn.execute(
        "UPDATE tracks SET recording_id = 'rec-a' WHERE id = ?1",
        [kept],
    )
    .unwrap();

    // Against a held lock any write fails busy at once, so getting through means none ran.
    let holder = open(&path).unwrap();
    holder.execute_batch("BEGIN IMMEDIATE").unwrap();
    conn.busy_timeout(std::time::Duration::ZERO).unwrap();

    crate::listens::reattach(&conn).unwrap();
    crate::playlists::reattach(&conn).unwrap();
    crate::bookmarks::reattach(&conn).unwrap();
    crate::links::reattach(&conn).unwrap();
    prune_missing(&mut conn, Path::new("/m"), &[PathBuf::from("/m/a.flac")]).unwrap();
    crate::links::settle(&mut conn).unwrap();
}

#[test]
fn every_relink_still_lands_when_something_moved() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = open(&tmp.path().join("library.db")).unwrap();
    init_schema(&conn).unwrap();
    let plain = test_track(&conn, "/m/a.flac");
    let cue = test_track(&conn, "/m/album.flac");
    conn.execute("UPDATE tracks SET sub = 2 WHERE id = ?1", [cue])
        .unwrap();
    let tagged = test_track(&conn, "/m/t.flac");
    conn.execute(
        "UPDATE tracks SET title = 'Mercy', artist = 'Muse', album = 'Drones' WHERE id = ?1",
        [tagged],
    )
    .unwrap();

    let moved = listen(&conn, plain, "/old/a.flac", ["", "", ""]);
    let by_path = listen(&conn, 901, "/m/a.flac", ["", "", ""]);
    let by_cue = listen(&conn, 902, "/m/album.flac#2", ["", "", ""]);
    let by_tags = listen(&conn, 903, "", ["Mercy", "Muse", "Drones"]);

    let list = crate::playlists::create(&conn, "a", 1).unwrap();
    let stale = member(&conn, list, plain, "/old/a.flac");
    let dangling = member(&conn, list, 904, "/m/t.flac");

    // Links back to a bare path and to a cue key. Two more point at files whose new ids are
    // already linked, so the relink leaves them and the sweep deletes them.
    link_row(&conn, 905, 8, "/m/album.flac#2");
    link_row(&conn, 906, 8, "/m/t.flac");
    link_row(&conn, plain, 9, "/m/a.flac");
    link_row(&conn, 907, 9, "/m/a.flac");
    link_row(&conn, 908, 9, "/m/album.flac#2");
    let marked = bookmark(&conn, 909, "/m/a.flac");

    crate::listens::reattach(&conn).unwrap();
    crate::playlists::reattach(&conn).unwrap();
    crate::links::reattach(&conn).unwrap();
    crate::bookmarks::reattach(&conn).unwrap();

    let listen_row = |id: i64| -> (i64, String) {
        conn.query_row(
            "SELECT track_id, path FROM listens WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
    };
    assert_eq!(listen_row(moved), (plain, "/m/a.flac".to_string()));
    assert_eq!(listen_row(by_path).0, plain);
    assert_eq!(listen_row(by_cue).0, cue);
    assert_eq!(listen_row(by_tags).0, tagged);

    let member_row = |id: i64| -> (i64, String) {
        conn.query_row(
            "SELECT track_id, path FROM playlist_tracks WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
    };
    assert_eq!(member_row(stale), (plain, "/m/a.flac".to_string()));
    assert_eq!(member_row(dangling).0, tagged);

    let links: Vec<(i64, i64)> = {
        let mut stmt = conn
            .prepare("SELECT track_id, group_id FROM track_links ORDER BY track_id")
            .unwrap();
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let mut want = vec![(plain, 9), (cue, 8), (tagged, 8)];
    want.sort_unstable();
    assert_eq!(links, want);

    let marked_track: i64 = conn
        .query_row(
            "SELECT track_id FROM bookmarks WHERE id = ?1",
            [marked],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(marked_track, plain);
}

#[test]
fn paths_by_id_matches_a_lookup_per_id_past_the_parameter_limit() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    let rows: Vec<TrackRow> = (0..300)
        .map(|n| row(&format!("/m/{n}.mp3"), "X", "Album", 1))
        .collect();
    insert_batch(&mut conn, &rows).unwrap();

    let limit = i64::from(
        conn.limit(rusqlite::limits::Limit::SQLITE_LIMIT_VARIABLE_NUMBER)
            .unwrap(),
    );
    let mut ids: Vec<i64> = conn
        .prepare("SELECT id FROM tracks ORDER BY id DESC")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    // Ids with no row, a repeat, and more ids in all than one statement could bind.
    ids.extend([-1, 0, 1_000_000, ids[0]]);
    ids.extend(1_000_001..1_000_001 + limit);

    let mut each = conn
        .prepare("SELECT path FROM tracks WHERE id = ?1")
        .unwrap();
    let mut want = HashMap::new();
    for &id in &ids {
        if let Ok(path) = each.query_row([id], |r| r.get::<_, String>(0)) {
            want.insert(id, path);
        }
    }

    assert_eq!(want.len(), 300);
    assert_eq!(paths_by_id(&conn, &ids).unwrap(), want);
    assert!(paths_by_id(&conn, &[]).unwrap().is_empty());
    assert!(paths_by_id(&conn, &[-5]).unwrap().is_empty());
}

#[test]
fn a_tracks_stored_tags_come_back_in_one_read_with_the_empty_ones_left_out() {
    use crate::text_tags::TextTag;

    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();

    let mut tagged = row("/m/a.flac", "A", "B", 10);
    tagged.compilation = Some(false);
    tagged.movement_no = 2;
    tagged.text_tags.set(TextTag::Movement, "Adagio");
    tagged.text_tags.set(TextTag::CatalogNumber, "CAT-1");
    tagged.text_tags.set(TextTag::ReleaseId, "rel-id");
    tagged.text_tags.set(TextTag::Label, "shown, so not here");
    let bare = row("/m/b.flac", "A", "B", 10);
    insert_batch(&mut conn, &[tagged, bare]).unwrap();

    let id = |path: &str| -> i64 {
        conn.query_row("SELECT id FROM tracks WHERE path = ?1", [path], |r| {
            r.get(0)
        })
        .unwrap()
    };

    let read = stored_tags(&conn, id("/m/a.flac")).unwrap().unwrap();
    assert_eq!(
        read.texts,
        [
            (TextTag::Movement, "Adagio".to_string()),
            (TextTag::CatalogNumber, "CAT-1".to_string()),
            (TextTag::ReleaseId, "rel-id".to_string()),
        ],
        "in the details order, the shown label left to its column"
    );
    assert_eq!(read.movement_no, 2);
    assert_eq!(
        read.compilation,
        Some(false),
        "a flag the file carries, even off"
    );

    let none = stored_tags(&conn, id("/m/b.flac")).unwrap().unwrap();
    assert!(none.is_empty());
    assert_eq!(stored_tags(&conn, 9999).unwrap(), None);
}

#[test]
fn the_shown_and_stored_tags_cover_every_tag_once() {
    use crate::text_tags::TextTag;

    for tag in TextTag::ALL {
        let places = TextTag::SHOWN.contains(&tag) as u8 + TextTag::STORED.contains(&tag) as u8;
        assert_eq!(places, 1, "{tag:?}");
    }
}

#[test]
fn a_tracks_custom_tags_are_replaced_with_it_and_go_with_it() {
    let tagged = |tags: &[(&str, &str)]| {
        let mut track = row("/m/1.flac", "Alder", "Aviary", 10);
        track.custom_tags = tags
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        track
    };
    let kept = |conn: &Connection| -> Vec<(String, String)> {
        let mut stmt = conn
            .prepare("SELECT name, value FROM custom_tags ORDER BY name")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };

    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    insert_batch(&mut conn, &[tagged(&[("MOOD", "Calm"), ("KEY", "Am")])]).unwrap();
    assert_eq!(kept(&conn).len(), 2);

    insert_batch(&mut conn, &[tagged(&[("Mood", "Warm")])]).unwrap();
    assert_eq!(kept(&conn), [("Mood".to_string(), "Warm".to_string())]);

    conn.execute("DELETE FROM tracks", []).unwrap();
    assert!(kept(&conn).is_empty());
}

#[test]
fn a_file_owed_a_reread_keeps_the_date_it_shows() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = Connection::open(tmp.path().join("library.db")).unwrap();
    run_ladder(&conn, &super::schema::MIGRATIONS[..6]).unwrap();
    conn.execute(
        "INSERT INTO tracks (source, path, title, artist, album_artist, album, genre, year,
                             track_no, duration_ms, size, mtime)
         VALUES ('local', '/m/a.flac', 'L', 'A', 'A', 'B', '', 0, 0, 0, 10, 500),
                ('plugin:demo', 'p', 'P', 'A', 'A', 'B', '', 0, 0, 0, 0, 600)",
        [],
    )
    .unwrap();

    init_schema(&conn).unwrap();

    let known = local_files(&conn).unwrap();
    assert_ne!(known["/m/a.flac"], (500, 10), "the scan reads it again");

    let mut dates = Vec::new();
    scan_range(&conn, 0, i64::MAX, |row| dates.push(row.modified)).unwrap();
    assert_eq!(dates, [500, 0], "a plugin's track has no file to date");
}
