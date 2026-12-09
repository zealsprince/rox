use super::*;
use rox_library::projection::FilterSet;
use rox_library::{TrackRow, store};

fn track(path: &str, album_artist: &str, album: &str, track_no: u16) -> TrackRow {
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
        title: path.into(),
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
        disc_no: 1,
        track_no,
        duration_ms: 1000,
        codec: "flac".into(),
        bitrate_kbps: 900,
        sample_rate_hz: 44100,
        bit_depth: 16,
        rating: 0,
        replay_gain: Default::default(),
        bpm: None,
        size: 0,
        mtime: 0,
    }
}

fn projection(rows: &[TrackRow]) -> Arc<Projection> {
    let mut conn = rox_library::rusqlite::Connection::open_in_memory().unwrap();
    store::init_schema(&conn).unwrap();
    store::insert_batch(&mut conn, rows).unwrap();
    Arc::new(Projection::load_serial(&conn, false).unwrap())
}

#[test]
fn the_play_window_centres_on_the_click_and_fills_the_budget() {
    for len in [1, 7, 40, 101] {
        for cap in [1, 2, 3, 10, 40, 500] {
            for pos in 0..len {
                let (range, start) = play_window(len, pos, cap).expect("in range");
                assert_eq!(range.start + start, pos, "len {len}, cap {cap}, pos {pos}");
                assert_eq!(range.len(), cap.min(len), "len {len}, cap {cap}, pos {pos}");
                assert!(range.end <= len);

                if range.end < len {
                    assert!(start <= cap / 2, "len {len}, cap {cap}, pos {pos}");
                }
            }
        }
    }
}

#[test]
fn the_play_window_needs_a_place() {
    assert!(play_window(4, 4, 10).is_none());
    assert!(play_window(4, 0, 0).is_none());
}

#[test]
fn the_shuffle_seed_samples_the_whole_order() {
    let len = 400;
    let mut landed = std::collections::HashSet::new();
    for _ in 0..20 {
        let places = shuffle_seed(len, Some(3), 30);
        assert_eq!(places[0], 3);
        assert_eq!(places.len(), 31);
        let distinct: std::collections::HashSet<usize> = places.iter().copied().collect();
        assert_eq!(distinct.len(), places.len(), "a place came back twice");
        landed.extend(places.iter().copied());
    }
    assert!(
        landed.iter().any(|&i| i > len / 2),
        "the draw never left the top of the order"
    );

    assert_eq!(shuffle_seed(4, None, 100).len(), 4);
    assert_eq!(shuffle_seed(4, Some(9), 100).len(), 4);
}

fn view_directly(inputs: &ViewInputs) -> View {
    let key = |projection: &Projection, row: u32| -> u64 {
        let i = row as usize;
        (projection.album_artist[i] as u64) << 32 | projection.album[i] as u64
    };
    view::view_with_order(
        &inputs.projection,
        inputs.order.clone(),
        &ViewSpec {
            query: &inputs.query,
            filter: &inputs.filter,
            similar: None,
            sort: inputs.sort,
            grouping: inputs
                .head_rows
                .filter(|_| inputs.query.is_empty() || inputs.group_search_results)
                .map(|head_rows| Grouping {
                    head_rows,
                    pre_sort: if inputs.query.is_empty() {
                        None
                    } else {
                        Some(GroupBy::Album.search_sort())
                    },
                    key: &key,
                    discs: true,
                    solo_heads: false,
                    collapse: None,
                    items: None,
                }),
        },
    )
}

fn inputs(projection: &Arc<Projection>, query: &str, head_rows: Option<u8>) -> ViewInputs {
    ViewInputs {
        projection: projection.clone(),
        projection_gen: 0,
        order: Arc::new(projection.sort_canonical()),
        query: query.to_string(),
        filter: FilterSet::default(),
        similar: None,
        sort: None,
        group_by: GroupBy::Album,
        group_search_results: true,
        head_rows,
        collapse: CollapseState::default(),
    }
}

#[test]
fn search_grouping_setting_controls_headers() {
    let p = projection(&[
        track("/m/a1.flac", "A", "One", 1),
        track("/m/a2.flac", "A", "One", 2),
        track("/m/b1.flac", "B", "Two", 1),
    ]);
    let mut grouped = inputs(&p, "a1", Some(1));
    grouped.group_search_results = true;
    let View { rows, groups, .. } = compute_rows(&grouped);
    assert_eq!(groups.len(), 1);
    assert_eq!(rows.len(), 2);
    assert!(matches!(rows[0], Row::Head(0, 0)));
    assert!(matches!(rows[1], Row::Track(_)));

    let mut flat = inputs(&p, "a1", Some(1));
    flat.group_search_results = false;
    let View { rows, groups, .. } = compute_rows(&flat);
    assert!(groups.is_empty());
    assert_eq!(rows.len(), 1);
    assert!(matches!(rows[0], Row::Track(_)));
}

#[test]
fn grouped_album_search_restores_canonical_order() {
    let p = projection(&[
        track("/m/a2.flac", "A", "Taking You Higher", 2),
        track("/m/other.flac", "B", "Another Album", 1),
        track("/m/a1.flac", "A", "Taking You Higher", 1),
    ]);
    let grouped = inputs(&p, "Taking You Higher", Some(1));
    let View { rows, groups, .. } = compute_rows(&grouped);

    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].tracks, 2);
    assert!(matches!(rows.first(), Some(Row::Head(0, 0))));
    let track_nos: Vec<u16> = rows
        .iter()
        .filter_map(|row| match row {
            Row::Track(row) => Some(p.track_no[*row as usize]),
            _ => None,
        })
        .collect();
    assert_eq!(track_nos, vec![1, 2]);
}

#[test]
fn a_collapsed_album_still_plays_through_the_order() {
    let p = projection(&[
        track("/m/a1.flac", "A", "One", 1),
        track("/m/a2.flac", "A", "One", 2),
        track("/m/b1.flac", "B", "Two", 1),
        track("/m/b2.flac", "B", "Two", 2),
        track("/m/c1.flac", "C", "Three", 1),
    ]);
    let mut folded = inputs(&p, "", Some(1));
    folded
        .collapse
        .flip(view::GroupName::Album("A".into(), "One".into()));
    let view = compute_rows(&folded);

    assert!(view.collapsible);
    assert!(view.groups[0].collapsed);
    assert_eq!(view.order.len(), 5, "the fold leaves the order whole");
    assert!(matches!(view.rows[0], Row::Head(0, 0)));
    assert!(matches!(view.rows[1], Row::Head(1, 0)));

    for (ix, row) in view.rows.iter().enumerate() {
        let place = order_pos(&view.rows, &view.groups, ix);
        match row {
            Row::Track(r) => assert_eq!(place.map(|pos| view.order[pos]), Some(*r)),
            _ => assert_eq!(place, None),
        }
    }

    let b1 = view
        .rows
        .iter()
        .position(|r| matches!(r, Row::Track(r) if p.resolve(*r).title == "/m/b1.flac"))
        .unwrap();
    let pos = order_pos(&view.rows, &view.groups, b1).unwrap();
    assert_eq!(pos, 2);
    let (range, start) = play_window(view.order.len(), pos, 5).unwrap();
    assert_eq!((range, start), (0..5, 2));
}

#[test]
fn a_search_opens_the_collapsed_groups() {
    let p = projection(&[
        track("/m/a1.flac", "A", "One", 1),
        track("/m/a2.flac", "A", "One", 2),
    ]);
    let mut searched = inputs(&p, "a1", Some(1));
    searched.collapse.all = true;
    let view = compute_rows(&searched);
    assert!(!view.collapsible);
    assert!(view.groups.iter().all(|g| !g.collapsed));
    assert_eq!(
        view.rows
            .iter()
            .filter(|r| matches!(r, Row::Track(_)))
            .count(),
        1
    );
}

#[test]
fn a_flat_view_is_its_own_order() {
    let p = projection(&[
        track("/m/a1.flac", "A", "One", 1),
        track("/m/b1.flac", "B", "Two", 1),
    ]);
    let view = compute_rows(&inputs(&p, "", None));
    for ix in 0..view.rows.len() {
        assert_eq!(order_pos(&view.rows, &view.groups, ix), Some(ix));
    }
}

#[test]
fn the_background_pass_computes_the_same_view() {
    let p = projection(&[
        track("/m/a1.flac", "A", "One", 1),
        track("/m/a2.flac", "A", "One", 2),
        track("/m/b1.flac", "B", "Two", 1),
        track("/m/b2.flac", "B", "Two", 2),
        track("/m/c1.flac", "C", "Three", 1),
    ]);
    for (query, head_rows, group_search_results) in [
        ("", Some(2u8), true),
        ("", None, true),
        ("b", Some(2u8), true),
        ("b", Some(2u8), false),
    ] {
        let mut direct_inputs = inputs(&p, query, head_rows);
        direct_inputs.group_search_results = group_search_results;
        let direct = view_directly(&direct_inputs);
        let mut sent = inputs(&p, query, head_rows);
        sent.group_search_results = group_search_results;
        let off_thread = std::thread::spawn(move || compute_rows(&sent))
            .join()
            .expect("the pass");
        assert_eq!(*off_thread.rows, *direct.rows, "rows for {query:?}");
        let shape = |groups: &[Group]| -> Vec<(u32, u32, u64)> {
            groups
                .iter()
                .map(|g| (g.first, g.tracks, g.total_ms))
                .collect()
        };
        assert_eq!(
            shape(&off_thread.groups),
            shape(&direct.groups),
            "groups for {query:?}"
        );
    }
}

#[test]
fn type_ahead_pins_the_composer_like_the_comment() {
    assert_eq!(
        TrackTable::type_ahead_pin("composer:hild"),
        Some(("composer", "hild"))
    );
    assert_eq!(
        TrackTable::type_ahead_pin("Comment:vinyl"),
        Some(("comment", "vinyl"))
    );
    assert_eq!(TrackTable::type_ahead_pin("year:1999"), None);
}

fn composed(path: &str, title: &str, composer: &str, track_no: u16) -> TrackRow {
    TrackRow {
        title: title.into(),
        composer: composer.into(),
        ..track(path, "Ann", "One", track_no)
    }
}

const NAMES: [&str; 4] = ["", "Alpha", "Beta", "Gamma"];

/// A track under each of its composers, keyed by place in [`NAMES`], standing in for the
/// Composer grouping.
fn by_composer(projection: &Arc<Projection>, collapse: Option<&view::CollapseKeys>) -> View {
    let items = |projection: &Projection, row: u32, out: &mut Vec<u64>| {
        let s = projection.composer(row as usize);
        out.extend(
            rox_library::projection::composer_items(s)
                .filter_map(|item| NAMES.iter().position(|name| *name == item))
                .map(|at| at as u64),
        );
        if out.is_empty() {
            out.push(0);
        }
    };
    let unused = |_: &Projection, _: u32| 0;
    let filter = FilterSet::default();

    view::view_with_order(
        projection,
        Arc::new(projection.sort_canonical()),
        &ViewSpec {
            query: "",
            filter: &filter,
            similar: None,
            sort: None,
            grouping: Some(Grouping {
                head_rows: 1,
                pre_sort: None,
                key: &unused,
                discs: false,
                solo_heads: true,
                collapse,
                items: Some(&items),
            }),
        },
    )
}

fn id_of(projection: &Projection, title: &str) -> i64 {
    let row = (0..projection.len() as u32)
        .find(|&row| projection.resolve(row).title == title)
        .unwrap();
    projection.db_id[row as usize]
}

fn composers() -> Vec<TrackRow> {
    vec![
        composed("/m/1.flac", "Hymn", "Alpha; Beta", 1),
        composed("/m/2.flac", "Aria", "Beta", 2),
        composed("/m/3.flac", "Song", "", 3),
    ]
}

#[test]
fn one_picked_copy_stays_the_only_one_when_another_group_folds() {
    let p = projection(&composers());
    let hymn = id_of(&p, "Hymn");
    let before = by_composer(&p, None);
    let under_beta = placed_index(&before.rows, &before.groups, &p.db_id, hymn, 2).unwrap();
    let under_alpha = placed_index(&before.rows, &before.groups, &p.db_id, hymn, 1).unwrap();
    assert_ne!(under_beta, under_alpha);
    assert_eq!(key_at(&before.rows, &before.groups, under_beta), Some(2));

    let folded = view::CollapseKeys {
        all: false,
        except: HashSet::from([0]),
    };
    let after = by_composer(&p, Some(&folded));
    let (picked, landed) = placed_picks(
        &after.rows,
        &after.groups,
        &after.order,
        &p.db_id,
        &HashSet::from([hymn]),
        &HashSet::from([(hymn, 2)]),
    );

    let now_under_beta = placed_index(&after.rows, &after.groups, &p.db_id, hymn, 2).unwrap();
    assert_eq!(
        picked,
        HashSet::from([now_under_beta]),
        "the Alpha copy stays unpicked"
    );
    assert_eq!(landed, HashSet::from([hymn]));
}

#[test]
fn a_track_a_tag_edit_moves_out_of_its_group_falls_back_to_its_first_place() {
    let p = projection(&composers());
    let hymn = id_of(&p, "Hymn");

    let mut edited = composers();
    edited[0].composer = "Gamma".into();
    let p = projection(&edited);
    assert_eq!(id_of(&p, "Hymn"), hymn);
    let after = by_composer(&p, None);

    let (picked, _) = placed_picks(
        &after.rows,
        &after.groups,
        &after.order,
        &p.db_id,
        &HashSet::from([hymn]),
        &HashSet::from([(hymn, 2)]),
    );

    let picked: Vec<usize> = picked.into_iter().collect();
    assert_eq!(picked.len(), 1);
    assert_eq!(
        key_at(&after.rows, &after.groups, picked[0]),
        Some(3),
        "now under Gamma"
    );
}

#[test]
fn a_view_with_repeats_plays_each_track_once() {
    assert_eq!(
        window_once(vec![1, 9, 2, 3, 9, 4], 4),
        (vec![1, 2, 3, 9, 4], 3)
    );
    assert_eq!(window_once(vec![1, 9, 2, 9], 1), (vec![1, 9, 2], 1));
    assert_eq!(first_places(vec![1, 9, 2, 9, 1]), [1, 9, 2]);
}

#[test]
fn row_keys_agree_with_key_at_on_every_track_row() {
    let p = projection(&composers());
    let view = by_composer(&p, None);
    let keys = row_keys(&view.rows, &view.groups);

    for (ix, row) in view.rows.iter().enumerate() {
        if matches!(row, Row::Track(_)) {
            assert_eq!(keys[ix], key_at(&view.rows, &view.groups, ix), "row {ix}");
        }
    }
    assert!(view.repeats);
}

fn under_composer(projection: &Arc<Projection>, query: &str) -> ViewInputs {
    ViewInputs {
        group_by: GroupBy::Composer,
        ..inputs(projection, query, Some(1))
    }
}

fn group_names(projection: &Projection, view: &View) -> Vec<String> {
    view.groups
        .iter()
        .map(
            |group| match GroupKind::Composer.group_name(projection, group) {
                GroupName::Name(name) => name,
                GroupName::Album(..) => unreachable!(),
            },
        )
        .collect()
}

fn group_titles(projection: &Projection, view: &View, at: usize) -> Vec<String> {
    view.order[view.groups[at].members.clone()]
        .iter()
        .map(|&row| projection.resolve(row).title.to_string())
        .collect()
}

#[test]
fn group_by_composer_shows_a_shared_track_under_each_name() {
    let p = projection(&composers());
    let view = compute_rows(&under_composer(&p, ""));

    assert!(view.repeats);
    assert_eq!(group_names(&p, &view), ["", "Alpha", "Beta"]);
    assert_eq!(
        view.groups.iter().map(|g| g.tracks).collect::<Vec<_>>(),
        [1, 1, 2]
    );
    assert_eq!(group_titles(&p, &view, 2), ["Hymn", "Aria"]);
}

#[test]
fn a_composer_pin_leaves_only_the_matching_names() {
    let p = projection(&composers());

    let pinned = compute_rows(&under_composer(&p, "composer:alph"));
    assert_eq!(group_names(&p, &pinned), ["Alpha"]);
    assert_eq!(group_titles(&p, &pinned, 0), ["Hymn"]);
    assert!(!pinned.repeats);

    let bare = compute_rows(&under_composer(&p, "hymn"));
    assert_eq!(
        group_names(&p, &bare),
        ["Alpha", "Beta"],
        "a bare word keeps every place"
    );
}

#[test]
fn a_composer_pick_in_the_filter_leaves_only_that_name() {
    let p = projection(&composers());
    let mut picked = under_composer(&p, "");
    picked
        .filter
        .toggle(rox_library::projection::FilterField::Composer, "Beta");

    let view = compute_rows(&picked);

    assert_eq!(group_names(&p, &view), ["Beta"]);
    assert_eq!(group_titles(&p, &view, 0), ["Hymn", "Aria"]);
}

#[test]
fn a_column_sort_under_composer_keeps_each_name_one_run() {
    let mut rows = composers();
    rows.push(composed("/m/4.flac", "Etude", "Alpha", 4));
    let p = projection(&rows);
    let mut sorted = under_composer(&p, "");
    sorted.sort = Some((rox_library::projection::SortKey::Title, false));

    let view = compute_rows(&sorted);

    // Song sits alone under Unknown, and a lone track under a foreign sort shows bare.
    assert_eq!(group_names(&p, &view), ["Alpha", "Beta"]);
    assert_eq!(
        group_titles(&p, &view, 0),
        ["Etude", "Hymn"],
        "the sort holds inside"
    );
    assert_eq!(group_titles(&p, &view, 1), ["Aria", "Hymn"]);
}

#[test]
fn a_folded_composer_is_saved_and_found_by_name() {
    let p = projection(&composers());
    let mut folded = under_composer(&p, "");
    folded.collapse.flip(GroupName::Name("Beta".into()));

    let view = compute_rows(&folded);

    let collapsed: Vec<bool> = view.groups.iter().map(|g| g.collapsed).collect();
    assert_eq!(collapsed, [false, false, true]);
    assert_eq!(
        GroupKind::Composer.group_name(&p, &view.groups[2]),
        GroupName::Name("Beta".into())
    );
}
