use super::*;

fn sent(start_ms: u64, title: &str) -> wire::Chapter {
    wire::Chapter {
        start_ms,
        title: title.into(),
    }
}

fn plugin_row(key: &str, duration_ms: Option<u32>) -> Locator {
    Locator::Plugin(PluginStream {
        source: "plugin:example".into(),
        key: key.into(),
        live: false,
        duration_ms,
    })
}

fn keys(streams: &[PluginStream]) -> Vec<&str> {
    streams.iter().map(|s| s.key.as_str()).collect()
}

#[test]
fn a_long_track_opens_whats_next_only_near_its_crossfade() {
    let held = Duration::from_secs(30);

    assert!(!preopen_due(held, Some(200.0), 6.0));
    assert!(preopen_due(held, Some(25.0), 6.0));
    assert!(
        !preopen_due(held, Some(25.0), 0.0),
        "no fade, a shorter lead"
    );
    assert!(
        !preopen_due(Duration::from_secs(1), Some(5.0), 6.0),
        "skipping through opens nothing"
    );
    assert!(preopen_due(held, None, 6.0), "no length, opens once held");
}

#[test]
fn the_second_entry_opens_only_when_it_plays_before_the_sweep() {
    let short_next = vec![
        plugin_row("a", Some(20_000)),
        plugin_row("b", Some(200_000)),
    ];
    assert_eq!(keys(&worth_preopening(short_next, Some(15.0))), ["a", "b"]);

    let long_next = vec![
        plugin_row("a", Some(200_000)),
        plugin_row("b", Some(200_000)),
    ];
    assert_eq!(keys(&worth_preopening(long_next, Some(15.0))), ["a"]);

    let unknown_next = vec![plugin_row("a", None), plugin_row("b", None)];
    assert_eq!(keys(&worth_preopening(unknown_next, Some(15.0))), ["a"]);
}

#[test]
fn chapters_come_sorted_with_the_blank_and_doubled_dropped() {
    let tidy = tidy_chapters(&[
        sent(271_000, " Story "),
        sent(0, "Intro"),
        sent(90_000, "  "),
        sent(271_000, "Again"),
    ]);

    assert_eq!(
        tidy,
        vec![
            Chapter {
                start_secs: 0.0,
                title: "Intro".into()
            },
            Chapter {
                start_secs: 271.0,
                title: "Story".into()
            },
        ]
    );
}

#[test]
fn a_reopen_with_no_chapters_forgets_the_old_ones() {
    let (source, key) = ("plugin:test-chapters", "reopened");
    note_chapters(source, key, &[sent(0, "Intro")]);
    assert_eq!(chapters(source, key).len(), 1);

    note_chapters(source, key, &[]);
    assert!(chapters(source, key).is_empty());
    assert!(chapters(source, "never-opened").is_empty());
}

#[test]
fn a_station_saves_where_it_got_to() {
    let station = Station {
        source: "plugin:example".into(),
        db_path: PathBuf::from("/nowhere/library.db"),
        at: Mutex::new(("t1".into(), Some("40".into()))),
        skip: Some("t1".into()),
    };

    let saved = continuation::Provider::saved(&station).expect("a station saves");
    let back: SavedStation = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        (
            back.source.as_str(),
            back.seed.as_str(),
            back.cursor.as_deref()
        ),
        ("plugin:example", "t1", Some("40"))
    );
    assert_eq!(back.skip.as_deref(), Some("t1"), "the seed stays skipped");

    let following = Station {
        at: Mutex::new((String::new(), None)),
        ..station
    };
    let saved = continuation::Provider::saved(&following).unwrap();
    let back: SavedStation = serde_json::from_str(&saved).unwrap();
    assert!(
        back.seed.is_empty(),
        "a follow-on station still seeds itself after a restart"
    );
}

#[test]
fn the_gate_wakes_a_waiter_when_it_opens() {
    let gate = Arc::new(Gate::new());
    let opener = Arc::clone(&gate);
    let thread = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        opener.open();
    });

    assert!(gate.wait(Duration::from_secs(10)));
    assert!(gate.is_open());
    thread.join().unwrap();
}

#[test]
fn a_gate_nobody_opens_gives_up_at_its_limit() {
    let gate = Gate::new();
    let began = Instant::now();

    assert!(!gate.wait(Duration::from_millis(50)));
    assert!(began.elapsed() >= Duration::from_millis(50));
}

#[test]
fn a_plugin_that_isnt_loaded_declares_nothing() {
    assert!(!declares_scrobble("plugin:never-loaded"));
    assert!(!declares_scrobble("subsonic:abc"));
}

fn folder_of(id: &str, caps: Value) -> Loaded {
    let document = json!({
        "id": id,
        "name": id,
        "version": "1",
        "api": 1,
        "entry": { "script": { "path": "run.sh", "interpreter": "sh" } },
        "capabilities": caps,
    });

    let manifest = rox_plugins::manifest::parse(&document.to_string()).unwrap();

    Loaded {
        id: id.into(),
        dir: PathBuf::from(id),
        origin: Origin::Folder,
        kind: manifest.kind(),
        manifest: Some(manifest),
        document,
        hash: format!("{id}-hash"),
        programs: Vec::new(),
        error: None,
        icon: None,
        action_icons: Vec::new(),
    }
}

#[test]
fn a_renderer_is_not_started_with_the_plugins() {
    let renderer = folder_of("bars", json!({ "renderer": { "label": "Bars" } }));
    let source = folder_of("tones", json!({ "source": { "label": "Tones" } }));
    let provider = folder_of("words", json!({ "providers": { "lyrics": true } }));

    assert!(!hosts(&renderer), "a renderer gets no host");
    assert!(hosts(&source) && hosts(&provider));

    assert!(is_renderer(&renderer));
    assert!(!is_renderer(&source) && !is_renderer(&provider));

    let manifest = renderer.manifest.as_ref().unwrap();
    assert_eq!(grants(manifest), [Grant::MusicSignals, Grant::Pointer]);
    assert!(grants(source.manifest.as_ref().unwrap()).is_empty());

    assert_eq!(
        changes(&source.document, &renderer.document),
        [
            Change::CapabilityAdded("renderer".into()),
            Change::CapabilityRemoved("source".into()),
        ]
    );
}

#[test]
fn plugins_off_stops_plugins_and_never_hosts_a_renderer() {
    let folders = [
        folder_of("bars", json!({ "renderer": { "label": "Bars" } })),
        folder_of("tones", json!({ "source": { "label": "Tones" } })),
    ];
    let on = |kind: Kind, id: &str| PluginRecord {
        id: id.into(),
        kind,
        enabled: true,
        ..Default::default()
    };
    let records = || vec![on(Kind::Renderer, "bars"), on(Kind::Plugin, "tones")];

    let with_plugins: Vec<String> = hosted(records(), &folders, &[], true).into_keys().collect();
    assert_eq!(with_plugins, ["plugin:tones"], "never the renderer");

    assert!(
        hosted(records(), &folders, &[], false).is_empty(),
        "a plugin switched on gets no host while plugins are off"
    );
    assert!(
        hosted(records(), &folders, &["plugin/tones".into()], true).is_empty(),
        "nor one changed since its approval"
    );
}

#[test]
fn a_renderer_is_granted_what_its_manifest_asks_and_nothing_more() {
    let grants_of = |renderer: Value| {
        let folder = folder_of("bars", json!({ "renderer": renderer }));
        grants(folder.manifest.as_ref().unwrap())
    };
    let band = json!([{ "kind": "band", "low": 30, "high": 120 }]);
    use Grant::*;

    let cases = [
        (json!({ "label": "B" }), vec![MusicSignals, Pointer]),
        (
            json!({ "label": "B", "palette": true }),
            vec![MusicSignals, Pointer, Palette],
        ),
        (
            json!({ "label": "B", "cover": true }),
            vec![MusicSignals, Pointer, Cover],
        ),
        (
            json!({ "label": "B", "signals": band }),
            vec![MusicSignals, Pointer, WantedSignals],
        ),
        (
            json!({ "label": "B", "signals": band, "palette": true, "cover": true }),
            vec![MusicSignals, Pointer, WantedSignals, Palette, Cover],
        ),
        (
            json!({ "label": "B", "palette": false, "cover": false, "signals": [] }),
            vec![MusicSignals, Pointer],
        ),
        (
            json!({ "label": "B", "signals": [{ "kind": "sparkle" }] }),
            vec![MusicSignals, Pointer],
        ),
        (
            json!({ "label": "B", "gpu": true }),
            vec![MusicSignals, Pointer],
        ),
        (
            json!({ "label": "B", "spectrum": true }),
            vec![MusicSignals, Pointer, Spectrum],
        ),
        (
            json!({ "label": "B", "spectrum": false }),
            vec![MusicSignals, Pointer],
        ),
        (
            json!({ "label": "B", "tags": true }),
            vec![MusicSignals, Pointer, Tags],
        ),
        (
            json!({ "label": "B", "signals": band, "palette": true, "cover": true, "spectrum": true }),
            vec![
                MusicSignals,
                Pointer,
                WantedSignals,
                Palette,
                Cover,
                Spectrum,
            ],
        ),
    ];

    for (renderer, want) in cases {
        assert_eq!(grants_of(renderer.clone()), want, "{renderer}");
    }
}

#[test]
fn a_sandboxed_renderers_asks_are_grants_and_unconfined_a_change() {
    let doc = |renderer: Value| folder_of("bars", json!({ "renderer": renderer })).document;
    let bare = doc(json!({ "label": "B" }));
    let pictures = doc(json!({ "label": "B", "access": { "read": ["pictures"] } }));

    assert_eq!(
        changes(
            &bare,
            &doc(json!({ "label": "B", "access": { "network": true, "read": ["library"] } }))
        ),
        [
            Change::Grant(Grant::Network),
            Change::Grant(Grant::ReadLibrary)
        ]
    );
    assert_eq!(
        changes(&bare, &pictures),
        [Change::Grant(Grant::ReadFolders)]
    );

    let more = doc(json!({ "label": "B", "access": { "read": ["pictures", "videos"] } }));
    assert_eq!(
        changes(&pictures, &more),
        [Change::Grant(Grant::ReadFolders)]
    );
    let unknown = doc(json!({ "label": "B", "access": { "read": ["pictures", "holograms"] } }));
    assert!(changes(&pictures, &unknown).is_empty());

    let loose = doc(json!({ "label": "B", "unconfined": true }));
    assert_eq!(changes(&bare, &loose), [Change::Unconfined(true)]);
    assert_eq!(changes(&loose, &bare), [Change::Unconfined(false)]);
}

#[test]
fn a_plugins_sandbox_asks_are_grants_and_leaving_it_a_change() {
    let doc = |extra: Value| {
        let mut caps = json!({ "source": { "label": "T" } });
        for (key, value) in extra.as_object().unwrap() {
            caps[key] = value.clone();
        }
        folder_of("tones", caps).document
    };
    let plain = doc(json!({}));
    let closed = doc(json!({ "sandbox": {} }));
    let open = doc(json!({ "sandbox": { "network": true, "read": ["library"] } }));

    assert!(changes(&plain, &closed).is_empty());
    assert!(changes(&closed, &plain).is_empty());
    assert_eq!(
        changes(&closed, &open),
        [
            Change::Grant(Grant::Network),
            Change::Grant(Grant::ReadLibrary)
        ]
    );
    assert_eq!(
        dropped(&open, &closed),
        [Grant::Network, Grant::ReadLibrary]
    );

    let loose = doc(json!({ "unconfined": true }));
    assert_eq!(changes(&closed, &loose), [Change::Unconfined(true)]);
    assert_eq!(changes(&plain, &loose), [Change::Unconfined(true)]);
    assert_eq!(changes(&loose, &plain), [Change::Unconfined(false)]);

    assert!(grants_in(&plain).is_empty());
    assert!(grants_in(&loose).is_empty(), "no asks outside the sandbox");
    assert_eq!(grants_in(&open), [Grant::Network, Grant::ReadLibrary]);
}

#[test]
fn another_host_list_or_picked_field_is_a_change_to_approve() {
    let doc = |sandbox: Value| {
        json!({
            "id": "p", "name": "P", "version": "1", "api": 1,
            "entry": { "native": { "linux-x86_64": "a" } },
            "capabilities": { "source": { "label": "P" }, "sandbox": sandbox },
        })
    };

    let one = doc(json!({ "network": ["api.example.org"] }));
    let two = doc(json!({ "network": ["api.example.org", "*.cdn.example.org"] }));
    assert_eq!(changes(&one, &two), [Change::Grant(Grant::Hosts)]);
    assert!(changes(&one, &one).is_empty());
    assert_eq!(dropped(&two, &doc(json!({}))), [Grant::Hosts]);

    let any = doc(json!({ "network": true }));
    assert_eq!(changes(&any, &one), [Change::Grant(Grant::Hosts)]);
    assert_eq!(dropped(&any, &one), [Grant::Network]);

    let picked = doc(json!({ "read": ["config:folder"] }));
    let other = doc(json!({ "read": ["config:elsewhere"] }));
    assert_eq!(
        changes(&doc(json!({})), &picked),
        [Change::Grant(Grant::PickedFolder)]
    );
    assert_eq!(
        changes(&picked, &other),
        [Change::Grant(Grant::PickedFolder)]
    );
}

#[test]
fn a_renderer_that_asks_for_more_shows_it_on_the_card() {
    let doc = |renderer: Value| folder_of("bars", json!({ "renderer": renderer })).document;
    let bare = doc(json!({ "label": "B" }));
    let band = json!([{ "kind": "band", "low": 30, "high": 120 }]);

    assert_eq!(
        changes(
            &bare,
            &doc(json!({ "label": "B", "palette": true, "cover": true }))
        ),
        [Change::Grant(Grant::Palette), Change::Grant(Grant::Cover)]
    );
    assert_eq!(
        changes(&bare, &doc(json!({ "label": "B", "signals": band }))),
        [Change::Grant(Grant::WantedSignals)]
    );

    let two = json!([
        { "kind": "band", "low": 30, "high": 120 },
        { "kind": "level" },
    ]);
    let with_band = doc(json!({ "label": "B", "signals": band, "cover": true }));
    assert_eq!(
        changes(
            &with_band,
            &doc(json!({ "label": "B", "signals": two, "cover": true }))
        ),
        [Change::Grant(Grant::WantedSignals)]
    );
    assert!(changes(&with_band, &bare).is_empty());
    assert!(changes(&with_band, &with_band).is_empty());

    let with_spectrum =
        doc(json!({ "label": "B", "signals": band, "cover": true, "spectrum": true }));
    assert_eq!(
        changes(&with_band, &with_spectrum),
        [Change::Grant(Grant::Spectrum)]
    );
    assert_eq!(
        since(&with_band, "a", &with_spectrum, "b"),
        Since::Declared(vec![Change::Grant(Grant::Spectrum)])
    );
    assert!(
        changes(&with_spectrum, &with_band).is_empty(),
        "asking for less"
    );

    let tagged = doc(json!({ "label": "B", "signals": band, "cover": true, "tags": true }));
    assert_eq!(changes(&with_band, &tagged), [Change::Grant(Grant::Tags)]);
    assert_eq!(
        since(&with_band, "a", &tagged, "b"),
        Since::Declared(vec![Change::Grant(Grant::Tags)])
    );
    assert_eq!(dropped(&tagged, &with_band), [Grant::Tags]);

    let gpu = doc(json!({ "label": "B", "gpu": true }));
    assert!(changes(&bare, &gpu).is_empty());
    assert_eq!(since(&bare, "a", &gpu, "b"), Since::Manifest);

    assert_eq!(
        since(&with_band, "a", &bare, "b"),
        Since::Manifest,
        "dropping a grant is a manifest change"
    );
    assert_eq!(
        dropped(&with_band, &bare),
        [Grant::WantedSignals, Grant::Cover]
    );
    assert!(dropped(&bare, &with_band).is_empty());
}

#[test]
fn developer_mode_approves_only_an_unchanged_manifest() {
    let approved = folder_of("bars", json!({ "renderer": { "label": "B" } })).document;
    let mut relabelled = approved.clone();
    relabelled["capabilities"]["renderer"]["label"] = json!("Bars");
    let mut redescribed = approved.clone();
    redescribed["meta"] = json!({ "description": "Louder." });
    let mut asking = approved.clone();
    asking["capabilities"]["renderer"]["palette"] = json!(true);

    assert!(redevelops(&since(&approved, "old", &approved, "new")));

    for now in [&relabelled, &redescribed, &asking] {
        assert!(!redevelops(&since(&approved, "old", now, "new")), "{now}");
    }
    assert!(matches!(
        since(&approved, "old", &asking, "new"),
        Since::Declared(_)
    ));
    assert_eq!(since(&approved, "old", &relabelled, "new"), Since::Manifest);

    assert!(!redevelops(&since(&approved, "same", &approved, "same")));
}

fn manifest(caps: Value, programs: Value, entry: &str) -> Value {
    json!({
        "id": "tones",
        "entry": { "script": { "path": entry, "interpreter": "python3" } },
        "capabilities": caps,
        "programs": programs,
    })
}

#[test]
fn an_unchanged_manifest_has_no_changes() {
    let doc = manifest(json!({ "source": { "label": "T" } }), json!(["a"]), "t.py");
    assert!(changes(&doc, &doc).is_empty());
}

#[test]
fn a_new_provider_domain_shows_on_the_card() {
    let before = manifest(
        json!({ "providers": { "lyrics": true } }),
        json!([]),
        "t.py",
    );
    let after = manifest(
        json!({ "providers": { "lyrics": true, "metadata": true } }),
        json!([]),
        "t.py",
    );
    assert_eq!(
        changes(&before, &after),
        vec![Change::ProviderAdded(ProviderDomain::Metadata)]
    );

    let bare = manifest(json!({}), json!([]), "t.py");
    let both = manifest(
        json!({ "providers": { "lyrics": true, "artist": true, "metadata": false } }),
        json!([]),
        "t.py",
    );
    assert_eq!(
        changes(&bare, &both),
        vec![
            Change::CapabilityAdded("providers".into()),
            Change::ProviderAdded(ProviderDomain::Lyrics),
            Change::ProviderAdded(ProviderDomain::Artist),
        ]
    );
}

#[test]
fn changed_arguments_are_a_changed_entry() {
    let before = manifest(json!({ "source": { "label": "T" } }), json!([]), "t.py");
    let mut after = before.clone();
    after["entry"]["script"]["args"] = json!(["-X", "dev"]);

    assert_eq!(changes(&before, &after), vec![Change::Entry]);
}

#[test]
fn the_diff_names_what_an_approval_would_grant() {
    let before = manifest(
        json!({ "source": { "label": "T" } }),
        json!(["a", "b"]),
        "t.py",
    );
    let after = manifest(
        json!({ "source": { "label": "T", "scrobble": true }, "panels": [] }),
        json!(["b", "c"]),
        "u.py",
    );

    assert_eq!(
        changes(&before, &after),
        vec![
            Change::CapabilityAdded("panels".into()),
            Change::ProgramAdded("c".into()),
            Change::Scrobble(true),
            Change::Entry,
        ]
    );

    let dropped = manifest(json!({}), json!(["b"]), "t.py");
    assert_eq!(
        changes(&before, &dropped),
        vec![Change::CapabilityRemoved("source".into())]
    );
}

#[test]
fn features_and_actions_inside_a_source_show_too() {
    let export = json!({ "id": "export", "label": "Export", "on": ["track"] });
    let before = manifest(
        json!({ "source": { "label": "T", "radio": true, "actions": [export] } }),
        json!([]),
        "t.py",
    );

    let changed = json!({ "id": "export", "label": "Export", "on": ["track", "node"] });
    let download = json!({ "id": "download", "label": "Download", "on": ["track"] });
    let after = manifest(
        json!({ "source": { "label": "T", "radio": true, "links": true,
                            "actions": [changed, download] } }),
        json!([]),
        "t.py",
    );

    assert_eq!(
        changes(&before, &after),
        vec![
            Change::CapabilityAdded("links".into()),
            Change::ActionChanged("Export".into()),
            Change::ActionAdded("Download".into()),
        ]
    );
}

#[test]
fn declaring_favourites_shows_as_a_new_capability() {
    let add = json!({ "id": "add", "label": "Add", "on": ["track"] });
    let drop = json!({ "id": "drop", "label": "Drop", "on": ["track"] });
    let before = manifest(
        json!({ "source": { "label": "T", "actions": [add.clone(), drop.clone()] } }),
        json!([]),
        "t.py",
    );
    let after = manifest(
        json!({ "source": { "label": "T", "actions": [add, drop],
                            "favourites": { "add": "add", "remove": "drop" } } }),
        json!([]),
        "t.py",
    );

    assert_eq!(
        changes(&before, &after),
        vec![Change::CapabilityAdded("favourites".into())]
    );
}

#[test]
fn declaring_ratings_shows_as_a_new_capability() {
    let before = manifest(json!({ "source": { "label": "T" } }), json!([]), "t.py");
    let after = manifest(
        json!({ "source": { "label": "T", "ratings": true } }),
        json!([]),
        "t.py",
    );

    assert_eq!(
        changes(&before, &after),
        vec![Change::CapabilityAdded("ratings".into())]
    );
}

#[test]
fn declaring_plays_shows_as_a_new_capability() {
    let before = manifest(
        json!({ "source": { "label": "T", "scrobble": true } }),
        json!([]),
        "t.py",
    );
    let after = manifest(
        json!({ "source": { "label": "T", "scrobble": true, "plays": true } }),
        json!([]),
        "t.py",
    );

    assert_eq!(
        changes(&before, &after),
        vec![Change::CapabilityAdded("plays".into())]
    );
}

#[test]
fn a_cover_asks_for_its_size_and_a_plugin_that_ignores_it_still_answers() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(ignores) = crate::plugin_ratings::tests::echo(&tmp, json!({})) else {
        return;
    };
    assert!(cover_from(&ignores, "t1", 512).is_some());
    ignores.stop("test over");

    let sized = crate::plugin_ratings::tests::echo(&tmp, json!({ "cover_size": 1280 })).unwrap();
    assert!(cover_from(&sized, "t1", 1280).is_some());
    assert!(cover_from(&sized, "t1", 512).is_none());
    sized.stop("test over");
}

#[test]
fn a_focus_refresh_waits_out_the_gap_and_anything_asking() {
    let start = Instant::now();
    let mut asked = Asked::default();

    assert!(asked.claim("plugin:a", start), "never asked");
    assert!(!asked.claim("plugin:a", start), "a refresh is in flight");

    asked.release("plugin:a", start);
    assert!(!asked.claim("plugin:a", start + FOCUS_REFRESH_GAP / 2));
    assert!(asked.claim("plugin:a", start + FOCUS_REFRESH_GAP));
    asked.release("plugin:a", start + FOCUS_REFRESH_GAP);

    asked.hold("plugin:b");
    assert!(!asked.claim("plugin:b", start), "a sync is asking");
    asked.release("plugin:b", start);
    assert!(
        !asked.claim("plugin:b", start + FOCUS_REFRESH_GAP / 2),
        "a sync's ask counts toward the gap"
    );
}

#[test]
fn favourites_or_a_when_has_library_rows_asked_for_their_flags() {
    let cap = |source: Value| -> SourceCap { serde_json::from_value(source).unwrap() };
    let add = json!({ "id": "add", "label": "Add", "on": ["track"] });
    let drop = json!({ "id": "drop", "label": "Drop", "on": ["track"] });

    assert!(!asks_flags_of(&cap(
        json!({ "label": "T", "actions": [add.clone()] })
    )));
    assert!(asks_flags_of(&cap(json!({
        "label": "T", "actions": [add.clone(), drop],
        "favourites": { "add": "add", "remove": "drop" }
    }))));
    assert!(asks_flags_of(&cap(json!({
        "label": "T",
        "actions": [{ "id": "add", "label": "Add", "on": ["track"], "when": "!favourite" }]
    }))));
}

#[test]
fn a_reapproval_claims_only_what_it_compared() {
    let mut approved = manifest(json!({ "source": { "label": "T" } }), json!([]), "t.py");
    approved["version"] = json!("1.0.0");
    approved["meta"] = json!({ "description": "Tones." });

    let mut meta = approved.clone();
    meta["meta"]["description"] = json!("Tones, louder.");
    assert_eq!(since(&approved, "old", &meta, "new"), Since::Manifest);

    assert_eq!(since(&approved, "old", &approved, "new"), Since::Files);

    let mut caps = approved.clone();
    caps["capabilities"]["panels"] = json!([]);
    let declared = Since::Declared(vec![Change::CapabilityAdded("panels".into())]);
    assert_eq!(since(&approved, "old", &caps, "new"), declared);

    let mut both = caps.clone();
    both["meta"]["description"] = json!("Tones, louder.");
    assert_eq!(since(&approved, "old", &both, "new"), declared);

    assert_eq!(since(&approved, "old", &approved, "old"), Since::Nothing);
}

#[test]
fn a_first_approval_diffs_against_nothing() {
    let doc = manifest(json!({ "source": { "label": "T" } }), json!([]), "t.py");
    assert_eq!(
        changes(&Value::Null, &doc),
        vec![Change::CapabilityAdded("source".into()), Change::Entry]
    );
}

fn results(found: &[(&str, &str)]) -> Vec<PluginTrack> {
    found
        .iter()
        .map(|&(artist, title)| PluginTrack {
            key: format!("{artist}/{title}"),
            artist: artist.into(),
            title: title.into(),
            ..Default::default()
        })
        .collect()
}

#[test]
fn the_same_song_wins_over_a_result_ranked_above_it() {
    let found = results(&[
        ("Air", "Sexy Boy (Karaoke Version)"),
        ("Air", "Kelly Watch the Stars"),
        ("Air", "Sexy Boy"),
        ("Air", "Sexy Boy"),
    ]);
    assert_eq!(same_song(&found, "air", "Sexy Boy"), Some(2));
}

#[test]
fn a_bracketed_qualifier_on_either_side_is_still_the_song() {
    let found = results(&[("Boards of Canada", "Olson (2013 Remaster)")]);
    assert_eq!(same_song(&found, "Boards of Canada", "Olson"), Some(0));

    let found = results(&[("Boards of Canada", "Olson")]);
    assert_eq!(
        same_song(&found, "Boards of Canada", "Olson (Remastered)"),
        Some(0)
    );
}

#[test]
fn a_cover_by_another_artist_is_not_the_song() {
    let found = results(&[("Some Covers Band", "Roygbiv")]);
    assert_eq!(same_song(&found, "Boards of Canada", "Roygbiv"), None);
}

#[test]
fn two_takes_that_differ_only_by_qualifier_settle_nothing() {
    let found = results(&[("Air", "Sexy Boy (Live)"), ("Air", "Sexy Boy (Demo)")]);
    assert_eq!(same_song(&found, "Air", "Sexy Boy"), None);
}

#[test]
fn a_credit_list_or_an_album_artist_finds_the_lead() {
    let found = results(&[("Lemaitre, Sofiloud", "Trip Sitter")]);
    assert_eq!(same_song(&found, "Lemaitre", "Trip Sitter"), Some(0));

    let mut found = results(&[("Sofiloud & Lemaitre", "Trip Sitter")]);
    found[0].album_artist = "Lemaitre".into();
    assert_eq!(same_song(&found, "Lemaitre", "Trip Sitter"), Some(0));
}

#[test]
fn no_results_find_nothing() {
    assert_eq!(same_song(&[], "Air", "Sexy Boy"), None);
}

struct Installing(PathBuf);

impl Installing {
    fn new(tag: &str) -> Installing {
        let root =
            std::env::temp_dir().join(format!("rox-services-install-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);

        let folder = root.join("src/tones");
        std::fs::create_dir_all(folder.join("bin")).unwrap();
        std::fs::write(folder.join("bin/tones"), "binary").unwrap();
        let manifest = format!(
            r#"{{ "id": "tones", "name": "Tones", "version": "1", "api": 1,
                     "entry": {{ "native": {{ "{}": "bin/tones" }} }} }}"#,
            rox_plugins::manifest::platform()
        );
        std::fs::write(folder.join("plugin.json"), manifest).unwrap();
        package::pack(&folder, Kind::Plugin, &root.join("tones-1.0.roxp")).unwrap();

        Installing(root)
    }

    fn archive(&self) -> PathBuf {
        self.0.join("tones-1.0.roxp")
    }

    fn plugins(&self) -> PathBuf {
        self.0.join("plugins")
    }

    fn renderer(&self) -> PathBuf {
        let folder = self.0.join("src/glow");
        std::fs::create_dir_all(folder.join("bin")).unwrap();
        std::fs::write(folder.join("bin/glow"), "binary").unwrap();
        let manifest = format!(
            r#"{{ "id": "glow", "name": "Glow", "version": "1", "api": 1,
                     "entry": {{ "native": {{ "{}": "bin/glow" }} }},
                     "capabilities": {{ "renderer": {{ "label": "Glow" }} }} }}"#,
            rox_plugins::manifest::platform()
        );
        std::fs::write(folder.join("renderer.json"), manifest).unwrap();

        let archive = self.0.join("glow-1.0.roxr");
        package::pack(&folder, Kind::Renderer, &archive).unwrap();
        archive
    }
}

impl Drop for Installing {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn install_copies_the_package_under_its_id() {
    let scratch = Installing::new("copies");

    let id = install_into(&scratch.archive(), &scratch.0).unwrap();
    assert_eq!(id, "tones");

    let names: Vec<String> = std::fs::read_dir(scratch.plugins())
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["tones.roxp"]);
    assert_eq!(
        std::fs::read(scratch.plugins().join("tones.roxp")).unwrap(),
        std::fs::read(scratch.archive()).unwrap()
    );

    assert_eq!(
        install_into(&scratch.archive(), &scratch.0).unwrap(),
        "tones"
    );
}

#[test]
fn a_renderer_installs_into_the_renderers_folder() {
    let scratch = Installing::new("renderer");
    let archive = scratch.renderer();

    assert_eq!(install_into(&archive, &scratch.0).unwrap(), "glow");
    assert!(scratch.0.join("renderers/glow.roxr").is_file());
    assert!(
        !scratch.plugins().exists(),
        "nothing lands among the plugins"
    );

    assert_eq!(
        install_file_as(&archive, Kind::Plugin).unwrap_err(),
        "this is a renderer: renderers.install and renderers.pack take it"
    );
}

#[test]
fn a_plugin_and_a_renderer_with_one_id_both_install() {
    let scratch = Installing::new("one-id");
    std::fs::create_dir_all(scratch.0.join("renderers/tones")).unwrap();
    assert_eq!(
        install_into(&scratch.archive(), &scratch.0).unwrap(),
        "tones"
    );

    let folder = scratch.0.join("src/glow");
    let renderer = scratch.renderer();
    let manifest = std::fs::read_to_string(folder.join("renderer.json"))
        .unwrap()
        .replace(r#""id": "glow""#, r#""id": "tones""#);
    std::fs::write(folder.join("renderer.json"), manifest).unwrap();
    std::fs::remove_file(&renderer).unwrap();
    std::fs::remove_dir_all(scratch.0.join("renderers/tones")).unwrap();
    let renamed = scratch.0.join("src/renderer/tones");
    std::fs::create_dir_all(renamed.parent().unwrap()).unwrap();
    std::fs::rename(&folder, &renamed).unwrap();
    let named = scratch.0.join("tones.roxr");
    package::pack(&renamed, Kind::Renderer, &named).unwrap();

    assert_eq!(install_into(&named, &scratch.0).unwrap(), "tones");
    assert!(scratch.plugins().join("tones.roxp").is_file());
    assert!(scratch.0.join("renderers/tones.roxr").is_file());
}

#[test]
fn install_refuses_an_id_a_folder_holds() {
    let scratch = Installing::new("folder");
    std::fs::create_dir_all(scratch.plugins().join("tones")).unwrap();

    let err = install_into(&scratch.archive(), &scratch.0).unwrap_err();
    assert_eq!(
        err,
        LoadError::Held {
            holder: Holder::Folder("plugins/tones".into()),
            kind: Kind::Plugin,
            id: "tones".into()
        }
    );
    assert!(!scratch.plugins().join("tones.roxp").exists());
}

#[test]
fn install_refuses_an_id_another_package_holds() {
    let scratch = Installing::new("package");
    std::fs::create_dir_all(scratch.plugins()).unwrap();
    std::fs::copy(scratch.archive(), scratch.plugins().join("old.roxp")).unwrap();

    let err = install_into(&scratch.archive(), &scratch.0).unwrap_err();
    assert_eq!(err.to_string(), "old.roxp already holds plugin tones");
    assert!(!scratch.plugins().join("tones.roxp").exists());
}

/// A data folder with both kinds' folders, a folder elsewhere, and a stand-in trash
/// that only ever moves into its own scratch folder.
struct Trashing(PathBuf);

impl Trashing {
    fn new(tag: &str) -> Trashing {
        let root =
            std::env::temp_dir().join(format!("rox-services-trash-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);

        for dir in ["data/plugins", "data/renderers", "elsewhere/work", "trash"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("elsewhere/work/renderer.json"), "{}").unwrap();

        Trashing(root)
    }

    fn roots(&self) -> Vec<PathBuf> {
        vec![self.0.join("data/plugins"), self.0.join("data/renderers")]
    }

    fn renderers(&self) -> PathBuf {
        self.0.join("data/renderers")
    }

    fn trashed(&self) -> Vec<String> {
        std::fs::read_dir(self.0.join("trash"))
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect()
    }

    fn trash(&self) -> impl FnOnce(&Path) -> Result<(), String> + '_ {
        move |entry: &Path| {
            let name = entry.file_name().unwrap();
            std::fs::rename(entry, self.0.join("trash").join(name)).map_err(|e| e.to_string())
        }
    }
}

impl Drop for Trashing {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn uninstall_trashes_a_folder_or_a_package_in_its_kinds_folder() {
    let scratch = Trashing::new("both");
    let folder = scratch.renderers().join("glow");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("renderer.json"), "{}").unwrap();
    let archive = scratch.0.join("data/plugins/tones.roxp");
    std::fs::write(&archive, "zip").unwrap();

    trash_entry(&folder, &scratch.roots(), scratch.trash()).unwrap();
    trash_entry(&archive, &scratch.roots(), scratch.trash()).unwrap();

    let mut trashed = scratch.trashed();
    trashed.sort();
    assert_eq!(trashed, ["glow", "tones.roxp"]);
    assert!(!folder.exists() && !archive.exists());
}

#[cfg(unix)]
#[test]
fn uninstall_trashes_a_linked_folder_as_the_link() {
    let scratch = Trashing::new("link");
    let link = scratch.renderers().join("work");
    std::os::unix::fs::symlink(scratch.0.join("elsewhere/work"), &link).unwrap();

    trash_entry(&link, &scratch.roots(), scratch.trash()).unwrap();

    assert_eq!(scratch.trashed(), ["work"]);
    assert!(link.symlink_metadata().is_err());
    assert!(
        scratch.0.join("elsewhere/work/renderer.json").is_file(),
        "what the link pointed at stays"
    );
}

#[test]
fn uninstall_refuses_a_path_that_escapes_the_kinds_folders() {
    let scratch = Trashing::new("escape");
    std::fs::create_dir_all(scratch.renderers().join("glow")).unwrap();

    for path in [
        scratch.0.join("elsewhere/work"),
        scratch.renderers().join("glow/../../../elsewhere/work"),
        scratch.renderers().join(".."),
        scratch.renderers(),
        scratch.renderers().join("glow/inner"),
    ] {
        let mut called = false;
        let err = trash_entry(&path, &scratch.roots(), |_| {
            called = true;
            Ok(())
        })
        .unwrap_err();

        assert!(
            err.contains("isn't in the plugins or renderers folder"),
            "{err}"
        );
        assert!(!called, "{} reached the trash", path.display());
    }
    assert!(scratch.0.join("elsewhere/work/renderer.json").is_file());
}

#[cfg(unix)]
#[test]
fn uninstall_refuses_a_kinds_folder_reached_through_a_link() {
    let scratch = Trashing::new("linked-parent");
    let into = scratch.renderers().join("into");
    std::os::unix::fs::symlink(scratch.0.join("elsewhere"), &into).unwrap();

    let err = trash_entry(&into.join("work"), &scratch.roots(), scratch.trash()).unwrap_err();

    assert!(
        err.contains("isn't in the plugins or renderers folder"),
        "{err}"
    );
    assert!(scratch.0.join("elsewhere/work/renderer.json").is_file());
}

#[test]
fn a_failed_trash_leaves_the_files_and_says_why() {
    let scratch = Trashing::new("fails");
    let folder = scratch.renderers().join("glow");
    std::fs::create_dir_all(&folder).unwrap();

    let err = trash_entry(&folder, &scratch.roots(), |_| {
        Err("no trash on this volume".to_string())
    })
    .unwrap_err();

    assert_eq!(err, "no trash on this volume");
    assert!(folder.is_dir());
}

fn level(by: SortBy, descending: bool) -> SortLevel {
    SortLevel { by, descending }
}

fn first_page(page: Value) -> wire::Page {
    wire::decode(page).unwrap()
}

#[test]
fn a_place_takes_the_sorts_its_first_page_offered() {
    let page = first_page(json!({
        "entries": [],
        "sorts": ["plays", "loudness", "plays", "year"],
        "fields": [
            {"id": "pop", "label": "Popularity", "kind": "percent", "sorts": true},
            {"id": "note", "label": "Note", "kind": "text"},
        ],
    }));
    let sortable = Sortable::of(&page);
    assert_eq!(
        sortable.keys,
        [SortName::Plays, SortName::Year],
        "unknown and doubled names drop"
    );
    assert_eq!(sortable.fields, ["pop"]);

    let plays = level(SortBy::Key(SortName::Plays), true);
    let pop = level(SortBy::Field("pop".into()), false);
    let title = level(SortBy::Key(SortName::Title), false);
    let note = level(SortBy::Field("note".into()), false);

    assert_eq!(
        sortable.sendable(&[plays.clone(), pop.clone()]),
        [plays.clone(), pop.clone()]
    );
    assert_eq!(
        sortable.sendable(&[plays.clone(), title.clone(), pop.clone()]),
        vec![plays.clone()],
        "a level after one the place can't take stays with rox"
    );
    assert!(sortable.sendable(&[title, plays.clone()]).is_empty());
    assert!(
        sortable.sendable(&[note]).is_empty(),
        "a field that doesn't sort"
    );

    let nine: Vec<SortLevel> = std::iter::repeat_n(plays, MAX_SORT + 1).collect();
    assert_eq!(sortable.sendable(&nine).len(), MAX_SORT);
}

#[test]
fn a_sort_goes_only_to_a_place_that_offered_one() {
    let source = "plugin:sort-blind-test";
    let place = Place::Browse {
        node: Some("n".into()),
        view: None,
    };
    let plays = vec![level(SortBy::Key(SortName::Plays), true)];

    assert!(
        sent_sort(source, &place, &plays).is_empty(),
        "a place never listed"
    );

    let mut params = json!({"node": "n", "cursor": null});
    with_sort(&mut params, &[]);
    assert_eq!(
        params,
        json!({"node": "n", "cursor": null}),
        "no sort sent leaves no key"
    );

    let silent = first_page(json!({"entries": []}));
    let (sortable, sorted) = settle_sort(source, place.clone(), true, &silent, &[]);
    assert!(sortable.is_empty() && sorted.is_empty());
    assert!(
        sent_sort(source, &place, &plays).is_empty(),
        "a place that offered nothing"
    );

    let offers = first_page(json!({"entries": [], "sorts": ["plays"]}));
    settle_sort(source, place.clone(), true, &offers, &[]);
    assert_eq!(sent_sort(source, &place, &plays), plays);

    with_sort(&mut params, &plays);
    assert_eq!(
        params["sort"],
        json!([{"key": "plays", "descending": true}])
    );

    let elsewhere = Place::Browse {
        node: Some("n".into()),
        view: Some("albums".into()),
    };
    assert!(
        sent_sort(source, &elsewhere, &plays).is_empty(),
        "each view is its own place"
    );

    sorting::forget(source);
    assert!(
        sent_sort(source, &place, &plays).is_empty(),
        "a restarted plugin starts over"
    );
}

#[test]
fn an_echo_that_isnt_the_start_of_the_order_reads_as_nothing_applied() {
    let source = "plugin:sort-echo-test";
    let place = Place::Search {
        typed: "minor".into(),
        view: None,
    };
    let sent = vec![
        level(SortBy::Key(SortName::Plays), true),
        level(SortBy::Key(SortName::Year), false),
    ];

    let honest = first_page(json!({
        "entries": [],
        "sorts": ["plays", "year"],
        "sorted": [{"key": "plays", "descending": true}],
    }));
    let (_, sorted) = settle_sort(source, place.clone(), true, &honest, &sent);
    assert_eq!(sorted, sent[..1]);

    let skewed = first_page(json!({
        "entries": [],
        "sorts": ["plays", "year"],
        "sorted": [{"key": "year", "descending": false}],
    }));
    let (sortable, sorted) = settle_sort(source, place.clone(), true, &skewed, &sent);
    assert!(sorted.is_empty());
    assert_eq!(
        sortable.keys,
        [SortName::Plays, SortName::Year],
        "the page still lists"
    );

    // A later page goes by what the first said, whatever it carries itself.
    let later = first_page(json!({"entries": [], "sorts": []}));
    let (sortable, _) = settle_sort(source, place, false, &later, &sent);
    assert_eq!(sortable.keys, [SortName::Plays, SortName::Year]);

    sorting::forget(source);
}

/// The tones example running as `source`, or `None` where its interpreter isn't installed.
fn tones_running(source: &str, data_dir: &Path) -> Option<Host> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins/tones");
    let manifest = rox_plugins::manifest::load(&dir, Kind::Plugin).expect("the example loads");
    if let Err(e) = rox_plugins::manifest::entry_for(&manifest, &dir) {
        eprintln!("skipping the tones sort test: {e}");
        return None;
    }

    let host = Host::new(HostConfig::new(
        dir,
        manifest,
        json!({}),
        data_dir.to_path_buf(),
    ));
    HOSTS.write().unwrap().insert(
        source.to_string(),
        Arc::new(Running {
            host: host.clone(),
            label: "Tones".into(),
            hash: String::new(),
            config: json!({}),
        }),
    );

    Some(host)
}

/// The page `task` lists. The host answers from threads of its own, outside the test
/// executor.
fn listed(cx: &mut gpui::TestAppContext, task: Task<Result<Page, String>>) -> Page {
    let landed = std::rc::Rc::new(std::cell::RefCell::new(None));
    let slot = landed.clone();
    cx.spawn(async move |_| *slot.borrow_mut() = Some(task.await))
        .detach();

    let deadline = Instant::now() + Duration::from_secs(20);
    while landed.borrow().is_none() {
        assert!(Instant::now() < deadline, "the page never landed");
        std::thread::sleep(Duration::from_millis(5));
        cx.run_until_parked();
    }

    let page = landed.borrow_mut().take();
    page.unwrap().expect("the page lists")
}

fn titles(page: &Page) -> Vec<&str> {
    page.entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Track(track) => Some(track.title.as_str()),

            _ => None,
        })
        .collect()
}

#[gpui::test]
fn a_running_plugin_is_sent_an_order_once_its_place_offered_one(cx: &mut gpui::TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let source = "plugin:tones-sort-test";
    let Some(host) = tones_running(source, tmp.path()) else {
        return;
    };

    let highest = vec![level(SortBy::Field("hertz".into()), true)];
    let browse_tones = |cx: &mut gpui::TestAppContext, node: &str, sort: Vec<SortLevel>| {
        let node = node.to_string();
        let task = cx.update(|cx| browse(source, Some(node), None, None, sort, cx));
        listed(cx, task)
    };

    let first = browse_tones(cx, "tones", highest.clone());
    assert!(
        first.sorted.is_empty(),
        "nothing is sent to a place rox hasn't read"
    );
    assert_eq!(
        first.sortable.keys,
        [SortName::Title, SortName::Duration, SortName::TrackNumber]
    );
    assert_eq!(first.sortable.fields, ["hertz"]);
    assert_eq!(titles(&first)[0], "A3, 220 Hz");

    let again = browse_tones(cx, "tones", highest.clone());
    assert_eq!(again.sorted, highest);
    assert_eq!(titles(&again)[0], "E5, 659 Hz");

    let plays_first = vec![
        level(SortBy::Key(SortName::Plays), true),
        level(SortBy::Field("hertz".into()), true),
    ];
    let unsent = browse_tones(cx, "tones", plays_first);
    assert!(
        unsent.sorted.is_empty(),
        "a level the place can't take leads, so nothing goes"
    );
    assert_eq!(titles(&unsent)[0], "A3, 220 Hz");

    let last_track = vec![level(SortBy::Key(SortName::TrackNumber), true)];
    let numbered = browse_tones(cx, "tones", last_track.clone());
    assert_eq!(numbered.sorted, last_track);
    assert_eq!(titles(&numbered)[0], "E5, 659 Hz");

    let asked = vec![
        level(SortBy::Key(SortName::Title), true),
        level(SortBy::Field("hertz".into()), false),
    ];
    browse_tones(cx, "chords", Vec::new());
    let chords = browse_tones(cx, "chords", asked.clone());
    assert_eq!(
        chords.sorted,
        asked[..1],
        "chords apply the first level alone"
    );
    assert_eq!(
        titles(&chords),
        ["G major", "F major", "C major", "A minor"]
    );

    let chords = browse_tones(cx, "chords", last_track.clone());
    assert_eq!(chords.sorted, last_track);
    assert_eq!(
        titles(&chords),
        ["G major", "F major", "A minor", "C major"]
    );

    host.stop("test over");
    HOSTS.write().unwrap().remove(source);
    sorting::forget(source);
}

fn read_sorted(
    cx: &mut gpui::TestAppContext,
    task: Task<Result<SortedNode, String>>,
) -> SortedNode {
    let landed = std::rc::Rc::new(std::cell::RefCell::new(None));
    let slot = landed.clone();
    cx.spawn(async move |_| *slot.borrow_mut() = Some(task.await))
        .detach();

    let deadline = Instant::now() + Duration::from_secs(20);
    while landed.borrow().is_none() {
        assert!(Instant::now() < deadline, "the node was never read");
        std::thread::sleep(Duration::from_millis(5));
        cx.run_until_parked();
    }

    let read = landed.borrow_mut().take();
    read.unwrap().expect("the node reads")
}

#[gpui::test]
fn a_node_played_in_an_order_is_asked_for_it_once_its_place_offered_one(
    cx: &mut gpui::TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let source = "plugin:tones-node-sort-test";
    let Some(host) = tones_running(source, tmp.path()) else {
        return;
    };

    let read_node = |cx: &mut gpui::TestAppContext, node: &str, sort: Vec<SortLevel>| {
        let node = node.to_string();
        let task = cx.update(|cx| node_sorted(source, &node, None, sort, 1000, cx));
        read_sorted(cx, task)
    };
    let first_title = |read: &SortedNode| {
        read.entries.iter().find_map(|entry| match entry {
            Entry::Track(track) => Some(track.title.clone()),

            _ => None,
        })
    };

    let tones = Place::Browse {
        node: Some("tones".into()),
        view: None,
    };
    assert!(sorting::declared(source, &tones).is_none());

    let highest = vec![level(SortBy::Field("hertz".into()), true)];
    let read = read_node(cx, "tones", highest.clone());
    assert_eq!(
        read.sorted, highest,
        "the first page is read as listed, and the node asked again with what it takes"
    );
    assert_eq!(first_title(&read).as_deref(), Some("E5, 659 Hz"));
    assert_eq!(read.values.len(), read.entries.len());

    let plays_first = vec![
        level(SortBy::Key(SortName::Plays), true),
        level(SortBy::Field("hertz".into()), true),
    ];
    let unsent = read_node(cx, "tones", plays_first);
    assert!(unsent.sorted.is_empty(), "rox sorts this one whole");
    assert_eq!(first_title(&unsent).as_deref(), Some("A3, 220 Hz"));

    let asked = vec![
        level(SortBy::Key(SortName::Title), true),
        level(SortBy::Field("hertz".into()), false),
    ];
    let chords = read_node(cx, "chords", asked.clone());
    assert_eq!(
        chords.sorted,
        asked[..1],
        "chords apply the first level alone"
    );
    assert_eq!(first_title(&chords).as_deref(), Some("G major"));

    host.stop("test over");
    HOSTS.write().unwrap().remove(source);
    sorting::forget(source);
}

#[test]
fn removing_a_renderer_takes_its_cache_and_no_other_folder() {
    let cache = settings::renderer_cache_dir("some-renderer");
    let caches = caches_of(Kind::Renderer, "some-renderer");

    assert!(caches.contains(&cache), "{caches:?}");
    assert!(caches_of(Kind::Renderer, "../some-renderer").is_empty());
    assert_eq!(
        caches_of(Kind::Plugin, "some-plugin"),
        [settings::plugin_home_dir("some-plugin")]
    );

    // On macOS its compiled shaders are in the folder a start gives it under the user's cache
    // folder, and that one goes too. Another renderer's stays.
    #[cfg(target_os = "macos")]
    {
        let given =
            rox_plugins::sandbox::Profile::renderer(Path::new("/package"), &[], &cache, &[], false)
                .text(None)
                .1
                .into_iter()
                .find(|(name, _)| name.starts_with("USER"))
                .expect("a renderer has one")
                .1;
        assert_eq!(caches, [given.clone(), cache]);

        let other = caches_of(Kind::Renderer, "another-renderer");
        assert!(!other.contains(&given), "{other:?}");
    }

    #[cfg(not(target_os = "macos"))]
    assert_eq!(caches, [cache]);
}

#[test]
fn a_synced_tracks_details_land_in_the_library() {
    let tmp = tempfile::tempdir().unwrap();
    let details = json!({"t1": {
        "comment": "Live take",
        "composer": "Example Composer",
        "month": 6,
        "day": 12,
        "sample_rate_hz": 96_000,
        "bit_depth": 24,
        "title_sort": "Tone One",
        "artist_sort": "Echo, The",
        "album_sort": "Fixtures, The",
        "bpm": 128,
        "isrc": "GB-AYE-65-00001",
    }});
    let Some(host) = crate::plugin_ratings::tests::echo(&tmp, json!({ "details": details })) else {
        return;
    };

    let (tracks, _) = fetch_collection(&host, "all", "").unwrap().unwrap();
    host.stop("test over");

    let mut conn = store::open(&tmp.path().join("library.db")).unwrap();
    store::init_schema(&conn).unwrap();
    members::set_collection(&mut conn, "plugin:echo", "all", &tracks).unwrap();

    let stored = |key: &str| {
        let key = TrackKey {
            source: rox_library::cue::source_id("plugin:echo"),
            path: key.into(),
            sub: 0,
        };
        rox_library::track_row::by_key(&conn, &key)
            .unwrap()
            .unwrap()
    };
    let t1 = stored("t1");
    assert_eq!(
        (t1.comment.as_str(), t1.composer.as_str()),
        ("Live take", "Example Composer")
    );
    assert_eq!((t1.year, t1.month, t1.day), (0, 6, 12));
    assert_eq!((t1.sample_rate_hz, t1.bit_depth), (96_000, 24));
    assert_eq!(
        (
            t1.title_sort.as_str(),
            t1.artist_sort.as_str(),
            t1.album_sort.as_str()
        ),
        ("Tone One", "Echo, The", "Fixtures, The")
    );
    assert_eq!(t1.bpm, Some(128.0));
    let isrc: String = conn
        .query_row("SELECT isrc FROM tracks WHERE path = 't1'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(isrc, "GBAYE6500001");

    let t2 = stored("t2");
    assert_eq!(
        (t2.comment.as_str(), t2.month, t2.sample_rate_hz),
        ("", 0, 0)
    );
}

#[test]
fn the_wire_holds_a_tempo_to_the_librarys_bounds() {
    assert_eq!(
        (wire::MIN_BPM, wire::MAX_BPM),
        (rox_library::tempo::SLOWEST, rox_library::tempo::FASTEST)
    );
}
