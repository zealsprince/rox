use super::*;
use crate::{TrackRow, listens, native};

fn row(path: &str, album: &str, disc_no: u16, track_no: u16) -> TrackRow {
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
        album_artist: "Various Artists".into(),
        album: album.into(),
        genre: String::new(),
        comment: String::new(),
        composer: String::new(),
        recording_id: String::new(),
        isrc: String::new(),
        month: 0,
        day: 0,
        year: 0,
        disc_no,
        track_no,
        duration_ms: 0,
        codec: String::new(),
        bitrate_kbps: 0,
        sample_rate_hz: 0,
        bit_depth: 0,
        rating: 0,
        replay_gain: Default::default(),
        bpm: None,
        size: 0,
        mtime: 0,
        ..Default::default()
    }
}

fn track(path: &str, title: &str, artist: &str, year: u16) -> TrackRow {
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
        title: title.into(),
        artist: artist.into(),
        album_artist: String::new(),
        album: String::new(),
        genre: String::new(),
        comment: String::new(),
        composer: String::new(),
        recording_id: String::new(),
        isrc: String::new(),
        month: 0,
        day: 0,
        year,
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
        size: 0,
        mtime: 0,
        ..Default::default()
    }
}

fn track_no(path: &str, title: &str, artist: &str, no: u16) -> TrackRow {
    let mut row = track(path, title, artist, 2018);
    row.track_no = no;
    row
}

fn titles_for(p: &Projection, query: &str) -> Vec<String> {
    p.search(query)
        .iter()
        .map(|&i| p.title.get(i as usize).to_string())
        .collect()
}

#[test]
fn query_parses_free_and_pinned_terms() {
    let terms = parse_query(r#"stronger artist:"Daft Punk" ac:dc year:199"#);
    assert_eq!(terms.len(), 4);
    assert_eq!(
        (terms[0].field, terms[0].needle.as_str()),
        (None, "stronger")
    );
    assert_eq!(
        (terms[1].field, terms[1].needle.as_str()),
        (Some(QueryField::Artist), "daft punk")
    );
    assert_eq!((terms[2].field, terms[2].needle.as_str()), (None, "ac:dc"));
    assert_eq!(
        (terms[3].field, terms[3].needle.as_str()),
        (Some(QueryField::Year), "199")
    );
}

#[test]
fn query_parses_numeric_terms() {
    let cases = [
        ("rating:>=4", QueryField::Rating, NumOp::Ge, 4),
        ("rating:3", QueryField::Rating, NumOp::Eq, 3),
        ("rating:=5", QueryField::Rating, NumOp::Eq, 5),
        ("rating:<=2", QueryField::Rating, NumOp::Le, 2),
        ("plays:0", QueryField::Plays, NumOp::Eq, 0),
        ("plays:>10", QueryField::Plays, NumOp::Gt, 10),
        ("added:<90d", QueryField::Added, NumOp::Lt, 90),
        ("added:>7", QueryField::Added, NumOp::Gt, 7),
        ("lastplayed:<30d", QueryField::LastPlayed, NumOp::Lt, 30),
        (r#"rating:">= 4""#, QueryField::Rating, NumOp::Ge, 4),
    ];
    for (query, field, op, value) in cases {
        let terms = parse_query(query);
        assert_eq!(terms.len(), 1, "{query} is one term");
        assert_eq!(terms[0].field, Some(field), "{query} pins its field");
        assert_eq!(
            terms[0].num,
            Some(NumTerm { op, value }),
            "{query} carries its comparison"
        );
    }
}

#[test]
fn operators_stay_literal_off_the_numeric_fields() {
    let terms = parse_query("year:>1990");
    assert_eq!(terms[0].field, Some(QueryField::Year));
    assert_eq!(terms[0].needle, ">1990");
    assert_eq!(terms[0].num, None);

    let terms = parse_query("rating:great");
    assert_eq!(
        (terms[0].field, terms[0].needle.as_str()),
        (None, "rating:great"),
        "an unparseable number reads as free text, colon and all"
    );
}

#[test]
fn numeric_pins_compare_the_projection_columns() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    let mut rated = track("/m/1.mp3", "Loved", "A", 2001);
    rated.rating = 100;
    let mut liked = track("/m/2.mp3", "Liked", "B", 2002);
    liked.rating = 80;
    let plain = track("/m/3.mp3", "Plain", "C", 2003);
    store::insert_batch(&mut conn, &[rated, liked, plain]).unwrap();

    let now = 1_700_000_000;
    let day = 86_400;
    conn.execute(
        "UPDATE tracks SET added = ?1 WHERE id = 1",
        [now - day * 10],
    )
    .unwrap();
    conn.execute(
        "UPDATE tracks SET added = ?1 WHERE id IN (2, 3)",
        [now - day * 400],
    )
    .unwrap();
    listens::append(
        &conn,
        &listens::Listen {
            track_id: 2,
            played_at: now,
            title: "Liked".into(),
            artist: "B".into(),
            album: String::new(),
            genre: String::new(),
            path: "/m/2.mp3".into(),
        },
    )
    .unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();

    let titles = |query: &str| -> Vec<String> {
        p.search_at(query, now)
            .iter()
            .map(|&i| p.title.get(i as usize).to_string())
            .collect()
    };
    assert_eq!(titles("rating:>=4"), ["Loved", "Liked"]);
    assert_eq!(titles("rating:5"), ["Loved"]);
    assert_eq!(titles("rating:0"), ["Plain"], "unrated is zero stars");
    assert_eq!(titles("plays:0"), ["Loved", "Plain"]);
    assert_eq!(titles("plays:>0"), ["Liked"]);
    assert_eq!(titles("added:<90d"), ["Loved"]);
    assert_eq!(titles("added:>=90d"), ["Liked", "Plain"]);
    assert_eq!(titles("rating:>=4 plays:0"), ["Loved"]);
    assert_eq!(titles("-rating:>=4"), ["Plain"]);
    assert_eq!(titles("-plays:0"), ["Liked"]);
    assert_eq!(titles("-added:<90d"), ["Liked", "Plain"]);
    assert_eq!(titles("-rating:0"), ["Loved", "Liked"]);
    assert_eq!(titles("lastplayed:<7d"), ["Liked"]);
    assert_eq!(
        titles("lastplayed:>=0"),
        ["Liked"],
        "a track never played has no day to compare"
    );
    assert_eq!(titles("-lastplayed:<7d"), ["Loved", "Plain"]);
    assert_eq!(titles("-lastplayed"), ["Loved", "Plain"]);

    for query in [
        "-lastplayed:<200d",
        "lastplayed:<200d",
        "lastplayed:>7d",
        "-added:<90d rating:>=4",
        "-lastplayed rating:=5",
        "-plays:0",
        r#"folder:"/m" -title:plain"#,
    ] {
        let printed = print_rules(&rules_of(query).unwrap());
        assert_eq!(titles(query), titles(&printed), "{query} as {printed}");
    }
    assert_eq!(titles("-lastplayed:<200d"), ["Loved", "Plain"]);
    assert!(titles("lastplayed:>=200d").is_empty());
}

#[test]
fn the_control_docs_list_every_field_a_search_takes() {
    let docs = [
        ("README_IPC.md", include_str!("../../../../README_IPC.md")),
        ("rox-mcp", include_str!("../../../rox-mcp/src/main.rs")),
    ];
    let starts = ["fields that take a pin are", "Fields: "];

    for ((name, text), start) in docs.into_iter().zip(starts) {
        let at = text.find(start).expect("the list of fields") + start.len();
        let list = text[at..].split('.').next().unwrap_or_default();
        let listed: Vec<&str> = list
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty() && *word != "and")
            .collect();
        let known: Vec<&str> = QUERY_FIELDS
            .iter()
            .filter(|(_, field)| *field != QueryField::Lyrics)
            .map(|(field, _)| *field)
            .collect();

        assert_eq!(listed, known, "{name}");
        // Takes no pin, so it has a sentence of its own.
        assert!(text.contains("has:lyrics"), "{name}");
    }
}

/// `folder` is joined with a slash, which is what splits a path on the system the tests run on.
fn in_folders(folders: &[(&str, &str)]) -> Projection {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    let rows: Vec<TrackRow> = folders
        .iter()
        .enumerate()
        .map(|(i, (title, folder))| track_no(&format!("{folder}/{i}.mp3"), title, "", i as u16))
        .collect();
    store::insert_batch(&mut conn, &rows).unwrap();

    Projection::load_serial(&conn, false).unwrap()
}

#[test]
fn a_whole_folder_takes_what_is_inside_it_and_no_sibling() {
    let slashed = in_folders(&[
        ("Direct", "/Music/Jazz"),
        ("Nested", "/Music/Jazz/Miles Davis/Kind of Blue"),
        ("Fusion", "/Music/Jazz Fusion"),
        ("Joined", "/Music/JazzHop/Tapes"),
        ("Copy", "/Backup/Music/Jazz"),
        ("Loose", "/Music"),
    ]);
    let found = |query: &str| {
        let mut titles = titles_for(&slashed, query);
        titles.sort();
        titles
    };

    for query in [
        "folder:=/Music/Jazz",
        "folder:=/Music/Jazz/",
        r#"folder:="/Music/Jazz""#,
        "FOLDER:=/music/jazz",
    ] {
        assert_eq!(found(query), ["Direct", "Nested"], "{query}");
    }
    assert_eq!(found(r#"folder:="/Music/Jazz Fusion""#), ["Fusion"]);
    assert_eq!(
        found("-folder:=/Music/Jazz"),
        ["Copy", "Fusion", "Joined", "Loose"]
    );
    assert_eq!(
        found(r#"folder:=/Music -folder:=/Music/Jazz -folder:="/Music/Jazz Fusion""#),
        ["Joined", "Loose"]
    );
    assert_eq!(found("folder:=/").len(), 6);
    assert!(found("folder:=/Music/Ja").is_empty());

    let drives = in_folders(&[
        ("Direct", r"D:\Music\Jazz"),
        ("Nested", r"D:\Music\Jazz\Miles Davis"),
        ("Fusion", r"D:\Music\Jazz Fusion"),
        ("Other", r"E:\Music\Jazz"),
        ("Share", r"\\nas\music\Jazz"),
    ]);
    let found = |query: &str| {
        let mut titles = titles_for(&drives, query);
        titles.sort();
        titles
    };

    for query in [
        r"folder:=D:\Music\Jazz",
        r"folder:=D:\Music\Jazz\",
        r#"folder:="d:\music\jazz\""#,
        "folder:=D:/Music/Jazz",
    ] {
        assert_eq!(found(query), ["Direct", "Nested"], "{query}");
    }
    assert_eq!(found(r#"folder:="D:\Music\Jazz Fusion\""#), ["Fusion"]);
    assert_eq!(found(r"folder:=D:\"), ["Direct", "Fusion", "Nested"]);
    assert_eq!(found("folder:=D:"), ["Direct", "Fusion", "Nested"]);
    assert_eq!(found(r"folder:=\\nas\music"), ["Share"]);
}

#[test]
fn a_folder_without_the_sign_or_the_full_path_still_matches_loosely() {
    let p = in_folders(&[
        ("Direct", "/Music/Jazz"),
        ("Fusion", "/Music/Jazz Fusion"),
        ("Signed", "/Music/mood=calm"),
    ]);

    assert_eq!(titles_for(&p, "folder:/Music/Jazz"), ["Direct", "Fusion"]);
    assert_eq!(titles_for(&p, "folder:Jazz"), ["Direct", "Fusion"]);
    assert_eq!(titles_for(&p, "folder:=calm"), ["Signed"]);
    assert_eq!(titles_for(&p, r#"folder:"=calm""#), ["Signed"]);
    assert!(titles_for(&p, r#"folder:"=/Music/Jazz""#).is_empty());
}

#[test]
fn a_track_outside_the_library_is_in_a_whole_folder_too() {
    let fields = |path: &'static str| TrackFields {
        db_id: None,
        title: "",
        artist: "",
        album_artist: "",
        album: "",
        genre: "",
        year: 0,
        codec: "",
        path,
        source: crate::cue::LOCAL,
    };
    let terms = parse_query("folder:=/Music/Jazz");

    assert!(track_matches(&terms, &fields("/Music/Jazz/a.mp3")));
    assert!(track_matches(&terms, &fields("/Music/Jazz/Miles/a.mp3")));
    assert!(!track_matches(&terms, &fields("/Music/Jazz Fusion/a.mp3")));
    assert!(track_matches(
        &parse_query("-folder:=/Music/Jazz"),
        &fields("/Music/Jazz Fusion/a.mp3")
    ));
    assert!(!track_matches(&parse_query("folder:=/"), &fields("stream")));
}

#[test]
fn query_parses_hyphen_terms() {
    let terms = parse_query("-year");
    assert_eq!(terms.len(), 1);
    assert_eq!(terms[0].field, Some(QueryField::Year));
    assert_eq!(terms[0].mode, TermMode::Absent);
    assert!(terms[0].needle.is_empty(), "an absence carries no needle");

    let terms = parse_query("-genre:rock");
    assert_eq!(
        (terms[0].field, terms[0].needle.as_str(), terms[0].mode),
        (Some(QueryField::Genre), "rock", TermMode::Exclude)
    );
    let terms = parse_query(r#"-artist:"Daft Punk""#);
    assert_eq!(
        (terms[0].field, terms[0].needle.as_str(), terms[0].mode),
        (Some(QueryField::Artist), "daft punk", TermMode::Exclude)
    );
    let terms = parse_query("-rating:>=4");
    assert_eq!(terms[0].field, Some(QueryField::Rating));
    assert_eq!(
        terms[0].num,
        Some(NumTerm {
            op: NumOp::Ge,
            value: 4
        })
    );
    assert_eq!(terms[0].mode, TermMode::Exclude);

    for query in ["-foo", "-folder", "-codec", "-added", "-", "-stronger"] {
        let terms = parse_query(query);
        assert_eq!(terms.len(), 1, "{query} is one term");
        assert_eq!(
            (terms[0].field, terms[0].needle.as_str(), terms[0].mode),
            (None, query, TermMode::Match),
            "{query} stays free text"
        );
    }
    for query in ["-foo:bar", "-rating:great"] {
        let terms = parse_query(query);
        assert_eq!(
            (terms[0].field, terms[0].needle.as_str(), terms[0].mode),
            (None, query, TermMode::Match),
            "{query} stays free text"
        );
    }
}

fn hyphen_rows() -> Projection {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    let mut tagged = track("/m/1.mp3", "Tagged", "A", 2001);
    tagged.album_artist = "A".into();
    tagged.album = "Discovery".into();
    tagged.genre = "Electronic".into();
    tagged.rating = 100;
    let bare = track("/m/2.mp3", "Bare", "", 0);
    let mut untitled = track("/m/3.mp3", "", "C", 1999);
    untitled.album_artist = "C".into();
    untitled.album = "Later".into();
    untitled.genre = "Rock".into();
    untitled.rating = 60;
    store::insert_batch(&mut conn, &[tagged, bare, untitled]).unwrap();
    listens::append(
        &conn,
        &listens::Listen {
            track_id: 1,
            played_at: 1_700_000_000,
            title: "Tagged".into(),
            artist: "A".into(),
            album: "Discovery".into(),
            genre: "Electronic".into(),
            path: "/m/1.mp3".into(),
        },
    )
    .unwrap();
    Projection::load_serial(&conn, false).unwrap()
}

#[test]
fn only_a_shared_untagged_bucket_keeps_the_placeholder() {
    let p = hyphen_rows();
    let row = |title: &str| {
        (0..p.len() as u32)
            .find(|&row| p.resolve(row).title == title)
            .unwrap()
    };

    let bare = p.resolve(row("Bare"));
    assert!(bare.wears_art(1), "a lone untagged track");
    assert!(!bare.wears_art(2), "the untagged bucket");
    assert!(p.resolve(row("Tagged")).wears_art(2));
}

#[test]
fn absence_terms_find_the_missing_values() {
    let p = hyphen_rows();
    for query in ["-year", "-genre", "-artist", "-albumartist", "-album"] {
        assert_eq!(titles_for(&p, query), ["Bare"], "{query}");
    }
    assert_eq!(titles_for(&p, "-rating"), ["Bare"], "unrated is absent");
    assert_eq!(titles_for(&p, "-plays"), ["Bare", ""], "never played");
    assert_eq!(titles_for(&p, "-title"), [""]);
    assert_eq!(titles_for(&p, "-year -rating"), ["Bare"]);
    for query in ["-folder", "-codec", "-added"] {
        assert!(titles_for(&p, query).is_empty(), "{query}");
    }
}

/// Dated 3 and 40 days before `NOW`, and one that isn't a file.
fn dated_rows() -> Projection {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    let mut fresh = track("/m/1.mp3", "Fresh", "A", 0);
    fresh.mtime = NOW - 3 * 86_400;
    fresh.lyrics = true;
    let mut old = track("/m/2.mp3", "Old", "A", 0);
    old.mtime = NOW - 40 * 86_400;
    store::insert_batch(&mut conn, &[fresh, old]).unwrap();

    let mut plugin = track("p", "Plugin", "A", 0);
    plugin.mtime = NOW;
    store::upsert_source_rows(&mut conn, "plugin:demo", &[plugin]).unwrap();
    Projection::load_serial(&conn, false).unwrap()
}

const NOW: i64 = 1_800_000_000;

#[test]
fn a_modified_date_compares_in_days_and_only_a_file_has_one() {
    let p = dated_rows();
    let titles = |query: &str| -> Vec<String> {
        p.search_at(query, NOW)
            .into_iter()
            .map(|row| p.resolve(row).title.to_string())
            .collect()
    };

    assert_eq!(titles("modified:<7d"), ["Fresh"]);
    assert_eq!(titles("modified:>7d"), ["Old"]);
    assert_eq!(titles("-modified:<7d"), ["Old", "Plugin"]);
    assert_eq!(titles("-modified"), ["Plugin"]);
    assert_eq!(titles("has:modified"), ["Fresh", "Old"]);
}

/// Files taken in 3 and 40 days before `NOW` and on no known day, all changed since.
fn taken_in() -> Projection {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    for (title, days) in [("Fresh", 3), ("Old", 40), ("Undated", 0)] {
        let mut file = track(&format!("/m/{title}.mp3"), title, "A", 0);
        file.mtime = NOW - 86_400;
        store::insert_batch(&mut conn, &[file]).unwrap();

        let at = if days == 0 { 0 } else { NOW - days * 86_400 };
        conn.execute(
            "UPDATE tracks SET intake = ?1 WHERE title = ?2",
            rusqlite::params![at, title],
        )
        .unwrap();
    }
    Projection::load_serial(&conn, false).unwrap()
}

#[test]
fn intake_is_searched_in_days_and_sorts_apart_from_the_modified_date() {
    let p = taken_in();
    let titles = |rows: Vec<u32>| -> Vec<String> {
        rows.into_iter()
            .map(|row| p.resolve(row).title.to_string())
            .collect()
    };
    let found = |query: &str| titles(p.search_at(query, NOW));

    assert_eq!(found("intake:<30d"), ["Fresh"]);
    assert_eq!(found("intake:>30d"), ["Old"]);
    assert_eq!(found("-intake:<30d"), ["Old", "Undated"]);
    assert_eq!(found("-intake"), ["Undated"]);
    assert_eq!(found("has:intake"), ["Fresh", "Old"]);
    assert_eq!(found("modified:<7d").len(), 3);

    let sorted = |descending| {
        let rows: Vec<u32> = (0..p.len() as u32).collect();
        titles(p.sort_view(&rows, SortKey::Intake, descending))
    };
    assert_eq!(sorted(false), ["Old", "Fresh", "Undated"]);
    assert_eq!(sorted(true), ["Fresh", "Old", "Undated"]);
}

#[test]
fn a_presence_term_is_the_opposite_of_an_absence() {
    let p = dated_rows();
    assert_eq!(titles_for(&p, "has:lyrics"), ["Fresh"]);
    assert_eq!(titles_for(&p, "HAS:Lyrics"), ["Fresh"]);
    assert_eq!(titles_for(&p, "-lyrics"), ["Old", "Plugin"]);
    assert_eq!(titles_for(&p, "-has:lyrics"), ["Old", "Plugin"]);

    let p = hyphen_rows();
    for field in ["year", "genre", "artist", "album", "title", "rating"] {
        let mut both = titles_for(&p, &format!("has:{field}"));
        let without = titles_for(&p, &format!("-{field}"));
        assert!(both.iter().all(|title| !without.contains(title)), "{field}");
        both.extend(without);
        assert_eq!(both.len(), 3, "{field}");
    }

    for text in ["has:folder", "has:nothing", "lyrics:love", "lyrics:"] {
        let terms = parse_query(text);
        assert_eq!((terms.len(), terms[0].field), (1, None), "{text} is text");
    }
}

#[test]
fn tracks_with_no_file_sort_last_by_date_both_ways() {
    let p = dated_rows();
    let titles = |key, descending| -> Vec<String> {
        let rows: Vec<u32> = (0..p.len() as u32).collect();
        p.sort_view(&rows, key, descending)
            .into_iter()
            .map(|row| p.resolve(row).title.to_string())
            .collect()
    };

    assert_eq!(titles(SortKey::Modified, false), ["Old", "Fresh", "Plugin"]);
    assert_eq!(titles(SortKey::Modified, true), ["Fresh", "Old", "Plugin"]);
    assert_eq!(titles(SortKey::Lyrics, false), ["Old", "Fresh", "Plugin"]);
    assert_eq!(titles(SortKey::Lyrics, true), ["Fresh", "Old", "Plugin"]);
}

#[test]
fn exclusion_terms_invert_their_field() {
    let mut p = hyphen_rows();
    assert_eq!(titles_for(&p, "genre:rock"), [""]);
    assert_eq!(titles_for(&p, "-genre:rock"), ["Tagged", "Bare"]);
    assert_eq!(titles_for(&p, "-artist:a"), ["Bare", ""]);
    assert_eq!(titles_for(&p, "-title:tagged"), ["Bare", ""]);
    assert_eq!(titles_for(&p, "-year:19"), ["Tagged", "Bare"]);
    assert_eq!(titles_for(&p, "-rating:>=4"), ["Bare", ""]);
    assert_eq!(titles_for(&p, "-genre:rock -rating:>=4"), ["Bare"]);

    let index: HashMap<i64, u32> = p
        .db_id
        .iter()
        .enumerate()
        .map(|(row, id)| (*id, row as u32))
        .collect();
    let gone = p.db_id[1];
    p.remove_ids(&[gone], &index);
    assert_eq!(titles_for(&p, "-genre:rock"), ["Tagged"]);
    assert!(titles_for(&p, "-year").is_empty());
}

#[test]
fn hyphen_terms_agree_between_the_matchers() {
    let p = hyphen_rows();
    let rows = [
        ("Tagged", "A", "A", "Discovery", "Electronic", 2001u16),
        ("Bare", "", "", "", "", 0),
        ("", "C", "C", "Later", "Rock", 1999),
    ];
    let queries = [
        "-genre:rock",
        "-artist:a",
        "-title:tagged",
        "-year:19",
        "-genre",
        "-year",
        "-title",
        "-album",
        "-albumartist",
        "-genre:rock -year:19",
    ];
    for query in queries {
        let terms = parse_query(query);
        let matched: Vec<String> = rows
            .iter()
            .filter(|r| {
                track_matches(
                    &terms,
                    &TrackFields {
                        db_id: None,
                        title: r.0,
                        artist: r.1,
                        album_artist: r.2,
                        album: r.3,
                        genre: r.4,
                        year: r.5,
                        codec: "mp3",
                        path: "/m/x.mp3",
                        source: "local",
                    },
                )
            })
            .map(|r| r.0.to_string())
            .collect();
        assert_eq!(titles_for(&p, query), matched, "{query}");
    }

    let queue_row = TrackFields {
        db_id: None,
        title: "Bare",
        artist: "",
        album_artist: "",
        album: "",
        genre: "",
        year: 0,
        codec: "mp3",
        path: "/m/x.mp3",
        source: "local",
    };
    assert!(!track_matches(&parse_query("-rating:>=4"), &queue_row));
    assert!(!track_matches(&parse_query("-rating"), &queue_row));
    assert!(!track_matches(&parse_query("-plays"), &queue_row));
}

#[test]
fn search_pins_terms_to_fields() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            track("/m/1.mp3", "Stronger", "Kanye West", 2007),
            track("/m/2.mp3", "Stronger", "Daft Punk", 2001),
            track("/m/3.mp3", "Daft Punk Tribute", "Nobody", 2010),
        ],
    )
    .unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();

    assert_eq!(titles_for(&p, "daft").len(), 2);
    let hits = p.search(r#"stronger artist:"daft punk""#);
    assert_eq!(hits.len(), 1);
    assert_eq!(p.resolve(hits[0]).artist, "Daft Punk");
    assert_eq!(titles_for(&p, "year:200").len(), 2);
    assert_eq!(titles_for(&p, "stronger year:2007").len(), 1);
}

#[test]
fn a_filterable_row_runs_both_matchers() {
    struct Queued {
        id: Option<i64>,
        title: String,
        artist: String,
    }

    impl Filterable for Queued {
        fn fields(&self) -> TrackFields<'_> {
            TrackFields {
                db_id: self.id,
                title: &self.title,
                artist: &self.artist,
                album_artist: &self.artist,
                album: "",
                genre: "",
                year: 0,
                codec: "flac",
                path: "/m/x.flac",
                source: "local",
            }
        }
    }

    let known = Queued {
        id: Some(7),
        title: "Stronger".into(),
        artist: "Daft Punk".into(),
    };
    let dropped = Queued {
        id: None,
        title: "Stronger".into(),
        artist: "Daft Punk".into(),
    };
    let none = FilterSet::default();
    let terms = parse_query("stronger");
    assert!(known.passes(&terms, &none, false));
    assert!(dropped.passes(&terms, &none, false));
    assert!(!known.passes(&parse_query("harder"), &none, false));

    let pinned = FilterSet::with_ids(vec![7]);
    assert!(known.passes(&terms, &pinned, false));
    assert!(!dropped.passes(&terms, &pinned, false));
}

#[test]
fn track_matcher_mirrors_search() {
    let fields = TrackFields {
        db_id: Some(1),
        title: "Stronger",
        artist: "Daft Punk",
        album_artist: "Daft Punk",
        album: "Discovery",
        genre: "Electronic",
        year: 2001,
        codec: "flac",
        path: "/music/Discovery/1.mp3",
        source: "local",
    };
    assert!(track_matches(&parse_query("stronger"), &fields));
    assert!(track_matches(&parse_query("DAFT"), &fields));
    assert!(track_matches(&parse_query("electronic"), &fields));
    assert!(!track_matches(&parse_query("kanye"), &fields));
    assert!(track_matches(&parse_query("stronger daft"), &fields));
    assert!(!track_matches(&parse_query("stronger kanye"), &fields));
    assert!(track_matches(
        &parse_query(r#"artist:"daft punk""#),
        &fields
    ));
    assert!(!track_matches(&parse_query("title:discovery"), &fields));
    assert!(track_matches(&parse_query("year:200"), &fields));
    assert!(track_matches(&parse_query("folder:discovery"), &fields));
    assert!(!track_matches(&parse_query("folder:other"), &fields));
    assert!(track_matches(&parse_query("codec:FLAC"), &fields));
    assert!(!track_matches(&parse_query("codec:mp3"), &fields));
    assert!(!track_matches(&parse_query("flac"), &fields));

    let mut filter = FilterSet::default();
    filter.toggle(FilterField::Artist, "Daft Punk");
    assert!(filter.matches(&fields, false));
    let mut narrower = filter.clone();
    narrower.toggle(FilterField::Artist, "Air");
    assert!(narrower.matches(&fields, false));
    let mut year = FilterSet::default();
    year.toggle(FilterField::Year, "2001");
    assert!(year.matches(&fields, false));
    year.clear(FilterField::Year);
    year.toggle(FilterField::Year, "1999");
    assert!(!year.matches(&fields, false));
}

#[test]
fn search_pins_folder() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            track("/music/Wrong Album/1.mp3", "One", "A", 2000),
            track("/music/Wrong Album/2.mp3", "Two", "A", 2000),
            track("/music/Other/3.mp3", "Three", "B", 2001),
        ],
    )
    .unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();

    assert_eq!(titles_for(&p, r#"folder:"wrong album""#).len(), 2);
    assert_eq!(titles_for(&p, "folder:music").len(), 3);
    assert_eq!(titles_for(&p, r#"one folder:"wrong album""#).len(), 1);
    assert!(titles_for(&p, "other").is_empty());
}

#[test]
fn stream_format_columns_load_and_sort() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("rox-projection-stream-format");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("library.db");
    let mut conn = store::open(&db).unwrap();
    store::init_schema(&conn).unwrap();
    let encoded = |path, title, hz, bits| {
        let mut row = track(path, title, "A", 2000);
        row.sample_rate_hz = hz;
        row.bit_depth = bits;
        row
    };
    store::insert_batch(
        &mut conn,
        &[
            encoded("/m/1.flac", "Hi Res", 96000, 24),
            encoded("/m/2.mp3", "Lossy", 44100, 0),
            encoded("/m/3.flac", "CD", 44100, 16),
        ],
    )
    .unwrap();

    let p = Projection::load_serial(&conn, false).unwrap();
    let by_title = |title: &str| {
        let row = (0..p.len()).find(|&i| p.title.get(i) == title).unwrap();
        let v = p.resolve(row as u32);
        (v.sample_rate_hz, v.bit_depth)
    };
    assert_eq!(by_title("Hi Res"), (96000, 24));
    assert_eq!(by_title("Lossy"), (44100, 0));
    assert_eq!(by_title("CD"), (44100, 16));

    let view: Vec<u32> = (0..p.len() as u32).collect();
    let titles = |order: Vec<u32>| -> Vec<String> {
        order
            .iter()
            .map(|&i| p.title.get(i as usize).to_string())
            .collect()
    };
    assert_eq!(
        titles(p.sort_view(&view, SortKey::BitDepth, false)),
        ["CD", "Hi Res", "Lossy"]
    );
    assert_eq!(
        titles(p.sort_view(&view, SortKey::SampleRate, true))[0],
        "Hi Res"
    );

    let parallel = Projection::load_parallel(&db, 3, false).unwrap();
    assert_eq!(parallel.sample_rate_hz, p.sample_rate_hz);
    assert_eq!(parallel.bit_depth, p.bit_depth);
}

fn sorted_library(
    tmp: &tempfile::TempDir,
    name: &str,
    rows: &[TrackRow],
) -> (std::path::PathBuf, rusqlite::Connection) {
    let dir = tmp.path().join(format!("rox-projection-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("library.db");
    let mut conn = store::open(&db).unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(&mut conn, rows).unwrap();
    (db, conn)
}

#[test]
fn a_source_is_searched_filtered_and_sorted_by_name() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = sorted_library(
        &tmp,
        "by-source",
        &[track("/m/one.flac", "So What", "Miles Davis", 1959)],
    );
    let mut remote = track("sg-4", "Blue in Green", "Miles Davis", 1959);
    remote.remote_url = "https://home/stream/4".into();
    store::upsert_source_rows(&mut conn, "subsonic:aaa", &[remote]).unwrap();

    crate::cue::set_source_labels(HashMap::from([
        ("local".to_string(), "Local".to_string()),
        ("subsonic:aaa".to_string(), "Home".to_string()),
    ]));
    let p = Projection::load_serial(&conn, false).unwrap();

    let titles = |rows: Vec<u32>| -> Vec<String> {
        rows.into_iter()
            .map(|row| p.resolve(row).title.to_string())
            .collect()
    };

    assert_eq!(titles(p.search("source:home")), ["Blue in Green"]);
    assert_eq!(titles(p.search("source:subsonic")), ["Blue in Green"]);
    assert_eq!(titles(p.search("source:local")), ["So What"]);
    assert!(p.search("home").is_empty(), "a pin, never a free term");

    let mut filter = FilterSet::default();
    filter.toggle(FilterField::Source, "subsonic:aaa");
    let mask = p.filter_mask(&filter).expect("a live filter");
    let picked: Vec<u32> = (0..p.len() as u32).filter(|&r| mask[r as usize]).collect();
    assert_eq!(titles(picked), ["Blue in Green"]);

    let all: Vec<u32> = (0..p.len() as u32).collect();
    assert_eq!(
        titles(p.sort_view(&all, SortKey::Source, false)),
        ["Blue in Green", "So What"]
    );

    let fields = TrackFields {
        db_id: None,
        title: "Blue in Green",
        artist: "Miles Davis",
        album_artist: "",
        album: "",
        genre: "",
        year: 1959,
        codec: "",
        path: "sg-4",
        source: "subsonic:aaa",
    };
    assert!(track_matches(&parse_query("source:home"), &fields));
    assert!(!track_matches(&parse_query("source:local"), &fields));
}

#[test]
fn a_held_out_row_leaves_browse_and_search_but_still_resolves() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = sorted_library(
        &tmp,
        "held-out",
        &[track("/m/one.flac", "So What", "Miles Davis", 1959)],
    );
    let picked = track("yt-1", "So What", "Miles Davis", 1959);
    let saved = track("yt-2", "So What", "Miles Davis", 1959);
    store::upsert_source_rows(&mut conn, "plugin:yt", &[picked, saved]).unwrap();

    let mut p = Projection::load_serial(&conn, false).unwrap();
    p.hide_sources(|_| false);
    let row_of = |p: &Projection, path: &str| {
        let id: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = ?1", [path], |r| {
                r.get(0)
            })
            .unwrap();
        p.db_id.iter().position(|&db| db == id).expect("loaded") as u32
    };
    let (held, kept) = (row_of(&p, "yt-1"), row_of(&p, "yt-2"));
    p.hide_rows([held]);
    p.mark_saved([kept]);

    assert!(!p.is_browsable(held));
    assert!(p.is_browsable(kept));
    assert_eq!(p.resolve(held).title, "So What");
    assert!(p.is_saved(kept) && !p.is_saved(held));

    let order = p.sort_canonical();
    assert!(!order.contains(&held) && order.contains(&kept));
    assert!(!p.search("so what").contains(&held));
    assert!(!p.search_all("so what").contains(&held));
    assert!(p.search_all("so what").contains(&kept));
}

#[test]
fn a_hidden_source_leaves_browse_and_search() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = sorted_library(
        &tmp,
        "hidden-source",
        &[track("/m/one.flac", "So What", "Miles Davis", 1959)],
    );

    let mut off = track("sg-9", "So What", "Miles Davis", 1959);
    off.remote_url = "https://off/stream/9".into();
    store::upsert_source_rows(&mut conn, "subsonic:off", &[off]).unwrap();

    let mut on = track("sg-4", "So What", "Miles Davis", 1959);
    on.remote_url = "https://on/stream/4".into();
    store::upsert_source_rows(&mut conn, "subsonic:on", &[on]).unwrap();

    let mut p = Projection::load_serial(&conn, false).unwrap();
    p.hide_sources(|source| source == "subsonic:off");

    let source_of =
        |p: &Projection, row: u32| p.sources.strings[p.source[row as usize] as usize].clone();
    let hidden = (0..p.len() as u32)
        .find(|&row| source_of(&p, row) == "subsonic:off")
        .expect("the hidden row is still loaded");

    assert!(!p.is_browsable(hidden));
    assert_eq!(p.resolve(hidden).title, "So What");

    let sources = |rows: Vec<u32>| -> Vec<String> {
        let mut out: Vec<String> = rows.into_iter().map(|row| source_of(&p, row)).collect();
        out.sort();
        out
    };
    let expected = ["local", "subsonic:on"];

    assert_eq!(sources(p.sort_canonical()), expected);
    assert_eq!(sources(p.search("so what")), expected);
    assert_eq!(sources(p.search_all("so what")), expected);
    assert_eq!(sources(p.search_all("")), expected);
}

#[test]
fn a_song_name_finds_its_local_file() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = sorted_library(
        &tmp,
        "find-local",
        &[
            track("/m/one.flac", "So What", "Miles Davis", 1959),
            track("/m/two.flac", "So What If", "Miles Davis", 1960),
        ],
    );

    let mut remote = track("cloud-9", "So What", "Miles Davis", 1959);
    remote.remote_url = "https://host/stream/9".into();
    store::upsert_source_rows(&mut conn, "subsonic:home", &[remote]).unwrap();

    let p = Projection::load_serial(&conn, false).unwrap();
    let one = |artist: &str, title: &str| p.find_locals(&[(artist, title)])[0];

    let found = one("Miles Davis", "So What").expect("the file");
    assert_eq!(p.resolve(found).source, "local");
    assert_eq!(p.resolve(found).title, "So What");

    assert!(one("miles davis", "so what").is_some());
    assert!(one("Miles Davis", "So").is_none());
    assert!(one("Bill Evans", "So What").is_none());
}

#[test]
fn a_list_of_songs_answers_in_order() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = sorted_library(
        &tmp,
        "find-locals",
        &[
            track("/m/one.flac", "So What", "Miles Davis", 1959),
            track("/m/two.flac", "Blue In Green", "Miles Davis", 1959),
        ],
    );

    let p = Projection::load_serial(&conn, false).unwrap();
    let found = p.find_locals(&[
        ("Miles Davis", "Blue In Green"),
        ("Bill Evans", "Peace Piece"),
        ("", "So What"),
        ("miles davis", "SO WHAT"),
    ]);

    let titles: Vec<Option<&str>> = found
        .iter()
        .map(|row| row.map(|row| p.resolve(row).title))
        .collect();
    assert_eq!(
        titles,
        vec![Some("Blue In Green"), None, None, Some("So What")]
    );
}

#[test]
fn a_row_resolves_its_own_source() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = sorted_library(
        &tmp,
        "mixed-sources",
        &[track("/m/local.flac", "At Home", "Aviary", 1991)],
    );

    let mut remote = track("cloud-7", "On A Server", "Aviary", 1991);
    remote.remote_url = "https://host/stream/7".into();
    store::upsert_source_rows(&mut conn, "subsonic:home", &[remote]).unwrap();

    let p = Projection::load_serial(&conn, false).unwrap();
    let by_title = |title: &str| {
        (0..p.len() as u32)
            .find(|&row| p.resolve(row).title == title)
            .map(|row| p.resolve(row).source.to_string())
            .unwrap()
    };

    assert_eq!(by_title("At Home"), "local");
    assert_eq!(by_title("On A Server"), "subsonic:home");
}

#[test]
fn a_remote_row_has_no_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = sorted_library(
        &tmp,
        "remote-folders",
        &[track("/m/local.flac", "At Home", "Aviary", 1991)],
    );

    let mut station = track("http://play.example/stream", "Noise FM", "", 0);
    station.remote_url = "http://play.example/stream".into();
    station.remote_live = true;
    store::upsert_source_rows(&mut conn, "radio", &[station]).unwrap();

    let p = Projection::load_serial(&conn, false).unwrap();
    let folder_of = |title: &str| {
        (0..p.len() as u32)
            .find(|&row| p.resolve(row).title == title)
            .map(|row| p.resolve(row).folder.to_string())
            .unwrap()
    };

    assert_eq!(folder_of("At Home"), "/m");
    assert_eq!(folder_of("Noise FM"), "");
}

#[test]
fn search_matches_a_sort_name() {
    let mut row = track("/m/1.mp3", "Lemon", "米津玄師", 2018);
    row.album_artist = "米津玄師".into();
    row.album = "BOOTLEG".into();
    row.title_sort = "Lemon".into();
    row.artist_sort = "Yonezu, Kenshi".into();
    row.album_artist_sort = "Yonezu, Kenshi".into();
    row.album_sort = "Bootleg".into();
    let mut other = track("/m/2.mp3", "Other", "Someone", 2018);
    other.album_artist = "Someone".into();
    other.album = "Elsewhere".into();
    let tmp = tempfile::tempdir().unwrap();
    let (db, conn) = sorted_library(&tmp, "sort-search", &[row, other]);

    for p in [
        Projection::load_serial(&conn, false).unwrap(),
        Projection::load_parallel(&db, 2, false).unwrap(),
    ] {
        assert_eq!(titles_for(&p, "yonezu"), ["Lemon"]);
        assert_eq!(titles_for(&p, "artist:yonezu"), ["Lemon"]);
        assert_eq!(titles_for(&p, "albumartist:yonezu"), ["Lemon"]);
        assert_eq!(titles_for(&p, "米津"), ["Lemon"]);
        assert!(titles_for(&p, "artist:elsewhere").is_empty());

        let artists = p.search_artists("yonezu");
        assert_eq!(artists.len(), 1);
        assert_eq!(
            p.album_artists.strings[artists[0].album_artist as usize],
            "米津玄師"
        );
        let albums = p.search_albums("yonezu");
        assert_eq!(albums.len(), 1);
        assert_eq!(p.albums.strings[albums[0].album as usize], "BOOTLEG");

        let view = p.resolve(p.search("yonezu")[0]);
        assert_eq!(view.artist_sort, "Yonezu, Kenshi");
        assert_eq!(view.title_sort, "Lemon");
        assert_eq!(view.album_sort, "Bootleg");
    }
}

#[test]
fn ordering_keys_off_the_sort_name() {
    let named = |path: &str, title: &str, artist: &str, artist_sort: &str| {
        let mut row = track(path, title, artist, 2018);
        row.artist_sort = artist_sort.into();
        row
    };
    let mut titled = named("/m/4.mp3", "ゆめうつつ", "Zzz", "");
    titled.title_sort = "Yumeutsutsu".into();
    let tmp = tempfile::tempdir().unwrap();
    let (_, conn) = sorted_library(
        &tmp,
        "sort-order",
        &[
            named("/m/1.mp3", "One", "Zebra", ""),
            named("/m/2.mp3", "Two", "米津玄師", "Yonezu, Kenshi"),
            named("/m/3.mp3", "Three", "Alpha", ""),
            named("/m/5.mp3", "Zoo", "Beta", ""),
            titled,
        ],
    );
    let p = Projection::load_serial(&conn, false).unwrap();
    let view: Vec<u32> = (0..p.len() as u32).collect();
    let titles = |order: Vec<u32>| -> Vec<String> {
        order
            .iter()
            .map(|&i| p.title.get(i as usize).to_string())
            .collect()
    };
    assert_eq!(
        titles(p.sort_view(&view, SortKey::Artist, false)),
        ["Three", "Zoo", "Two", "One", "ゆめうつつ"]
    );
    assert_eq!(
        titles(p.sort_title()),
        ["One", "Three", "Two", "ゆめうつつ", "Zoo"]
    );
}

#[test]
fn a_sort_column_orders_on_its_own_value_and_parks_the_empties() {
    let named = |path: &str, title: &str, artist: &str, artist_sort: &str, track: u16| {
        let mut row = track_no(path, title, artist, track);
        row.artist_sort = artist_sort.into();
        row
    };
    let tmp = tempfile::tempdir().unwrap();
    let (_, conn) = sorted_library(
        &tmp,
        "sort-column-order",
        &[
            named("/m/1.mp3", "One", "Zebra", "", 1),
            named("/m/2.mp3", "Two", "米津玄師", "Yonezu, Kenshi", 3),
            named("/m/3.mp3", "Three", "Alpha", "", 2),
            named("/m/4.mp3", "Four", "宇多田ヒカル", "Utada, Hikaru", 4),
        ],
    );
    let p = Projection::load_serial(&conn, false).unwrap();
    let view: Vec<u32> = (0..p.len() as u32).collect();
    let titles = |order: Vec<u32>| -> Vec<String> {
        order
            .iter()
            .map(|&i| p.title.get(i as usize).to_string())
            .collect()
    };
    assert_eq!(
        titles(p.sort_view(&view, SortKey::ArtistSort, false)),
        ["Four", "Two", "One", "Three"]
    );
    assert_eq!(
        titles(p.sort_view(&view, SortKey::ArtistSort, true)),
        ["Two", "Four", "One", "Three"]
    );
    assert_eq!(
        titles(p.sort_view(&view, SortKey::Artist, false)),
        ["Three", "Four", "Two", "One"]
    );
}

#[test]
fn the_title_sort_column_reads_the_sort_title_alone() {
    let titled = |path: &str, title: &str, title_sort: &str, track: u16| {
        let mut row = track_no(path, title, "Artist", track);
        row.title_sort = title_sort.into();
        row
    };
    let tmp = tempfile::tempdir().unwrap();
    let (_, conn) = sorted_library(
        &tmp,
        "title-sort-column-order",
        &[
            titled("/m/1.mp3", "Ichi", "Bravo", 1),
            titled("/m/2.mp3", "Ni", "Alpha", 2),
            titled("/m/3.mp3", "San", "", 3),
            titled("/m/4.mp3", "Shi", "", 4),
        ],
    );
    let p = Projection::load_serial(&conn, false).unwrap();
    let view: Vec<u32> = (0..p.len() as u32).collect();
    let titles = |order: Vec<u32>| -> Vec<String> {
        order
            .iter()
            .map(|&i| p.title.get(i as usize).to_string())
            .collect()
    };
    assert_eq!(
        titles(p.sort_view(&view, SortKey::TitleSort, false)),
        ["Ni", "Ichi", "San", "Shi"]
    );
    assert_eq!(
        titles(p.sort_view(&view, SortKey::TitleSort, true)),
        ["Ichi", "Ni", "San", "Shi"]
    );

    let tmp = tempfile::tempdir().unwrap();
    let (_, conn) = sorted_library(
        &tmp,
        "title-sort-column-none",
        &[
            titled("/m/1.mp3", "Ichi", "", 1),
            titled("/m/2.mp3", "Ni", "", 2),
        ],
    );
    let p = Projection::load_serial(&conn, false).unwrap();
    let view: Vec<u32> = (0..p.len() as u32).collect();
    let canonical = p.sort_canonical();
    assert_eq!(p.sort_view(&view, SortKey::TitleSort, false), canonical);
    assert_eq!(p.sort_view(&view, SortKey::TitleSort, true), canonical);
}

#[test]
fn canonical_key_orders_rows_like_the_canonical_sort() {
    let numbered = |path: &str, album: &str, disc: u16, track_no: u16| {
        let mut row = track(path, path, "Artist", 2000);
        row.album_artist = "Artist".into();
        row.album = album.into();
        row.disc_no = disc;
        row.track_no = track_no;
        row
    };
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = sorted_library(
        &tmp,
        "canonical-key",
        &[
            numbered("/m/b2-1.flac", "B", 2, 1),
            numbered("/m/a1-2.flac", "A", 1, 2),
            numbered("/m/b1-3.flac", "B", 1, 3),
            numbered("/m/a1-1.flac", "A", 1, 1),
        ],
    );
    let p = Projection::load_serial(&conn, false).unwrap();

    let mut rows: Vec<u32> = (0..p.len() as u32).collect();
    rows.sort_by_key(|&row| p.canonical_key(row as usize));
    assert_eq!(rows, p.sort_canonical());
}

#[test]
fn search_folds_accents_off_the_names_and_the_titles() {
    let mut lead = track("/m/1.mp3", "Déjà Vu", "Beyoncé", 2006);
    lead.album_artist = "Beyoncé".into();
    lead.album = "B'Day".into();
    lead.genre = "Rhythm & Blues".into();
    let mut german = track("/m/2.mp3", "Sonne", "Rammstein", 2001);
    german.album = "Straße der Besten".into();
    let tmp = tempfile::tempdir().unwrap();
    let (db, conn) = sorted_library(&tmp, "fold-search", &[lead, german]);

    for p in [
        Projection::load_serial(&conn, false).unwrap(),
        Projection::load_parallel(&db, 2, false).unwrap(),
    ] {
        assert_eq!(titles_for(&p, "beyonce"), ["Déjà Vu"]);
        assert_eq!(titles_for(&p, "artist:beyonce"), ["Déjà Vu"]);
        assert_eq!(titles_for(&p, "albumartist:beyonce"), ["Déjà Vu"]);
        assert_eq!(titles_for(&p, "Beyoncé"), ["Déjà Vu"]);
        assert_eq!(titles_for(&p, "BEYONCE"), ["Déjà Vu"]);
        assert_eq!(titles_for(&p, "deja vu"), ["Déjà Vu"]);
        assert_eq!(titles_for(&p, "title:deja"), ["Déjà Vu"]);
        assert_eq!(titles_for(&p, "strasse"), ["Sonne"]);
        assert_eq!(titles_for(&p, "album:strasse"), ["Sonne"]);
        assert_eq!(titles_for(&p, "Straße"), ["Sonne"]);
        assert!(titles_for(&p, "artist:rammstein").len() == 1);
        assert!(titles_for(&p, "artist:beyonce").len() == 1);

        let artists = p.search_artists("beyonce");
        assert_eq!(artists.len(), 1);
        assert_eq!(
            p.album_artists.strings[artists[0].album_artist as usize],
            "Beyoncé"
        );
    }
}

#[test]
fn the_row_matcher_folds_accents_too() {
    let fields = TrackFields {
        db_id: Some(1),
        title: "Déjà Vu",
        artist: "Beyoncé",
        album_artist: "Beyoncé",
        album: "B'Day",
        genre: "Rhythm & Blues",
        year: 2006,
        codec: "flac",
        path: "/music/B'Day/1.mp3",
        source: "local",
    };
    assert!(track_matches(&parse_query("beyonce"), &fields));
    assert!(track_matches(&parse_query("artist:beyonce"), &fields));
    assert!(track_matches(&parse_query("deja"), &fields));
    assert!(track_matches(&parse_query("Beyoncé"), &fields));
    assert!(!track_matches(&parse_query("beyonc3"), &fields));
}

#[test]
fn a_filter_pick_on_an_accented_value_still_narrows() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            track("/m/1.mp3", "One", "Beyoncé", 2006),
            track("/m/2.mp3", "Two", "Beyonce", 2006),
            track("/m/3.mp3", "Three", "Moby", 1999),
        ],
    )
    .unwrap();

    for fold in [false, true] {
        let p = Projection::load_serial(&conn, fold).unwrap();
        let hits = |filter: &FilterSet| -> Vec<&str> {
            let mask = p.filter_mask(filter).unwrap();
            (0..p.len() as u32)
                .filter(|&i| mask[i as usize])
                .map(|i| p.resolve(i).title)
                .collect()
        };
        let mut f = FilterSet::default();
        f.toggle(FilterField::Artist, "Beyoncé");
        assert_eq!(hits(&f), ["One"]);
        let mut plain = FilterSet::default();
        plain.toggle(FilterField::Artist, "Beyonce");
        assert_eq!(hits(&plain), ["Two"]);
        assert_eq!(titles_for(&p, "artist:beyonce"), ["One", "Two"]);
    }
}

#[test]
fn ordering_folds_accents_into_the_latin_run() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, conn) = sorted_library(
        &tmp,
        "fold-order",
        &[
            track("/m/1.mp3", "One", "Frank", 2018),
            track("/m/2.mp3", "Two", "Émilie", 2018),
            track("/m/3.mp3", "Three", "Dana", 2018),
            track("/m/4.mp3", "Four", "Zebra", 2018),
        ],
    );
    let p = Projection::load_serial(&conn, false).unwrap();
    let view: Vec<u32> = (0..p.len() as u32).collect();
    let titles: Vec<String> = p
        .sort_view(&view, SortKey::Artist, false)
        .iter()
        .map(|&i| p.title.get(i as usize).to_string())
        .collect();
    assert_eq!(titles, ["Three", "Two", "One", "Four"]);
}

#[test]
fn a_library_without_sort_tags_carries_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (db, conn) = sorted_library(
        &tmp,
        "sort-absent",
        &[
            track("/m/1.mp3", "One", "Alpha", 2000),
            track("/m/2.mp3", "Two", "Beta", 2001),
        ],
    );
    for p in [
        Projection::load_serial(&conn, false).unwrap(),
        Projection::load_parallel(&db, 2, false).unwrap(),
    ] {
        assert!(p.title_sort.is_none());
        for table in [&p.artists, &p.album_artists, &p.albums, &p.genres] {
            assert!(table.sort.is_empty());
            assert!(table.sort_lower.is_empty());
        }
        assert_eq!(p.artists.sort_name(0), "");
        assert_eq!(p.artists.sort_key(0), "alpha");
        assert_eq!(p.title_sort(0), "");
        assert_eq!(p.title_sort_key(0), "one");
    }
}

#[test]
fn a_meta_row_fills_a_symbol_the_files_left_bare() {
    let mut looked_up = track("/m/1.mp3", "One", "崎山蒼志", 2018);
    looked_up.album_artist = "崎山蒼志".into();
    let mut bare = track("/m/2.mp3", "Two", "Zebra", 2018);
    bare.album_artist = "Zebra".into();
    let tmp = tempfile::tempdir().unwrap();
    let (db, conn) = sorted_library(&tmp, "sort-meta-fill", &[looked_up, bare]);
    crate::artist_meta::set(
        &conn,
        "崎山蒼志",
        "Sakiyama, Soushi",
        crate::artist_meta::MUSICBRAINZ,
    )
    .unwrap();

    for p in [
        Projection::load_serial(&conn, false).unwrap(),
        Projection::load_parallel(&db, 2, false).unwrap(),
    ] {
        assert_eq!(titles_for(&p, "sakiyama"), ["One"]);
        assert_eq!(titles_for(&p, "artist:sakiyama"), ["One"]);
        assert_eq!(titles_for(&p, "albumartist:sakiyama"), ["One"]);
        let view: Vec<u32> = (0..p.len() as u32).collect();
        let order: Vec<&str> = p
            .sort_view(&view, SortKey::Artist, false)
            .iter()
            .map(|&i| p.title.get(i as usize))
            .collect();
        assert_eq!(order, ["One", "Two"]);
        assert_eq!(
            p.resolve(p.search("sakiyama")[0]).artist_sort,
            "Sakiyama, Soushi"
        );
        assert_eq!(p.resolve(p.search("zebra")[0]).artist_sort, "");
        assert!(p.albums.sort.is_empty());
    }
}

#[test]
fn a_file_sort_name_beats_the_meta_table() {
    let mut tagged = track("/m/1.mp3", "One", "米津玄師", 2018);
    tagged.artist_sort = "Yonezu, Kenshi".into();
    let tmp = tempfile::tempdir().unwrap();
    let (_, conn) = sorted_library(&tmp, "sort-meta-loses", &[tagged]);
    crate::artist_meta::set(
        &conn,
        "米津玄師",
        "Wrong, Answer",
        crate::artist_meta::MUSICBRAINZ,
    )
    .unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();
    assert_eq!(p.artists.sort_name(0), "Yonezu, Kenshi");
    assert!(titles_for(&p, "wrong").is_empty());
}

#[test]
fn an_album_meta_row_fills_the_album_table() {
    let mut ja = track("/m/1.mp3", "One", "Zebra", 2017);
    ja.album = "打上花火".into();
    let mut latin = track("/m/2.mp3", "Two", "Zebra", 2017);
    latin.album = "Aardvark".into();
    let tmp = tempfile::tempdir().unwrap();
    let (db, conn) = sorted_library(&tmp, "sort-album-meta", &[ja, latin]);
    crate::album_meta::set(
        &conn,
        "打上花火",
        "uchiagehanabi",
        crate::artist_meta::ROMANIZED,
    )
    .unwrap();

    for p in [
        Projection::load_serial(&conn, false).unwrap(),
        Projection::load_parallel(&db, 2, false).unwrap(),
    ] {
        assert_eq!(titles_for(&p, "uchiage"), ["One"]);
        assert_eq!(titles_for(&p, "album:uchiage"), ["One"]);
        let view: Vec<u32> = (0..p.len() as u32).collect();
        let order: Vec<&str> = p
            .sort_view(&view, SortKey::Album, false)
            .iter()
            .map(|&i| p.title.get(i as usize))
            .collect();
        assert_eq!(order, ["Two", "One"]);
        assert!(p.artists.sort.is_empty());
    }
}

#[test]
fn a_track_meta_row_fills_a_row_the_files_left_bare() {
    let tmp = tempfile::tempdir().unwrap();
    let (db, conn) = sorted_library(
        &tmp,
        "sort-track-meta",
        &[
            track("/m/1.mp3", "レモン", "Zebra", 2018),
            track("/m/2.mp3", "Aardvark", "Zebra", 2018),
        ],
    );
    let bare = Projection::load_serial(&conn, false).unwrap();
    assert!(bare.title_sort.is_none());
    let ja = bare
        .db_id
        .iter()
        .zip(0..bare.len())
        .find(|(_, row)| bare.title.get(*row) == "レモン")
        .map(|(id, _)| *id)
        .expect("the row is in the library");
    crate::track_meta::set(&conn, ja, "remon", crate::artist_meta::ROMANIZED).unwrap();

    for p in [
        Projection::load_serial(&conn, false).unwrap(),
        Projection::load_parallel(&db, 2, false).unwrap(),
    ] {
        assert_eq!(titles_for(&p, "remon"), ["レモン"]);
        assert_eq!(titles_for(&p, "title:remon"), ["レモン"]);
        let view: Vec<u32> = (0..p.len() as u32).collect();
        let order: Vec<&str> = p
            .sort_view(&view, SortKey::Title, false)
            .iter()
            .map(|&i| p.title.get(i as usize))
            .collect();
        assert_eq!(order, ["Aardvark", "レモン"]);
        let latin = (0..p.len())
            .find(|&row| p.title.get(row) == "Aardvark")
            .unwrap();
        assert_eq!(p.title_sort(latin), "");
        assert_eq!(p.title_sort_key(latin), "aardvark");
    }
}

#[test]
fn a_file_sort_title_beats_the_track_meta_table() {
    let mut tagged = track("/m/1.mp3", "レモン", "Zebra", 2018);
    tagged.title_sort = "Lemon".into();
    let tmp = tempfile::tempdir().unwrap();
    let (_, conn) = sorted_library(&tmp, "sort-track-meta-loses", &[tagged]);
    let id = Projection::load_serial(&conn, false).unwrap().db_id[0];
    crate::track_meta::set(&conn, id, "remon", crate::artist_meta::ROMANIZED).unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();
    assert_eq!(p.title_sort(0), "Lemon");
    assert!(titles_for(&p, "remon").is_empty());
}

#[test]
fn replay_gain_loads_and_sorts_by_the_mode() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("rox-projection-replay-gain");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("library.db");
    let mut conn = store::open(&db).unwrap();
    store::init_schema(&conn).unwrap();
    let levelled = |path, title, track_db, album_db| {
        let mut row = track(path, title, "A", 2000);
        row.replay_gain = crate::replaygain::ReplayGain {
            track_db,
            track_peak: None,
            album_db,
            album_peak: None,
        };
        row
    };
    store::insert_batch(
        &mut conn,
        &[
            levelled("/m/1.flac", "Loud", Some(-9.55), Some(-8.10)),
            levelled("/m/2.flac", "Quiet", Some(-2.40), Some(-8.10)),
            levelled("/m/3.flac", "Album Only", None, Some(-5.00)),
            levelled("/m/4.flac", "Untagged", None, None),
        ],
    )
    .unwrap();

    let p = Projection::load_serial(&conn, false).unwrap();
    let row_of = |title: &str| (0..p.len()).find(|&i| p.title.get(i) == title).unwrap() as u32;
    assert_eq!(p.resolve(row_of("Loud")).track_gain_db, Some(-9.55));
    assert_eq!(p.resolve(row_of("Loud")).album_gain_db, Some(-8.10));
    assert_eq!(p.resolve(row_of("Untagged")).track_gain_db, None);

    assert_eq!(p.gain_db(row_of("Loud"), false), Some(-9.55));
    assert_eq!(p.gain_db(row_of("Loud"), true), Some(-8.10));
    assert_eq!(p.gain_db(row_of("Album Only"), false), Some(-5.00));
    assert_eq!(p.gain_db(row_of("Untagged"), true), None);

    let view: Vec<u32> = (0..p.len() as u32).collect();
    let titles = |order: Vec<u32>| -> Vec<String> {
        order
            .iter()
            .map(|&i| p.title.get(i as usize).to_string())
            .collect()
    };
    assert_eq!(
        titles(p.sort_view(&view, SortKey::TrackGain, false)),
        ["Loud", "Album Only", "Quiet", "Untagged"]
    );
    assert_eq!(
        titles(p.sort_view(&view, SortKey::AlbumGain, false)),
        ["Loud", "Quiet", "Album Only", "Untagged"]
    );

    let parallel = Projection::load_parallel(&db, 3, false).unwrap();
    assert_eq!(parallel.track_gain, p.track_gain);
    assert_eq!(parallel.album_gain, p.album_gain);
}

#[test]
fn tempo_loads_with_the_source_that_filled_it() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("rox-projection-tempo");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("library.db");
    let mut conn = store::open(&db).unwrap();
    store::init_schema(&conn).unwrap();
    let at = |path, title, bpm| {
        let mut row = track(path, title, "A", 2000);
        row.bpm = bpm;
        row
    };
    store::insert_batch(
        &mut conn,
        &[
            at("/m/1.flac", "Tagged", Some(174.0)),
            at("/m/2.flac", "Fractional", Some(128.25)),
            at("/m/3.flac", "Untagged", None),
        ],
    )
    .unwrap();
    store::set_measured_bpm(&mut conn, &[("/m/3.flac", 0, 92.5)]).unwrap();

    let p = Projection::load_serial(&conn, false).unwrap();
    let row_of = |title: &str| (0..p.len()).find(|&i| p.title.get(i) == title).unwrap() as u32;
    assert_eq!(p.resolve(row_of("Tagged")).bpm, Some(174.0));
    assert_eq!(
        p.resolve(row_of("Tagged")).bpm_source,
        crate::tempo::Source::Tags
    );
    assert_eq!(p.resolve(row_of("Fractional")).bpm, Some(128.25));
    let estimated = p.resolve(row_of("Untagged"));
    assert_eq!(estimated.bpm, Some(92.5));
    assert_eq!(estimated.bpm_source, crate::tempo::Source::Measured);

    assert_eq!(pack_bpm(Some(0.0)), NO_BPM);
    assert_eq!(pack_bpm(Some(900.0)), NO_BPM);
    assert_eq!(pack_bpm(None), NO_BPM);
    assert_eq!(unpack_bpm(NO_BPM), None);

    let parallel = Projection::load_parallel(&db, 3, false).unwrap();
    assert_eq!(parallel.bpm, p.bpm);
    assert_eq!(parallel.bpm_source, p.bpm_source);
}

#[test]
fn tempo_sorts_slowest_first_with_the_untimed_last() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("rox-projection-tempo-sort");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("library.db");
    let mut conn = store::open(&db).unwrap();
    store::init_schema(&conn).unwrap();
    let at = |path, title, bpm| {
        let mut row = track(path, title, "A", 2000);
        row.bpm = bpm;
        row
    };
    store::insert_batch(
        &mut conn,
        &[
            at("/m/1.flac", "Fast", Some(174.0)),
            at("/m/2.flac", "Slow", Some(90.0)),
            at("/m/3.flac", "Untimed", None),
        ],
    )
    .unwrap();

    let p = Projection::load_serial(&conn, false).unwrap();
    let view: Vec<u32> = (0..p.len() as u32).collect();
    let titles = |order: Vec<u32>| -> Vec<String> {
        order
            .iter()
            .map(|&i| p.title.get(i as usize).to_string())
            .collect()
    };
    assert_eq!(
        titles(p.sort_view(&view, SortKey::Bpm, false)),
        ["Slow", "Fast", "Untimed"]
    );
    assert_eq!(
        titles(p.sort_view(&view, SortKey::Bpm, true)),
        ["Fast", "Slow", "Untimed"]
    );
}

#[test]
fn search_pins_codec() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    let encoded = |path, title, codec: &str| {
        let mut row = track(path, title, "A", 2000);
        row.codec = codec.into();
        row
    };
    store::insert_batch(
        &mut conn,
        &[
            encoded("/m/1.flac", "One", "flac"),
            encoded("/m/2.mp3", "Two", "mp3"),
            encoded("/m/3.mp3", "Flac Tribute", "mp3"),
        ],
    )
    .unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();

    assert_eq!(titles_for(&p, "codec:flac"), ["One"]);
    assert_eq!(titles_for(&p, "codec:MP3").len(), 2);
    assert_eq!(titles_for(&p, "tribute codec:mp3"), ["Flac Tribute"]);
    assert_eq!(titles_for(&p, "flac"), ["Flac Tribute"]);
}

#[test]
fn folder_filter_scopes_subtree() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            track(&native("/music/Air/1.mp3"), "One", "A", 2000),
            track(&native("/music/Air/Moon Safari/2.mp3"), "Two", "A", 1998),
            track(&native("/music/Airborne/3.mp3"), "Three", "B", 2001),
        ],
    )
    .unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();

    let mut filter = FilterSet::default();
    filter.toggle(FilterField::Folder, &native("/music/Air"));
    let mask = p.filter_mask(&filter).unwrap();
    let hits: Vec<String> = (0..p.len())
        .filter(|&i| mask[i])
        .map(|i| p.title.get(i).to_string())
        .collect();
    assert_eq!(hits, ["One", "Two"]);

    let fields = |path| TrackFields {
        db_id: Some(1),
        title: "",
        artist: "",
        album_artist: "",
        album: "",
        genre: "",
        year: 0,
        codec: "",
        path,
        source: "local",
    };
    let (inside, beside) = (
        native("/music/Air/Moon Safari/2.mp3"),
        native("/music/Airborne/3.mp3"),
    );
    assert!(filter.matches(&fields(&inside), false));
    assert!(!filter.matches(&fields(&beside), false));
}

#[test]
fn genre_filter_splits_lists() {
    fn genre_track(path: &str, title: &str, genre: &str) -> TrackRow {
        let mut row = track(path, title, "A", 2000);
        row.genre = genre.into();
        row
    }
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            genre_track("/m/1.mp3", "One", "Rock; Shoegaze"),
            genre_track("/m/2.mp3", "Two", "Rock"),
            genre_track("/m/3.mp3", "Three", "Electronic"),
            genre_track("/m/4.mp3", "Four", ""),
        ],
    )
    .unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();

    let hits = |filter: &FilterSet| -> Vec<String> {
        let mask = p.filter_mask(filter).unwrap();
        (0..p.len())
            .filter(|&i| mask[i])
            .map(|i| p.title.get(i).to_string())
            .collect()
    };
    let mut filter = FilterSet::default();
    filter.toggle(FilterField::Genre, "Shoegaze");
    assert_eq!(hits(&filter), ["One"]);
    filter.toggle(FilterField::Genre, "Electronic");
    assert_eq!(hits(&filter), ["One", "Three"]);
    let mut unknown = FilterSet::default();
    unknown.toggle(FilterField::Genre, "");
    assert_eq!(hits(&unknown), ["Four"]);

    let fields = TrackFields {
        db_id: Some(1),
        title: "One",
        artist: "A",
        album_artist: "A",
        album: "",
        genre: "Rock; Shoegaze",
        year: 2000,
        codec: "mp3",
        path: "/m/1.mp3",
        source: "local",
    };
    assert!(filter.matches(&fields, false));
    assert!(!unknown.matches(&fields, false));

    assert_eq!(p.filter_genre("Rock").len(), 2);
    assert!(p.filter_genre("Rock; Shoegaze").is_empty());
    assert_eq!(p.genre_terms().strings, ["Rock", "Shoegaze", "Electronic"]);
}

#[test]
fn folded_load_merges_case_variants() {
    fn full(path: &str, artist: &str, genre: &str) -> TrackRow {
        let mut row = track(path, "T", artist, 2000);
        row.genre = genre.into();
        row
    }
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            full("/m/1.mp3", "Daft Punk", "Rock; Pop"),
            full("/m/2.mp3", "Daft Punk", "rock"),
            full("/m/3.mp3", "daft punk", "rock"),
        ],
    )
    .unwrap();

    let exact = Projection::load_serial(&conn, false).unwrap();
    assert_eq!(exact.artists.strings.len(), 2, "exact keeps casings apart");

    let folded = Projection::load_serial(&conn, true).unwrap();
    assert_eq!(
        folded.artists.strings,
        ["Daft Punk"],
        "one symbol, the majority casing"
    );
    assert_eq!(folded.genre_terms().strings, ["rock", "Pop"]);

    let mut filter = FilterSet::default();
    filter.toggle(FilterField::Artist, "daft punk");
    let mask = folded.filter_mask(&filter).unwrap();
    assert_eq!(mask.iter().filter(|&&b| b).count(), 3);
    let fields = TrackFields {
        db_id: Some(1),
        title: "T",
        artist: "DAFT PUNK",
        album_artist: "",
        album: "",
        genre: "ROCK",
        year: 2000,
        codec: "mp3",
        path: "/m/1.mp3",
        source: "local",
    };
    assert!(filter.matches(&fields, true));
    assert!(!filter.matches(&fields, false));
    let mut genre_pick = FilterSet::default();
    genre_pick.toggle(FilterField::Genre, "Rock");
    let mask = folded.filter_mask(&genre_pick).unwrap();
    assert_eq!(mask.iter().filter(|&&b| b).count(), 3);
    assert_eq!(folded.filter_genre("POP").len(), 1);
}

#[test]
fn search_surfaces_albums_and_artists() {
    fn full(path: &str, album_artist: &str, album: &str, title: &str) -> TrackRow {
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
            title: title.into(),
            artist: album_artist.into(),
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
            size: 0,
            mtime: 0,
            ..Default::default()
        }
    }
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            full(
                "/m/1.mp3",
                "Fleet Foxes",
                "Fleet Foxes",
                "White Winter Hymnal",
            ),
            full("/m/2.mp3", "Fleet Foxes", "Helplessness Blues", "Montezuma"),
            full("/m/3.mp3", "ODESZA", "A Moment Apart", "Line Of Sight"),
        ],
    )
    .unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();

    let artists = p.search_artists("fleet");
    assert_eq!(artists.len(), 1);
    assert_eq!(
        p.album_artists.strings[artists[0].album_artist as usize],
        "Fleet Foxes"
    );

    let albums = p.search_albums("fleet");
    assert_eq!(albums.len(), 2);
    assert_eq!(p.albums.strings[albums[0].album as usize], "Fleet Foxes");
    assert_eq!(
        p.albums.strings[albums[1].album as usize],
        "Helplessness Blues"
    );

    let pinned = p.search_albums("album:helpless");
    assert_eq!(pinned.len(), 1);
    assert_eq!(
        p.albums.strings[pinned[0].album as usize],
        "Helplessness Blues"
    );

    assert!(p.search_albums("title:montezuma").is_empty());
    assert!(p.search_artists("title:montezuma").is_empty());

    let artists = p.search_artists("-artist:fleet");
    assert_eq!(artists.len(), 1);
    assert_eq!(
        p.album_artists.strings[artists[0].album_artist as usize],
        "ODESZA"
    );
    let albums = p.search_albums("-album:helpless");
    assert_eq!(albums.len(), 2);
    assert_eq!(p.albums.strings[albums[0].album as usize], "Fleet Foxes");
    assert_eq!(p.albums.strings[albums[1].album as usize], "A Moment Apart");
    assert!(p.search_artists("-title:montezuma").is_empty());
    assert!(p.search_albums("-title:montezuma").is_empty());
    assert!(p.search_artists("-genre").is_empty());
    assert!(p.search_albums("-year").is_empty());
}

/// A projection of one track per genre tag.
fn tagged(genres: &[&str], fold: bool) -> Projection {
    let rows: Vec<TrackRow> = genres
        .iter()
        .enumerate()
        .map(|(ix, genre)| {
            let mut row = track(&format!("/m/{ix}.mp3"), "Rock Song", "Rock Band", 2000);
            row.genre = (*genre).into();
            row
        })
        .collect();
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(&mut conn, &rows).unwrap();

    Projection::load_serial(&conn, fold).unwrap()
}

fn found_genres(p: &Projection, query: &str) -> Vec<(String, u32)> {
    p.search_genres(query)
        .iter()
        .map(|hit| {
            let name = p.genre_terms().strings[hit.genre as usize].clone();
            (name, hit.tracks)
        })
        .collect()
}

fn genre_names(p: &Projection, query: &str) -> Vec<String> {
    let found = found_genres(p, query);
    found.into_iter().map(|(name, _)| name).collect()
}

#[test]
fn search_puts_the_exact_genre_first_then_the_biggest() {
    let p = tagged(
        &[
            "Punk Rock",
            "Punk Rock; Indie Rock",
            "Punk Rock",
            "Indie Rock; Rock",
            "Drum & Bass",
            "Bass; Drum & Bass; Drum & Bass",
            "",
        ],
        false,
    );

    assert_eq!(
        found_genres(&p, "rock"),
        [
            ("Rock".to_string(), 1),
            ("Punk Rock".to_string(), 3),
            ("Indie Rock".to_string(), 2),
        ]
    );
    assert_eq!(genre_names(&p, "ROCK ind"), ["Indie Rock"]);
    assert_eq!(genre_names(&p, "bass"), ["Bass", "Drum & Bass"]);
    assert_eq!(
        found_genres(&p, "drum & bass"),
        [("Drum & Bass".to_string(), 2)],
        "a tag naming a genre twice counts its track once"
    );

    assert!(p.search_genres("").is_empty());
    assert!(p.search_genres("song").is_empty(), "a title isn't a genre");
    for hit in p.search_genres("rock") {
        let name = &p.genre_terms().strings[hit.genre as usize];
        assert_eq!(p.filter_genre(name).len(), hit.tracks as usize, "{name}");
    }
}

#[test]
fn search_genres_reads_terms_as_the_artists_do() {
    let p = tagged(&["Rock", "Punk Rock", "Jazz"], false);

    assert_eq!(genre_names(&p, "genre:rock"), ["Rock", "Punk Rock"]);
    assert_eq!(genre_names(&p, "genre:\"punk rock\""), ["Punk Rock"]);
    assert_eq!(genre_names(&p, "-genre:rock"), ["Jazz"]);
    assert_eq!(genre_names(&p, "rock -genre:punk"), ["Rock"]);

    assert!(p.search_genres("artist:rock").is_empty());
    assert!(p.search_genres("rock artist:rock").is_empty());
    assert!(p.search_genres("-artist:rock").is_empty());
    assert!(p.search_genres("-genre").is_empty());
    assert!(p.search_genres("rock has:lyrics").is_empty());
}

#[test]
fn a_genre_is_found_by_any_casing_only_when_they_are_one() {
    let tags = ["Rock; Jazz", "rock", "Rock"];

    let p = tagged(&tags, true);
    assert_eq!(p.genre_named("ROCK"), Some("Rock"));
    assert_eq!(p.genre_named("Rock; Jazz"), None);

    let p = tagged(&tags, false);
    assert_eq!(p.genre_named("rock"), Some("rock"));
    assert_eq!(p.genre_named("ROCK"), None);
}

#[test]
fn any_casing_finds_the_spelling_most_tracks_have() {
    for fold in [true, false] {
        let p = tagged(&["rock", "Rock; Jazz", "Rock"], fold);

        assert_eq!(p.genre_in_any_case("ROCK"), Some("Rock"));
        assert_eq!(p.genre_in_any_case("Roc"), None);
    }
}

#[test]
fn a_genre_leads_when_the_query_is_its_name_or_asks_for_genres_alone() {
    let p = tagged(&["Metal", "Heavy Metal", "Drum & Bass"], false);
    let leading = |query: &str| -> Vec<String> {
        p.search_genres(query)
            .iter()
            .filter(|hit| hit.leads)
            .map(|hit| p.genre_terms().strings[hit.genre as usize].clone())
            .collect()
    };

    assert_eq!(leading("METAL"), ["Metal"]);
    assert!(leading("met").is_empty());
    assert!(leading("heavy").is_empty());
    assert_eq!(leading("drum & bass"), ["Drum & Bass"]);
    assert!(leading("bass & drum").is_empty(), "its words, not its name");

    assert_eq!(leading("genre:met"), ["Heavy Metal", "Metal"]);
    assert_eq!(leading("-genre:drum"), ["Heavy Metal", "Metal"]);
    assert!(leading("heavy genre:met").is_empty());
}

#[test]
fn search_genres_follows_the_case_setting_and_the_library() {
    let tags = ["Rock", "rock", "rock", "rock; Pop"];

    assert_eq!(
        found_genres(&tagged(&tags, false), "rock"),
        [("rock".to_string(), 3), ("Rock".to_string(), 1)]
    );

    let mut p = tagged(&tags, true);
    assert_eq!(found_genres(&p, "ROCK"), [("rock".to_string(), 4)]);

    let index: HashMap<i64, u32> = (0..p.len() as u32)
        .map(|row| (p.db_id[row as usize], row))
        .collect();
    let popped = p.filter_genre("Pop")[0];
    p.remove_ids(&[p.db_id[popped as usize]], &index);

    assert_eq!(found_genres(&p, "rock"), [("rock".to_string(), 3)]);
    assert!(p.search_genres("pop").is_empty());
}

#[test]
fn filter_mask_matches_exact_values() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            track("/m/1.mp3", "One", "Air", 1998),
            track("/m/2.mp3", "Two", "Airborne", 1998),
            track("/m/3.mp3", "Three", "Air", 2001),
            track("/m/4.mp3", "Four", "Moby", 1999),
        ],
    )
    .unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();

    let hits = |filter: &FilterSet| -> Vec<&str> {
        let mask = p.filter_mask(filter).unwrap();
        (0..p.len() as u32)
            .filter(|&i| mask[i as usize])
            .map(|i| p.resolve(i).title)
            .collect()
    };

    assert!(p.filter_mask(&FilterSet::default()).is_none());

    let mut f = FilterSet::default();
    f.toggle(FilterField::Artist, "Air");
    assert_eq!(hits(&f), ["One", "Three"]);

    f.toggle(FilterField::Artist, "Moby");
    assert_eq!(hits(&f), ["One", "Three", "Four"]);

    f.toggle(FilterField::Year, "1998");
    assert_eq!(hits(&f), ["One"]);

    f.toggle(FilterField::Year, "1998");
    f.toggle(FilterField::Artist, "Moby");
    assert_eq!(hits(&f), ["One", "Three"]);
}

#[test]
fn filter_mask_pins_explicit_ids() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            track("/m/1.mp3", "One", "Air", 1998),
            track("/m/2.mp3", "Two", "Airborne", 1998),
            track("/m/3.mp3", "Three", "Air", 2001),
        ],
    )
    .unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();

    let hits = |filter: &FilterSet| -> Vec<&str> {
        let mask = p.filter_mask(filter).unwrap();
        (0..p.len() as u32)
            .filter(|&i| mask[i as usize])
            .map(|i| p.resolve(i).title)
            .collect()
    };
    let id_of = |title: &str| -> i64 {
        let row = (0..p.len() as u32)
            .find(|&i| p.resolve(i).title == title)
            .unwrap();
        p.db_id[row as usize]
    };

    let pinned = FilterSet::with_ids(vec![id_of("One"), id_of("Three")]);
    assert!(!pinned.is_empty());
    assert_eq!(hits(&pinned), ["One", "Three"]);

    assert_eq!(hits(&FilterSet::with_ids(Vec::new())), Vec::<&str>::new());

    let mut both = FilterSet::with_ids(vec![id_of("One"), id_of("Three")]);
    both.toggle(FilterField::Year, "2001");
    assert_eq!(hits(&both), ["Three"]);

    assert!(pinned.fields_empty());
}

#[test]
fn an_id_less_row_never_passes_an_id_pin() {
    let dropped = TrackFields {
        db_id: None,
        title: "Bootleg",
        artist: "Air",
        album_artist: "Air",
        album: "",
        genre: "Electronic",
        year: 2001,
        codec: "flac",
        path: "/tmp/bootleg.flac",
        source: "local",
    };
    let catalogued = TrackFields {
        db_id: Some(7),
        ..dropped
    };

    for ids in [vec![7], vec![0], vec![0, 7], Vec::new()] {
        let pinned = FilterSet::with_ids(ids);
        assert!(
            !pinned.matches(&dropped, false),
            "an off-catalog row has no id to pin"
        );
    }
    assert!(FilterSet::with_ids(vec![7]).matches(&catalogued, false));

    let mut by_artist = FilterSet::default();
    by_artist.toggle(FilterField::Artist, "Air");
    assert!(by_artist.matches(&dropped, false));
    by_artist.toggle(FilterField::Artist, "Air");
    by_artist.toggle(FilterField::Artist, "Daft Punk");
    assert!(!by_artist.matches(&dropped, false));
}

#[test]
fn plays_fill_from_listens() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            track("/m/1.mp3", "One", "A", 2000),
            track("/m/2.mp3", "Two", "B", 2001),
        ],
    )
    .unwrap();
    let listen = crate::listens::listen_for_path(&conn, "/m/2.mp3", 100)
        .unwrap()
        .unwrap();
    crate::listens::append(&conn, &listen).unwrap();
    crate::listens::append(&conn, &listen).unwrap();

    let p = Projection::load_serial(&conn, false).unwrap();
    assert_eq!(p.resolve(0).plays, 0);
    assert_eq!(p.resolve(1).plays, 2);
    let by_plays = p.sort_view(&[0, 1], SortKey::Plays, true);
    assert_eq!(by_plays, [1, 0]);
}

fn ref_artists(p: &Projection, query: &str) -> Vec<(String, u32)> {
    let terms = parse_query(query);
    if terms.is_empty() {
        return Vec::new();
    }
    let matches = |lower: &str| {
        terms.iter().all(|t| match t.field {
            None | Some(QueryField::Artist) | Some(QueryField::AlbumArtist) => {
                lower.contains(&t.needle)
            }
            _ => false,
        })
    };
    let mut seen: HashSet<u32> = HashSet::new();
    let mut out: Vec<(String, u32)> = Vec::new();
    for row in 0..p.len() as u32 {
        let sym = p.album_artist[row as usize];
        if !seen.insert(sym) {
            continue;
        }
        let name = &p.album_artists.strings[sym as usize];
        if name.is_empty() || !matches(&p.album_artists.lower[sym as usize]) {
            continue;
        }
        out.push((name.clone(), row));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn ref_albums(p: &Projection, query: &str) -> Vec<(String, String, u32)> {
    let terms = parse_query(query);
    if terms.is_empty() {
        return Vec::new();
    }
    let matches = |artist: &str, album: &str| {
        terms.iter().all(|t| match t.field {
            None => artist.contains(&t.needle) || album.contains(&t.needle),
            Some(QueryField::Album) => album.contains(&t.needle),
            Some(QueryField::Artist) | Some(QueryField::AlbumArtist) => artist.contains(&t.needle),
            _ => false,
        })
    };
    let mut seen: HashSet<u64> = HashSet::new();
    let mut out: Vec<(String, String, u32)> = Vec::new();
    for row in 0..p.len() as u32 {
        let i = row as usize;
        let aa = p.album_artist[i];
        let al = p.album[i];
        let key = (aa as u64) << 32 | al as u64;
        if !seen.insert(key) {
            continue;
        }
        let album_name = &p.albums.strings[al as usize];
        if album_name.is_empty()
            || !matches(
                &p.album_artists.lower[aa as usize],
                &p.albums.lower[al as usize],
            )
        {
            continue;
        }
        out.push((
            p.album_artists.strings[aa as usize].clone(),
            album_name.clone(),
            row,
        ));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    out
}

#[test]
fn search_grouped_matches_reference() {
    fn full(path: &str, album_artist: &str, album: &str, title: &str) -> TrackRow {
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
            title: title.into(),
            artist: album_artist.into(),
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
            size: 0,
            mtime: 0,
            ..Default::default()
        }
    }
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            full(
                "/m/1.mp3",
                "Fleet Foxes",
                "Fleet Foxes",
                "White Winter Hymnal",
            ),
            full("/m/2.mp3", "Fleet Foxes", "Helplessness Blues", "Montezuma"),
            full("/m/3.mp3", "ODESZA", "A Moment Apart", "Line Of Sight"),
            full("/m/4.mp3", "Daft Punk", "Discovery", "One More Time"),
            full("/m/5.mp3", "Daft Punk", "Discovery", "Aerodynamic"),
        ],
    )
    .unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();

    let check = |q: &str| {
        let got_artists: Vec<(String, u32)> = p
            .search_artists(q)
            .iter()
            .map(|h| {
                (
                    p.album_artists.strings[h.album_artist as usize].clone(),
                    h.row,
                )
            })
            .collect();
        assert_eq!(
            got_artists,
            ref_artists(&p, q),
            "artists mismatch for {q:?}"
        );
        let got_albums: Vec<(String, String, u32)> = p
            .search_albums(q)
            .iter()
            .map(|h| {
                (
                    p.album_artists.strings[h.album_artist as usize].clone(),
                    p.albums.strings[h.album as usize].clone(),
                    h.row,
                )
            })
            .collect();
        assert_eq!(got_albums, ref_albums(&p, q), "albums mismatch for {q:?}");
    };

    check("");
    check("zzznomatch");
    check("fleet");
    check("daft");
    check("d");
    check("daft discovery");
    check("album:discovery");
    check("artist:fleet album:helpless");
    check("title:montezuma");
}

#[test]
fn search_cache_is_stable_across_calls() {
    fn full(path: &str, album_artist: &str, album: &str) -> TrackRow {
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
            title: "t".into(),
            artist: album_artist.into(),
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
            size: 0,
            mtime: 0,
            ..Default::default()
        }
    }
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            full("/m/1.mp3", "Air", "Moon Safari"),
            full("/m/2.mp3", "Air", "Talkie Walkie"),
            full("/m/3.mp3", "Moby", "Play"),
        ],
    )
    .unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();

    let artists1: Vec<u32> = p
        .search_artists("a")
        .iter()
        .map(|h| h.album_artist)
        .collect();
    let artists2: Vec<u32> = p
        .search_artists("a")
        .iter()
        .map(|h| h.album_artist)
        .collect();
    assert_eq!(artists1, artists2);

    let albums1: Vec<(u32, u32)> = p
        .search_albums("a")
        .iter()
        .map(|h| (h.album_artist, h.album))
        .collect();
    let albums2: Vec<(u32, u32)> = p
        .search_albums("a")
        .iter()
        .map(|h| (h.album_artist, h.album))
        .collect();
    assert_eq!(albums1, albums2);

    assert_eq!(p.search("air"), p.search("air"));
}

#[test]
fn search_year_filter_matches_and_boundaries() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            track("/m/1.mp3", "Zero", "A", 0),
            track("/m/2.mp3", "Nineties", "B", 1999),
            track("/m/3.mp3", "Two Thousand", "C", 2000),
            track("/m/4.mp3", "Max", "D", u16::MAX),
        ],
    )
    .unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();

    assert_eq!(titles_for(&p, "year:199"), ["Nineties"]);
    assert_eq!(titles_for(&p, "year:2000"), ["Two Thousand"]);
    assert_eq!(titles_for(&p, "year:0"), ["Zero", "Two Thousand"]);
    assert_eq!(titles_for(&p, &format!("year:{}", u16::MAX)), ["Max"]);
}

#[test]
fn heap_bytes_counts_added() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", 2000)]).unwrap();
    let small = Projection::load_serial(&conn, false).unwrap();

    store::insert_batch(
        &mut conn,
        &[
            track("/m/2.mp3", "Two", "A", 2000),
            track("/m/3.mp3", "Three", "A", 2000),
            track("/m/4.mp3", "Four", "A", 2000),
        ],
    )
    .unwrap();
    let big = Projection::load_serial(&conn, false).unwrap();

    assert!(big.added.len() > small.added.len());
    assert!(big.heap_bytes() > small.heap_bytes());
}

#[test]
fn canonical_order_keys_disc_before_track() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            row("/m/2-1.mp3", "Set", 2, 1),
            row("/m/1-2.mp3", "Set", 1, 2),
            row("/m/2-2.mp3", "Set", 2, 2),
            row("/m/1-1.mp3", "Set", 1, 1),
        ],
    )
    .unwrap();

    let p = Projection::load_serial(&conn, false).unwrap();
    let keys: Vec<(u16, u16)> = p
        .sort_canonical()
        .iter()
        .map(|&i| (p.disc_no[i as usize], p.track_no[i as usize]))
        .collect();
    assert_eq!(keys, [(1, 1), (1, 2), (2, 1), (2, 2)]);
}

struct Live {
    projection: Projection,
    order: Vec<u32>,
    index: HashMap<i64, u32>,
}

impl Live {
    fn load(conn: &rusqlite::Connection, fold: bool) -> Self {
        let projection = Projection::load_serial(conn, fold).unwrap();
        let order = projection.sort_canonical();
        let index = projection
            .db_id
            .iter()
            .enumerate()
            .map(|(row, &id)| (id, row as u32))
            .collect();
        Live {
            projection,
            order,
            index,
        }
    }

    fn sync(&mut self, conn: &rusqlite::Connection, changed: &[i64], gone: &[i64]) {
        let shard = shard_for_ids(conn, changed, self.projection.fold).unwrap();
        let plays = store::plays_for_ids(conn, shard.ids()).unwrap();
        let spans = store::cue_spans_for_ids(conn, shard.ids()).unwrap();
        let mut patch = self
            .projection
            .apply_upserts(shard, &self.index, &plays, &spans)
            .expect("the shard fits");
        let removed = self.projection.remove_ids(gone, &self.index);
        patch.dropped.extend(removed.dropped);
        patch.gone = removed.gone;
        self.order = if patch.reordered {
            self.projection.sort_canonical()
        } else {
            self.projection.patch_order(&self.order, &patch)
        };
        for &row in &patch.added {
            self.index.insert(self.projection.db_id[row as usize], row);
        }
        for id in &patch.gone {
            self.index.remove(id);
        }
    }
}

fn row_snapshot(p: &Projection, row: u32) -> String {
    let i = row as usize;
    let v = p.resolve(row);
    format!(
        "{id} {title:?} {artist:?} {album_artist:?} {album:?} {genre:?} {year} {disc}/{track} \
             {duration} {codec:?} {bitrate} {rate}/{depth} r{rating} p{plays} a{added} m{modified} i{intake} l{lyrics:?} \
             {track_gain:?}/{album_gain:?} {bpm:?} {bpm_source:?} {source:?} {folder:?} sub{sub} \
             sorts {title_sort:?}/{artist_sort:?}/{aa_sort:?}/{album_sort:?} \
             keys {title_key:?}/{artist_key:?}/{aa_key:?}/{album_key:?}/{genre_key:?} \
             span {span:?} comment {comment:?} original {original:?}",
        id = p.db_id[i],
        title = v.title,
        artist = v.artist,
        album_artist = v.album_artist,
        album = v.album,
        genre = v.genre,
        year = v.year,
        disc = v.disc_no,
        track = v.track_no,
        duration = v.duration_ms,
        codec = v.codec,
        bitrate = v.bitrate_kbps,
        rate = v.sample_rate_hz,
        depth = v.bit_depth,
        rating = v.rating,
        plays = v.plays,
        added = v.added,
        modified = v.modified,
        intake = v.intake,
        lyrics = v.lyrics,
        track_gain = v.track_gain_db,
        album_gain = v.album_gain_db,
        bpm = v.bpm,
        bpm_source = v.bpm_source,
        source = v.source,
        folder = v.folder,
        sub = v.sub,
        title_sort = v.title_sort,
        artist_sort = v.artist_sort,
        aa_sort = v.album_artist_sort,
        album_sort = v.album_sort,
        title_key = p.title_sort_key(i),
        artist_key = p.artists.sort_key(p.artist[i] as usize),
        aa_key = p.album_artists.sort_key(p.album_artist[i] as usize),
        album_key = p.albums.sort_key(p.album[i] as usize),
        genre_key = p.genres.sort_key(p.genre[i] as usize),
        span = p.span(row),
        comment = v.comment,
        original = v.original_date,
    )
}

fn snapshot_all(p: &Projection, order: &[u32]) -> Vec<String> {
    order.iter().map(|&row| row_snapshot(p, row)).collect()
}

fn full_row(
    path: &str,
    title: &str,
    artist: &str,
    album: &str,
    disc_no: u16,
    track_no: u16,
) -> TrackRow {
    TrackRow {
        path: path.into(),
        title: title.into(),
        artist: artist.into(),
        album_artist: artist.into(),
        album: album.into(),
        genre: "Shoegaze".into(),
        year: 1991,
        disc_no,
        track_no,
        duration_ms: 200_000 + track_no as u32,
        codec: "flac".into(),
        bitrate_kbps: 900,
        sample_rate_hz: 44_100,
        bit_depth: 16,
        rating: 60,
        ..track(path, title, artist, 1991)
    }
}

fn library_for(
    tmp: &tempfile::TempDir,
    name: &str,
    rows: &[TrackRow],
) -> (std::path::PathBuf, rusqlite::Connection) {
    sorted_library(tmp, name, rows)
}

fn id_of(conn: &rusqlite::Connection, path: &str) -> i64 {
    store::ids_for_paths(conn, &[std::path::PathBuf::from(path)]).unwrap()[0]
}

fn library_and_station() -> Projection {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    let mut local = track("/m/1.mp3", "Sunset Drive", "Aviary", 2001);
    local.album_artist = "Aviary".into();
    local.album = "First".into();
    local.genre = "Shoegaze".into();
    store::insert_batch(&mut conn, &[local]).unwrap();
    crate::stations::put(
        &mut conn,
        &[crate::stations::Station {
            url: "http://127.0.0.1:8768/stream".into(),
            name: "Noise FM - EDM Radio".into(),
            genre: "EDM".into(),
        }],
    )
    .unwrap();
    Projection::load_serial(&conn, false).unwrap()
}

fn rows_by_origin(p: &Projection) -> (u32, u32) {
    let origin =
        |row: u32| crate::cue::Origin::of(&p.sources.strings[p.source[row as usize] as usize]);
    let radio = (0..p.len() as u32)
        .find(|&row| origin(row) == crate::cue::Origin::Radio)
        .expect("the station row");
    let local = (0..p.len() as u32)
        .find(|&row| origin(row) == crate::cue::Origin::Local)
        .expect("the local row");
    (local, radio)
}

#[test]
fn a_station_row_loads_but_does_not_browse() {
    let p = library_and_station();
    let (local, radio) = rows_by_origin(&p);

    assert_eq!(p.len(), 2);
    assert!(!p.is_dead(radio));
    assert_eq!(p.resolve(radio).title, "Noise FM - EDM Radio");

    assert!(p.is_browsable(local));
    assert!(!p.is_browsable(radio));
}

#[test]
fn the_browse_seams_leave_a_station_out() {
    let p = library_and_station();
    let (local, radio) = rows_by_origin(&p);

    assert_eq!(p.sort_canonical(), [local], "the canonical order");
    assert_eq!(p.sort_title(), [local], "a title sort");
    assert_eq!(p.sort_year(), [local], "a year sort");

    assert_eq!(p.search(""), [local]);
    assert!(p.search("noise fm").is_empty());
    assert!(p.search("edm").is_empty(), "not through its genre either");
    assert_eq!(titles_for(&p, "sunset"), ["Sunset Drive"]);

    let mask = p
        .filter_mask(&FilterSet::with_ids(p.db_id.clone()))
        .expect("an id pin is not an empty filter");
    assert!(mask[local as usize]);
    assert!(!mask[radio as usize]);

    assert!(!p.genre_terms().strings.iter().any(|g| g == "EDM"));
}

#[test]
fn a_general_search_finds_a_station_after_the_tracks() {
    let p = library_and_station();
    let (local, radio) = rows_by_origin(&p);

    assert_eq!(p.search_all("noise fm"), [radio]);
    assert_eq!(p.search_all("edm"), [radio]);

    assert_eq!(p.search_all("sunset"), [local]);
    assert_eq!(
        p.search_all("http://127.0.0.1:8768/stream"),
        Vec::<u32>::new(),
        "the URL is a path, not a matched field"
    );

    assert_eq!(p.search_all(""), [local, radio]);

    assert!(p.search("noise fm").is_empty());
    assert_eq!(p.sort_canonical(), [local]);
}

#[test]
fn a_general_search_puts_the_station_last() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    crate::stations::put(
        &mut conn,
        &[crate::stations::Station {
            url: "http://127.0.0.1:8768/stream".into(),
            name: "Sunset Radio".into(),
            genre: "EDM".into(),
        }],
    )
    .unwrap();
    let mut local = track("/m/1.mp3", "Sunset Drive", "Aviary", 2001);
    local.album_artist = "Aviary".into();
    local.album = "First".into();
    store::insert_batch(&mut conn, &[local]).unwrap();
    let p = Projection::load_serial(&conn, false).unwrap();
    let (local, radio) = rows_by_origin(&p);
    assert!(radio < local, "the station really is the earlier row");

    assert_eq!(p.search_all("sunset"), [local, radio]);
}

#[test]
fn a_patched_in_station_stays_out_of_the_order() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    let mut local = track("/m/1.mp3", "Sunset Drive", "Aviary", 2001);
    local.album_artist = "Aviary".into();
    local.album = "First".into();
    store::insert_batch(&mut conn, &[local]).unwrap();
    let mut p = Projection::load_serial(&conn, false).unwrap();
    let order = p.sort_canonical();
    assert_eq!(order.len(), 1);

    crate::stations::put(
        &mut conn,
        &[crate::stations::Station {
            url: "http://127.0.0.1:8768/stream".into(),
            name: "Noise FM - EDM Radio".into(),
            genre: "EDM".into(),
        }],
    )
    .unwrap();
    let index: HashMap<i64, u32> = p
        .db_id
        .iter()
        .enumerate()
        .map(|(row, id)| (*id, row as u32))
        .collect();
    let added = store::id_for_path(
        &conn,
        crate::stations::SOURCE,
        "http://127.0.0.1:8768/stream",
    )
    .unwrap()
    .expect("the station's id");
    let shard = shard_for_ids(&conn, &[added], false).unwrap();
    let patch = p
        .apply_upserts(shard, &index, &HashMap::new(), &HashMap::new())
        .expect("the shard fits");

    assert_eq!(patch.added.len(), 1, "the row did land in the columns");
    let patched = p.patch_order(&order, &patch);
    assert_eq!(patched, order, "and nowhere near the browse order");
    assert_eq!(p.sort_canonical(), order);
}

#[test]
fn an_upsert_swaps_what_search_finds() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = library_for(
        &tmp,
        "upsert-search",
        &[
            full_row("/m/A/1.flac", "Sunset Drive", "Aviary", "First", 1, 1),
            full_row("/m/A/2.flac", "Night Bus", "Aviary", "First", 1, 2),
        ],
    );
    let mut live = Live::load(&conn, false);
    assert_eq!(titles_for(&live.projection, "sunset").len(), 1);

    let id = id_of(&conn, "/m/A/1.flac");
    store::insert_batch(
        &mut conn,
        &[full_row(
            "/m/A/1.flac",
            "Sunrise Drive",
            "Aviary",
            "First",
            1,
            1,
        )],
    )
    .unwrap();
    live.sync(&conn, &[id], &[]);

    assert!(titles_for(&live.projection, "sunset").is_empty());
    assert_eq!(titles_for(&live.projection, "sunrise"), ["Sunrise Drive"]);
    assert_eq!(live.projection.live_len(), 2);
    assert_eq!(live.projection.len(), 3);
    assert_eq!(live.projection.dead_rows(), 1);
    assert_eq!(live.order.len(), 2);
}

#[test]
fn a_removed_row_leaves_search_filter_and_sort() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = library_for(
        &tmp,
        "remove-hides",
        &[
            full_row("/m/A/1.flac", "Sunset Drive", "Aviary", "First", 1, 1),
            full_row("/m/A/2.flac", "Night Bus", "Aviary", "First", 1, 2),
        ],
    );
    let mut live = Live::load(&conn, false);
    let gone = id_of(&conn, "/m/A/2.flac");
    let gone_row = live.index[&gone];
    store::remove_subtree(&conn, std::path::Path::new("/m/A/2.flac")).unwrap();
    live.sync(&conn, &[], &[gone]);

    assert!(titles_for(&live.projection, "night").is_empty());
    assert_eq!(titles_for(&live.projection, "sunset"), ["Sunset Drive"]);
    assert!(!live.projection.search("").contains(&gone_row));
    assert!(!live.projection.filter_genre("Shoegaze").contains(&gone_row));
    let mask = live
        .projection
        .filter_mask(&FilterSet {
            fields: vec![(FilterField::Artist, vec!["Aviary".into()])],
            ids: None,
        })
        .unwrap();
    assert!(!mask[gone_row as usize]);
    assert!(!live.projection.sort_canonical().contains(&gone_row));
    assert!(!live.projection.sort_title().contains(&gone_row));
    assert!(!live.order.contains(&gone_row));
    assert_eq!(live.projection.live_len(), 1);
    assert_eq!(live.projection.dead_fraction(), 0.5);
}

#[test]
fn inserts_land_in_canonical_order() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = library_for(
        &tmp,
        "insert-order",
        &[
            full_row("/m/C/1.flac", "Cedar", "Cormorant", "Third", 1, 1),
            full_row("/m/A/1.flac", "Alder", "Aviary", "First", 1, 1),
        ],
    );
    let mut live = Live::load(&conn, false);

    let fresh = [
        full_row("/m/B/1.flac", "Birch", "Bellwether", "Second", 1, 1),
        full_row("/m/A/2.flac", "Ash", "Aviary", "First", 1, 2),
        full_row("/m/Z/1.flac", "Zelkova", "Zenith", "Fourth", 1, 1),
    ];
    store::insert_batch(&mut conn, &fresh).unwrap();
    let ids: Vec<i64> = fresh.iter().map(|row| id_of(&conn, &row.path)).collect();
    live.sync(&conn, &ids, &[]);

    assert_eq!(live.order, live.projection.sort_canonical());
    let titles: Vec<&str> = live
        .order
        .iter()
        .map(|&row| live.projection.title.get(row as usize))
        .collect();
    assert_eq!(titles, ["Alder", "Ash", "Birch", "Cedar", "Zelkova"]);
}

#[test]
fn a_patched_projection_matches_a_fresh_load() {
    let mut seed = vec![
        full_row("/m/A/1.flac", "Alder", "Aviary", "First", 1, 1),
        full_row("/m/A/2.flac", "Ash", "Aviary", "First", 1, 2),
        full_row("/m/A/3.flac", "Aspen", "Aviary", "First", 2, 1),
        full_row("/m/B/1.flac", "Birch", "Bellwether", "Second", 1, 1),
        full_row("/m/B/2.flac", "Beech", "Bellwether", "Second", 1, 2),
        full_row("/m/C/1.flac", "Cedar", "Cormorant", "Third", 1, 1),
    ];
    seed[3].artist_sort = "Bellwether, The".into();
    seed[3].album_artist_sort = "Bellwether, The".into();
    seed[4].artist_sort = "Bellwether, The".into();
    seed[4].album_artist_sort = "Bellwether, The".into();
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = library_for(&tmp, "patch-equals-load", &seed);
    let mut live = Live::load(&conn, false);

    let played = id_of(&conn, "/m/A/2.flac");
    listens::append(
        &conn,
        &listens::Listen {
            track_id: played,
            played_at: 1_700_000_000,
            title: "Ash".into(),
            artist: "Aviary".into(),
            album: "First".into(),
            genre: "Shoegaze".into(),
            path: "/m/A/2.flac".into(),
        },
    )
    .unwrap();

    let mut edited = full_row("/m/A/1.flac", "Alderwood", "Aviary", "First", 1, 1);
    edited.title_sort = "Alderwood, The".into();
    let mut moved = full_row("/m/C/1.flac", "Cedarwood", "Cormorant", "Third", 1, 1);
    moved.rating = 100;
    moved.year = 1994;
    crate::artist_meta::set(&conn, "Dovetail", "Dovetail, The", "musicbrainz").unwrap();
    crate::artist_meta::set(&conn, "Cormorant", "Cormorant, The", "musicbrainz").unwrap();
    crate::album_meta::set(&conn, "Fourth", "Fourth, The", "romanized").unwrap();
    crate::track_meta::set(&conn, played, "Ash, The", "romanized").unwrap();
    let arrivals = [
        edited,
        moved,
        full_row("/m/D/1.flac", "Dogwood", "Dovetail", "Fourth", 1, 1),
        full_row("/m/D/2.flac", "Douglas", "Dovetail", "Fourth", 1, 2),
    ];
    store::insert_batch(&mut conn, &arrivals).unwrap();
    let changed: Vec<i64> = arrivals
        .iter()
        .map(|row| id_of(&conn, &row.path))
        .chain(std::iter::once(played))
        .collect();
    let gone = vec![id_of(&conn, "/m/B/2.flac"), id_of(&conn, "/m/A/3.flac")];
    store::remove_subtree(&conn, std::path::Path::new("/m/B/2.flac")).unwrap();
    store::remove_subtree(&conn, std::path::Path::new("/m/A/3.flac")).unwrap();
    live.sync(&conn, &changed, &gone);

    let fresh = Projection::load_serial(&conn, false).unwrap();
    let fresh_order = fresh.sort_canonical();
    assert_eq!(live.projection.live_len(), fresh.len());
    assert_eq!(live.order, live.projection.sort_canonical());
    assert_eq!(
        snapshot_all(&live.projection, &live.order),
        snapshot_all(&fresh, &fresh_order)
    );
    assert_eq!(
        titles_for(&live.projection, "wood"),
        titles_for(&fresh, "wood")
    );
    assert_eq!(live.projection.distinct_years(), fresh.distinct_years());
    assert_eq!(
        live.projection
            .search_albums("o")
            .iter()
            .map(|hit| live.projection.albums.strings[hit.album as usize].clone())
            .collect::<Vec<_>>(),
        fresh
            .search_albums("o")
            .iter()
            .map(|hit| fresh.albums.strings[hit.album as usize].clone())
            .collect::<Vec<_>>(),
    );

    let second = [full_row(
        "/m/D/3.flac",
        "Dawn Redwood",
        "Dovetail",
        "Fourth",
        1,
        3,
    )];
    store::insert_batch(&mut conn, &second).unwrap();
    let more = vec![id_of(&conn, "/m/D/3.flac")];
    let also_gone = vec![id_of(&conn, "/m/A/2.flac")];
    store::remove_subtree(&conn, std::path::Path::new("/m/A/2.flac")).unwrap();
    live.sync(&conn, &more, &also_gone);

    let fresh = Projection::load_serial(&conn, false).unwrap();
    let fresh_order = fresh.sort_canonical();
    assert_eq!(
        snapshot_all(&live.projection, &live.order),
        snapshot_all(&fresh, &fresh_order)
    );

    assert!(live.projection.dead_rows() > 0);
    let compacted = Live::load(&conn, false);
    assert_eq!(compacted.projection.dead_rows(), 0);
    assert_eq!(
        snapshot_all(&compacted.projection, &compacted.order),
        snapshot_all(&live.projection, &live.order)
    );
}

#[test]
fn a_patch_keeps_a_folded_library_folded() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = library_for(
        &tmp,
        "patch-folded",
        &[
            full_row("/m/A/1.flac", "Alder", "Aviary", "First", 1, 1),
            full_row("/m/A/2.flac", "Ash", "AVIARY", "First", 1, 2),
        ],
    );
    let mut live = Live::load(&conn, true);
    let symbols = live.projection.artists.strings.len();

    store::insert_batch(
        &mut conn,
        &[full_row("/m/A/3.flac", "Aspen", "aviary", "First", 2, 1)],
    )
    .unwrap();
    let id = id_of(&conn, "/m/A/3.flac");
    live.sync(&conn, &[id], &[]);

    assert_eq!(live.projection.artists.strings.len(), symbols);
    assert_eq!(titles_for(&live.projection, "artist:aviary").len(), 3);
}

#[test]
fn a_patch_matches_an_accented_symbol_without_merging_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = library_for(
        &tmp,
        "patch-accents",
        &[full_row("/m/A/1.flac", "First", "Beyoncé", "B'Day", 1, 1)],
    );
    let mut live = Live::load(&conn, true);
    let symbols = live.projection.artists.strings.len();

    store::insert_batch(
        &mut conn,
        &[full_row("/m/A/2.flac", "Second", "Beyoncé", "B'Day", 1, 2)],
    )
    .unwrap();
    let id = id_of(&conn, "/m/A/2.flac");
    live.sync(&conn, &[id], &[]);
    assert_eq!(live.projection.artists.strings.len(), symbols);

    store::insert_batch(
        &mut conn,
        &[full_row("/m/A/3.flac", "Third", "Beyonce", "B'Day", 1, 3)],
    )
    .unwrap();
    let id = id_of(&conn, "/m/A/3.flac");
    live.sync(&conn, &[id], &[]);
    assert_eq!(live.projection.artists.strings.len(), symbols + 1);

    assert_eq!(titles_for(&live.projection, "artist:beyonce").len(), 3);
}

#[test]
fn the_arena_refuses_an_offset_it_cannot_hold() {
    assert_eq!(Arena::checked_end(0, 5), Some(5));
    assert_eq!(Arena::checked_end(u32::MAX as usize - 5, 5), Some(u32::MAX));
    assert_eq!(Arena::checked_end(u32::MAX as usize - 4, 5), None);
    assert_eq!(Arena::checked_end(usize::MAX, 1), None);

    let mut arena = Arena::default();
    assert!(arena.push("kept"));
    assert!(!arena.fits(u32::MAX as usize));
    assert_eq!(arena.get(0), "kept");
    arena.pop();
    assert_eq!(arena.bytes_len(), 0);
}
#[test]
fn the_order_survives_a_pile_of_ties() {
    let seed: Vec<TrackRow> = (0..30)
        .map(|n| {
            full_row(
                &format!("/m/T/{n}.flac"),
                &format!("Tie {n}"),
                "Twin",
                "Same",
                1,
                1,
            )
        })
        .collect();
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = library_for(&tmp, "order-ties", &seed);
    let mut live = Live::load(&conn, false);

    let mut gone = Vec::new();
    for n in (0..30).step_by(6) {
        let path = format!("/m/T/{n}.flac");
        gone.push(id_of(&conn, &path));
        store::remove_subtree(&conn, std::path::Path::new(&path)).unwrap();
    }
    let arrivals: Vec<TrackRow> = (1..30)
        .step_by(7)
        .map(|n| {
            full_row(
                &format!("/m/T/{n}.flac"),
                &format!("Tie {n} again"),
                "Twin",
                "Same",
                1,
                1,
            )
        })
        .chain((0..3).map(|n| {
            full_row(
                &format!("/m/T/new-{n}.flac"),
                &format!("Fresh {n}"),
                "Twin",
                "Same",
                1,
                1,
            )
        }))
        .collect();
    store::insert_batch(&mut conn, &arrivals).unwrap();
    let changed: Vec<i64> = arrivals.iter().map(|row| id_of(&conn, &row.path)).collect();
    live.sync(&conn, &changed, &gone);

    let mut in_order = live.order.clone();
    in_order.sort_unstable();
    let mut expected: Vec<u32> = (0..live.projection.len() as u32)
        .filter(|&row| !live.projection.is_dead(row))
        .collect();
    expected.sort_unstable();
    assert_eq!(in_order, expected);
    let mut ids: Vec<i64> = live
        .order
        .iter()
        .map(|&row| live.projection.db_id[row as usize])
        .collect();
    ids.sort_unstable();
    let fresh = Projection::load_serial(&conn, false).unwrap();
    let mut want: Vec<i64> = fresh.db_id.clone();
    want.sort_unstable();
    assert_eq!(ids, want);
}

#[test]
fn a_patch_that_moves_a_known_value_rebuilds_the_order() {
    let seed = vec![
        full_row("/m/A/1.flac", "Alder", "Aviary", "First", 1, 1),
        full_row("/m/B/1.flac", "Birch", "Bellwether", "Second", 1, 1),
        full_row("/m/B/2.flac", "Beech", "Bellwether", "Second", 1, 2),
        full_row("/m/B/3.flac", "Bay", "Bellwether", "Second", 1, 3),
        full_row("/m/C/1.flac", "Cedar", "Cormorant", "Third", 1, 1),
        full_row("/m/D/1.flac", "Dogwood", "Dovetail", "Fourth", 1, 1),
    ];
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = library_for(&tmp, "patch-adopts-a-sort-name", &seed);
    let mut live = Live::load(&conn, false);

    let mut edited = full_row("/m/B/2.flac", "Beech", "Bellwether", "Second", 1, 2);
    edited.artist_sort = "Zulu".into();
    edited.album_artist_sort = "Zulu".into();
    store::insert_batch(&mut conn, &[edited]).unwrap();
    live.sync(&conn, &[id_of(&conn, "/m/B/2.flac")], &[]);

    assert_eq!(
        live.order,
        live.projection.sort_canonical(),
        "the order a patch left behind is the order a fresh sort gives"
    );
    let fresh = Projection::load_serial(&conn, false).unwrap();
    assert_eq!(
        snapshot_all(&live.projection, &live.order),
        snapshot_all(&fresh, &fresh.sort_canonical())
    );
}

#[test]
fn only_an_adopted_sort_name_marks_a_patch_reordered() {
    let seed = vec![full_row("/m/A/1.flac", "Alder", "Aviary", "First", 1, 1)];
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = library_for(&tmp, "patch-reordered-flag", &seed);
    let mut live = Live::load(&conn, false);

    store::insert_batch(
        &mut conn,
        &[full_row(
            "/m/D/1.flac",
            "Dogwood",
            "Dovetail",
            "Fourth",
            1,
            1,
        )],
    )
    .unwrap();
    let shard = shard_for_ids(&conn, &[id_of(&conn, "/m/D/1.flac")], false).unwrap();
    let patch = live
        .projection
        .apply_upserts(shard, &live.index, &HashMap::new(), &HashMap::new())
        .expect("the shard fits");
    assert!(!patch.reordered);
    live.order = live.projection.patch_order(&live.order, &patch);
    for &row in &patch.added {
        live.index.insert(live.projection.db_id[row as usize], row);
    }

    let mut edited = full_row("/m/D/1.flac", "Dogwood", "Dovetail", "Fourth", 1, 1);
    edited.artist_sort = "Dovetail, The".into();
    edited.album_artist_sort = "Dovetail, The".into();
    store::insert_batch(&mut conn, &[edited]).unwrap();
    let shard = shard_for_ids(&conn, &[id_of(&conn, "/m/D/1.flac")], false).unwrap();
    let patch = live
        .projection
        .apply_upserts(shard, &live.index, &HashMap::new(), &HashMap::new())
        .expect("the shard fits");
    assert!(patch.reordered);
}

#[test]
fn tied_sort_keys_hold_their_places_when_the_table_grows() {
    for n in [2usize, 50, 500, 5000, 50000] {
        let mut table = SymTable {
            strings: Vec::new(),
            lower: Vec::new(),
            sort: Vec::new(),
            sort_lower: Vec::new(),
            elsewhere: Vec::new(),
            parts: HashMap::new(),
        };
        for i in 0..n {
            table.push_symbol(&format!("Name{i:06}"), "");
            table.push_symbol(&format!("name{i:06}"), "");
        }
        let before = Projection::ranks(&table);
        table.push_symbol("Name000123-arrival", "");
        let after = Projection::ranks(&table);
        let swaps = (0..n)
            .filter(|i| (before[2 * i] < before[2 * i + 1]) != (after[2 * i] < after[2 * i + 1]))
            .count();
        assert_eq!(
            swaps, 0,
            "{swaps} ties swapped when the table grew, at {n} pairs"
        );
    }
}

#[test]
fn a_patch_carries_the_sort_names_the_meta_tables_hold() {
    let seed = vec![
        full_row("/m/A/1.flac", "Alder", "Aviary", "First", 1, 1),
        full_row("/m/A/2.flac", "Ash", "Aviary", "First", 1, 2),
    ];
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = library_for(&tmp, "patch-keeps-meta-sorts", &seed);
    let one = id_of(&conn, "/m/A/1.flac");
    crate::track_meta::set(&conn, one, "Romanized Alder", "romanized").unwrap();
    crate::artist_meta::set(&conn, "Dovetail", "Dovetail, The", "musicbrainz").unwrap();
    crate::album_meta::set(&conn, "Fourth", "Fourth, The", "romanized").unwrap();

    let mut live = Live::load(&conn, false);
    assert_eq!(
        live.projection.title_sort(live.index[&one] as usize),
        "Romanized Alder"
    );

    store::insert_batch(
        &mut conn,
        &[full_row("/m/A/1.flac", "Alder", "Aviary", "First", 1, 1)],
    )
    .unwrap();
    let one = id_of(&conn, "/m/A/1.flac");
    live.sync(&conn, &[one], &[]);
    assert_eq!(
        live.projection.title_sort(live.index[&one] as usize),
        "Romanized Alder",
        "a patched row kept the sort title the library looked up"
    );

    store::insert_batch(
        &mut conn,
        &[full_row(
            "/m/D/1.flac",
            "Dogwood",
            "Dovetail",
            "Fourth",
            1,
            1,
        )],
    )
    .unwrap();
    let four = id_of(&conn, "/m/D/1.flac");
    live.sync(&conn, &[four], &[]);
    let row = live.index[&four] as usize;
    assert_eq!(
        live.projection
            .album_artists
            .sort_name(live.projection.album_artist[row] as usize),
        "Dovetail, The"
    );
    assert_eq!(
        live.projection
            .albums
            .sort_name(live.projection.album[row] as usize),
        "Fourth, The"
    );

    let fresh = Projection::load_serial(&conn, false).unwrap();
    assert_eq!(
        snapshot_all(&live.projection, &live.order),
        snapshot_all(&fresh, &fresh.sort_canonical())
    );
}

#[test]
fn a_shard_reads_a_repeated_id_once() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = library_for(
        &tmp,
        "shard-dedups-ids",
        &[full_row("/m/A/1.flac", "Alder", "Aviary", "First", 1, 1)],
    );
    let one = id_of(&conn, "/m/A/1.flac");
    let shard = shard_for_ids(&conn, &[one, one, one], false).unwrap();
    assert_eq!(shard.ids(), [one]);
}

fn commented(path: &str, title: &str, comment: &str) -> TrackRow {
    let mut row = track(path, title, "Aviary", 2001);
    row.comment = comment.into();
    row
}

fn comment_library(
    tmp: &tempfile::TempDir,
    name: &str,
) -> (std::path::PathBuf, rusqlite::Connection) {
    sorted_library(
        tmp,
        name,
        &[
            commented("/m/1.flac", "One", "P_dnb, P_chill"),
            commented("/m/2.flac", "Two", "P_dnb"),
            commented("/m/3.flac", "Three", ""),
            commented("/m/4.flac", "Four", "Ripped from vinyl"),
        ],
    )
}

#[test]
fn a_library_without_comments_carries_no_comment_column() {
    let tmp = tempfile::tempdir().unwrap();
    let (db, conn) = sorted_library(
        &tmp,
        "comment-absent",
        &[
            track("/m/1.mp3", "One", "Alpha", 2000),
            track("/m/2.mp3", "Two", "Beta", 2001),
        ],
    );
    for p in [
        Projection::load_serial(&conn, false).unwrap(),
        Projection::load_parallel(&db, 2, false).unwrap(),
    ] {
        assert!(p.comment.is_none());
        assert_eq!(p.comments.strings, [""]);
        assert_eq!(p.resolve(0).comment, "");
        assert!(titles_for(&p, "comment:one").is_empty());
        assert_eq!(titles_for(&p, "-comment").len(), 2);
    }
}

#[test]
fn comments_intern_into_one_column_when_any_row_has_one() {
    let tmp = tempfile::tempdir().unwrap();
    let (db, conn) = comment_library(&tmp, "comment-interned");
    for p in [
        Projection::load_serial(&conn, false).unwrap(),
        Projection::load_parallel(&db, 2, false).unwrap(),
    ] {
        assert!(p.comment.is_some());
        let mut table = p.comments.strings.clone();
        table.sort();
        assert_eq!(table, ["", "P_dnb", "P_dnb, P_chill", "Ripped from vinyl"]);

        let one = (0..p.len()).find(|&i| p.title.get(i) == "One").unwrap();
        assert_eq!(p.resolve(one as u32).comment, "P_dnb, P_chill");
    }
}

#[test]
fn a_folded_library_interns_comment_casings_together() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = sorted_library(
        &tmp,
        "comment-folded",
        &[
            commented("/m/1.flac", "One", "P_dnb"),
            commented("/m/2.flac", "Two", "P_dnb"),
            commented("/m/3.flac", "Three", "p_DNB"),
        ],
    );
    let p = Projection::load_serial(&conn, true).unwrap();
    assert_eq!(p.comments.strings, ["P_dnb"]);

    let exact = Projection::load_serial(&conn, false).unwrap();
    assert_eq!(exact.comments.strings.len(), 2);
}

#[test]
fn only_a_pinned_term_reaches_the_comment() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = comment_library(&tmp, "comment-pinned");
    let p = Projection::load_serial(&conn, false).unwrap();

    assert!(
        titles_for(&p, "dnb").is_empty(),
        "a bare word skips comments"
    );
    assert!(titles_for(&p, "vinyl").is_empty());

    let mut hits = titles_for(&p, "comment:p_dnb");
    hits.sort();
    assert_eq!(hits, ["One", "Two"]);
    assert_eq!(titles_for(&p, "comment:chill"), ["One"]);
    assert_eq!(titles_for(&p, r#"comment:"from vinyl""#), ["Four"]);

    assert_eq!(titles_for(&p, "-comment"), ["Three"]);
    let mut rest = titles_for(&p, "-comment:dnb");
    rest.sort();
    assert_eq!(rest, ["Four", "Three"]);
}

#[test]
fn a_plain_row_list_never_matches_a_comment_pin() {
    let fields = TrackFields {
        db_id: Some(1),
        title: "dnb",
        artist: "",
        album_artist: "",
        album: "",
        genre: "",
        year: 0,
        codec: "",
        path: "/m/1.flac",
        source: "local",
    };
    assert!(track_matches(&parse_query("dnb"), &fields));
    assert!(!track_matches(&parse_query("comment:dnb"), &fields));
    assert!(!track_matches(&parse_query("-comment"), &fields));
}

#[test]
fn the_comment_column_sorts_by_comment() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = comment_library(&tmp, "comment-sort");
    let p = Projection::load_serial(&conn, false).unwrap();
    let view: Vec<u32> = (0..p.len() as u32).collect();
    let titles =
        |order: Vec<u32>| -> Vec<&str> { order.iter().map(|&i| p.title.get(i as usize)).collect() };

    assert_eq!(
        titles(p.sort_view(&view, SortKey::Comment, false)),
        ["Two", "One", "Four", "Three"]
    );
    assert_eq!(
        titles(p.sort_view(&view, SortKey::Comment, true)),
        ["Four", "One", "Two", "Three"]
    );
}

#[test]
fn a_comment_pick_takes_one_item_of_the_list() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = comment_library(&tmp, "comment-filter");
    let p = Projection::load_serial(&conn, false).unwrap();
    let picked = |value: &str| -> Vec<&str> {
        let mut filter = FilterSet::default();
        filter.toggle(FilterField::Comment, value);
        let mask = p.filter_mask(&filter).unwrap();
        let mut titles: Vec<&str> = (0..p.len())
            .filter(|&i| mask[i])
            .map(|i| p.title.get(i))
            .collect();
        titles.sort();
        titles
    };

    assert_eq!(picked("P_dnb"), ["One", "Two"]);
    assert_eq!(picked("P_chill"), ["One"]);
    assert!(picked("P_d").is_empty(), "a pick is a whole item");
    assert_eq!(picked(""), ["Three"]);
}

#[test]
fn comment_items_split_on_commas_and_semicolons() {
    assert_eq!(
        comment_items(" P_dnb, P_chill;P_live ,, ").collect::<Vec<_>>(),
        ["P_dnb", "P_chill", "P_live"]
    );
    assert!(comment_has("P_dnb, P_chill", "p_chill", true));
    assert!(!comment_has("P_dnb, P_chill", "p_chill", false));
    assert!(comment_has("", "", false));
    assert!(!comment_has("P_dnb", "", false));
}

#[test]
fn a_patch_turns_the_comment_column_on() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = library_for(
        &tmp,
        "comment-patch",
        &[
            full_row("/m/A/1.flac", "Alder", "Aviary", "First", 1, 1),
            full_row("/m/A/2.flac", "Ash", "Aviary", "First", 1, 2),
        ],
    );
    let mut live = Live::load(&conn, false);
    assert!(live.projection.comment.is_none());

    let mut tagged = full_row("/m/A/2.flac", "Ash", "Aviary", "First", 1, 2);
    tagged.comment = "P_dnb".into();
    let arrival = full_row("/m/A/3.flac", "Aspen", "Aviary", "First", 1, 3);
    store::insert_batch(&mut conn, &[tagged, arrival]).unwrap();
    let changed = vec![id_of(&conn, "/m/A/2.flac"), id_of(&conn, "/m/A/3.flac")];
    live.sync(&conn, &changed, &[]);

    assert!(live.projection.comment.is_some());
    assert_eq!(titles_for(&live.projection, "comment:dnb"), ["Ash"]);
    assert_eq!(titles_for(&live.projection, "-comment").len(), 2);

    let fresh = Projection::load_serial(&conn, false).unwrap();
    assert_eq!(
        snapshot_all(&live.projection, &live.order),
        snapshot_all(&fresh, &fresh.sort_canonical())
    );
}

fn composed(path: &str, title: &str, composer: &str) -> TrackRow {
    let mut row = track(path, title, "Aviary", 2001);
    row.composer = composer.into();
    row
}

#[test]
fn composers_intern_into_a_column_only_when_any_row_has_one() {
    let tmp = tempfile::tempdir().unwrap();
    let (db, conn) = sorted_library(
        &tmp,
        "composer-absent",
        &[track("/m/1.mp3", "One", "Alpha", 2000)],
    );
    let p = Projection::load_serial(&conn, false).unwrap();
    assert!(p.composer.is_none());
    assert_eq!(p.resolve(0).composer, "");
    drop((db, conn));

    let (db, conn) = sorted_library(
        &tmp,
        "composer-sorted",
        &[
            composed("/m/1.flac", "One", "Mozart"),
            composed("/m/2.flac", "Two", ""),
            composed("/m/3.flac", "Three", "Bach; Telemann"),
        ],
    );
    for p in [
        Projection::load_serial(&conn, false).unwrap(),
        Projection::load_parallel(&db, 2, false).unwrap(),
    ] {
        assert!(p.composer.is_some());
        let view: Vec<u32> = (0..p.len() as u32).collect();
        let titles = |order: Vec<u32>| -> Vec<String> {
            order
                .iter()
                .map(|&i| p.title.get(i as usize).to_string())
                .collect()
        };
        assert_eq!(
            titles(p.sort_view(&view, SortKey::Composer, false)),
            ["Three", "One", "Two"]
        );
        let one = (0..p.len()).find(|&i| p.title.get(i) == "Three").unwrap();
        assert_eq!(p.resolve(one as u32).composer, "Bach; Telemann");
    }
}

#[test]
fn composer_names_split_each_string_and_sort_the_names() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(
        &mut conn,
        &[
            composed("/m/1.flac", "One", "Telemann; bach"),
            composed("/m/2.flac", "Two", ""),
            composed("/m/3.flac", "Three", "Bach"),
            composed("/m/4.flac", "Four", " ; Bach;Bach "),
        ],
    )
    .unwrap();

    let names_of = |p: &Projection, title: &str| -> Vec<String> {
        let row = (0..p.len()).find(|&i| p.title.get(i) == title).unwrap();
        let table = p.composer_names();
        let mut names: Vec<String> = table.of[p.composer_sym(row) as usize]
            .iter()
            .map(|&at| table.names[at as usize].clone())
            .collect();
        names.sort();
        names
    };

    let exact = Projection::load_serial(&conn, false).unwrap();
    assert_eq!(
        exact.composer_names().names,
        ["", "bach", "Bach", "Telemann"]
    );
    assert_eq!(names_of(&exact, "One"), ["Telemann", "bach"]);
    assert_eq!(
        names_of(&exact, "Two"),
        [""],
        "no composer is the empty name"
    );
    assert_eq!(
        names_of(&exact, "Four"),
        ["Bach"],
        "separators alone and repeats fold away"
    );

    let folded = Projection::load_serial(&conn, true).unwrap();
    assert_eq!(
        folded.composer_names().names.len(),
        3,
        "bach and Bach are one name"
    );
    assert_eq!(names_of(&folded, "One").len(), 2);
}

fn composer_library(
    tmp: &tempfile::TempDir,
    name: &str,
) -> (std::path::PathBuf, rusqlite::Connection) {
    sorted_library(
        tmp,
        name,
        &[
            composed("/m/1.flac", "One", "Johann Sebastian Bach"),
            composed("/m/2.flac", "Two", "Clara Schumann; Robert Schumann"),
            composed("/m/3.flac", "Three", ""),
            composed("/m/4.flac", "Bach Remixed", ""),
        ],
    )
}

/// A saved smart playlist's bare words have to keep matching the tracks they did.
#[test]
fn a_plain_word_skips_the_composer() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = composer_library(&tmp, "composer-plain");
    let p = Projection::load_serial(&conn, true).unwrap();

    assert_eq!(titles_for(&p, "bach"), ["Bach Remixed"]);
    assert!(titles_for(&p, "robert").is_empty());
}

#[test]
fn the_composer_pin_reads_the_composer_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = composer_library(&tmp, "composer-pinned");
    let p = Projection::load_serial(&conn, true).unwrap();

    assert_eq!(titles_for(&p, "composer:bach"), ["One"]);
    assert_eq!(titles_for(&p, r#"composer:"clara schumann""#), ["Two"]);

    let mut absent = titles_for(&p, "-composer");
    absent.sort();
    assert_eq!(absent, ["Bach Remixed", "Three"]);
    let mut rest = titles_for(&p, "-composer:schumann");
    rest.sort();
    assert_eq!(rest, ["Bach Remixed", "One", "Three"]);
}

#[test]
fn a_library_without_composers_answers_the_pin_with_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = sorted_library(
        &tmp,
        "composer-none",
        &[track("/m/1.mp3", "One", "Alpha", 2000)],
    );
    let p = Projection::load_serial(&conn, true).unwrap();

    assert!(titles_for(&p, "composer:alpha").is_empty());
    assert_eq!(titles_for(&p, "-composer"), ["One"]);
    assert_eq!(titles_for(&p, "alpha"), ["One"]);
}

#[test]
fn a_composer_pick_matches_one_name_of_a_pair() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = composer_library(&tmp, "composer-pick");
    let p = Projection::load_serial(&conn, true).unwrap();
    let picked = |value: &str| -> Vec<String> {
        let mut filter = FilterSet::default();
        filter.toggle(FilterField::Composer, value);
        let mask = p.filter_mask(&filter).unwrap();
        let mut titles: Vec<String> = (0..p.len())
            .filter(|&i| mask[i])
            .map(|i| p.title.get(i).to_string())
            .collect();
        titles.sort();
        titles
    };

    assert_eq!(picked("robert schumann"), ["Two"]);
    assert!(picked("Schumann").is_empty(), "a pick is a whole name");
    assert_eq!(picked(""), ["Bach Remixed", "Three"]);
}

#[test]
fn a_filter_saved_before_composer_reads_as_it_did() {
    let saved = r#"{"fields":[["Comment",["P_dnb"]],["Genre",["Rock"]]],"ids":null}"#;
    let filter: FilterSet = serde_json::from_str(saved).unwrap();
    assert_eq!(filter.values(FilterField::Comment), ["P_dnb"]);
    assert_eq!(filter.values(FilterField::Genre), ["Rock"]);

    let mut composed = FilterSet::default();
    composed.toggle(FilterField::Composer, "Hildegard");
    let json = serde_json::to_string(&composed).unwrap();
    assert!(json.contains(r#"["Composer",["Hildegard"]]"#), "{json}");
    assert_eq!(serde_json::from_str::<FilterSet>(&json).unwrap(), composed);
}

#[test]
fn a_plain_row_list_never_matches_a_composer_pin() {
    let fields = TrackFields {
        db_id: Some(1),
        title: "bach",
        artist: "",
        album_artist: "",
        album: "",
        genre: "",
        year: 0,
        codec: "",
        path: "/m/1.flac",
        source: "local",
    };
    assert!(!track_matches(&parse_query("composer:bach"), &fields));
    assert!(!track_matches(&parse_query("-composer"), &fields));
}

#[test]
fn an_edit_patches_the_composer_column_on_without_a_rescan() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = library_for(
        &tmp,
        "composer-patch",
        &[full_row("/m/A/1.flac", "Alder", "Aviary", "First", 1, 1)],
    );
    let mut live = Live::load(&conn, false);
    assert!(live.projection.composer.is_none());

    let id = id_of(&conn, "/m/A/1.flac");
    let change = crate::writer::Change {
        field: crate::writer::Field::Composer,
        value: Some("Hildegard".into()),
    };
    store::apply_changes(&conn, id, &[change]).unwrap();
    live.sync(&conn, &[id], &[]);

    let p = &live.projection;
    let row = (0..p.len())
        .find(|&i| p.db_id[i] == id && !p.is_dead(i as u32))
        .unwrap();
    assert_eq!(p.resolve(row as u32).composer, "Hildegard");
}

#[test]
fn file_names_sort_folded_and_numbered_and_take_in_an_upsert() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = library_for(
        &tmp,
        "file-names",
        &[
            full_row("/m/A/track10.flac", "Ten", "Aviary", "First", 1, 10),
            full_row("/m/B/Track2.flac", "Two", "Aviary", "First", 1, 2),
            full_row("/m/A/track1.flac", "One", "Aviary", "First", 1, 1),
        ],
    );
    let mut live = Live::load(&conn, false);
    let by_name = |p: &Projection| -> Vec<String> {
        p.order_rows(
            &p.browse_rows(),
            &crate::order::Order::by(SortKey::FileName, false),
        )
        .into_iter()
        .map(|row| p.resolve(row).title.to_string())
        .collect()
    };
    assert_eq!(by_name(&live.projection), ["One", "Two", "Ten"]);

    store::insert_batch(
        &mut conn,
        &[full_row(
            "/m/C/track3.flac",
            "Three",
            "Aviary",
            "First",
            1,
            3,
        )],
    )
    .unwrap();
    let id = id_of(&conn, "/m/C/track3.flac");
    live.sync(&conn, &[id], &[]);

    assert_eq!(by_name(&live.projection), ["One", "Two", "Three", "Ten"]);
}

const PLUGIN: &str = "plugin:sorts";

fn sorted_plugin_track(
    key: &str,
    artist: &str,
    album: &str,
    sort: &str,
) -> crate::members::PluginTrack {
    crate::members::PluginTrack {
        key: key.into(),
        title: key.into(),
        artist: artist.into(),
        album: album.into(),
        details: Box::new(crate::members::Details {
            artist_sort: Some(sort.into()),
            album_sort: Some(sort.into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn plugin_ids(conn: &rusqlite::Connection) -> Vec<i64> {
    let mut stmt = conn
        .prepare("SELECT id FROM tracks WHERE source = ?1 ORDER BY id")
        .unwrap();
    stmt.query_map([PLUGIN], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn sort_of<'a>(table: &'a SymTable, name: &str) -> &'a str {
    let sym = table.strings.iter().position(|s| s == name).unwrap();
    table.sort_name(sym)
}

// Every way the library builds its tables: whole, in shards, and patched in after a local load.
fn each_build(
    db: &std::path::Path,
    conn: &mut rusqlite::Connection,
    add: impl Fn(&mut rusqlite::Connection),
) -> Vec<Projection> {
    builds(db, conn, false, add)
}

fn builds(
    db: &std::path::Path,
    conn: &mut rusqlite::Connection,
    fold: bool,
    add: impl Fn(&mut rusqlite::Connection),
) -> Vec<Projection> {
    let mut live = Live::load(conn, fold);
    add(conn);
    live.sync(conn, &plugin_ids(conn), &[]);

    vec![
        Projection::load_serial(conn, fold).unwrap(),
        Projection::load_parallel(db, 2, fold).unwrap(),
        live.projection,
    ]
}

fn shown<'a>(table: &'a SymTable, name: &str) -> &'a str {
    let folded = name.to_lowercase();
    let mut found = table.strings.iter().filter(|s| s.to_lowercase() == folded);
    let first = found.next().unwrap();
    assert!(found.next().is_none(), "{name} folds to one symbol");
    first
}

fn cased_plugin_track(key: &str, artist: &str, genre: &str) -> crate::members::PluginTrack {
    crate::members::PluginTrack {
        key: key.into(),
        title: key.into(),
        artist: artist.into(),
        genre: genre.into(),
        ..Default::default()
    }
}

#[test]
fn a_plugin_sort_name_never_reorders_a_local_artist() {
    let bach = track("/m/1.flac", "Air", "Bach", 1990);
    let mut abba = track("/m/2.flac", "Waterloo", "Abba", 1974);
    abba.artist_sort = "ABBA".into();
    let tmp = tempfile::tempdir().unwrap();
    let (db, mut conn) = sorted_library(&tmp, "plugin-sorts-local-artist", &[bach, abba]);
    crate::artist_meta::set(
        &conn,
        "Bach",
        "Bach, Johann Sebastian",
        crate::artist_meta::USER,
    )
    .unwrap();
    let served = track("song-1", "Song", "Served", 2001);
    store::upsert_source_rows(&mut conn, "subsonic:home", &[served]).unwrap();

    let builds = each_build(&db, &mut conn, |conn| {
        let mut tracks = vec![
            sorted_plugin_track("b", "Bach", "", "000"),
            sorted_plugin_track("s", "Served", "", "000"),
        ];
        tracks.extend((0..5).map(|i| sorted_plugin_track(&format!("a{i}"), "Abba", "", "zzz")));
        crate::members::set_collection(conn, PLUGIN, "all", &tracks).unwrap();
    });
    for p in builds {
        assert_eq!(sort_of(&p.artists, "Bach"), "Bach, Johann Sebastian");
        assert_eq!(
            sort_of(&p.artists, "Served"),
            "",
            "a music server's name is the user's too"
        );
        assert_eq!(
            sort_of(&p.artists, "Abba"),
            "ABBA",
            "five plugin rows don't outvote one file"
        );
    }
}

#[test]
fn a_plugin_album_sort_name_leaves_a_local_album_of_that_name() {
    let mut hits = track("/m/1.flac", "One", "Local", 2001);
    hits.album = "Greatest Hits".into();
    let tmp = tempfile::tempdir().unwrap();
    let (db, mut conn) = sorted_library(&tmp, "plugin-sorts-local-album", &[hits]);

    let builds = each_build(&db, &mut conn, |conn| {
        let track = sorted_plugin_track("g", "Remote", "Greatest Hits", "000");
        crate::members::set_collection(conn, PLUGIN, "all", &[track]).unwrap();
    });
    for p in builds {
        assert_eq!(sort_of(&p.albums, "Greatest Hits"), "");
    }
}

#[test]
fn a_name_only_a_plugin_has_takes_its_sort_name_unless_the_meta_table_has_one() {
    let tmp = tempfile::tempdir().unwrap();
    let (db, mut conn) = sorted_library(
        &tmp,
        "plugin-sorts-own-name",
        &[track("/m/1.flac", "One", "Local", 2001)],
    );
    crate::artist_meta::set(&conn, "Named", "Named, The", crate::artist_meta::USER).unwrap();

    let builds = each_build(&db, &mut conn, |conn| {
        let tracks = [
            sorted_plugin_track("p", "Plugins", "Plugged", "Plugins, The"),
            sorted_plugin_track("n", "Named", "", "000"),
        ];
        crate::members::set_collection(conn, PLUGIN, "all", &tracks).unwrap();
    });
    for p in builds {
        assert_eq!(sort_of(&p.artists, "Plugins"), "Plugins, The");
        assert_eq!(sort_of(&p.albums, "Plugged"), "Plugins, The");
        assert_eq!(sort_of(&p.artists, "Named"), "Named, The");
    }
}

#[test]
fn a_row_only_a_playlist_mirror_holds_votes_like_any_plugin_row() {
    let tmp = tempfile::tempdir().unwrap();
    let (db, mut conn) = sorted_library(
        &tmp,
        "plugin-sorts-mirror",
        &[track("/m/1.flac", "Air", "Bach", 1990)],
    );

    let builds = each_build(&db, &mut conn, |conn| {
        let tracks = [
            sorted_plugin_track("b", "Bach", "", "000"),
            sorted_plugin_track("m", "Mirrored", "", "Mirrored, The"),
        ];
        crate::members::pick(conn, PLUGIN, &tracks).unwrap();
    });
    for p in builds {
        assert_eq!(sort_of(&p.artists, "Bach"), "");
        assert_eq!(sort_of(&p.artists, "Mirrored"), "Mirrored, The");
    }
}

#[test]
fn a_local_row_takes_a_name_over_from_a_plugin_in_a_patch() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = sorted_library(
        &tmp,
        "plugin-sorts-taken-over",
        &[track("/m/1.flac", "One", "Local", 2001)],
    );
    let listed = sorted_plugin_track("b", "Bach", "", "000");
    crate::members::set_collection(&mut conn, PLUGIN, "all", &[listed]).unwrap();
    let mut live = Live::load(&conn, false);
    assert_eq!(sort_of(&live.projection.artists, "Bach"), "000");

    store::insert_batch(&mut conn, &[track("/m/2.flac", "Air", "Bach", 1990)]).unwrap();
    live.sync(&conn, &[id_of(&conn, "/m/2.flac")], &[]);

    assert_eq!(sort_of(&live.projection.artists, "Bach"), "");
    let fresh = Projection::load_serial(&conn, false).unwrap();
    assert_eq!(sort_of(&fresh.artists, "Bach"), "");
}

#[test]
fn plugin_rows_never_recase_a_local_name() {
    let mut bach = track("/m/1.flac", "Air", "Bach", 1990);
    bach.genre = "Baroque".into();
    let tmp = tempfile::tempdir().unwrap();
    let (db, mut conn) = sorted_library(&tmp, "plugin-casing-local", &[bach]);

    let built = builds(&db, &mut conn, true, |conn| {
        let tracks: Vec<_> = (0..5)
            .map(|i| cased_plugin_track(&format!("b{i}"), "BACH", "BAROQUE"))
            .collect();
        crate::members::set_collection(conn, PLUGIN, "all", &tracks).unwrap();
    });
    for p in built {
        assert_eq!(shown(&p.artists, "bach"), "Bach");
        assert_eq!(shown(&p.genres, "baroque"), "Baroque");
    }
}

#[test]
fn a_name_only_plugins_carry_takes_their_majority_casing() {
    let tmp = tempfile::tempdir().unwrap();
    let (db, mut conn) = sorted_library(
        &tmp,
        "plugin-casing-own",
        &[track("/m/1.flac", "One", "Local", 2001)],
    );

    let built = builds(&db, &mut conn, true, |conn| {
        // The first row seen is the minority, so the pick has to come from the plugins' votes.
        let tracks = [
            cased_plugin_track("a", "THE BAND", ""),
            cased_plugin_track("b", "The Band", ""),
            cased_plugin_track("c", "The Band", ""),
        ];
        crate::members::set_collection(conn, PLUGIN, "all", &tracks).unwrap();
    });
    for p in built {
        assert_eq!(shown(&p.artists, "the band"), "The Band");
    }
}

#[test]
fn a_local_row_takes_a_names_casing_over_in_a_patch() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = sorted_library(
        &tmp,
        "plugin-casing-taken-over",
        &[track("/m/1.flac", "One", "Local", 2001)],
    );
    let tracks: Vec<_> = (0..3)
        .map(|i| cased_plugin_track(&format!("b{i}"), "BACH", "BAROQUE"))
        .collect();
    crate::members::set_collection(&mut conn, PLUGIN, "all", &tracks).unwrap();
    let mut live = Live::load(&conn, true);
    assert_eq!(shown(&live.projection.artists, "bach"), "BACH");

    let mut bach = track("/m/2.flac", "Air", "Bach", 1990);
    bach.genre = "Baroque".into();
    store::insert_batch(&mut conn, &[bach]).unwrap();
    live.sync(&conn, &[id_of(&conn, "/m/2.flac")], &[]);

    let fresh = Projection::load_serial(&conn, true).unwrap();
    for p in [&live.projection, &fresh] {
        assert_eq!(shown(&p.artists, "bach"), "Bach");
        assert_eq!(shown(&p.genres, "baroque"), "Baroque");
    }
    assert_eq!(live.order, live.projection.sort_canonical());
}

fn first_released(path: &str, title: &str, year: u16, original: (u16, u8, u8)) -> TrackRow {
    let mut row = track(path, title, "Aviary", year);
    row.original_date = crate::year::Date {
        year: original.0,
        month: original.1,
        day: original.2,
    };
    row
}

#[test]
fn original_dates_take_a_column_only_when_any_row_has_one() {
    let tmp = tempfile::tempdir().unwrap();
    let (db, conn) = sorted_library(
        &tmp,
        "original-absent",
        &[track("/m/1.mp3", "One", "Alpha", 2000)],
    );
    let p = Projection::load_serial(&conn, false).unwrap();
    assert!(!p.has_original_dates());
    assert_eq!(
        p.original_or_own(0).year,
        2000,
        "the track's own date stands in"
    );
    drop((db, conn));

    let (db, conn) = sorted_library(
        &tmp,
        "original-sorted",
        &[
            first_released("/m/1.flac", "Reissue", 2010, (1977, 5, 25)),
            first_released("/m/2.flac", "Undated", 0, (0, 0, 0)),
            first_released("/m/3.flac", "Own", 1985, (0, 0, 0)),
            first_released("/m/4.flac", "March", 1990, (1985, 3, 0)),
        ],
    );
    for p in [
        Projection::load_serial(&conn, false).unwrap(),
        Projection::load_parallel(&db, 2, false).unwrap(),
    ] {
        assert!(p.has_original_dates());
        let view: Vec<u32> = (0..p.len() as u32).collect();
        let titles = |order: Vec<u32>| -> Vec<String> {
            order
                .iter()
                .map(|&i| p.title.get(i as usize).to_string())
                .collect()
        };

        assert_eq!(
            titles(p.sort_view(&view, SortKey::OriginalYear, false)),
            ["Reissue", "Own", "March", "Undated"],
            "a track with no original date goes by its own"
        );
        assert_eq!(
            titles(p.sort_view(&view, SortKey::Year, false)),
            ["Own", "March", "Reissue", "Undated"],
            "and the year sort doesn't change"
        );

        assert_eq!(titles_for(&p, "originalyear:1977"), ["Reissue"]);
        assert_eq!(
            titles_for(&p, "originalyear:1985"),
            ["March"],
            "a search goes by the tag alone"
        );

        let reissue = (0..p.len()).find(|&i| p.title.get(i) == "Reissue").unwrap();
        assert_eq!(
            p.resolve(reissue as u32).original_date,
            crate::year::Date {
                year: 1977,
                month: 5,
                day: 25
            }
        );
    }
}

#[test]
fn an_upsert_with_the_first_original_date_grows_the_column() {
    let seed = vec![full_row("/m/A/1.flac", "Alder", "Aviary", "First", 1, 1)];
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = library_for(&tmp, "original-upsert", &seed);
    let mut live = Live::load(&conn, false);
    assert!(!live.projection.has_original_dates());

    let mut dated = full_row("/m/B/1.flac", "Beech", "Bellwether", "Second", 1, 1);
    dated.original_date = crate::year::Date {
        year: 1968,
        month: 0,
        day: 0,
    };
    store::insert_batch(&mut conn, &[dated]).unwrap();
    live.sync(&conn, &[id_of(&conn, "/m/B/1.flac")], &[]);

    assert!(live.projection.has_original_dates());
    let beech = (0..live.projection.len())
        .find(|&i| live.projection.title.get(i) == "Beech")
        .unwrap();
    assert_eq!(live.projection.original_date(beech).year, 1968);
    let alder = (0..live.projection.len())
        .find(|&i| live.projection.title.get(i) == "Alder")
        .unwrap();
    assert_eq!(live.projection.original_date(alder).year, 0);
}

fn labelled(path: &str, title: &str, label: &str, remixer: &str) -> TrackRow {
    let mut row = track(path, title, "Aviary", 2000);
    row.text_tags.set(crate::text_tags::TextTag::Label, label);
    row.text_tags
        .set(crate::text_tags::TextTag::Remixer, remixer);
    row
}

#[test]
fn a_text_tag_takes_a_column_only_when_any_row_has_a_value() {
    use crate::text_tags::TextTag;

    let tmp = tempfile::tempdir().unwrap();
    let (db, conn) = sorted_library(
        &tmp,
        "text-absent",
        &[track("/m/1.mp3", "One", "Alpha", 2000)],
    );
    let p = Projection::load_serial(&conn, false).unwrap();
    for tag in TextTag::SHOWN {
        assert!(!p.has_text(tag), "{tag:?}");
        assert_eq!(p.text(tag, 0), "");
    }
    drop((db, conn));

    // Two shards, and only the second has values: the first's rows fill in empty.
    let (db, conn) = sorted_library(
        &tmp,
        "text-sorted",
        &[
            labelled("/m/1.flac", "Plain", "", ""),
            labelled("/m/2.flac", "Bare", "", ""),
            labelled("/m/3.flac", "Warp", "Warp", ""),
            labelled("/m/4.flac", "Both", "Ninja Tune; Warp", "Kim"),
        ],
    );
    for p in [
        Projection::load_serial(&conn, false).unwrap(),
        Projection::load_parallel(&db, 2, false).unwrap(),
    ] {
        assert!(p.has_text(TextTag::Label));
        assert!(p.has_text(TextTag::Remixer));
        assert!(!p.has_text(TextTag::Work), "an untagged tag stays absent");

        let titles = |rows: Vec<u32>| -> Vec<String> {
            rows.iter()
                .map(|&i| p.title.get(i as usize).to_string())
                .collect()
        };
        let view: Vec<u32> = (0..p.len() as u32).collect();
        assert_eq!(
            titles(p.sort_view(&view, SortKey::Label, false)),
            ["Both", "Warp", "Plain", "Bare"],
            "whole values in order, the unlabelled last"
        );

        let mut found = titles(p.search("label:warp"));
        found.sort();
        assert_eq!(found, ["Both", "Warp"]);
        assert_eq!(titles(p.search("remixer:kim")), ["Both"]);

        let both = (0..p.len() as u32)
            .find(|&row| p.title.get(row as usize) == "Both")
            .unwrap();
        let view = p.resolve(both);
        assert_eq!(
            view.texts[TextTag::Label.slot().unwrap()],
            "Ninja Tune; Warp"
        );

        let mut filter = FilterSet::default();
        filter.toggle(FilterField::Label, "Warp");
        let mask = p.filter_mask(&filter).unwrap();
        let mut picked: Vec<String> = (0..p.len())
            .filter(|&i| mask[i])
            .map(|i| p.title.get(i).to_string())
            .collect();
        picked.sort();
        assert_eq!(
            picked,
            ["Both", "Warp"],
            "a filter value matches inside a list"
        );
    }
}

#[test]
fn a_library_with_none_of_the_text_tags_pays_a_fixed_few_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let rows: Vec<TrackRow> = (0..1000)
        .map(|i| track(&format!("/m/{i}.flac"), "Song", "Alpha", 2000))
        .collect();
    let (_db, conn) = sorted_library(&tmp, "text-bytes", &rows);
    let p = Projection::load_serial(&conn, false).unwrap();

    let columns: usize = p.text.iter().flatten().map(Vec::capacity).sum();
    let tables: usize = p.texts.iter().map(SymTable::heap_bytes).sum();
    assert_eq!(columns, 0, "no column for a tag no track has");
    assert_eq!(
        tables, 480,
        "an empty name each, whatever the library's size"
    );
}

#[test]
fn an_upsert_with_the_first_label_grows_the_column() {
    use crate::text_tags::TextTag;

    let seed = vec![full_row("/m/A/1.flac", "Alder", "Aviary", "First", 1, 1)];
    let tmp = tempfile::tempdir().unwrap();
    let (_db, mut conn) = library_for(&tmp, "text-upsert", &seed);
    let mut live = Live::load(&conn, false);
    assert!(!live.projection.has_text(TextTag::Label));

    let mut labelled = full_row("/m/B/1.flac", "Beech", "Bellwether", "Second", 1, 1);
    labelled.text_tags.set(TextTag::Label, "Warp");
    store::insert_batch(&mut conn, &[labelled]).unwrap();
    live.sync(&conn, &[id_of(&conn, "/m/B/1.flac")], &[]);

    let p = &live.projection;
    assert!(p.has_text(TextTag::Label));
    let at = |title: &str| (0..p.len()).find(|&i| p.title.get(i) == title).unwrap();
    assert_eq!(p.text(TextTag::Label, at("Beech")), "Warp");
    assert_eq!(p.text(TextTag::Label, at("Alder")), "");
}

fn moody(path: &str, title: &str, tags: &[(&str, &str)]) -> TrackRow {
    let mut row = track(path, title, "Aviary", 2000);
    row.custom_tags = tags
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
    row
}

fn found_titles(p: &Projection, query: &str) -> Vec<String> {
    let mut titles: Vec<String> = p
        .search(query)
        .iter()
        .map(|&row| p.title.get(row as usize).to_string())
        .collect();
    titles.sort();
    titles
}

#[test]
fn a_custom_tag_is_searched_and_sorted_by() {
    use crate::extra_tags::{CustomTag, ExtraTag};
    use crate::text_tags::TextTag;

    let tmp = tempfile::tempdir().unwrap();
    let mut coded = moody("/m/4.flac", "Coded", &[]);
    coded.text_tags.set(TextTag::CatalogNumber, "WARP 101");
    let (db, conn) = sorted_library(
        &tmp,
        "custom",
        &[
            moody("/m/1.flac", "Bare", &[]),
            moody(
                "/m/2.flac",
                "Warm",
                &[("MOOD", "Warm"), ("Album Mood", "Sad")],
            ),
            moody("/m/3.flac", "Calm", &[("Mood", "calm; warm")]),
            coded,
        ],
    );

    for p in [
        Projection::load_serial(&conn, false).unwrap(),
        Projection::load_parallel(&db, 3, false).unwrap(),
    ] {
        assert_eq!(found_titles(&p, "tag:mood:WARM"), ["Calm", "Warm"]);
        assert_eq!(
            found_titles(&p, "-tag:mood:calm"),
            ["Bare", "Coded", "Warm"]
        );
        assert_eq!(found_titles(&p, "-tag:mood"), ["Bare", "Coded"]);
        assert_eq!(found_titles(&p, "TAG:\"album mood\":sad"), ["Warm"]);
        assert!(found_titles(&p, "tag:nothing:sad").is_empty());

        assert_eq!(found_titles(&p, "catalognumber:\"warp 1\""), ["Coded"]);
        assert_eq!(found_titles(&p, "-catalognumber").len(), 3);

        let mood = CustomTag::typed("tag:mood").unwrap();
        assert_eq!(p.extras().custom().len(), 2);
        let rows: Vec<u32> = (0..p.len() as u32).collect();
        let key = SortKey::Extra(ExtraTag::Custom(mood));
        let sorted: Vec<&str> = p
            .sort_view(&rows, key, false)
            .iter()
            .map(|&row| p.title.get(row as usize))
            .collect();
        assert_eq!(sorted[..2], ["Calm", "Warm"]);
    }
}

#[test]
fn a_custom_tag_narrows_to_its_picks() {
    use crate::extra_tags::ExtraTag;

    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = sorted_library(
        &tmp,
        "custom-picks",
        &[
            moody("/m/1.flac", "Bare", &[]),
            moody("/m/2.flac", "Warm", &[("MOOD", "Warm")]),
            moody("/m/3.flac", "Both", &[("Mood", "calm; warm")]),
            moody("/m/4.flac", "Comma", &[("Mood", "calm, slow")]),
        ],
    );
    let p = Projection::load_serial(&conn, true).unwrap();
    let mood = FilterField::Extra(ExtraTag::of_key("tag:mood").unwrap());
    let era = FilterField::Extra(ExtraTag::of_key("tag:era").unwrap());

    let picked = |field: FilterField, picks: &[&str]| -> Vec<String> {
        let mut filter = FilterSet::default();
        for pick in picks {
            filter.toggle(field, pick);
        }

        let saved = serde_json::to_string(&filter).unwrap();
        let filter: FilterSet = serde_json::from_str(&saved).unwrap();
        let mask = p.filter_mask(&filter).unwrap();
        let mut titles: Vec<String> = (0..p.len())
            .filter(|&row| mask[row])
            .map(|row| p.title.get(row).to_string())
            .collect();
        titles.sort();
        titles
    };

    assert_eq!(picked(mood, &["warm"]), ["Both", "Warm"]);
    assert_eq!(picked(mood, &["calm"]), ["Both"], "a comma is in the value");
    assert_eq!(picked(mood, &["Warm", "calm, slow"]).len(), 3);
    assert_eq!(picked(mood, &[""]), ["Bare"]);
    assert_eq!(picked(mood, &["", "calm"]), ["Bare", "Both"]);
    assert!(picked(era, &["1990s"]).is_empty());
    assert_eq!(picked(era, &[""]).len(), 4, "no track has the tag");
}

#[test]
fn a_patched_library_reads_the_new_custom_tags() {
    let tmp = tempfile::tempdir().unwrap();
    let rows = [
        moody("/m/1.flac", "One", &[("MOOD", "Calm")]),
        moody("/m/2.flac", "Two", &[]),
    ];
    let (_db, mut conn) = sorted_library(&tmp, "custom-live", &rows);
    let mut live = Live::load(&conn, false);

    let changed = [
        moody("/m/1.flac", "One", &[]),
        moody("/m/2.flac", "Two", &[("Mood", "Warm"), ("KEY", "Am")]),
    ];
    store::insert_batch(&mut conn, &changed).unwrap();
    let ids = [id_of(&conn, "/m/1.flac"), id_of(&conn, "/m/2.flac")];
    live.sync(&conn, &ids, &[]);

    assert!(found_titles(&live.projection, "tag:mood:calm").is_empty());
    assert_eq!(found_titles(&live.projection, "tag:mood:warm"), ["Two"]);
    assert_eq!(found_titles(&live.projection, "tag:key:am"), ["Two"]);
}

#[test]
fn a_files_numbers_are_compared_in_the_units_a_list_shows() {
    let tmp = tempfile::tempdir().unwrap();
    let sized = |path: &str, title: &str, ms: u32, rate: u32, bpm: Option<f32>| {
        let mut row = track(path, title, "Aviary", 2000);
        (row.duration_ms, row.sample_rate_hz, row.bpm) = (ms, rate, bpm);
        row
    };
    let (_db, conn) = sorted_library(
        &tmp,
        "numbers",
        &[
            sized("/m/1.flac", "Short", 200_000, 44_100, Some(90.)),
            sized("/m/2.flac", "Long", 400_900, 96_000, None),
        ],
    );
    let p = Projection::load_serial(&conn, false).unwrap();

    assert_eq!(found_titles(&p, "length:>5:00"), ["Long"]);
    assert_eq!(found_titles(&p, "length:6:40"), ["Long"]);
    assert_eq!(found_titles(&p, "length:<300"), ["Short"]);
    assert_eq!(found_titles(&p, "samplerate:44.1"), ["Short"]);
    assert_eq!(found_titles(&p, "samplerate:>=96000"), ["Long"]);
    assert_eq!(
        found_titles(&p, "bpm:<120"),
        ["Short"],
        "no tempo isn't a slow one"
    );
    assert_eq!(found_titles(&p, "-bpm"), ["Long"]);
    assert_eq!(found_titles(&p, "filename:2.fl"), ["Long"]);
}

#[test]
fn the_new_fields_read_back_as_the_rules_that_print_them() {
    for query in [
        "tag:mood:calm",
        "-tag:mood:calm",
        "-tag:mood",
        "tag:\"album mood\":\"very sad\"",
        "length:>5:00",
        "length:<=1:02:03",
        "samplerate:>=44.1",
        "-bpm",
        "barcode:0123",
    ] {
        let rules = rules_of(query).unwrap();
        assert_eq!(rules.len(), 1, "{query}");
        assert_eq!(print_rules(&rules), query);
    }
}

/// Three tracks: one by two artists, one by each of them alone, and one by a third with a
/// semicolon after the name.
fn joined_artists() -> Vec<TrackRow> {
    let by = |path: &str, title: &str, artist: &str, sort: &str| TrackRow {
        album: "Record".into(),
        album_artist: artist.into(),
        artist_sort: sort.into(),
        album_artist_sort: sort.into(),
        ..track(path, title, artist, 2020)
    };

    vec![
        by("/m/1.flac", "Both", "The Alphas; Beta", "Alphas, The; Beta"),
        by("/m/2.flac", "Own", "Beta", ""),
        by("/m/3.flac", "Uneven", "Gamma; Delta", "Gamma and Delta"),
        by("/m/4.flac", "Comma", "Earth, Wind & Fire", ""),
    ]
}

fn artist_names(p: &Projection) -> Vec<&str> {
    let mut names: Vec<&str> = p
        .distinct_artists()
        .iter()
        .map(|hit| p.album_artists.strings[hit.album_artist as usize].as_str())
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn each_artist_of_a_track_is_an_artist_and_the_joined_value_is_none() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = sorted_library(&tmp, "joined-artists", &joined_artists());

    for fold in [false, true] {
        let p = Projection::load_serial(&conn, fold).unwrap();

        assert_eq!(
            artist_names(&p),
            ["Beta", "Delta", "Earth, Wind & Fire", "Gamma", "The Alphas"]
        );
        let found = p.search_artists("beta");
        assert_eq!(found.len(), 1);
        assert_eq!(
            p.album_artists.strings[found[0].album_artist as usize],
            "Beta"
        );

        let sort_of = |name: &str| {
            let sym = p.artists.find(name, fold).unwrap();
            p.artists.sort_name(sym as usize).to_string()
        };
        assert_eq!(
            sort_of("The Alphas"),
            "Alphas, The",
            "each its own by place"
        );
        assert_eq!(sort_of("Beta"), "Beta");
        assert_eq!(sort_of("Gamma"), "", "one sort name for two is neither's");

        assert_eq!(
            p.distinct_albums().len(),
            4,
            "an album goes by its whole album artist"
        );
    }
}

#[test]
fn an_artist_filter_finds_a_track_under_each_name_and_under_the_whole_value() {
    let tmp = tempfile::tempdir().unwrap();
    let (_db, conn) = sorted_library(&tmp, "joined-filter", &joined_artists());
    let p = Projection::load_serial(&conn, false).unwrap();

    for field in [FilterField::Artist, FilterField::AlbumArtist] {
        let titles = |pick: &str| -> Vec<&str> {
            let mask = p.filter_mask(&FilterSet {
                fields: vec![(field, vec![pick.to_string()])],
                ids: None,
            });
            let mask = mask.unwrap();
            (0..p.len())
                .filter(|&row| mask[row])
                .map(|row| p.title.get(row))
                .collect()
        };

        assert_eq!(titles("Beta"), ["Both", "Own"]);
        assert_eq!(titles("The Alphas"), ["Both"]);
        assert_eq!(titles("The Alphas; Beta"), ["Both"]);
        assert_eq!(titles("Alphas"), Vec::<&str>::new());
        assert_eq!(titles("Earth"), Vec::<&str>::new());
    }
}

#[test]
fn a_song_by_several_artists_is_found_by_any_one_of_them() {
    let tmp = tempfile::tempdir().unwrap();
    let mut rows = joined_artists();
    rows.push(track("/m/5.flac", "Both", "Beta", 2021));
    let (_db, conn) = sorted_library(&tmp, "joined-locals", &rows);
    let p = Projection::load_serial(&conn, false).unwrap();

    let path = |artist: &str| {
        p.find_locals(&[(artist, "Both")])[0].map(|row| p.file_name.get(row as usize).to_string())
    };
    assert_eq!(path("the alphas").as_deref(), Some("1.flac"));
    assert_eq!(path("The Alphas; Beta").as_deref(), Some("1.flac"));
    assert_eq!(
        path("Beta").as_deref(),
        Some("5.flac"),
        "the track by that artist alone comes first"
    );
}

#[test]
fn a_track_that_gains_artists_lists_them_without_a_reload() {
    let tmp = tempfile::tempdir().unwrap();
    let alone = |artist: &str| TrackRow {
        album_artist: artist.into(),
        ..track("/m/1.flac", "Song", artist, 2020)
    };
    let (_db, mut conn) = sorted_library(&tmp, "joined-patch", &[alone("Alpha")]);
    let mut p = Projection::load_serial(&conn, false).unwrap();
    assert_eq!(artist_names(&p), ["Alpha"]);
    assert!(!p.artists.any_joined());

    store::insert_batch(&mut conn, &[alone("Alpha; Beta")]).unwrap();
    let id = p.db_id[0];
    let shard = shard_for_ids(&conn, &[id], false).unwrap();
    let index = HashMap::from([(id, 0)]);
    p.apply_upserts(shard, &index, &HashMap::new(), &HashMap::new())
        .unwrap();

    assert_eq!(artist_names(&p), ["Alpha", "Beta"]);
    let sym = p.artists.find("Alpha; Beta", false).unwrap();
    assert_eq!(p.artists.held(&sym).len(), 2);
}
