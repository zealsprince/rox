use rox_library::{TrackRow, store};

use super::*;

fn song(row: u32, path: &str, sub: u16, title: &str) -> SongRow {
    SongRow {
        row,
        id: i64::from(row),
        title: title.to_owned().into(),
        key: Some(TrackKey {
            source: rox_library::cue::local(),
            path: path.into(),
            sub,
        }),
    }
}

fn rows(groups: &[SongGroup], expanded: &[&str], dimmed: &[u32]) -> Vec<Row> {
    let mut out = Vec::new();
    append_songs(
        &mut out,
        groups,
        "Mixes",
        1,
        &expanded.iter().map(PathBuf::from).collect(),
        &dimmed.iter().copied().collect(),
        true,
    );
    out
}

fn labels(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|row| row.label.as_ref()).collect()
}

#[test]
fn ordinary_file_keeps_filename_and_identity() {
    let groups = group_songs(vec![song(7, "ordinary-song.mp3", 0, "Title")]);
    let out = rows(&groups, &[], &[]);
    assert_eq!(labels(&out), ["ordinary-song.mp3"]);
    assert!(matches!(
        out[0].kind,
        RowKind::Track {
            row: 7,
            id: 7,
            pos: 0,
            ..
        }
    ));
    assert_eq!(out[0].depth, 1);
}

#[test]
fn cue_children_use_subsong_numbers_and_titles() {
    let groups = group_songs(vec![
        song(8, "mix.mp3", 4, "Four"),
        song(3, "mix.mp3", 1, "One"),
        song(6, "mix.mp3", 2, "Two"),
    ]);
    let collapsed = rows(&groups, &[], &[]);
    assert_eq!(labels(&collapsed), ["mix.mp3"]);
    assert!(
        matches!(&collapsed[0].kind, RowKind::Cue { ids, expanded: false, .. } if ids == &[3, 6, 8])
    );
    let out = rows(&groups, &["mix.mp3"], &[]);
    assert_eq!(labels(&out), ["mix.mp3", "01. One", "02. Two", "04. Four"]);
    assert_eq!(out[3].depth, 2);
    assert!(matches!(
        out[3].kind,
        RowKind::Track {
            row: 8,
            id: 8,
            pos: 2,
            ..
        }
    ));

    let mut plain = Vec::new();
    let open = HashSet::from([PathBuf::from("mix.mp3")]);
    append_songs(
        &mut plain,
        &groups,
        "Mixes",
        1,
        &open,
        &HashSet::new(),
        false,
    );
    assert_eq!(labels(&plain), ["mix.mp3", "1. One", "2. Two", "4. Four"]);
}

#[test]
fn images_gather_where_their_first_track_comes() {
    let groups = group_songs(vec![
        song(0, "mix10.flac", 4, "Ten four"),
        song(1, "mix2.flac", 2, "Two two"),
        song(2, "mix3.mp3", 0, "Ordinary"),
        song(3, "mix10.flac", 1, "Ten one"),
        song(4, "mix2.flac", 1, "Two one"),
    ]);
    assert_eq!(groups.len(), 3);
    let out = rows(&groups, &["mix2.flac", "mix10.flac"], &[]);
    assert_eq!(
        labels(&out),
        [
            "mix10.flac",
            "01. Ten one",
            "04. Ten four",
            "mix2.flac",
            "01. Two one",
            "02. Two two",
            "mix3.mp3",
        ]
    );
    let collapsed = rows(&groups, &[], &[]);

    assert!(matches!(
        collapsed[2].kind,
        RowKind::Track { id: 2, pos: 4, .. }
    ));
}

#[test]
fn grouping_uses_full_path_and_keeps_plain_tracks_separate() {
    let groups = group_songs(vec![
        song(0, "a/mix.flac", 1, "A"),
        song(1, "b/mix.flac", 1, "B"),
        song(2, "a/mix.flac", 0, "Plain"),
    ]);
    assert_eq!(groups.len(), 3);
    assert_eq!(groups.iter().filter(|group| group.cue.is_some()).count(), 2);
}

#[test]
fn filter_keeps_parent_of_matching_child_and_dims_only_misses() {
    let hidden = group_songs(vec![song(4, "mix.flac", 4, "Match")]);
    assert_eq!(
        labels(&rows(&hidden, &["mix.flac"], &[])),
        ["mix.flac", "04. Match"]
    );
    let groups = group_songs(vec![
        song(1, "mix.flac", 1, "Miss"),
        song(4, "mix.flac", 4, "Match"),
    ]);
    let out = rows(&groups, &["mix.flac"], &[1]);
    assert!(matches!(out[0].kind, RowKind::Cue { dimmed: false, .. }));
    assert!(matches!(out[1].kind, RowKind::Track { dimmed: true, .. }));
    assert!(matches!(out[2].kind, RowKind::Track { dimmed: false, .. }));
    assert!(matches!(
        rows(&groups, &[], &[1, 4])[0].kind,
        RowKind::Cue { dimmed: true, .. }
    ));
}

#[test]
fn reveal_opens_the_playing_image_before_locating_its_child() {
    let groups = group_songs(vec![song(4, "mix.flac", 4, "Playing")]);
    let mut expanded = HashSet::new();
    let mut out = Vec::new();
    append_songs(
        &mut out,
        &groups,
        "Mixes",
        1,
        &expanded,
        &HashSet::new(),
        true,
    );
    assert_eq!(out.len(), 1);
    reveal_cue(
        &mut expanded,
        &TrackKey {
            source: rox_library::cue::local(),
            path: "mix.flac".into(),
            sub: 4,
        },
    );
    out.clear();
    append_songs(
        &mut out,
        &groups,
        "Mixes",
        1,
        &expanded,
        &HashSet::new(),
        true,
    );
    assert_eq!(
        out.iter()
            .position(|row| matches!(row.kind, RowKind::Track { id: 4, .. })),
        Some(1)
    );
    reveal_cue(
        &mut expanded,
        &TrackKey {
            source: rox_library::cue::local(),
            path: "plain.mp3".into(),
            sub: 0,
        },
    );
    assert!(!expanded.contains(&PathBuf::from("plain.mp3")));
}

#[test]
fn cue_expansion_config_is_backward_compatible_and_round_trips() {
    let old: FolderTreeConfig = serde_json::from_str(r#"{"expanded":["Mixes"]}"#).unwrap();
    assert!(old.expanded_cues.is_empty());
    let config = FolderTreeConfig {
        expanded_cues: vec!["Mixes/mix.flac".into()],
        ..old
    };
    let saved = serde_json::to_string(&config).unwrap();
    let restored: FolderTreeConfig = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.expanded, ["Mixes"]);
    assert_eq!(restored.expanded_cues, [PathBuf::from("Mixes/mix.flac")]);
}

#[test]
fn stripes_default_on_and_round_trip() {
    let old: FolderTreeConfig = serde_json::from_str(r#"{"expanded":["Mixes"]}"#).unwrap();
    assert!(old.stripes);

    let config = FolderTreeConfig {
        stripes: false,
        ..old
    };
    let saved = serde_json::to_string(&config).unwrap();
    let restored: FolderTreeConfig = serde_json::from_str(&saved).unwrap();
    assert!(!restored.stripes);
}

fn file(
    name: &str,
    album_artist: &str,
    album: &str,
    (disc, track, sub): (u16, u16, u16),
    rating: u8,
) -> TrackRow {
    TrackRow {
        remote_url: String::new(),
        remote_live: false,
        title_sort: String::new(),
        artist_sort: String::new(),
        album_artist_sort: String::new(),
        album_sort: String::new(),
        sub,
        cue: None,
        path: format!("/m/Folder/{name}"),
        title: name.into(),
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
        year: 2000,
        disc_no: disc,
        track_no: track,
        duration_ms: 1000,
        codec: "flac".into(),
        bitrate_kbps: 900,
        sample_rate_hz: 44100,
        bit_depth: 16,
        rating,
        replay_gain: Default::default(),
        bpm: None,
        size: 0,
        mtime: 0,
        ..Default::default()
    }
}

fn folder(files: &[TrackRow]) -> Projection {
    let mut conn = rox_library::rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(&mut conn, files).unwrap();
    Projection::load_serial(&conn, false).unwrap()
}

/// The folder's songs in the order `order` plays them, a cue track named with its number.
fn played(projection: &Projection, order: &Order) -> Vec<String> {
    let sorts = projection.sort_levels(order);
    let rows = (0..projection.len() as u32).collect();

    sorted_songs(projection, rows, &sorts)
        .into_iter()
        .map(|row| {
            let name = projection.file_name.get(row as usize);
            match projection.sub[row as usize] {
                0 => name.to_string(),
                sub => format!("{name} {sub}"),
            }
        })
        .collect()
}

/// A folder holding two albums, one of them over two discs, an unnumbered track, a cue
/// image and file names whose case and numbers disagree with the tags.
fn sample() -> Projection {
    folder(&[
        file("Track10.flac", "A", "X", (1, 10, 0), 0),
        file("track2.flac", "A", "X", (1, 2, 0), 0),
        file("Bonus.flac", "A", "X", (1, 0, 0), 3),
        file("intro.flac", "A", "X", (2, 1, 0), 0),
        file("Live.flac", "A", "X", (1, 5, 2), 0),
        file("Live.flac", "A", "X", (1, 4, 1), 0),
        file("alpha.flac", "B", "Y", (1, 1, 0), 5),
    ])
}

fn stored(json: &str) -> Order {
    serde_json::from_str::<FolderTreeConfig>(json)
        .unwrap()
        .order
}

#[test]
fn base_order_plays_a_folder_as_the_old_track_order_did() {
    let order: Order = serde_json::from_str("[]").unwrap();
    assert!(order.is_base());

    // Album artist, album, disc, track, the unnumbered track after its disc's numbered
    // ones and the image at its first track's place.
    assert_eq!(
        played(&sample(), &order),
        [
            "track2.flac",
            "Live.flac 1",
            "Live.flac 2",
            "Track10.flac",
            "Bonus.flac",
            "intro.flac",
            "alpha.flac",
        ]
    );
}

#[test]
fn a_tree_with_no_order_of_its_own_opens_by_file_name() {
    let order = stored(r#"{"stripes":false}"#);
    assert_eq!(order, Order::by(SortKey::FileName, false));
    assert_eq!(FolderTreeConfig::default().order, order, "a new tree too");

    // A 1.x layout wrote its fixed sort whether or not it was picked, so neither counts.
    assert_eq!(stored(r#"{"song_order":"track"}"#), order);
    assert_eq!(stored(r#"{"song_order":"filename"}"#), order);

    // Lower case, numbers in number order.
    assert_eq!(
        played(&sample(), &order),
        [
            "alpha.flac",
            "Bonus.flac",
            "intro.flac",
            "Live.flac 1",
            "Live.flac 2",
            "track2.flac",
            "Track10.flac",
        ]
    );
}

#[test]
fn equal_track_places_fall_back_to_file_name_order() {
    let projection = folder(&[
        file("track10.flac", "A", "X", (0, 0, 0), 0),
        file("Track2.flac", "A", "X", (0, 0, 0), 0),
        file("track1.flac", "A", "X", (0, 0, 0), 0),
        file("dup b.flac", "A", "X", (1, 5, 0), 0),
        file("dup a.flac", "A", "X", (1, 5, 0), 0),
    ]);

    assert_eq!(
        played(&projection, &Order::default()),
        [
            "track1.flac",
            "Track2.flac",
            "track10.flac",
            "dup a.flac",
            "dup b.flac",
        ]
    );
}

#[test]
fn an_order_of_two_keys_falls_back_to_the_track_places() {
    let order: Order = [(SortKey::Rating, true), (SortKey::FileName, true)]
        .into_iter()
        .map(|(key, descending)| rox_library::order::Sort { key, descending })
        .collect();

    assert_eq!(
        played(&sample(), &order),
        [
            "alpha.flac",
            "Bonus.flac",
            "Track10.flac",
            "track2.flac",
            "Live.flac 1",
            "Live.flac 2",
            "intro.flac",
        ]
    );
}

#[test]
fn a_tree_order_round_trips_base_order_included() {
    let config = FolderTreeConfig {
        order: Order::by(SortKey::Plays, true),
        ..FolderTreeConfig::default()
    };
    let saved = serde_json::to_value(&config).unwrap();
    assert!(saved.get("song_order").is_none());
    assert!(saved.get("sort_button").is_none());

    let restored: FolderTreeConfig = serde_json::from_value(saved).unwrap();
    assert_eq!(restored.order, config.order);
    assert!(restored.sort_button);

    let base = FolderTreeConfig {
        order: Order::default(),
        ..FolderTreeConfig::default()
    };
    let saved = serde_json::to_value(&base).unwrap();
    assert_eq!(
        saved["order"],
        serde_json::json!([]),
        "written to stay base order"
    );
    let restored: FolderTreeConfig = serde_json::from_value(saved).unwrap();
    assert!(restored.order.is_base());

    // An order the config holds wins over the fixed one it was saved with before.
    let both = r#"{"song_order":"filename","order":[{"key":"Plays","descending":true}]}"#;
    assert_eq!(stored(both), config.order);
}

#[test]
fn track_number_sorts_by_disc_then_track_with_the_unnumbered_last() {
    let by_number = Order::by(SortKey::TrackNo, false);
    assert_eq!(
        played(&sample(), &by_number),
        [
            "alpha.flac",
            "track2.flac",
            "Live.flac 1",
            "Live.flac 2",
            "Track10.flac",
            "intro.flac",
            "Bonus.flac",
        ]
    );

    let down = Order::by(SortKey::TrackNo, true);
    assert_eq!(
        played(&sample(), &down),
        [
            "intro.flac",
            "Track10.flac",
            "Live.flac 1",
            "Live.flac 2",
            "track2.flac",
            "alpha.flac",
            "Bonus.flac",
        ]
    );
}

#[test]
fn builtin_presets_round_trip_through_the_dump() {
    let presets = builtin_presets();
    let mut keys: Vec<&str> = presets.iter().map(|(key, _)| *key).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), presets.len(), "duplicate preset key");

    for (key, config) in presets {
        let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
        let back: FolderTreeConfig = panel::config_from_info(&info);

        assert!(back.cover == config.cover, "{key}");
        assert_eq!(back.stripes, config.stripes, "{key}");
        assert!(back.folders == config.folders, "{key}");
        assert!(back.songs == config.songs, "{key}");
        assert_eq!(back.order, config.order, "{key}");
        assert_eq!(back.sort_button, config.sort_button, "{key}");
        assert_eq!(back.search, config.search, "{key}");
        assert_eq!(back.follow_playing, config.follow_playing, "{key}");
        assert_eq!(back.resume_playing, config.resume_playing, "{key}");
        assert_eq!(back.smooth_follow, config.smooth_follow, "{key}");
        assert!(back.chrome.title.is_none(), "{key}");
    }
}

#[test]
fn the_preview_lists_a_folder_as_the_tree_does() {
    let projection = sample();
    let rows: Vec<u32> = (0..projection.len() as u32).collect();
    let names = |order: &Order, count: usize| -> Vec<String> {
        folder_head(&projection, &rows, order, count)
            .into_iter()
            .map(|shown| match shown.name {
                Some(ShownValue::Name(name)) => name,
                other => panic!("a file is named by its file name, not {other:?}"),
            })
            .collect()
    };

    // The base order's tiebreaks hold, and the cue image stands once.
    assert_eq!(
        names(&Order::default(), 10),
        [
            "track2.flac",
            "Live.flac",
            "Track10.flac",
            "Bonus.flac",
            "intro.flac",
            "alpha.flac",
        ]
    );
    assert_eq!(
        names(&Order::by(SortKey::FileName, false), 3),
        ["alpha.flac", "Bonus.flac", "intro.flac"]
    );

    let rated = folder_head(&projection, &rows, &Order::by(SortKey::Rating, true), 2);
    assert_eq!(
        rated[0].values,
        [Some(ShownValue::Rating(5))],
        "with what it has under the order's keys"
    );
}

#[test]
fn playing_label_reads_on_a_look_whose_highlight_is_a_pale_fill() {
    // Phosphor light: `highlight` is #d6ffd0 on a #f1f5ec panel, so a label inked in it vanished.
    let mut theme = palette::PanelTheme::default();
    theme.set_color("highlight", palette::parse_hex("#d6ffd0"));
    theme.set_color("accent", palette::parse_hex("#157a15"));
    let scope = theme.scope().expect("a theme with colours scopes");

    let ink = palette::scoped(&scope, playing_ink);
    assert_eq!(ink, palette::parse_hex("#157a15").unwrap());
}
