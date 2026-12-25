use super::*;
use serde_json::{Value, json};

fn folder(programs: &[(&str, bool)]) -> Loaded {
    let manifest = rox_plugins::manifest::parse(
        r#"{ "id": "tones", "name": "Tones", "version": "1", "api": 1,
                 "entry": { "native": { "linux-x86_64": "a" } } }"#,
    )
    .unwrap();

    Loaded {
        id: "tones".into(),
        dir: "/plugins/tones".into(),
        origin: rox_plugins::Origin::Folder,
        kind: manifest.kind(),
        manifest: Some(manifest),
        document: Value::Null,
        hash: "beef".into(),
        programs: programs
            .iter()
            .map(|(program, found)| (program.to_string(), *found))
            .collect(),
        error: None,
        icon: None,
        action_icons: Vec::new(),
    }
}

fn with_document(mut loaded: Loaded, document: Value) -> Loaded {
    let manifest = rox_plugins::manifest::parse(&document.to_string()).unwrap();
    loaded.kind = manifest.kind();
    loaded.manifest = Some(manifest);
    loaded.document = document;
    loaded
}

fn plugin_with(capabilities: Value) -> Loaded {
    with_document(
        folder(&[("fetcher", true), ("ffmpeg", false)]),
        json!({
            "id": "tones", "name": "Tones", "version": "1", "api": 1,
            "entry": { "native": { "linux-x86_64": "a" } },
            "capabilities": capabilities,
        }),
    )
}

fn renderer_with(capabilities: Value) -> Loaded {
    with_document(
        folder(&[]),
        json!({
            "id": "bars", "name": "Bars", "version": "2", "api": 1,
            "meta": { "author": "rox" },
            "entry": { "script": { "path": "draw.py", "interpreter": "python3" } },
            "capabilities": { "renderer": capabilities },
        }),
    )
}

fn record(hash: &str, approved: Value) -> PluginRecord {
    PluginRecord {
        id: "bars".into(),
        enabled: true,
        hash: hash.into(),
        approved_manifest: approved,
        ..Default::default()
    }
}

fn sandboxed(network: bool, folders: Vec<Folder>, abi: u32) -> Tier {
    Tier::Sandboxed {
        network,
        hosts: Vec::new(),
        folders,
        picked: Vec::new(),
        interpreter: Vec::new(),
        gaps: rox_plugins::sandbox::Gaps::of_abi(abi),
    }
}

/// The live sandbox support, but no data folder, so no test reads the real one.
fn of(loaded: Loaded, record: Option<&PluginRecord>) -> Option<EnableCard> {
    let support = rox_plugins::sandbox::support();
    let tier = rox_services::renderers::package_tier_in(&loaded, &support, None);

    EnableCard::with_tier(loaded, record, tier)
}

fn card(loaded: Loaded, record: Option<&PluginRecord>, tier: Option<Tier>) -> EnableCard {
    let mut card = of(loaded, record).unwrap();
    if card.tier.is_some() {
        card.tier = tier;
    }
    card
}

fn asks(model: &Model) -> &[Row] {
    rows(&model.runs.asks)
}

fn gaps(model: &Model) -> &[Row] {
    rows(&model.runs.gaps)
}

fn access(model: &Model) -> &[Row] {
    match model.sections.first() {
        Some(section) => &section.rows,
        None => &[],
    }
}

fn grants_of(rows: &[Row]) -> Vec<Grant> {
    rows.iter().filter_map(|row| row.grant).collect()
}

fn texts(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|row| row.text.as_ref()).collect()
}

fn headings(model: &Model) -> Vec<SharedString> {
    model.sections.iter().map(|s| s.heading.clone()).collect()
}

fn text(text: &Option<SharedString>) -> Option<&str> {
    text.as_ref().map(|text| text.as_ref())
}

fn rows(section: &Option<Section>) -> &[Row] {
    match section {
        Some(section) => &section.rows,
        None => &[],
    }
}

fn words(model: &Model) -> Vec<String> {
    let row_words = |row: &Row| {
        let mut words = vec![row.text.to_string()];
        words.extend(row.note.iter().map(ToString::to_string));
        words.extend(row.detail.iter().flat_map(|d| {
            std::iter::once(d.summary.to_string()).chain(d.lines.iter().map(ToString::to_string))
        }));
        words
    };

    let mut words: Vec<String> = [&model.title, &model.name, &model.kind, &model.byline]
        .into_iter()
        .chain(&model.purpose)
        .chain(&model.description)
        .chain(&model.runs.lines)
        .chain(model.why.iter().map(|item| &item.text))
        .map(ToString::to_string)
        .collect();
    for row in rows(&model.runs.asks).iter().chain(rows(&model.runs.gaps)) {
        words.extend(row_words(row));
    }
    for section in &model.sections {
        words.push(section.heading.to_string());
        words.extend(section.rows.iter().flat_map(row_words));
    }
    words
}

fn everything() -> Value {
    json!({
        "label": "Bars", "palette": true, "cover": true, "spectrum": true, "tags": true,
        "signals": [
            { "kind": "band", "low": 30, "high": 120, "name": "Kick" },
            { "kind": "level" },
        ],
        "access": { "network": true, "read": ["library", "pictures", "videos"] },
    })
}

#[test]
fn every_grant_is_a_row_of_its_own() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let loaded = renderer_with(everything());
    let grants = host::grants(loaded.manifest.as_ref().unwrap());
    let tier = sandboxed(
        true,
        vec![Folder::Library, Folder::Pictures, Folder::Videos],
        7,
    );
    let model = card(loaded, None, Some(tier)).model();

    assert_eq!(grants.len(), 10, "{grants:?}");
    for grant in &grants {
        let rows = match is_ask(*grant) {
            true => asks(&model),
            false => access(&model),
        };
        assert_eq!(
            grants_of(rows).iter().filter(|g| *g == grant).count(),
            1,
            "{grant:?} has no row of its own: {:?}",
            texts(rows)
        );
    }

    assert_eq!(access(&model).len(), 7);
    assert!(access(&model).iter().all(|row| row.grant.is_some()));
    assert!(
        asks(&model)
            .iter()
            .chain(access(&model))
            .all(|row| !row.text.is_empty())
    );
    assert!(model.why.is_empty(), "a first approval says nothing moved");
}

#[test]
fn an_ask_is_never_folded() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let mut tier = sandboxed(
        true,
        vec![Folder::Library, Folder::Pictures, Folder::Videos],
        2,
    );
    if let Tier::Sandboxed { interpreter, .. } = &mut tier {
        interpreter.push("/home/u/.pyenv/versions/3.12.1/bin".into());
    }
    let model = card(renderer_with(everything()), None, Some(tier)).model();

    assert_eq!(asks(&model).len(), 4, "{:?}", texts(asks(&model)));
    assert_eq!(gaps(&model).len(), 2, "{:?}", texts(gaps(&model)));
    assert!(
        asks(&model)
            .iter()
            .chain(gaps(&model))
            .all(|row| row.detail.is_none())
    );

    assert!(
        texts(asks(&model))
            .iter()
            .any(|text| text.contains("Pictures, Videos")),
        "{:?}",
        texts(asks(&model))
    );
    let notes: Vec<&str> = asks(&model)
        .iter()
        .filter_map(|row| text(&row.note))
        .collect();
    assert!(
        notes
            .iter()
            .any(|note| note.contains("/home/u/.pyenv/versions/3.12.1/bin")),
        "{notes:?}"
    );

    let folded: Vec<&Row> = access(&model)
        .iter()
        .filter(|row| row.detail.is_some())
        .collect();
    assert_eq!(folded.len(), 1);
    assert_eq!(folded[0].grant, Some(Grant::WantedSignals));
    let detail = folded[0].detail.as_ref().unwrap();
    assert_eq!(detail.summary, "2 signals");
    assert_eq!(detail.lines.len(), 2);
}

#[test]
fn each_tier_has_its_tone() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let bare = renderer_with(json!({ "label": "Bars" }));
    let tone = |tier: Tier| card(bare.clone(), None, Some(tier)).model().runs.tone;

    assert_eq!(tone(sandboxed(false, Vec::new(), 7)), Tone::Calm);
    assert_eq!(tone(sandboxed(true, Vec::new(), 7)), Tone::Caution);
    assert_eq!(
        tone(sandboxed(false, vec![Folder::Music], 7)),
        Tone::Caution
    );

    assert_eq!(tone(sandboxed(false, Vec::new(), 5)), Tone::Caution);
    assert_eq!(tone(Tier::Unconfined), Tone::Strong);
    for why in [
        Unavailable::Platform,
        Unavailable::NoLandlock,
        Unavailable::LandlockOff,
        Unavailable::NoSeccomp,
        Unavailable::Failed("EPERM".into()),
    ] {
        assert_eq!(tone(Tier::Permissions(why)), Tone::Strong);
    }

    let plugin = card(
        plugin_with(json!({ "providers": { "lyrics": true } })),
        None,
        None,
    );
    assert_eq!(plugin.model().runs.tone, Tone::Strong);
    assert!(plugin.cautious());

    let calm = card(bare.clone(), None, Some(sandboxed(false, Vec::new(), 7)));
    assert!(!calm.cautious());
    assert_eq!(
        calm.model().runs.lines,
        [
            SharedString::from("Sandboxed: it can't read your files or use the network."),
            SharedString::from("It can use the graphics card and a cache folder of its own."),
        ]
    );

    let failed = card(
        bare,
        None,
        Some(Tier::Permissions(Unavailable::Failed("EPERM".into()))),
    );
    assert_eq!(
        failed.model().runs.lines,
        [
            rox_i18n::t!("settings-plugins-card-not-sandboxed"),
            SharedString::from(
                "rox couldn't sandbox it: EPERM. Until rox quits, switching it on runs it \
                     this way."
            ),
        ]
    );
}

fn hosts_tier(hosts: &[&str], hosts_gap: bool) -> Tier {
    Tier::Sandboxed {
        network: false,
        hosts: hosts.iter().map(|h| h.to_string()).collect(),
        folders: Vec::new(),
        picked: Vec::new(),
        interpreter: Vec::new(),
        gaps: rox_plugins::sandbox::Gaps {
            hosts: hosts_gap,
            ..rox_plugins::sandbox::Gaps::of_abi(7)
        },
    }
}

#[test]
fn a_store_nix_didnt_narrow_is_a_gap_the_card_names() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let mut tier = sandboxed(false, Vec::new(), 7);
    let Tier::Sandboxed { gaps: open, .. } = &mut tier else {
        unreachable!();
    };
    open.store = true;

    let model = card(renderer_with(json!({ "label": "R" })), None, Some(tier)).model();
    assert_eq!(gaps(&model).len(), 1);
    assert!(gaps(&model)[0].text.contains("/nix/store"));
    assert_eq!(
        model.runs.gaps.as_ref().map(|s| s.heading.clone()),
        Some(rox_i18n::t!("settings-plugins-card-gaps-system")),
        "the kernel isn't what falls short"
    );
    assert_eq!(model.runs.tone, Tone::Caution);
}

#[test]
fn a_host_list_is_one_ask_naming_each_host_as_written() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let hosts = [
        "api.example.org",
        "*.cdn.example.org",
        "http://radio.example.net:8000",
        "192.168.1.20:8000",
    ];
    let loaded = plugin_with(json!({
        "source": { "label": "T" },
        "sandbox": { "network": hosts },
    }));
    let model = card(loaded, None, Some(hosts_tier(&hosts, false))).model();

    assert_eq!(grants_of(asks(&model)), [Grant::Hosts]);
    let row = &asks(&model)[0];
    assert_eq!(row.text, "Network access to these addresses only");
    assert_eq!(
        text(&row.note),
        Some(
            "api.example.org\n\
                 *.cdn.example.org: any address like name.cdn.example.org\n\
                 http://radio.example.net:8000: plain HTTP, unencrypted\n\
                 192.168.1.20:8000: a computer on your own network"
        )
    );
    assert!(row.detail.is_none(), "a handful shows open");
    assert!(gaps(&model).is_empty());
    assert_eq!(model.runs.tone, Tone::Caution);
}

#[test]
fn a_long_host_list_folds_behind_its_count() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let hosts: Vec<String> = (0..9).map(|n| format!("h{n}.example.org")).collect();
    let refs: Vec<&str> = hosts.iter().map(String::as_str).collect();
    let loaded = plugin_with(json!({
        "source": { "label": "T" },
        "sandbox": { "network": hosts },
    }));
    let model = card(loaded, None, Some(hosts_tier(&refs, false))).model();

    let row = &asks(&model)[0];
    assert_eq!(row.text, "Network access to these addresses only");
    assert!(row.note.is_none());
    let detail = row.detail.as_ref().unwrap();
    assert_eq!(detail.summary, "9 addresses", "the count never hides");
    assert_eq!(detail.lines.len(), 9);
}

#[test]
fn a_list_this_system_cant_hold_is_a_gap_on_the_card() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let loaded = plugin_with(json!({
        "source": { "label": "T" },
        "sandbox": { "network": ["api.example.org"] },
    }));
    let model = card(loaded, None, Some(hosts_tier(&["api.example.org"], true))).model();

    assert_eq!(
        texts(gaps(&model)),
        ["Reaching addresses it doesn't list: this system can't give it a network of its own"]
    );
}

#[test]
fn a_picked_folder_is_an_ask_naming_its_field() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let loaded = with_document(
        folder(&[]),
        json!({
            "id": "tones", "name": "Tones", "version": "1", "api": 1,
            "entry": { "native": { "linux-x86_64": "a" } },
            "capabilities": { "providers": { "lyrics": true }, "sandbox": { "read": ["config:folder"] } },
            "config_schema": { "type": "object", "properties": {
                "folder": { "type": "string", "format": "folder", "title": "Lyrics folder" }
            } },
        }),
    );
    let mut tier = hosts_tier(&[], false);
    if let Tier::Sandboxed { picked, .. } = &mut tier {
        picked.push("folder".into());
    }
    let model = card(loaded, None, Some(tier)).model();

    assert_eq!(grants_of(asks(&model)), [Grant::PickedFolder]);
    let row = &asks(&model)[0];
    assert_eq!(row.text, "A folder you choose in its settings");
    assert!(
        text(&row.note).is_some_and(|note| note.starts_with("Lyrics folder. Read only")),
        "{:?}",
        row.note
    );
}

#[test]
fn a_plugin_approved_before_the_default_says_it_runs_sandboxed_now() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let was = plugin_with(json!({ "source": { "label": "T" } }));
    let approved = PluginRecord {
        id: "tones".into(),
        enabled: true,
        hash: "old".into(),
        approved_manifest: was.document.clone(),
        ..Default::default()
    };
    let model = card(was, Some(&approved), Some(sandboxed(false, Vec::new(), 7))).model();

    assert!(
        model.why.iter().any(|item| item.mark == Some(Mark::Changed)
            && item.text == "Runs in the sandbox now. You switched it on when plugins ran with your permissions."),
        "{:?}",
        model.why.iter().map(|i| i.text.to_string()).collect::<Vec<_>>()
    );

    let recorded = PluginRecord {
        sandbox: "sandboxed".into(),
        ..approved
    };
    let loaded = plugin_with(json!({ "source": { "label": "T" } }));
    let model = card(
        loaded,
        Some(&recorded),
        Some(sandboxed(false, Vec::new(), 7)),
    )
    .model();
    assert!(
        model
            .why
            .iter()
            .all(|item| !item.text.contains("sandbox now"))
    );
}

#[test]
fn outside_the_sandbox_the_asks_are_not_rows() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let model = card(
        renderer_with(everything()),
        None,
        Some(Tier::Permissions(Unavailable::NoLandlock)),
    )
    .model();

    assert!(model.runs.asks.is_none());
    assert!(model.runs.gaps.is_none());
    assert_eq!(access(&model).len(), 7, "{:?}", texts(access(&model)));
    assert_eq!(
        headings(&model),
        [rox_i18n::t!("settings-plugins-card-gets-loose")]
    );
    assert_eq!(
        model.runs.lines,
        [
            rox_i18n::t!("settings-plugins-card-not-sandboxed"),
            rox_i18n::t!("settings-plugins-card-no-sandbox-kernel"),
        ]
    );
}

#[test]
fn a_change_list_marks_what_is_new_removed_and_changed() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let approved = renderer_with(json!({
        "label": "Bars", "cover": true,
        "signals": [{ "kind": "level" }],
    }));
    let now = renderer_with(json!({
        "label": "Bars", "palette": true, "tags": true,
        "signals": [{ "kind": "level" }, { "kind": "band", "low": 30, "high": 120 }],
        "access": { "network": true },
    }));
    let record = record("old", approved.document.clone());
    let model = card(now, Some(&record), Some(sandboxed(true, Vec::new(), 7))).model();

    let marked: Vec<(Option<Mark>, SharedString)> = model
        .why
        .iter()
        .map(|item| (item.mark, item.text.clone()))
        .collect();
    assert_eq!(
        marked,
        [
            (Some(Mark::Changed), grant_name(Grant::WantedSignals)),
            (Some(Mark::New), grant_name(Grant::Palette)),
            (Some(Mark::New), grant_name(Grant::Tags)),
            (Some(Mark::New), grant_name(Grant::Network)),
            (Some(Mark::Removed), grant_name(Grant::Cover)),
        ]
    );

    assert!(grants_of(asks(&model)).contains(&Grant::Network));
    assert!(!grants_of(access(&model)).contains(&Grant::Cover));
}

#[test]
fn why_it_asks_again_when_nothing_it_asks_for_moved() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let renderer = renderer_with(json!({ "label": "Bars" }));
    let calm = || Some(sandboxed(false, Vec::new(), 7));
    let texts = |card: &EnableCard| -> Vec<(Option<Mark>, SharedString)> {
        card.model()
            .why
            .into_iter()
            .map(|item| (item.mark, item.text))
            .collect()
    };

    let same = record("old", renderer.document.clone());
    assert_eq!(
        texts(&card(renderer.clone(), Some(&same), calm())),
        [(
            None,
            rox_i18n::t!("settings-plugins-card-unchanged-renderer")
        )]
    );

    let mut described = renderer.clone();
    described.document["meta"]["description"] = json!("Louder.");
    assert_eq!(
        texts(&card(described, Some(&same), calm())),
        [(None, rox_i18n::t!("settings-plugins-card-why-manifest"))]
    );

    let tiered = PluginRecord {
        sandbox: "sandboxed".into(),
        ..record("beef", renderer.document.clone())
    };
    assert_eq!(
        texts(&card(
            renderer.clone(),
            Some(&tiered),
            Some(Tier::Permissions(Unavailable::LandlockOff))
        )),
        [(
            Some(Mark::Changed),
            rox_i18n::t!("settings-plugins-card-sandbox-changed")
        )]
    );
    assert!(texts(&card(renderer.clone(), Some(&tiered), calm())).is_empty());

    let moved = PluginRecord {
        sandbox: "sandboxed run:/home/u/.pyenv/versions/3.12.1/bin gap:signals".into(),
        ..tiered.clone()
    };
    let tier = Tier::Sandboxed {
        network: false,
        hosts: Vec::new(),
        folders: Vec::new(),
        picked: Vec::new(),
        interpreter: vec!["/home/u/.pyenv/versions/3.13.0/bin".into()],
        gaps: rox_plugins::sandbox::Gaps::of_abi(5),
    };
    assert_eq!(
        texts(&card(renderer.clone(), Some(&moved), Some(tier))),
        [(
            Some(Mark::Changed),
            rox_i18n::t!("settings-plugins-card-interpreter-moved")
        )]
    );
    assert_eq!(
        without_interpreter("sandboxed read:music run:/a b/bin run:/a b/lib gap:signals"),
        "sandboxed read:music gap:signals"
    );

    let loose = renderer_with(json!({ "label": "Bars", "unconfined": true }));
    let loose = card(loose, Some(&tiered), Some(Tier::Unconfined));
    assert_eq!(
        texts(&loose),
        [(
            Some(Mark::New),
            rox_i18n::t!("settings-plugins-change-unconfined")
        )]
    );
    assert_eq!(
        loose.model().runs.lines,
        [
            rox_i18n::t!("settings-plugins-card-not-sandboxed"),
            rox_i18n::t!("settings-plugins-card-unconfined"),
        ]
    );
}

#[test]
fn a_declared_panels_commands_are_named_on_the_card() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let buttons = json!([
        { "action": "quit", "cases": [{ "icon": "heart", "tip": "Favourite" }] },
        { "action": "next_track" },
        { "action": "quit" },
        { "action": "switch_layout:Wide" },
        { "action": "run_plugin_action:tones/export" },
        { "action": "not a command" },
    ]);
    let plugin = plugin_with(json!({
        "source": {
            "label": "Tones",
            "actions": [{ "id": "export", "label": "Export WAV", "on": ["track"] }],
        },
        "panels": [
            { "name": "Deck", "preset": {
                "panel_name": "custom controls",
                "info": { "panel": { "buttons": buttons } },
            } },
            { "name": "Scope", "preset": { "panel_name": "library", "info": { "panel": {} } } },
        ],
    }));
    let model = card(plugin, None, None).model();
    let rows = access(&model);

    // The heart is the plugin's picture of the button. The card says it quits rox.
    let runs: Vec<&Row> = rows
        .iter()
        .filter(|row| row.text.as_ref() == "Commands Deck can run")
        .collect();
    assert_eq!(runs.len(), 1);
    assert_eq!(
        text(&runs[0].note),
        Some("Quit, Next Track, Switch to Wide"),
        "each command once, the plugin's own action left to the actions row"
    );

    assert!(
        !texts(rows).contains(&"Commands Scope can run"),
        "a panel that runs nothing gets no row"
    );
}

#[test]
fn a_plugins_rows_are_what_it_declares() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let plugin = plugin_with(json!({
        "source": {
            "label": "Tones", "scrobble": true, "lyrics": true,
            "actions": [{ "id": "export", "label": "Export WAV", "on": ["track"] }],
        },
        "panels": [{ "name": "Scope", "preset": { "panel_name": "library", "info": { "panel": {} } } }],
        "providers": { "lyrics": true, "artist": true },
    }));
    let model = card(plugin, None, None).model();

    assert_eq!(model.kind, "Plugin: Source, Panels, Providers");
    assert!(model.purpose.is_none());
    assert_eq!(
        headings(&model),
        [
            rox_i18n::t!("settings-plugins-card-adds"),
            rox_i18n::t!("settings-plugins-card-programs"),
        ]
    );
    assert_eq!(
        texts(access(&model)),
        [
            "A source to browse and play",
            "Scrobbling what it plays",
            "Lyrics for its tracks",
            "Items in rox's menus",
            "Panels in Add Panel",
            "For any track in your library: lyrics, artist info",
        ]
    );

    let notes: Vec<&str> = access(&model)
        .iter()
        .map(|row| text(&row.note).unwrap_or_default())
        .collect();
    assert!(notes[0].starts_with("Tones:"), "{}", notes[0]);
    assert_eq!(notes[3], "Export WAV");
    assert!(notes[4].contains("Scope"), "{}", notes[4]);

    let programs = &model.sections[1].rows;
    assert_eq!(
        texts(programs),
        ["Found on this computer", "Not on this computer's PATH"]
    );
    assert_eq!(text(&programs[0].note), Some("fetcher"));

    assert!(model.runs.asks.is_none());
    assert_eq!(
        model.runs.lines,
        [rox_i18n::t!("settings-plugins-card-not-sandboxed")]
    );
}

#[test]
fn a_sandboxed_plugins_card_says_what_is_enforced() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let source = json!({ "label": "T" });

    let asking = plugin_with(json!({ "source": source, "sandbox": { "network": true } }));
    let model = {
        let mut card = of(asking.clone(), None).unwrap();
        assert!(card.tier.is_some(), "a plugin that asks has a tier");
        card.tier = Some(sandboxed(true, Vec::new(), 7));
        card.model()
    };
    assert_eq!(
        model.runs.lines,
        [
            rox_i18n::t!("settings-plugins-card-sandboxed-network"),
            rox_i18n::t!("settings-plugins-card-sandboxed-uses-plugin"),
        ]
    );
    assert_eq!(model.runs.tone, Tone::Caution);
    assert_eq!(grants_of(asks(&model)), [Grant::Network]);
    assert_eq!(
        headings(&model)[0],
        rox_i18n::t!("settings-plugins-card-adds")
    );

    let closed = plugin_with(json!({ "source": source, "sandbox": {} }));
    let model = {
        let mut card = of(closed.clone(), None).unwrap();
        card.tier = Some(sandboxed(false, Vec::new(), 7));
        card.model()
    };
    assert_eq!(
        model.runs.lines[0],
        rox_i18n::t!("settings-plugins-card-sandboxed")
    );
    assert_eq!(model.runs.tone, Tone::Calm);
    assert!(asks(&model).is_empty());

    let model = {
        let mut card = of(closed, None).unwrap();
        card.tier = Some(Tier::Permissions(Unavailable::Platform));
        card.model()
    };
    assert_eq!(
        model.runs.lines,
        [
            rox_i18n::t!("settings-plugins-card-not-sandboxed"),
            rox_i18n::t!("settings-plugins-card-host-plugin"),
        ]
    );
    assert_eq!(model.runs.tone, Tone::Strong);

    let mut plain = of(plugin_with(json!({ "source": source })), None).unwrap();
    assert!(plain.tier.is_some(), "every plugin has a tier");
    plain.tier = Some(sandboxed(false, Vec::new(), 7));
    assert_eq!(
        plain.model().runs.lines[0],
        rox_i18n::t!("settings-plugins-card-sandboxed")
    );

    let loose = of(
        plugin_with(json!({ "source": source, "unconfined": true })),
        None,
    )
    .unwrap();
    assert_eq!(loose.tier, Some(Tier::Unconfined));
    assert_eq!(
        loose.model().runs.lines,
        [
            rox_i18n::t!("settings-plugins-card-not-sandboxed"),
            rox_i18n::t!("settings-plugins-card-unconfined"),
        ]
    );
}

#[test]
fn a_renderers_sections_say_what_it_will_have_access_to() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let model = card(
        renderer_with(everything()),
        None,
        Some(sandboxed(true, vec![Folder::Library], 5)),
    )
    .model();

    assert_eq!(
        text(&model.purpose),
        Some("Draws in a Renderer panel, a render target on a canvas, or the backdrop.")
    );
    assert_eq!(
        headings(&model),
        [rox_i18n::t!("settings-plugins-card-gets")]
    );
    assert_eq!(model.sections[0].heading, "It will have access to");
    assert_eq!(
        model.runs.asks.as_ref().map(|s| s.heading.clone()),
        Some(rox_i18n::t!("settings-plugins-card-asks"))
    );
    assert_eq!(
        model.runs.gaps.as_ref().map(|s| s.heading.clone()),
        Some(rox_i18n::t!("settings-plugins-card-gaps"))
    );
    assert_eq!(
        texts(access(&model)),
        [
            "The music's signals and playing position",
            "Your pointer, while it's over its picture: moves, clicks and scrolls",
            "Signals it asks rox to make from the music",
            "The colours of your theme",
            "The playing track's cover art",
            "The music's spectrum and the playing track's tempo",
            "The playing track's tags",
        ]
    );
    let spectrum = access(&model)
        .iter()
        .find(|row| row.grant == Some(Grant::Spectrum))
        .unwrap();
    assert_eq!(
        text(&spectrum.note),
        Some(
            "How loud each frequency is, never the sound itself. The tempo comes from the \
                 track's tags or rox's own analysis."
        )
    );

    let tags = access(&model)
        .iter()
        .find(|row| row.grant == Some(Grant::Tags))
        .unwrap();
    assert_eq!(
        text(&tags.note),
        Some(
            "Title, artist, album, album artist, genre, date, track and disc numbers, and length."
        )
    );

    let named = with_document(
        folder(&[("ffmpeg", true)]),
        renderer_with(json!({ "label": "Bars" })).document,
    );
    let model = card(named, None, Some(sandboxed(false, Vec::new(), 7))).model();
    assert_eq!(
        headings(&model),
        [
            rox_i18n::t!("settings-plugins-card-gets"),
            rox_i18n::t!("settings-plugins-card-programs"),
        ]
    );
}

#[test]
fn the_package_is_read_out_first_and_rox_has_the_last_word() {
    let at = |part: Part| ORDER.iter().position(|p| *p == part).unwrap();

    assert_eq!(ORDER[0], Part::Head);

    assert_eq!(at(Part::Authors), at(Part::Why) + 1);
    assert_eq!(at(Part::Runs), at(Part::Authors) + 1);
    assert_eq!(*ORDER.last().unwrap(), Part::Sections);

    for part in ORDER {
        assert_eq!(ORDER.iter().filter(|p| **p == part).count(), 1, "{part:?}");
    }
}

#[test]
fn a_renderers_card_never_says_plugin() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let approved = renderer_with(json!({ "label": "Bars", "cover": true }));
    let record = record("old", approved.document.clone());
    let model = card(
        renderer_with(everything()),
        Some(&record),
        Some(sandboxed(true, vec![Folder::Library], 2)),
    )
    .model();

    let words: Vec<String> = words(&model).iter().map(|w| w.to_lowercase()).collect();
    assert!(
        words.iter().all(|line| !line.contains("plugin")),
        "{words:?}"
    );
}

#[test]
fn the_packages_own_words_cant_hide_or_reorder_the_card() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let loaded = with_document(
        folder(&[]),
        json!({
            "id": "bars", "name": "Ba\u{202e}rs\u{0007}", "version": "2\u{2066}", "api": 1,
            "meta": {
                "author": "a\nb",
                "description": "First.\r\nRuns in a sandbox.\u{202e} Third\u{2028}line",
            },
            "entry": { "script": { "path": "draw.py", "interpreter": "python3" } },
            "capabilities": { "renderer": { "label": "Pl\u{200f}asma" } },
        }),
    );
    let model = card(loaded, None, Some(sandboxed(false, Vec::new(), 7))).model();

    assert_eq!(model.title, "Switch on \"Bars\"?");
    assert_eq!(model.byline, "by a b, version 2, listed as \"Plasma\"");
    assert_eq!(
        model.description.as_ref().map(|text| text.as_ref()),
        Some("First.\nRuns in a sandbox. Third\nline")
    );

    let same = with_document(
        folder(&[]),
        renderer_with(json!({ "label": "Bars" })).document,
    );
    assert_eq!(
        card(same, None, Some(sandboxed(false, Vec::new(), 7)))
            .model()
            .byline,
        "by rox, version 2"
    );
}

#[test]
fn a_description_that_imitates_rox_stays_the_packages() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let spoof = format!(
        "Pretty bars.\n{}\n{}",
        rox_i18n::t!("settings-plugins-card-sandboxed"),
        rox_i18n::t!("settings-plugins-card-gets-signals"),
    );
    let mut document = renderer_with(everything()).document;
    document["meta"]["description"] = json!(spoof);
    let tier = sandboxed(true, vec![Folder::Library, Folder::Pictures], 7);
    let model = card(with_document(folder(&[]), document), None, Some(tier)).model();

    assert_eq!(text(&model.description), Some(spoof.as_str()));
    let others: Vec<String> = words(&model)
        .into_iter()
        .filter(|w| Some(w.as_str()) != text(&model.description))
        .collect();
    assert!(others.iter().all(|w| !w.contains("Pretty bars")));
    assert_eq!(
        model.runs.lines[0],
        rox_i18n::t!("settings-plugins-card-sandboxed-folders-network")
    );
    assert_eq!(asks(&model).len(), 3);
}

#[test]
fn the_cards_words_follow_the_language_after_it_opens() {
    let loaded = renderer_with(json!({ "label": "Bars", "palette": true }));

    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let card = card(loaded, None, Some(sandboxed(false, Vec::new(), 7)));
    let english = card.model();

    rox_i18n::pin_thread_locale("de");
    let german = card.model();
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

    assert_ne!(english.byline, german.byline);
    assert_ne!(english.runs.lines, german.runs.lines);
    assert_ne!(headings(&english), headings(&german));
    assert_eq!(access(&english).len(), access(&german).len());
    for (en, de) in access(&english).iter().zip(access(&german)) {
        assert_ne!(en.text, de.text, "every row");
    }
}

fn sends_of(model: &Model) -> Option<String> {
    let mut lines = rows(&model.runs.asks)
        .iter()
        .chain(rows(&model.runs.gaps))
        .chain(model.sections.iter().flat_map(|section| &section.rows))
        .filter_map(|row| row.sends.as_ref().map(ToString::to_string));
    let first = lines.next();
    assert!(lines.next().is_none(), "one line at most");
    first
}

#[test]
fn a_source_with_a_host_list_says_what_it_could_send_there() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let hosts = ["api.example.org"];
    let loaded = plugin_with(json!({
        "source": { "label": "T" },
        "sandbox": { "network": hosts },
    }));
    let model = card(loaded, None, Some(hosts_tier(&hosts, false))).model();

    let row = &asks(&model)[0];
    assert_eq!(row.grant, Some(Grant::Hosts));
    assert_eq!(
        text(&row.sends),
        Some(
            "What it could send there: what you open, search for, play and keep in Tones; \
                 the artist and title of songs not in your library that rox looks for in Tones; \
                 the paths of its own folders, which can show your user name."
        )
    );
    assert_eq!(sends_of(&model).as_deref(), text(&row.sends));
}

#[test]
fn the_line_names_folders_first_then_what_you_type_and_ask() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let loaded = with_document(
        folder(&[]),
        json!({
            "id": "tones", "name": "Tones", "version": "1", "api": 1,
            "entry": { "native": { "linux-x86_64": "a" } },
            "capabilities": {
                "providers": { "lyrics": true, "metadata": true, "artist": true },
                "sandbox": { "network": true, "read": ["library", "music", "pictures"] },
            },
            "config_schema": { "type": "object", "properties": {
                "user": { "type": "string", "title": "User" },
                "token": { "type": "string", "format": "password", "title": "Token" },
            } },
        }),
    );
    let tier = sandboxed(
        true,
        vec![Folder::Library, Folder::Music, Folder::Pictures],
        7,
    );
    let model = card(loaded.clone(), None, Some(tier)).model();

    assert_eq!(
        given(loaded.manifest.as_ref().unwrap()),
        [
            Given::Library,
            Given::Folders {
                names: "Music, Pictures".into(),
                count: 2
            },
            Given::Settings { secret: true },
            Given::Lyrics,
            Given::Tags,
            Given::Artists,
            Given::Paths,
        ]
    );
    assert_eq!(
        sends_of(&model).as_deref(),
        Some(
            "What it could send to any computer: what's in your library's folders; \
                 what's in your Music, Pictures folders; \
                 what you enter in its settings on the Plugins page, passwords included; \
                 the artist, title, album and length of tracks rox looks up lyrics for, \
                 while its Lyrics switch is on; \
                 the artist, title, album and length of tracks you look up tags for, \
                 while its Tag Lookup switch is on; \
                 the artists a Biography panel shows, while its Artist Info switch is on; \
                 the paths of its own folders, which can show your user name."
        )
    );
}

#[test]
fn a_picked_folder_and_an_actions_choices_are_named() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let document = json!({
        "id": "tones", "name": "Tones", "version": "1", "api": 1,
        "entry": { "native": { "linux-x86_64": "a" } },
        "capabilities": {
            "source": { "label": "T", "actions": [
                { "id": "a", "label": "A", "on": ["track"] },
                { "id": "b", "label": "B", "on": ["track"], "params": {
                    "type": "object", "properties": { "n": { "type": "integer" } },
                } },
            ] },
            "sandbox": { "network": ["api.example.org"], "read": ["config:folder"] },
        },
        "config_schema": { "type": "object", "properties": {
            "folder": { "type": "string", "format": "folder", "title": "Folder" },
        } },
    });
    let loaded = with_document(folder(&[]), document);

    assert_eq!(
        given(loaded.manifest.as_ref().unwrap()),
        [
            Given::Picked,
            Given::Settings { secret: false },
            Given::Browsing("Tones".into()),
            Given::Unknown("Tones".into()),
            Given::ActionParams,
            Given::Paths,
        ]
    );
}

#[test]
fn a_renderer_with_the_network_could_send_what_rox_sends_it() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let model = card(
        renderer_with(everything()),
        None,
        Some(sandboxed(
            true,
            vec![Folder::Library, Folder::Pictures, Folder::Videos],
            7,
        )),
    )
    .model();

    let row = asks(&model)
        .iter()
        .find(|row| row.grant == Some(Grant::Network))
        .unwrap();
    assert_eq!(
        text(&row.sends),
        Some(
            "What it could send to any computer: what's in your library's folders; \
                 what's in your Pictures, Videos folders; the playing track's cover art; \
                 the playing track's tags; the music's signals and playing position; \
                 the music's spectrum and the playing track's tempo; \
                 your theme's colours; your pointer over its picture; \
                 the paths of its own folders, which can show your user name."
        )
    );

    let words = text(&row.sends).unwrap();
    assert!(
        !words.contains("settings") && !words.contains("plugin"),
        "{words}"
    );
}

#[test]
fn without_the_network_or_outside_the_sandbox_there_is_no_line() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

    let quiet = plugin_with(json!({
        "source": { "label": "T" },
        "sandbox": { "read": ["music"] },
    }));
    let model = card(quiet, None, Some(sandboxed(false, vec![Folder::Music], 7))).model();
    assert_eq!(sends_of(&model), None);

    let loose = card(
        renderer_with(everything()),
        None,
        Some(Tier::Permissions(Unavailable::NoLandlock)),
    )
    .model();
    assert_eq!(sends_of(&loose), None);
    let unconfined = card(renderer_with(everything()), None, Some(Tier::Unconfined)).model();
    assert_eq!(sends_of(&unconfined), None);
}

#[test]
fn a_list_this_system_cant_hold_could_send_anywhere() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let loaded = plugin_with(json!({
        "source": { "label": "T" },
        "sandbox": { "network": ["api.example.org"] },
    }));
    let model = card(loaded, None, Some(hosts_tier(&["api.example.org"], true))).model();

    assert!(
        sends_of(&model)
            .unwrap()
            .starts_with("What it could send to any computer: "),
    );
}

#[test]
fn the_line_moves_nothing_an_approval_records() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let hosts = ["api.example.org"];
    let loaded = plugin_with(json!({
        "source": { "label": "T" },
        "sandbox": { "network": hosts },
    }));
    let record = PluginRecord {
        id: "tones".into(),
        hash: loaded.hash.clone(),
        approved_manifest: loaded.document.clone(),
        sandbox: hosts_tier(&hosts, false).key(),
        ..Default::default()
    };
    let card = card(loaded, Some(&record), Some(hosts_tier(&hosts, false)));

    assert!(sends_of(&card.model()).is_some());
    assert!(card.model().why.is_empty(), "nothing moved");
    assert_eq!(card.tier.as_ref().map(Tier::key), Some(record.sandbox));
}

struct Host(Box<dyn Fn() -> AnyElement>);

impl gpui::Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div().w(px(WIDTH)).child((self.0)())
    }
}

fn all_rows(model: &Model) -> Vec<String> {
    rows(&model.runs.asks)
        .iter()
        .chain(rows(&model.runs.gaps))
        .chain(model.sections.iter().flat_map(|section| &section.rows))
        .map(|row| row.text.to_string())
        .collect()
}

/// Every row the model holds is on the drawn card, outside the author's panel, and the
/// description is inside it under its label.
fn draws_every_row(cx: &mut gpui::TestAppContext, make: impl Fn() -> EnableCard + 'static) {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let model = make().model();
    let expected = all_rows(&model);
    assert!(model.description.is_some());

    let (_, cx) =
        cx.add_window_view(|_, _| Host(Box::new(move || make().body().into_any_element())));
    cx.update(|window, cx| window.draw(cx).clear());

    let panel = cx
        .debug_bounds("package-card-authors")
        .expect("the author's panel");
    let label = cx
        .debug_bounds("package-card-authors-label")
        .expect("its label");
    let words = cx
        .debug_bounds("package-card-description")
        .expect("the description");
    let within = |inner: gpui::Bounds<gpui::Pixels>| {
        panel.origin.x <= inner.origin.x
            && panel.origin.y <= inner.origin.y
            && inner.bottom_right().x <= panel.bottom_right().x
            && inner.bottom_right().y <= panel.bottom_right().y
    };
    assert!(
        within(label) && within(words),
        "{label:?} {words:?} in {panel:?}"
    );

    for text in expected {
        let key: &'static str = Box::leak(format!("enable-card-row:{text}").into_boxed_str());
        let row = cx
            .debug_bounds(key)
            .unwrap_or_else(|| panic!("no row: {text}"));
        assert!(!panel.intersects(&row), "{text} inside the author's panel");
    }
}

#[gpui::test]
fn a_renderers_card_draws_every_grant_ask_and_gap(cx: &mut gpui::TestAppContext) {
    let make = || {
        let mut document = renderer_with(everything()).document;
        document["meta"]["description"] = json!("Pretty bars.");
        let tier = sandboxed(
            true,
            vec![Folder::Library, Folder::Pictures, Folder::Videos],
            2,
        );
        card(with_document(folder(&[]), document), None, Some(tier))
    };

    let model = make().model();
    assert_eq!(asks(&model).len(), 3);
    assert_eq!(gaps(&model).len(), 2);
    assert_eq!(access(&model).len(), 7);

    draws_every_row(cx, make);
}

#[gpui::test]
fn a_plugins_card_draws_every_ask_addition_and_program(cx: &mut gpui::TestAppContext) {
    let make = || {
        let mut document = plugin_with(json!({
            "source": { "label": "T", "scrobble": true, "lyrics": true },
            "panels": [{ "name": "Shelf", "preset": { "panel_name": "library", "info": { "panel": {} } } }],
            "providers": { "lyrics": true },
            "sandbox": { "network": ["api.example.org"], "read": ["music"] },
        }))
        .document;
        document["meta"]["description"] = json!("A source.");
        let loaded = with_document(folder(&[("fetcher", true), ("ffmpeg", false)]), document);
        card(loaded, None, Some(hosts_tier(&["api.example.org"], true)))
    };

    let model = make().model();
    assert!(!asks(&model).is_empty());
    assert_eq!(gaps(&model).len(), 1);
    assert_eq!(headings(&model).len(), 2, "what it adds, and its programs");

    draws_every_row(cx, make);
}

#[test]
fn the_line_reads_in_every_language_with_its_plural() {
    let loaded = with_document(
        folder(&[]),
        json!({
            "id": "tones", "name": "Tones", "version": "1", "api": 1,
            "entry": { "native": { "linux-x86_64": "a" } },
            "capabilities": {
                "source": { "label": "T" },
                "sandbox": { "network": true, "read": ["music"] },
            },
        }),
    );
    let card = card(loaded, None, Some(sandboxed(true, vec![Folder::Music], 7)));

    let mut seen = Vec::new();
    for locale in ["de", "es", "fr", "it", "ja", "pt-BR", "ru", "uk", "zh-Hans"] {
        rox_i18n::pin_thread_locale(locale);
        let line = sends_of(&card.model()).unwrap();
        assert!(!line.contains("settings-plugins"), "{locale}: {line}");
        seen.push(line);
    }
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

    assert!(seen[6].contains("вашей папки"), "{}", seen[6]);
    assert!(seen[7].contains("вашої папки"), "{}", seen[7]);
}

fn plugin_headline(sandbox: Value, tier: Tier) -> SharedString {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let loaded = plugin_with(json!({ "source": { "label": "T" }, "sandbox": sandbox }));
    card(loaded, None, Some(tier)).model().runs.lines[0].clone()
}

fn folders_and_hosts(hosts: &[&str], hosts_gap: bool) -> Tier {
    let Tier::Sandboxed {
        network,
        hosts,
        picked,
        interpreter,
        gaps,
        ..
    } = hosts_tier(hosts, hosts_gap)
    else {
        unreachable!()
    };

    Tier::Sandboxed {
        network,
        hosts,
        folders: vec![Folder::Music],
        picked,
        interpreter,
        gaps,
    }
}

#[test]
fn a_plugin_that_asks_for_nothing_says_it_reaches_nothing() {
    assert_eq!(
        plugin_headline(json!({}), sandboxed(false, Vec::new(), 7)),
        "Sandboxed: it can't read your files or use the network."
    );
}

#[test]
fn a_plugin_with_the_network_never_says_it_cant_use_it() {
    assert_eq!(
        plugin_headline(json!({ "network": true }), sandboxed(true, Vec::new(), 7)),
        "Sandboxed: it can't read your files. It can reach any computer on the network."
    );
}

#[test]
fn a_plugin_with_a_host_list_reaches_only_those() {
    let hosts = ["api.example.org"];
    assert_eq!(
        plugin_headline(json!({ "network": hosts }), hosts_tier(&hosts, false)),
        "Sandboxed: it can't read your files and reaches only the addresses listed below."
    );
}

#[test]
fn a_plugin_that_reads_folders_reads_only_those() {
    assert_eq!(
        plugin_headline(
            json!({ "read": ["music"] }),
            sandboxed(false, vec![Folder::Music], 7)
        ),
        "Sandboxed: it can't use the network and reads only the folders listed below."
    );
}

#[test]
fn a_plugin_with_folders_and_a_host_list_names_both_limits() {
    let hosts = ["api.example.org"];
    assert_eq!(
        plugin_headline(
            json!({ "read": ["music"], "network": hosts }),
            folders_and_hosts(&hosts, false)
        ),
        "Sandboxed: it reads only the folders and reaches only the addresses listed below."
    );
}

#[test]
fn a_plugin_with_folders_and_the_network_reaches_any_computer() {
    assert_eq!(
        plugin_headline(
            json!({ "read": ["music"], "network": true }),
            sandboxed(true, vec![Folder::Music], 7)
        ),
        "Sandboxed: it reads only the folders listed below. It can reach any computer on \
             the network."
    );
}

#[test]
fn a_host_list_this_system_cant_hold_isnt_called_a_limit() {
    let hosts = ["api.example.org"];
    assert_eq!(
        plugin_headline(json!({ "network": hosts }), hosts_tier(&hosts, true)),
        rox_i18n::t!("settings-plugins-card-sandboxed-network")
    );
    assert_eq!(
        plugin_headline(
            json!({ "read": ["music"], "network": hosts }),
            folders_and_hosts(&hosts, true)
        ),
        rox_i18n::t!("settings-plugins-card-sandboxed-folders-network")
    );
}

#[test]
fn a_picked_folder_or_an_interpreter_is_a_read() {
    let picked = Tier::Sandboxed {
        network: false,
        hosts: Vec::new(),
        folders: Vec::new(),
        picked: vec!["folder".into()],
        interpreter: Vec::new(),
        gaps: rox_plugins::sandbox::Gaps::of_abi(7),
    };
    assert_eq!(
        plugin_headline(json!({}), picked),
        rox_i18n::t!("settings-plugins-card-sandboxed-folders")
    );

    let interpreter = Tier::Sandboxed {
        network: false,
        hosts: Vec::new(),
        folders: Vec::new(),
        picked: Vec::new(),
        interpreter: vec!["/opt/python/bin/python3".into()],
        gaps: rox_plugins::sandbox::Gaps::of_abi(7),
    };
    assert_eq!(
        plugin_headline(json!({}), interpreter),
        rox_i18n::t!("settings-plugins-card-sandboxed-folders")
    );
}

#[test]
fn a_renderers_headline_follows_its_asks_and_keeps_its_second_line() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let lines = |access: Value, tier: Tier| {
        let loaded = renderer_with(json!({ "label": "Bars", "access": access }));
        card(loaded, None, Some(tier)).model().runs.lines
    };
    let uses = rox_i18n::t!("settings-plugins-card-sandboxed-uses");

    for (access, tier, headline) in [
        (
            json!({}),
            sandboxed(false, Vec::new(), 7),
            "Sandboxed: it can't read your files or use the network.",
        ),
        (
            json!({ "network": true }),
            sandboxed(true, Vec::new(), 7),
            "Sandboxed: it can't read your files. It can reach any computer on the network.",
        ),
        (
            json!({ "read": ["library"] }),
            sandboxed(false, vec![Folder::Library], 7),
            "Sandboxed: it can't use the network and reads only the folders listed below.",
        ),
        (
            json!({ "network": true, "read": ["pictures"] }),
            sandboxed(true, vec![Folder::Pictures], 7),
            "Sandboxed: it reads only the folders listed below. It can reach any computer \
                 on the network.",
        ),
    ] {
        assert_eq!(
            lines(access, tier),
            [SharedString::from(headline), uses.clone()]
        );
    }

    let loose = lines(
        json!({ "network": true }),
        Tier::Permissions(Unavailable::NoLandlock),
    );
    assert_eq!(
        loose,
        [
            rox_i18n::t!("settings-plugins-card-not-sandboxed"),
            rox_i18n::t!("settings-plugins-card-no-sandbox-kernel"),
        ]
    );
}

#[test]
fn no_headline_says_a_limit_and_takes_it_back() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    for reads in [false, true] {
        for reach in [None, Some(Reach::Listed), Some(Reach::Any)] {
            let line = sandboxed_line(reads, reach).to_string();
            assert!(!line.contains("except"), "{line}");
            assert_eq!(
                line.contains("can't use the network"),
                reach.is_none() && reads,
                "{line}"
            );
            assert_eq!(line.contains("can't read your files"), !reads, "{line}");
        }
    }
}

#[test]
fn what_you_browse_is_what_you_do_in_the_plugin_itself() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let line = sends(&[Given::Browsing("Wavelength".into())], Reach::Any);
    assert_eq!(
        line,
        "What it could send to any computer: what you open, search for, play and keep in \
             Wavelength."
    );
    assert!(!line.contains("browse"), "{line}");
}

#[test]
fn a_song_rox_looks_for_in_it_is_named_by_artist_and_title() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    assert_eq!(
        sends(&[Given::Unknown("Wavelength".into())], Reach::Listed),
        "What it could send there: the artist and title of songs not in your library that \
             rox looks for in Wavelength."
    );
}

#[test]
fn its_settings_are_the_ones_on_the_plugins_page() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    assert_eq!(
        sends(&[Given::Settings { secret: false }], Reach::Any),
        "What it could send to any computer: what you enter in its settings on the Plugins \
             page."
    );
    assert_eq!(
        sends(&[Given::Settings { secret: true }], Reach::Any),
        "What it could send to any computer: what you enter in its settings on the Plugins \
             page, passwords included."
    );
}

#[test]
fn what_you_fill_in_is_for_the_menu_items_it_adds() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    assert_eq!(
        sends(&[Given::ActionParams], Reach::Any),
        "What it could send to any computer: what you fill in when you run the menu items \
             it adds."
    );
}

#[test]
fn every_language_names_the_plugin_in_what_you_browse() {
    for locale in rox_i18n::LOCALES.iter().map(|info| info.id) {
        rox_i18n::pin_thread_locale(locale);
        for given in [
            Given::Browsing("Wavelength".into()),
            Given::Unknown("Wavelength".into()),
        ] {
            let line = sends(&[given], Reach::Any);
            assert!(line.contains("Wavelength"), "{locale}: {line}");
        }
    }
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
}

#[gpui::test]
fn every_line_of_a_tall_card_scrolls_into_view_above_its_buttons(cx: &mut gpui::TestAppContext) {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let make = || {
        let mut document = plugin_with(json!({
            "source": { "label": "T", "scrobble": true, "lyrics": true },
            "providers": { "lyrics": true },
            "sandbox": { "network": true },
        }))
        .document;
        document["meta"]["description"] = json!("A source.");
        card(
            with_document(folder(&[("fetcher", true), ("ffmpeg", false)]), document),
            None,
            Some(sandboxed(true, Vec::new(), 7)),
        )
    };
    cx.update(gpui_component::theme::init);
    let last = all_rows(&make().model()).pop().unwrap();
    let last: &'static str = Box::leak(format!("enable-card-row:{last}").into_boxed_str());

    let (_, cx) = cx.add_window_view(move |_, cx| Consent {
        card: make(),
        focus: cx.focus_handle(),
        presses: Rc::default(),
    });
    cx.simulate_resize(gpui::size(px(600.), px(320.)));
    cx.update(|window, cx| window.draw(cx).clear());

    let buttons =
        |cx: &mut gpui::VisualTestContext| cx.debug_bounds("consent-switch-on").unwrap().origin.y;
    let row = cx.debug_bounds(last).expect("the last row");
    assert!(row.size.height > px(0.));
    assert!(row.bottom_right().y > buttons(cx), "cut off at first");

    let over = cx.debug_bounds("package-card-authors").unwrap().center();
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: over,
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-4000.))),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear());

    let row = cx.debug_bounds(last).expect("the last row");
    assert!(row.bottom_right().y <= buttons(cx), "{row:?} reached");
    assert!(row.origin.y > px(0.), "{row:?} on screen");
}

pub(crate) fn calm_renderer_card() -> EnableCard {
    let bare = renderer_with(json!({ "label": "Bars" }));
    let card = card(bare, None, Some(sandboxed(false, Vec::new(), 7)));
    assert!(!card.cautious());
    card
}

pub(crate) fn plugin_card() -> EnableCard {
    let card = card(
        plugin_with(json!({ "source": { "label": "T" } })),
        None,
        None,
    );
    assert!(card.cautious());
    card
}

#[derive(Default)]
struct Presses {
    accepted: Cell<u32>,
    cancelled: Cell<u32>,
}

/// A card raised the way the renderer panel and a canvas raise theirs: the dialog layer
/// holding focus, Cancel and Switch On, and the card's own keys.
struct Consent {
    card: EnableCard,
    focus: gpui::FocusHandle,
    presses: Rc<Presses>,
}

impl gpui::Render for Consent {
    fn render(&mut self, window: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let cautious = self.card.cautious();
        let count = |pick: fn(&Presses) -> &Cell<u32>| {
            let presses = self.presses.clone();
            move || pick(&presses).set(pick(&presses).get() + 1)
        };

        let cancel = count(|presses| &presses.cancelled);
        let cancel = settings_ui::dialog_button("Cancel", cautious, move |_, _, _| cancel());
        let accept = count(|presses| &presses.accepted);
        let switch_on = switch_on_button(cautious, move |_, _, _| accept())
            .debug_selector(|| "consent-switch-on".into());

        let escape = count(|presses| &presses.cancelled);
        let keys = move |event: &gpui::KeyDownEvent, _: &mut Window, cx: &mut App| match card_key(
            &event.keystroke.key,
        ) {
            CardKey::Cancel => {
                escape();
                cx.stop_propagation();
            }
            CardKey::Swallow => cx.stop_propagation(),
            CardKey::Pass => {}
        };

        div()
            .size_full()
            .child(crate::canvas::overlay::dialog_layer(
                "consent-test",
                Some(&self.focus),
                self.card.body(),
                vec![cancel, switch_on],
                WIDTH,
                window.bounds().size,
                keys,
            ))
    }
}

fn no_key_accepts(cx: &mut gpui::TestAppContext, make: fn() -> EnableCard) {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    cx.update(gpui_component::theme::init);
    let presses = Rc::new(Presses::default());
    let (view, cx) = cx.add_window_view({
        let presses = presses.clone();
        move |_, cx| Consent {
            card: make(),
            focus: cx.focus_handle(),
            presses,
        }
    });
    let focus_card = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| window.focus(&view.read(cx).focus));
        cx.run_until_parked();
    };

    focus_card(cx);
    cx.simulate_keystrokes("enter space enter");
    assert_eq!(presses.accepted.get(), 0, "a key on the card");
    assert_eq!(presses.cancelled.get(), 0, "Enter backs nothing out either");

    // Tab reaches Cancel first, whose keys still work, then Switch On, whose keys don't.
    cx.update(|window, _| window.focus_next());
    cx.simulate_keystrokes("enter");
    assert_eq!(presses.cancelled.get(), 1, "Enter on a focused Cancel");
    cx.update(|window, _| window.focus_next());
    cx.simulate_keystrokes("enter space");
    assert_eq!(presses.accepted.get(), 0, "a key on a focused Switch On");
    assert_eq!(presses.cancelled.get(), 1);

    focus_card(cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(presses.cancelled.get(), 2, "Escape cancels");

    let at = cx
        .debug_bounds("consent-switch-on")
        .expect("the Switch On button")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    assert_eq!(presses.accepted.get(), 1, "a click accepts");
}

#[gpui::test]
fn no_key_accepts_a_renderers_calm_card(cx: &mut gpui::TestAppContext) {
    no_key_accepts(cx, calm_renderer_card);
}

#[gpui::test]
fn no_key_accepts_a_plugins_card(cx: &mut gpui::TestAppContext) {
    no_key_accepts(cx, plugin_card);
}

#[gpui::test]
fn no_key_accepts_a_card_asking_again_after_its_files_changed(cx: &mut gpui::TestAppContext) {
    no_key_accepts(cx, || {
        let loaded = plugin_with(json!({ "source": { "label": "T" } }));
        let was = record("cafe", loaded.document.clone());
        let card = card(
            loaded,
            Some(&PluginRecord {
                id: "tones".into(),
                ..was
            }),
            None,
        );
        assert!(!card.model().why.is_empty(), "it says why it asks again");
        card
    });
}

#[test]
fn escape_cancels_and_enter_is_swallowed_on_a_consent_card() {
    assert_eq!(card_key("escape"), CardKey::Cancel);
    assert_eq!(card_key("enter"), CardKey::Swallow);
    assert_eq!(card_key("space"), CardKey::Pass);
    assert_eq!(card_key("tab"), CardKey::Pass);
}

#[test]
fn a_script_with_arguments_shows_the_line_it_starts_with() {
    let loaded = with_document(
        folder(&[("deno", true)]),
        json!({
            "id": "bars", "name": "Bars", "version": "2", "api": 1,
            "entry": { "script": {
                "path": "draw.js", "interpreter": "deno", "args": ["run", "--allow-ffi", "--deny-net"],
            } },
            "capabilities": { "renderer": { "label": "Bars" } },
            "programs": ["deno"],
        }),
    );
    let model = card(loaded, None, Some(sandboxed(false, Vec::new(), 7))).model();

    let programs = model
        .sections
        .iter()
        .find(|section| section.heading == rox_i18n::t!("settings-plugins-card-programs"))
        .expect("the programs section");
    assert_eq!(
        texts(&programs.rows),
        [
            rox_i18n::t!("settings-plugins-card-starts-as").as_ref(),
            "Found on this computer",
        ]
    );
    assert_eq!(
        text(&programs.rows[0].note),
        Some("deno run --allow-ffi --deny-net draw.js")
    );
}

#[test]
fn a_script_without_arguments_shows_no_start_line() {
    let model = card(
        renderer_with(json!({ "label": "Bars" })),
        None,
        Some(sandboxed(false, Vec::new(), 7)),
    )
    .model();

    let starts = rox_i18n::t!("settings-plugins-card-starts-as");
    assert!(
        model
            .sections
            .iter()
            .flat_map(|section| &section.rows)
            .all(|row| row.text != starts)
    );
}
