use super::*;

#[test]
fn a_plugin_panel_keeps_its_owner_through_a_dump() {
    let info = rox_dock::PanelInfo::Panel(serde_json::json!({
        "source": "plugin:example-tones",
        "owner": "plugin:example-tones",
    }));
    let config: SourceBrowserConfig = rox_panel_api::panel::config_from_info(&info);
    assert_eq!(config.chrome.owner, "plugin:example-tones");

    let dumped = serde_json::to_value(&config).unwrap();
    assert_eq!(dumped["owner"], "plugin:example-tones");

    let plain = serde_json::to_value(SourceBrowserConfig::default()).unwrap();
    assert!(plain.get("owner").is_none(), "a core panel writes no owner");
}

fn node(id: &str) -> Entry {
    Entry::Node {
        id: id.to_string(),
        title: id.to_string(),
        subtitle: String::new(),
        collection: false,
        kind: None,
        art: String::new(),
        home: false,
    }
}

fn page(ids: &[&str], cursor: Option<&str>) -> Page {
    Page {
        entries: ids.iter().map(|id| node(id)).collect(),
        cursor: cursor.map(str::to_string),
        ..Page::default()
    }
}

fn rows_of(listing: &Listing) -> Vec<ordering::Row<'_>> {
    listing
        .entries
        .iter()
        .zip(&listing.values)
        .map(|(entry, values)| ordering::Row {
            entry,
            values,
            heard: None,
        })
        .collect()
}

fn at(id: &str) -> Place {
    Place {
        trail: vec![Crumb {
            id: id.to_string(),
            title: id.to_string(),
            query: None,
            collection: true,
            kind: None,
        }],
        ..Place::default()
    }
}

fn ids(listing: &Listing) -> Vec<String> {
    listing
        .entries
        .iter()
        .map(|entry| match entry {
            Entry::Node { id, .. } => id.clone(),
            Entry::Track(track) => track.key.clone(),
            Entry::Section { title, .. } => title.clone(),
        })
        .collect()
}

#[test]
fn a_first_page_brings_its_views_and_a_next_page_keeps_them() {
    let mut listing = Listing::default();
    let views = vec![
        View {
            id: "all".into(),
            label: "All".into(),
        },
        View {
            id: "albums".into(),
            label: "Albums".into(),
        },
    ];

    let mut albums = at("search");
    albums.view = Some("albums".into());
    let first = listing.begin(Some(albums.clone()));
    listing.land(
        first,
        Ok(Page {
            views: views.clone(),
            view: Some("albums".into()),
            ..page(&["a"], Some("1"))
        }),
    );
    assert_eq!(listing.views, views);
    assert_eq!(listing.view.as_deref(), Some("albums"));

    let next = listing.begin(None);
    listing.land(next, Ok(page(&["b"], None)));
    assert_eq!(listing.views, views, "a next page doesn't clear the views");
    assert_eq!(listing.place, albums);

    let all = listing.begin(Some(at("search")));
    assert_eq!(
        listing.land(all, Ok(page(&["x"], None))),
        Landed::Replaced { moved: true },
        "another view of the same place is a move"
    );
}

#[test]
fn a_sort_keeps_values_with_their_rows_and_rows_under_their_heading() {
    let mut listing = Listing::default();
    let asked = listing.begin(Some(at("search")));
    let pop = |n: f64| vec![("pop".to_string(), FieldValue::Number(n))];

    listing.land(
        asked,
        Ok(Page {
            entries: vec![
                Entry::Section {
                    title: "Albums".into(),
                    tiles: false,
                },
                node("a"),
                node("b"),
                node("c"),
                Entry::Section {
                    title: "Tracks".into(),
                    tiles: false,
                },
                node("x"),
                node("y"),
            ],
            fields: vec![Field {
                id: "pop".into(),
                label: "Popularity".into(),
                kind: FieldKind::Percent,
                sorts: false,
            }],
            values: vec![
                vec![],
                pop(10.),
                vec![],
                pop(90.),
                vec![],
                pop(5.),
                pop(50.),
            ],
            ..Page::default()
        }),
    );

    listing.order = vec![ordering::Level::field("pop".into(), true)];
    let order = {
        let rows = rows_of(&listing);
        ordering::finished(&rows, &listing.applied, listing.rest())
    };
    listing.reorder(order);

    assert_eq!(ids(&listing), ["Albums", "c", "a", "b", "Tracks", "y", "x"]);
    assert_eq!(listing.values[1], pop(90.), "a value moves with its row");
    assert!(listing.values[3].is_empty(), "a row without one goes last");
}

#[test]
fn counts_read_short_and_percents_whole() {
    assert_eq!(
        fmt_field(FieldKind::Count, &FieldValue::Number(999.)),
        "999"
    );
    assert_eq!(
        fmt_field(FieldKind::Count, &FieldValue::Number(1234.)),
        "1.2k"
    );
    assert_eq!(
        fmt_field(FieldKind::Count, &FieldValue::Number(12_000.)),
        "12k"
    );
    assert_eq!(
        fmt_field(FieldKind::Count, &FieldValue::Number(3_400_000.)),
        "3.4M"
    );
    assert_eq!(
        fmt_field(FieldKind::Percent, &FieldValue::Number(77.6)),
        "78%"
    );
    assert_eq!(
        fmt_field(FieldKind::Date, &FieldValue::Text("2019-03".into())),
        "2019-03"
    );
}

#[test]
fn a_second_page_appends() {
    let mut listing = Listing::default();

    let first = listing.begin(Some(at("liked")));
    assert_eq!(
        listing.land(first, Ok(page(&["a", "b"], Some("2")))),
        Landed::Replaced { moved: true }
    );
    assert!(listing.wants_more());

    let second = listing.begin(None);
    assert!(!listing.wants_more(), "one page in flight at a time");
    assert_eq!(
        listing.land(second, Ok(page(&["c"], None))),
        Landed::Appended
    );

    assert_eq!(ids(&listing), ["a", "b", "c"]);
    assert!(!listing.wants_more(), "a null cursor is the last page");
}

#[test]
fn the_home_follows_the_roots_and_pages_on() {
    let mut listing = Listing::default();

    let mut roots = page(&["a", "home"], None);
    if let Entry::Node { home, .. } = &mut roots.entries[1] {
        *home = true;
    }

    let first = listing.begin(Some(Place::default()));
    listing.land(first, Ok(roots));
    listing.follow_home();

    assert_eq!(ids(&listing), ["a"], "the home isn't a node of its own");
    assert!(
        listing.wants_more(),
        "the roots ran out but the home hasn't"
    );
    assert_eq!(listing.next_page(), (Some("home".into()), None, true));

    let (_, _, home_first) = listing.next_page();
    let second = listing.begin_page(None, home_first);
    listing.land(second, Ok(page(&["x"], Some("2"))));
    assert_eq!(
        listing.next_page(),
        (Some("home".into()), Some("2".into()), false)
    );

    let third = listing.begin(None);
    listing.land(third, Ok(page(&["y"], None)));
    assert_eq!(ids(&listing), ["a", "x", "y"]);
    assert!(!listing.wants_more());

    let again = listing.begin(Some(Place::default()));
    listing.land(again, Ok(page(&["a"], None)));
    assert_eq!(listing.home, Home::None);
}

#[test]
fn a_search_resets_the_list() {
    let mut listing = Listing::default();
    let first = listing.begin(Some(at("liked")));
    listing.land(first, Ok(page(&["a", "b"], Some("2"))));

    let search = Place {
        query: Some("tones".into()),
        ..Place::default()
    };
    let asked = listing.begin(Some(search.clone()));
    assert_eq!(
        listing.land(asked, Ok(page(&["x"], None))),
        Landed::Replaced { moved: true }
    );

    assert_eq!(ids(&listing), ["x"]);
    assert_eq!(listing.place, search);
    assert_eq!(listing.cursor, None);
}

#[test]
fn a_failed_page_keeps_the_list() {
    let mut listing = Listing::default();
    let first = listing.begin(Some(at("liked")));
    listing.land(first, Ok(page(&["a", "b"], Some("2"))));

    let second = listing.begin(None);
    assert_eq!(
        listing.land(second, Err("the plugin timed out".into())),
        Landed::Failed
    );

    assert_eq!(ids(&listing), ["a", "b"]);
    assert_eq!(listing.error.as_deref(), Some("the plugin timed out"));
    assert_eq!(listing.cursor.as_deref(), Some("2"), "kept for a retry");
    assert!(!listing.wants_more(), "a failure doesn't retry on its own");

    let away = listing.begin(Some(at("mixes")));
    listing.land(away, Err("no plugin host".into()));
    assert_eq!(ids(&listing), ["a", "b"]);
    assert_eq!(listing.place, at("liked"));
}

#[test]
fn an_answer_for_a_replaced_request_is_dropped() {
    let mut listing = Listing::default();
    let slow = listing.begin(Some(at("liked")));
    let fast = listing.begin(Some(at("mixes")));

    assert_eq!(
        listing.land(fast, Ok(page(&["m"], None))),
        Landed::Replaced { moved: true }
    );
    assert_eq!(listing.land(slow, Ok(page(&["l"], None))), Landed::Stale);
    assert_eq!(ids(&listing), ["m"]);
}

#[test]
fn go_to_steps_back_or_sideways_instead_of_stacking() {
    let target = |id: &str, kind| Target {
        id: id.to_string(),
        title: id.to_string(),
        collection: kind == NodeKind::Album,
        kind: Some(kind),
    };
    let trail = |place: &Place| -> Vec<String> {
        place
            .trail
            .iter()
            .map(|crumb| crumb.title.clone())
            .collect()
    };

    let album = at("liked").going_to(&target("showgirl", NodeKind::Album));
    assert_eq!(trail(&album), ["liked", "showgirl"]);

    let artist = album.going_to(&target("taylor", NodeKind::Artist));
    assert_eq!(trail(&artist), ["liked", "taylor"], "an album gives way");

    let opened = artist.clone().opening(Crumb {
        id: "midnights".into(),
        title: "midnights".into(),
        query: None,
        collection: true,
        kind: Some(NodeKind::Album),
    });
    let back = opened.going_to(&target("taylor", NodeKind::Artist));
    assert_eq!(back, artist, "a node on the trail is stepped back to");

    let searched = Place {
        query: Some("swift".into()),
        ..Place::default()
    };
    let from_results = searched.going_to(&target("taylor", NodeKind::Artist));
    assert_eq!(trail(&from_results), ["swift", "taylor"]);
}

#[test]
fn rereading_a_place_is_not_a_move() {
    let mut listing = Listing::default();
    let first = listing.begin(Some(at("liked")));
    listing.land(first, Ok(page(&["a"], None)));

    let again = listing.begin(Some(at("liked")));
    assert_eq!(
        listing.land(again, Ok(page(&["a", "b"], None))),
        Landed::Replaced { moved: false }
    );
}

#[test]
fn a_play_runs_on_from_the_clicked_track() {
    assert_eq!(
        play_window(20, 3, 1000),
        (0..20, 3),
        "a short list plays whole"
    );

    assert_eq!(play_window(100, 50, 10), (45..55, 5));

    assert_eq!(play_window(100, 2, 10), (0..10, 2));
    assert_eq!(play_window(100, 98, 10), (90..100, 8));
}

#[test]
fn the_config_keeps_its_source_through_a_dump() {
    let config = SourceBrowserConfig {
        chrome: PanelChrome {
            title: Some("Mine".into()),
            ..PanelChrome::default()
        },
        source: "plugin:example-tones".into(),
        ..SourceBrowserConfig::default()
    };

    let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
    let back: SourceBrowserConfig = panel::config_from_info(&info);

    assert_eq!(back.source, "plugin:example-tones");
    assert_eq!(back.chrome.title.as_deref(), Some("Mine"));
}

#[test]
fn a_layout_without_a_source_opens_the_picker() {
    let info = rox_dock::PanelInfo::panel(serde_json::json!({}));
    let back: SourceBrowserConfig = panel::config_from_info(&info);

    assert!(back.source.is_empty());
}

#[test]
fn the_librarys_top_is_no_plugin_root_and_keeps_its_flag_down_the_trail() {
    let top = Place::library();
    assert!(!top.is_root(), "the home doesn't follow the library's top");
    assert_eq!(top.node(), None);

    let kept = top.opening(Crumb {
        id: "liked".into(),
        title: "Liked".into(),
        query: None,
        collection: true,
        kind: None,
    });
    assert!(kept.library);
    assert_eq!(kept.node().map(|crumb| crumb.id.as_str()), Some("liked"));
}

#[test]
fn search_results_list_no_node_even_as_a_crumb() {
    let results = Place {
        trail: vec![Crumb {
            id: "liked".into(),
            title: "Liked".into(),
            query: None,
            collection: true,
            kind: None,
        }],
        query: Some("tones".into()),
        view: None,
        library: false,
    };
    assert_eq!(results.node(), None, "search results list no node");
    assert!(!results.is_root());
    assert!(Place::default().is_root());

    let left = Place {
        trail: vec![Crumb {
            id: String::new(),
            title: "tones".into(),
            query: Some("tones".into()),
            collection: false,
            kind: None,
        }],
        ..Place::default()
    };
    assert_eq!(left.node(), None, "a results crumb isn't a node to list");
}

#[test]
fn a_tiles_section_draws_its_run_as_one_shelf() {
    let section = |tiles| Entry::Section {
        title: "s".into(),
        tiles,
    };
    let entries = vec![
        section(true),
        node("a"),
        node("b"),
        section(false),
        node("c"),
        section(true),
        section(true),
        node("d"),
    ];

    assert_eq!(
        layout(&entries, 4),
        vec![
            Visual::Row(0),
            Visual::Shelf(1..3),
            Visual::Row(3),
            Visual::Row(4),
            Visual::Row(5),
            Visual::Row(6),
            Visual::Shelf(7..8),
        ]
    );
    assert_eq!(visual_of(&layout(&entries, 4), 2), Some(1));
    assert_eq!(visual_of(&layout(&entries, 4), 4), Some(3));
}

#[test]
fn a_page_of_one_tiles_section_wraps_into_lines() {
    let entries = vec![
        Entry::Section {
            title: "s".into(),
            tiles: true,
        },
        node("a"),
        node("b"),
        node("c"),
        node("d"),
        node("e"),
    ];

    let visuals = layout(&entries, 2);
    assert_eq!(
        visuals,
        vec![
            Visual::Row(0),
            Visual::Line(1..3),
            Visual::Line(3..5),
            Visual::Line(5..6),
        ]
    );
    assert_eq!(visual_of(&visuals, 4), Some(2));
}

#[test]
fn a_library_page_owed_from_the_open_goes_again_once_the_library_lands() {
    assert!(
        goes_again(true, false, false),
        "a shown library page follows every landing"
    );
    assert!(
        !goes_again(true, true, false),
        "one already on its way is left to land"
    );
    assert!(
        goes_again(true, true, true),
        "the wait from the open has nothing on its way"
    );
    assert!(
        !goes_again(false, false, true),
        "a plugin page never reads the library"
    );
}

fn track(key: &str, artist: &str, album: &str) -> Entry {
    Entry::Track(PluginTrack {
        key: key.to_string(),
        title: key.to_string(),
        artist: artist.to_string(),
        album: album.to_string(),
        ..PluginTrack::default()
    })
}

fn key(name: SortName, descending: bool) -> SortLevel {
    SortLevel {
        by: SortBy::Key(name),
        descending,
    }
}

use rox_library::projection::SortKey;
use rox_services::catalog::Heard;
use rox_services::plugins::{SortBy, SortName};

fn level(name: SortName, descending: bool) -> ordering::Level {
    ordering::Level(key(name, descending))
}

fn levels(keys: &[SortLevel]) -> Vec<ordering::Level> {
    ordering::levels(keys)
}

#[test]
fn a_place_remembers_its_order_and_the_oldest_of_too_many_goes() {
    let mut orders = Vec::new();
    let by_artist = vec![level(SortName::Artist, false)];

    ordering::remember(&mut orders, "tones", &at("liked"), by_artist.clone());
    assert_eq!(ordering::recall(&orders, "tones", &at("liked")), by_artist);
    assert!(ordering::recall(&orders, "other", &at("liked")).is_empty());

    let mut albums = at("liked");
    albums.view = Some("albums".into());
    assert!(
        ordering::recall(&orders, "tones", &albums).is_empty(),
        "another view is another place"
    );

    for n in 0..ordering::REMEMBERED_PLACES {
        ordering::remember(&mut orders, "tones", &at(&n.to_string()), by_artist.clone());
    }
    assert_eq!(orders.len(), ordering::REMEMBERED_PLACES);
    assert!(ordering::recall(&orders, "tones", &at("liked")).is_empty());
    assert_eq!(ordering::recall(&orders, "tones", &at("0")), by_artist);

    ordering::remember(&mut orders, "tones", &at("0"), Vec::new());
    assert!(
        ordering::recall(&orders, "tones", &at("0")).is_empty(),
        "as listed forgets the place"
    );
}

#[test]
fn a_remembered_order_this_build_cant_read_costs_only_itself() {
    let config: SourceBrowserConfig = serde_json::from_value(serde_json::json!({
        "source": "plugin:tones",
        "orders": [
            {"source": "plugin:tones", "node": "a", "order": [{"key": "artist"}]},
            {"source": "plugin:tones", "node": "b", "order": [{"key": "mood"}]},
        ],
    }))
    .unwrap();

    assert_eq!(config.source, "plugin:tones");
    assert_eq!(config.orders.len(), 1);
    assert_eq!(
        ordering::recall(&config.orders, "plugin:tones", &at("a")),
        [level(SortName::Artist, false)]
    );

    let plain = serde_json::to_value(SourceBrowserConfig::default()).unwrap();
    assert!(plain.get("orders").is_none());
}

#[test]
fn the_control_shows_keys_as_an_order_and_a_field_on_its_own() {
    let levels = vec![level(SortName::Plays, true), level(SortName::Title, false)];
    let (order, field) = ordering::shown(&levels);
    assert_eq!(ordering::levels_of(&order), levels);
    assert_eq!(field, None);

    let on_field = vec![ordering::Level::field("pop".into(), true)];
    assert_eq!(
        ordering::shown(&on_field),
        (
            rox_library::order::Order::default(),
            Some(("pop".into(), true))
        )
    );
}

#[test]
fn rows_the_service_sorted_apart_stay_apart_and_runs_that_tie_are_finished() {
    let mut listing = Listing {
        entries: vec![
            track("b2", "B", "Two"),
            track("b1", "B", "One"),
            track("a2", "a", "Two"),
            track("a1", "a", "One"),
            track("c1", "C", "One"),
        ],
        values: vec![Values::new(); 5],
        order: vec![level(SortName::Artist, true), level(SortName::Album, false)],
        applied: vec![key(SortName::Artist, true)],
        ..Listing::default()
    };

    let order = {
        let rows = rows_of(&listing);
        ordering::finished(&rows, &listing.applied, listing.rest())
    };
    listing.reorder(order);

    assert_eq!(
        ids(&listing),
        ["b1", "b2", "a1", "a2", "c1"],
        "the service's artist order stands even where rox would sort it otherwise"
    );
}

#[test]
fn listens_are_keys_only_where_rox_holds_one() {
    let entries = [track("x", "A", ""), track("y", "B", "")];
    let values = [Values::new(), Values::new()];
    let played = Heard {
        plays: 3,
        last_played: 1_700_000_000,
        added: 1_600_000_000,
        rating: 0,
    };

    fn rows<'a>(
        entries: &'a [Entry],
        values: &'a [Values],
        heard: [Option<&'a Heard>; 2],
    ) -> Vec<ordering::Row<'a>> {
        entries
            .iter()
            .zip(values)
            .zip(heard)
            .map(|((entry, values), heard)| ordering::Row {
                entry,
                values,
                heard,
            })
            .collect()
    }

    let unheard = ordering::answerable(&rows(&entries, &values, [None, None]));
    assert!(unheard.contains(&SortKey::Artist));
    assert!(unheard.contains(&SortKey::Title));
    assert!(!unheard.contains(&SortKey::Plays));
    assert!(!unheard.contains(&SortKey::Album), "no row has an album");

    let heard = rows(&entries, &values, [None, Some(&played)]);
    let answerable = ordering::answerable(&heard);
    assert!(answerable.contains(&SortKey::Plays));
    assert!(answerable.contains(&SortKey::LastPlayed));
    assert!(answerable.contains(&SortKey::Added));

    let by_plays = ordering::finished(&heard, &[], &[level(SortName::Plays, false)]);
    assert_eq!(by_plays, [1, 0], "a row never played goes last");
}

#[test]
fn a_place_asks_again_when_rox_sent_less_than_it_takes() {
    let mut listing = Listing::default();
    let order = vec![
        level(SortName::Artist, false),
        level(SortName::Title, false),
    ];
    let takes = Sortable {
        keys: vec![SortName::Artist],
        fields: Vec::new(),
    };

    let first = listing.begin_sorted(Some(at("liked")), order.clone(), false);
    let unsorted = Page {
        sortable: takes.clone(),
        ..page(&["a"], None)
    };
    assert!(listing.short(first, &unsorted));

    let again = listing.begin_sorted(Some(at("liked")), order.clone(), true);
    assert!(
        !listing.short(again, &unsorted),
        "a second ask lands whatever it got"
    );

    let sorted = Page {
        sortable: takes,
        sorted: vec![key(SortName::Artist, false)],
        ..page(&["a"], None)
    };
    let fresh = listing.begin_sorted(Some(at("liked")), order, false);
    assert!(!listing.short(fresh, &sorted));

    let plain = listing.begin_sorted(Some(at("liked")), Vec::new(), false);
    assert!(!listing.short(plain, &unsorted), "as listed asks once");
}

#[test]
fn a_later_page_sorted_otherwise_lists_the_place_again_once() {
    let mut listing = Listing::default();
    let by_artist = vec![key(SortName::Artist, false)];

    let first = listing.begin_sorted(Some(at("liked")), levels(&by_artist), false);
    listing.land(
        first,
        Ok(Page {
            sorted: by_artist.clone(),
            ..page(&["a"], Some("2"))
        }),
    );
    assert_eq!(listing.applied, by_artist);
    assert_eq!(listing.order, levels(&by_artist));

    let next = listing.begin(None);
    assert_eq!(
        listing.land(next, Ok(page(&["b"], Some("3")))),
        Landed::Drifted
    );
    assert_eq!(ids(&listing), ["a"], "the drifted page isn't shown");

    listing.drifted = true;
    let next = listing.begin(None);
    assert_eq!(listing.land(next, Ok(page(&["b"], None))), Landed::Appended);
    assert!(
        listing.applied.is_empty(),
        "past one drift rox sorts the whole place"
    );
    assert!(listing.sorts_all_here());
}

fn keys_of(tracks: &[PluginTrack]) -> Vec<&str> {
    tracks.iter().map(|track| track.key.as_str()).collect()
}

#[test]
fn a_node_plays_in_the_order_it_would_show_in() {
    let read = SortedNode {
        entries: vec![
            track("b2", "B", "Two"),
            track("b1", "B", "One"),
            track("a2", "a", "Two"),
            track("a1", "a", "One"),
            node("more"),
        ],
        values: vec![Values::new(); 5],
        sorted: vec![key(SortName::Artist, true)],
    };
    let order = [level(SortName::Artist, true), level(SortName::Album, false)];

    let played = tracks_in_order(&read, &order, &HashMap::new());
    assert_eq!(
        keys_of(&played),
        ["b1", "b2", "a1", "a2"],
        "the service's levels stand and the rest are finished, with no node played"
    );
}

#[test]
fn a_node_rox_sorts_whole_plays_the_first_rows_it_would_show() {
    let count = SORT_CAP + 5;
    let entries: Vec<Entry> = (0..count)
        .map(|n| track(&format!("t{n}"), "A", ""))
        .collect();
    let heard: HashMap<String, Heard> = (0..count)
        .map(|n| {
            let heard = Heard {
                plays: n as u32,
                ..Heard::default()
            };
            (format!("t{n}"), heard)
        })
        .collect();
    let read = SortedNode {
        values: vec![Values::new(); entries.len()],
        entries,
        sorted: Vec::new(),
    };

    let played = tracks_in_order(&read, &[level(SortName::Plays, true)], &heard);
    assert_eq!(played.len(), SORT_CAP);
    assert_eq!(
        played[0].key,
        format!("t{}", count - 1),
        "the whole read is sorted before the cap cuts it"
    );
}

#[test]
fn track_number_goes_to_a_place_that_takes_it_and_rox_sorts_it_elsewhere() {
    let numbered = |key: &str, disc: u16, track_no: u16| {
        Entry::Track(PluginTrack {
            key: key.to_string(),
            disc_no: disc,
            track_no,
            ..PluginTrack::default()
        })
    };
    let entries = [
        numbered("d2t1", 2, 1),
        numbered("none", 1, 0),
        numbered("d1t10", 1, 10),
        numbered("d1t2", 1, 2),
    ];
    let values = vec![Values::new(); entries.len()];
    let heard = HashMap::new();
    let rows = order_rows(&entries, &values, &heard);

    assert!(ordering::answerable(&rows).contains(&SortKey::TrackNo));
    assert!(!ordering::answerable(&rows[1..2]).contains(&SortKey::TrackNo));

    let picked = ordering::levels_of(&rox_library::order::Order::by(SortKey::TrackNo, false));
    assert_eq!(ordering::wire(&picked), [key(SortName::TrackNumber, false)]);

    let takes = Sortable {
        keys: vec![SortName::TrackNumber],
        fields: Vec::new(),
    };
    assert_eq!(
        takes.sendable(&ordering::wire(&picked)),
        ordering::wire(&picked)
    );
    assert!(
        Sortable::default()
            .sendable(&ordering::wire(&picked))
            .is_empty(),
        "a place that doesn't declare it isn't sent it"
    );
    assert!(
        ordering::offer(&Sortable::default(), &ordering::answerable(&rows), &[])
            .runs
            .unwrap()
            .contains(&SortKey::TrackNo),
        "rox offers it where the tracks have numbers"
    );
    assert_eq!(
        ordering::offer(&takes, &[SortKey::TrackNo], &[])
            .runs
            .unwrap()
            .iter()
            .filter(|key| **key == SortKey::TrackNo)
            .count(),
        1,
        "the declared key and the one rox answers are one choice"
    );

    assert_eq!(
        ordering::shown(&picked).0,
        rox_library::order::Order::by(SortKey::TrackNo, false)
    );

    let order: Vec<&str> = ordering::finished(&rows, &[], &picked)
        .into_iter()
        .map(|ix| match &entries[ix] {
            Entry::Track(track) => track.key.as_str(),

            _ => "",
        })
        .collect();
    assert_eq!(order, ["d1t2", "d1t10", "d2t1", "none"]);

    // Remembered as the wire spells it, and readable back.
    let mut orders = Vec::new();
    let mut both = vec![level(SortName::Artist, false)];
    both.extend(picked);
    ordering::remember(&mut orders, "tones", &at("liked"), both.clone());
    let config = SourceBrowserConfig {
        orders,
        ..SourceBrowserConfig::default()
    };
    let saved = serde_json::to_value(&config).unwrap();
    assert_eq!(
        saved["orders"][0]["order"][1],
        serde_json::json!({ "key": "track_number", "descending": false })
    );

    let back: SourceBrowserConfig = serde_json::from_value(saved).unwrap();
    assert_eq!(ordering::recall(&back.orders, "tones", &at("liked")), both);
}

#[test]
fn an_older_remembered_track_number_level_reads_as_the_wire_key() {
    let config: SourceBrowserConfig = serde_json::from_value(serde_json::json!({
        "orders": [{
            "source": "tones",
            "node": "liked",
            "order": [
                { "key": "artist", "descending": false },
                { "own": "track_number", "descending": true },
            ],
        }],
    }))
    .unwrap();

    assert_eq!(
        ordering::recall(&config.orders, "tones", &at("liked")),
        [
            level(SortName::Artist, false),
            level(SortName::TrackNumber, true)
        ]
    );
}

#[test]
fn a_path_from_the_tree_becomes_the_trail() {
    let target = |id: &str| Target {
        id: id.to_string(),
        title: id.to_uppercase(),
        collection: false,
        kind: Some(NodeKind::Folder),
    };
    let place = Place::along(&[target("music"), target("rock")]);

    let trail: Vec<(&str, &str)> = place
        .trail
        .iter()
        .map(|crumb| (crumb.id.as_str(), crumb.title.as_str()))
        .collect();
    assert_eq!(trail, [("music", "MUSIC"), ("rock", "ROCK")]);
    assert!(place.query.is_none() && !place.library);
    assert_eq!(place.node().map(|crumb| crumb.id.as_str()), Some("rock"));

    let up = place.going_to(&target("music"));
    assert_eq!(
        up.trail.len(),
        1,
        "going to a node on the trail goes back up to it"
    );
}
