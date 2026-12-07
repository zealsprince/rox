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
        order: OrderKey::default(),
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
fn mixed_images_group_independent_of_input_order_and_sort_naturally() {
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
            "mix2.flac",
            "01. Two one",
            "02. Two two",
            "mix3.mp3",
            "mix10.flac",
            "01. Ten one",
            "04. Ten four"
        ]
    );
    let collapsed = rows(&groups, &[], &[]);

    assert!(matches!(
        collapsed[1].kind,
        RowKind::Track { id: 2, pos: 2, .. }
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

fn tagged(row: u32, path: &str, disc: u16, track: u16) -> SongRow {
    SongRow {
        order: (0, 0, disc, track == 0, track),
        ..song(row, path, 0, path)
    }
}

fn by_track(songs: Vec<SongRow>) -> Vec<SongGroup> {
    let mut groups = group_songs(songs);
    sort_by_track(&mut groups);
    groups
}

#[test]
fn track_order_runs_disc_then_track_whatever_the_filenames() {
    let groups = by_track(vec![
        tagged(0, "Alpha.flac", 2, 1),
        tagged(1, "Bravo.flac", 1, 2),
        tagged(2, "Charlie.flac", 1, 10),
        tagged(3, "Delta.flac", 1, 1),
        tagged(4, "Echo.flac", 2, 2),
    ]);
    let out = rows(&groups, &[], &[]);
    assert_eq!(
        labels(&out),
        [
            "Delta.flac",
            "Bravo.flac",
            "Charlie.flac",
            "Alpha.flac",
            "Echo.flac"
        ]
    );

    assert_eq!(play_order(&groups), [3, 1, 2, 0, 4]);
    let positions: Vec<usize> = out
        .iter()
        .map(|row| match row.kind {
            RowKind::Track { pos, .. } => pos,
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(positions, [0, 1, 2, 3, 4]);
}

#[test]
fn unnumbered_songs_follow_the_numbered_ones_on_their_disc() {
    let groups = by_track(vec![
        tagged(0, "Bonus.flac", 1, 0),
        tagged(1, "Second.flac", 1, 2),
        tagged(2, "First.flac", 1, 1),
        tagged(3, "Next disc.flac", 2, 1),
    ]);
    assert_eq!(play_order(&groups), [2, 1, 0, 3]);
}

#[test]
fn equal_track_keys_fall_back_to_filename_order() {
    let groups = by_track(vec![
        tagged(0, "track10.flac", 0, 0),
        tagged(1, "Track2.flac", 0, 0),
        tagged(2, "track1.flac", 0, 0),
        tagged(3, "dup b.flac", 1, 5),
        tagged(4, "dup a.flac", 1, 5),
    ]);
    let out = rows(&groups, &[], &[]);
    assert_eq!(
        labels(&out),
        [
            "track1.flac",
            "Track2.flac",
            "track10.flac",
            "dup a.flac",
            "dup b.flac"
        ]
    );
}

#[test]
fn cue_image_sorts_by_its_first_subsong() {
    let mut image = vec![
        song(0, "image.flac", 2, "Two"),
        song(1, "image.flac", 1, "One"),
    ];
    image[0].order = (0, 0, 1, false, 2);
    image[1].order = (0, 0, 1, false, 1);
    let mut songs = vec![tagged(2, "aaa.flac", 1, 3)];
    songs.extend(image);

    let groups = by_track(songs);
    assert_eq!(play_order(&groups), [1, 0, 2]);
}

#[test]
fn song_order_defaults_to_track_and_survives_old_layouts() {
    assert!(FolderTreeConfig::default().song_order == SongOrder::Track);
    let old: FolderTreeConfig = serde_json::from_str(r#"{"stripes":false}"#).unwrap();
    assert!(old.song_order == SongOrder::Track);

    let config = FolderTreeConfig {
        song_order: SongOrder::Filename,
        ..FolderTreeConfig::default()
    };
    let saved = serde_json::to_string(&config).unwrap();
    assert!(saved.contains(r#""song_order":"filename""#));
    let restored: FolderTreeConfig = serde_json::from_str(&saved).unwrap();
    assert!(restored.song_order == SongOrder::Filename);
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
        assert!(back.song_order == config.song_order, "{key}");
        assert_eq!(back.search, config.search, "{key}");
        assert_eq!(back.follow_playing, config.follow_playing, "{key}");
        assert_eq!(back.resume_playing, config.resume_playing, "{key}");
        assert_eq!(back.smooth_follow, config.smooth_follow, "{key}");
        assert!(back.chrome.title.is_none(), "{key}");
    }
}
