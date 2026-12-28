use super::*;

fn summary(id: &str, kind: &str, fields: serde_json::Value) -> Summary {
    let mut value = serde_json::json!({
        "id": id,
        "kind": kind,
        "name": id,
        "author": "someone",
        "summary": "One line.",
        "latest": {
            "version": "1.0",
            "file": format!("files/{id}.roxw"),
            "bytes": 10,
            "sha256": "0".repeat(64),
            "min_rox": "2.0.0",
        },
    });
    for (key, field) in fields.as_object().unwrap() {
        value[key] = field.clone();
    }

    serde_json::from_value(value).unwrap()
}

#[test]
fn search_matches_name_author_summary_and_tags() {
    let aurora = entry(&summary(
        "aurora",
        "workspace",
        serde_json::json!({
            "name": "Aurora Borealis",
            "author": "Night Owl",
            "summary": "Green ribbons over a dark sky.",
            "tags": ["minimal", "Dark"],
        }),
    ));

    for query in [
        "aurora", "BOREALIS", "owl", "ribbons", "minimal", "dark", "",
    ] {
        assert!(matches(&aurora, query), "{query:?}");
    }

    assert!(matches(&aurora, "owl minimal"));
    assert!(!matches(&aurora, "owl sunrise"));

    assert!(!matches(&aurora, "roxw"));
}

#[test]
fn the_updates_tab_hides_when_there_are_none() {
    assert!(!tabs(0).contains(&Tab::Updates));
    assert_eq!(
        tabs(0),
        vec![Tab::All, Tab::Workspaces, Tab::Renderers, Tab::Plugins]
    );
    assert_eq!(tabs(2).last(), Some(&Tab::Updates));

    let tones = entry(&summary("tones", "plugin", serde_json::json!({})));
    let updates: HashSet<String> = ["plugin/tones".to_string()].into();
    assert!(in_tab(&tones, Tab::Updates, &updates));
    assert!(in_tab(&tones, Tab::Plugins, &updates));
    assert!(!in_tab(&tones, Tab::Updates, &HashSet::new()));
}

#[test]
fn a_window_opens_on_the_tab_it_was_asked_for() {
    assert_eq!(first_tab(None), Tab::All);
    assert_eq!(first_tab(Some(Tab::Workspaces)), Tab::Workspaces);
    assert_eq!(
        first_tab(Some(Tab::Updates)),
        Tab::All,
        "nothing is listed yet, so Updates has no tab"
    );
}

fn named(link: &str) -> Option<String> {
    install_name(link)
}

#[test]
fn a_link_opens_on_its_kind_and_id() {
    assert_eq!(
        named("rox://install/workspace/aurora").as_deref(),
        Some("workspace/aurora")
    );
    assert_eq!(
        named("ROX://install/plugin/tones-2").as_deref(),
        Some("plugin/tones-2")
    );
    assert_eq!(
        named("rox://install/renderer/zealsprince-aero").as_deref(),
        Some("renderer/zealsprince-aero")
    );
}

#[test]
fn a_link_with_one_trailing_slash_opens_on_its_kind_and_id() {
    assert_eq!(
        named("rox://install/workspace/aurora/").as_deref(),
        Some("workspace/aurora")
    );
    assert_eq!(
        named("ROX://install/plugin/tones-2/").as_deref(),
        Some("plugin/tones-2")
    );
}

#[test]
fn a_link_in_the_old_form_opens_nothing() {
    for link in ["rox://install/aurora", "rox://install/zealsprince-aero/"] {
        assert_eq!(named(link), None, "{link}");
        assert!(install_rest(link).is_some_and(is_slug), "{link}");
    }
}

#[test]
fn a_link_with_more_after_the_slash_is_dropped() {
    for link in [
        "rox://install/workspace/aurora//",
        "rox://install/workspace/aurora/x",
        "rox://install/workspace/aurora/?",
        "rox://install/workspace/aurora/#now",
        "rox://install/workspace//",
        "rox://install//aurora",
        "rox://install//workspace/aurora",
    ] {
        assert_eq!(named(link), None, "{link}");
    }
}

#[test]
fn a_link_with_a_query_is_dropped() {
    for link in [
        "rox://install/workspace/aurora?file=https://elsewhere.example/a.roxw",
        "rox://install/workspace/aurora?",
        "rox://install/workspace/aurora?/",
        "rox://install/workspace/aurora#now",
        "rox://install/workspace/aurora#/",
        "rox://install/workspace/aurora/files/x.roxw",
    ] {
        assert_eq!(named(link), None, "{link}");
    }
}

#[test]
fn a_link_with_a_bad_kind_or_id_is_dropped() {
    for link in [
        "rox://install/",
        "rox://install/renderer/",
        "rox://install/renderer/Aurora",
        "rox://install/renderer/-flag",
        "rox://install/renderer/../index",
        "rox://install/renderer/aur%6Fra",
        "rox://install/renderer/a b",
        "rox://install/renderer/aurora\n",
        "rox://install/renderer/über",
        "rox://install/theme/aurora",
        "rox://install/unknown/aurora",
        "rox://install/object/lamp",
        "rox://install/Renderer/aurora",
        &format!("rox://install/renderer/{}", "a".repeat(65)),
    ] {
        assert_eq!(named(link), None, "{link:?}");
    }

    assert_eq!(
        named(&format!("rox://install/plugin/{}", "a".repeat(64))).map(|name| name.len()),
        Some("plugin/".len() + 64)
    );
}

#[test]
fn a_link_to_another_action_is_dropped() {
    for link in [
        "rox://open/workspace/aurora",
        "rox://INSTALL/workspace/aurora",
        "rox://install-now/workspace/aurora",
        "rox:install/workspace/aurora",
        "rox:///install/workspace/aurora",
        "https://install/workspace/aurora",
        "rox://",
        "rox",
        "",
    ] {
        assert_eq!(named(link), None, "{link}");
    }
}

#[test]
fn addons_text_is_plain_and_bounded() {
    assert_eq!(
        line("A\u{202E}gnp.exe\u{202C}\tname\r\nhere\u{0007}", 80),
        "Agnp.exe name here"
    );
    assert_eq!(line("  \u{200B}  ", 80), "");

    assert_eq!(line("<b>bold</b> **x**", 80), "<b>bold</b> **x**");

    assert_eq!(line(&"ü".repeat(100), 10), format!("{}...", "ü".repeat(7)));

    assert_eq!(
        block("one\n\n\n\ntwo\r\nthree\n\n", 100, 10),
        "one\n\ntwo\nthree"
    );
    assert_eq!(block(&"x\n".repeat(50), 1000, 3), "x\nx\nx\n...");

    let bare = entry(&summary(
        "bare",
        "plugin",
        serde_json::json!({ "name": "\u{202E}" }),
    ));
    assert_eq!(bare.name, "bare");
}

#[test]
fn a_selection_from_another_tab_does_not_stay_open() {
    let listing = Listing {
        entries: vec![
            entry(&summary("aero", "workspace", serde_json::json!({}))),
            entry(&summary("roxr-aero", "plugin", serde_json::json!({}))),
        ],
        updates: ["workspace/aero".to_string()].into(),
        ..Listing::default()
    };

    assert!(selection_in_tab(
        &listing,
        Some("workspace/aero"),
        Tab::Workspaces
    ));
    assert!(!selection_in_tab(
        &listing,
        Some("workspace/aero"),
        Tab::Plugins
    ));
    assert!(selection_in_tab(
        &listing,
        Some("plugin/roxr-aero"),
        Tab::Plugins
    ));

    assert!(selection_in_tab(
        &listing,
        Some("workspace/aero"),
        Tab::Updates
    ));
    assert!(!selection_in_tab(
        &listing,
        Some("plugin/roxr-aero"),
        Tab::Updates
    ));

    assert!(!selection_in_tab(&listing, None, Tab::Workspaces));
    assert!(!selection_in_tab(&listing, Some("gone"), Tab::Workspaces));
}

#[test]
fn a_renderer_lists_under_renderers_whatever_its_name() {
    let bars = entry(&summary("bars", "renderer", serde_json::json!({})));
    let none = HashSet::new();

    assert!(in_tab(&bars, Tab::Renderers, &none));
    assert!(!in_tab(&bars, Tab::Plugins, &none));
    assert_eq!(Tab::of(Kind::Renderer), Some(Tab::Renderers));
    assert_eq!(
        kind_label(Kind::Renderer),
        rox_i18n::t!("addons-kind-renderer")
    );
}

#[test]
fn a_card_shows_every_preview_a_package_may_carry() {
    let pictures = |n: usize| -> Vec<Preview> {
        (0..n)
            .map(|ix| Preview {
                file: format!("previews/{ix}.png"),
                ..Preview::default()
            })
            .collect()
    };
    let card = |n: usize| {
        detail(
            Record {
                id: "aero".into(),
                previews: pictures(n),
                ..Record::default()
            },
            "",
        )
    };

    let most = rox_package::preview::MAX_COUNT;
    assert_eq!(card(most).previews.len(), most);
    assert_eq!(card(most + 1).previews.len(), most);
}

fn listed(fields: &[(&str, &str, serde_json::Value)]) -> Listing {
    let packages: Vec<serde_json::Value> = fields
        .iter()
        .map(|(id, kind, extra)| {
            let mut value = serde_json::json!({
                "id": id,
                "kind": kind,
                "name": id,
                "author": "someone",
                "summary": "One line.",
                "latest": {
                    "version": "1.0",
                    "file": format!("files/{id}.{}", rox_net::sources::addons::Kind::ext(
                        serde_json::from_value(serde_json::json!(kind)).unwrap(),
                    )
                    .unwrap_or("zip")),
                    "bytes": 10,
                    "sha256": "0".repeat(64),
                    "min_rox": "2.0.0",
                },
            });
            for (key, field) in extra.as_object().unwrap() {
                value[key] = field.clone();
            }
            value
        })
        .collect();
    let text = serde_json::json!({ "version": 1, "packages": packages }).to_string();

    Listing {
        entries: wire::parse_index(&text)
            .unwrap()
            .packages
            .iter()
            .map(entry)
            .collect(),
        platform: "linux-x86_64".into(),
        ..Listing::default()
    }
}

/// Sandboxed only and Runs on this computer, both on.
const FILTERED: Shows = Shows {
    unsandboxed: false,
    other_systems: false,
    only_here: true,
    sort: Sort::Name,
    descending: false,
};

const UNSANDBOXED: Shows = Shows {
    unsandboxed: true,
    other_systems: false,
    only_here: true,
    sort: Sort::Name,
    descending: false,
};

const EVERYTHING: Shows = Shows {
    unsandboxed: true,
    other_systems: true,
    only_here: true,
    sort: Sort::Name,
    descending: false,
};

fn ids(listing: &Listing, view: &View) -> Vec<String> {
    view.hits
        .iter()
        .map(|&ix| listing.entries[ix].id.clone())
        .collect()
}

fn mixed() -> Listing {
    use serde_json::json;

    listed(&[
        ("loose", "plugin", json!({ "sandbox": "unconfined" })),
        ("silent", "plugin", json!({})),
        ("tones", "plugin", json!({ "sandbox": "sandboxed" })),
        (
            "far",
            "plugin",
            json!({ "sandbox": "sandboxed", "platforms": ["macos-aarch64"] }),
        ),
        (
            "radio",
            "plugin",
            json!({ "sandbox": "sandboxed", "asks": { "network": true } }),
        ),
        ("bars", "renderer", json!({ "sandbox": "unconfined" })),
    ])
}

#[test]
fn the_default_view_lists_what_is_sandboxed_and_runs_here() {
    let listing = mixed();

    let shown = view(&listing, Tab::Plugins, "", FILTERED, None);
    assert_eq!(ids(&listing, &shown), vec!["tones", "radio"]);
    assert_eq!(shown.hidden, 3);

    assert!(listing.entries[1].tier == Some(Tier::Unknown));

    let unsandboxed = view(&listing, Tab::Plugins, "", UNSANDBOXED, None);
    assert_eq!(
        ids(&listing, &unsandboxed),
        vec!["tones", "radio", "loose", "silent"]
    );
    assert_eq!(unsandboxed.hidden, 1);

    let all = view(&listing, Tab::Plugins, "", EVERYTHING, None);
    assert_eq!(
        ids(&listing, &all),
        vec!["tones", "radio", "loose", "silent", "far"]
    );
    assert_eq!(all.hidden, 0);

    let renderers = view(&listing, Tab::Renderers, "", FILTERED, None);
    assert!(renderers.hits.is_empty());
    assert_eq!(renderers.hidden, 1);
}

#[test]
fn all_lists_every_kind_by_name_behind_the_same_filters() {
    let mut listing = mixed();
    listing
        .entries
        .push(entry(&summary("Opal", "workspace", serde_json::json!({}))));

    let shown = view(&listing, Tab::All, "", FILTERED, None);
    assert_eq!(ids(&listing, &shown), vec!["Opal", "radio", "tones"]);
    assert_eq!(shown.hidden, 4);

    let all = view(&listing, Tab::All, "", EVERYTHING, None);
    assert_eq!(all.hits.len(), listing.entries.len());
    assert_eq!(all.hidden, 0);
}

#[test]
fn a_search_counts_only_the_matches_the_filters_hide() {
    let listing = mixed();

    let searched = view(&listing, Tab::Plugins, "loose", FILTERED, None);
    assert!(searched.hits.is_empty());
    assert_eq!(searched.hidden, 1);

    let missed = view(&listing, Tab::Plugins, "nothing", FILTERED, None);
    assert_eq!(missed.hidden, 0);
}

#[test]
fn an_entry_asked_for_by_name_lists_whatever_the_filters_say() {
    let listing = mixed();
    let asked = |key| view(&listing, Tab::Plugins, "", FILTERED, Some(key));

    let unsandboxed = asked("plugin/loose");
    assert_eq!(ids(&listing, &unsandboxed), vec!["tones", "radio", "loose"]);
    assert_eq!(unsandboxed.hidden, 2);

    let elsewhere = asked("plugin/far");
    assert_eq!(ids(&listing, &elsewhere), vec!["tones", "radio", "far"]);
}

#[test]
fn updates_hold_nothing_back() {
    let mut listing = mixed();
    listing.updates = ["plugin/loose", "plugin/far", "renderer/bars"]
        .map(String::from)
        .into();

    let updates = view(&listing, Tab::Updates, "", FILTERED, None);
    assert_eq!(ids(&listing, &updates), vec!["loose", "bars", "far"]);
    assert_eq!(updates.hidden, 0);
}

#[test]
fn a_system_rox_never_sandboxes_lists_what_runs_there() {
    let mut listing = mixed();
    listing.unavailable = Some(Unavailable::Platform);

    let shown = view(&listing, Tab::Plugins, "", FILTERED, None);
    assert_eq!(
        ids(&listing, &shown),
        vec!["loose", "silent", "tones", "radio"]
    );
    assert_eq!(shown.hidden, 1, "the one with no build for this system");
}

#[test]
fn without_the_kernels_sandbox_everything_that_runs_code_is_held_back() {
    let mut listing = mixed();
    listing.unavailable = Some(Unavailable::NoLandlock);

    let shown = view(&listing, Tab::Plugins, "", FILTERED, None);
    assert!(shown.hits.is_empty());
    assert_eq!(shown.hidden, 5);

    let looks = listed(&[("aurora", "workspace", serde_json::json!({}))]);
    assert!(!loose(&looks.entries[0], false));
}

#[test]
fn an_update_says_what_it_reaches_that_the_installed_one_doesnt() {
    let mut listing = mixed();
    listing.updates = [
        "plugin/radio".to_string(),
        "plugin/tones".to_string(),
        "plugin/loose".to_string(),
    ]
    .into();
    listing
        .was
        .insert("plugin/radio".into(), Some(Tier::Sandboxed));
    listing
        .was
        .insert("plugin/tones".into(), Some(Tier::Sandboxed));
    listing.was.insert("plugin/loose".into(), None);

    let by_id = |id: &str| listing.entries.iter().find(|e| e.id == id).unwrap();
    assert!(matches!(
        moved(by_id("radio"), &listing),
        Some(Moved::Wider(wider)) if wider == vec![wire::Wider::Network]
    ));
    assert!(moved(by_id("tones"), &listing).is_none());
    assert!(matches!(
        moved(by_id("loose"), &listing),
        Some(Moved::Unknown)
    ));
    assert!(moved(by_id("far"), &listing).is_none());
}

#[test]
fn a_plugin_and_a_renderer_sharing_an_id_list_and_select_apart() {
    use serde_json::json;

    let mut listing = listed(&[
        ("aero", "plugin", json!({ "sandbox": "sandboxed" })),
        ("aero", "renderer", json!({ "sandbox": "sandboxed" })),
    ]);
    listing.installed = ["renderer/aero".to_string()].into();

    let plugins = view(&listing, Tab::Plugins, "", FILTERED, Some("renderer/aero"));
    let renderers = view(&listing, Tab::Renderers, "", FILTERED, None);
    assert_eq!(plugins.hits, [0]);
    assert_eq!(renderers.hits, [1]);
    assert!(!selection_in_tab(
        &listing,
        Some("renderer/aero"),
        Tab::Plugins
    ));
    assert!(selection_in_tab(
        &listing,
        Some("renderer/aero"),
        Tab::Renderers
    ));

    let installed: Vec<bool> = listing
        .entries
        .iter()
        .map(|entry| listing.installed.contains(&entry.key))
        .collect();
    assert_eq!(installed, [false, true]);
}

#[test]
fn two_listings_carrying_one_package_list_it_twice_and_name_the_other() {
    use rox_net::sources::addons::{Index, Origin};

    let shelf = |origin: &str| {
        let index = Index {
            packages: vec![summary("bars", "renderer", serde_json::json!({}))],
            ..Index::default()
        };
        addons::Kept::new(Origin::new(origin).unwrap(), index)
    };
    let kept = [shelf(addons::ORIGIN), shelf("https://addons.example")];

    let (entries, too_new) = entries_of(&kept);
    let keys: Vec<&str> = entries.iter().map(|entry| entry.key.as_str()).collect();
    let listings: Vec<Option<&str>> = entries.iter().map(|e| e.listing.as_deref()).collect();

    assert!(too_new.is_empty());
    assert_eq!(
        keys,
        ["renderer/bars", "renderer/bars@https://addons.example"]
    );
    assert_eq!(listings, [None, Some("addons.example")]);
    assert!(entries.iter().all(|entry| entry.package == "renderer/bars"));
}

#[test]
fn an_addons_entry_headline_is_the_one_its_card_will_show() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    let asks = |network: bool, hosts: &[&str], read: &[&str]| wire::Asks {
        network,
        hosts: hosts.iter().map(|host| host.to_string()).collect(),
        read: read.iter().map(|folder| folder.to_string()).collect(),
    };
    let key = |asks: wire::Asks, unheld: bool| asks_line(&asks, unheld);

    assert_eq!(
        key(asks(true, &[], &[]), false),
        rox_i18n::t!("settings-plugins-card-sandboxed-network")
    );
    assert_eq!(
        key(asks(true, &["example.org"], &[]), false),
        rox_i18n::t!("settings-plugins-card-sandboxed-hosts")
    );
    assert_eq!(
        key(asks(true, &["example.org"], &[]), true),
        rox_i18n::t!("settings-plugins-card-sandboxed-network")
    );
    assert_eq!(
        key(asks(false, &[], &["music"]), false),
        rox_i18n::t!("settings-plugins-card-sandboxed-folders")
    );
    assert_eq!(
        key(asks(true, &["example.org"], &["library"]), false),
        rox_i18n::t!("settings-plugins-card-sandboxed-folders-hosts")
    );
    assert_eq!(
        key(asks(true, &[], &["music"]), false),
        rox_i18n::t!("settings-plugins-card-sandboxed-folders-network")
    );
}

#[test]
fn a_row_names_each_system_once_and_a_search_finds_it() {
    let keys = ["linux-aarch64", "linux-x86_64", "windows-x86_64"].map(String::from);
    assert_eq!(systems(&keys), ["linux", "windows"]);
    assert!(systems(&[]).is_empty());

    let listing = mixed();
    let far = listing.entries.iter().find(|e| e.id == "far").unwrap();
    assert!(matches(far, "macos"));
    assert!(!matches(far, "windows"));
}

#[test]
fn a_refused_install_names_this_computer_and_what_it_runs_on() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

    let said = why(&addons::Problem::NoBuild {
        here: "linux-x86_64".into(),
        builds: vec!["macos-aarch64".into()],
    });
    assert!(
        said.contains("Linux (x86-64)") && said.contains("macOS (ARM)"),
        "{said}"
    );
}

#[test]
fn a_platform_reads_as_its_systems_name() {
    assert_eq!(platform_name("linux-x86_64"), "Linux (x86-64)");
    assert_eq!(platform_name("macos-aarch64"), "macOS (ARM)");
    assert_eq!(platform_name("plan9-mips"), "plan9 (mips)");
}

#[test]
fn an_entry_names_the_host_its_file_is_linked_on() {
    let file = |file: &str| {
        let mut latest = summary("bars", "renderer", serde_json::json!({})).latest;
        latest.file = file.into();
        entry(&summary(
            "bars",
            "renderer",
            serde_json::json!({ "latest": latest }),
        ))
        .file_host
    };

    assert_eq!(file("files/bars.roxr"), None);
    assert_eq!(
        file("https://forge.example/someone/bars/bars.roxr").as_deref(),
        Some("forge.example")
    );
}

fn on_disk(document: serde_json::Value) -> Loaded {
    let manifest = rox_plugins::manifest::parse(&document.to_string()).unwrap();

    Loaded {
        id: manifest.id.clone(),
        dir: "/data/renderers/x".into(),
        origin: rox_plugins::Origin::Folder,
        kind: manifest.kind(),
        manifest: Some(manifest),
        document,
        hash: "beef".into(),
        programs: Vec::new(),
        error: None,
        icon: None,
        action_icons: Vec::new(),
    }
}

fn renderer(id: &str, renderer: serde_json::Value) -> Loaded {
    on_disk(serde_json::json!({
        "id": id, "name": "Ember", "version": "1.0.0", "api": 1,
        "meta": {
            "author": "zealsprince",
            "license": "MIT",
            "description": "Jets of glowing gas.\n\nColoured from the track's cover.",
        },
        "entry": { "native": { "linux-x86_64": "bin/linux-x86_64/ember" } },
        "capabilities": { "renderer": renderer },
    }))
}

#[test]
fn a_package_on_this_computer_lists_under_all_and_its_kind() {
    use serde_json::json;

    let mut listing = listed(&[("bars", "renderer", json!({ "sandbox": "sandboxed" }))]);
    add_local(
        &mut listing.entries,
        &[renderer("ember", json!({ "label": "Ember" }))],
    );

    let ember = listing.entries.iter().find(|e| e.id == "ember").unwrap();
    assert_eq!(ember.key, "renderer/ember");
    assert_eq!(ember.kind, Kind::Renderer);
    assert!(ember.local.is_some());
    assert_eq!(ember.tier, Some(Tier::Sandboxed));
    assert_eq!(
        ember.platforms.as_deref(),
        Some(&["linux-x86_64".into()][..])
    );

    for tab in [Tab::All, Tab::Renderers] {
        let shown = view(&listing, tab, "", FILTERED, None);
        assert!(ids(&listing, &shown).contains(&"ember".into()), "{tab:?}");
    }
    let plugins = view(&listing, Tab::Plugins, "", FILTERED, None);
    assert!(plugins.hits.is_empty());

    for query in ["ember", "zealsprince", "glowing", "linux"] {
        let found = view(&listing, Tab::All, query, FILTERED, None);
        assert_eq!(ids(&listing, &found), vec!["ember"], "{query:?}");
    }
}

#[test]
fn a_package_the_index_lists_is_not_listed_twice() {
    use serde_json::json;

    let mut listing = listed(&[("ember", "renderer", json!({ "sandbox": "sandboxed" }))]);
    let mut broken = renderer("lost", json!({ "label": "Lost" }));
    broken.manifest = None;

    add_local(
        &mut listing.entries,
        &[
            renderer("ember", json!({ "label": "Ember" })),
            renderer("twice", json!({ "label": "Twice" })),
            renderer("twice", json!({ "label": "Twice" })),
            broken,
        ],
    );

    let keys: Vec<(&str, bool)> = listing
        .entries
        .iter()
        .map(|entry| (entry.key.as_str(), entry.local.is_some()))
        .collect();
    assert_eq!(
        keys,
        vec![("renderer/ember", false), ("renderer/twice", true)]
    );
}

#[test]
fn packages_on_this_computer_list_with_no_index() {
    let mut entries = Vec::new();
    add_local(
        &mut entries,
        &[renderer("ember", serde_json::json!({ "label": "Ember" }))],
    );
    let listing = Listing {
        entries,
        platform: "linux-x86_64".into(),
        ..Listing::default()
    };

    assert!(!listing.catalogue);
    let shown = view(&listing, Tab::All, "", FILTERED, None);
    assert_eq!(ids(&listing, &shown), vec!["ember"]);
}

#[test]
fn the_switches_hold_a_package_on_this_computer_to_what_its_manifest_says() {
    use serde_json::json;

    let mut entries = Vec::new();
    add_local(
        &mut entries,
        &[
            renderer("loose", json!({ "label": "Loose", "unconfined": true })),
            renderer("tight", json!({ "label": "Tight" })),
            on_disk(json!({
                "id": "far", "name": "Far", "version": "1", "api": 1,
                "entry": { "native": { "macos-aarch64": "bin/far" } },
                "capabilities": { "renderer": { "label": "Far" } },
            })),
            on_disk(json!({
                "id": "script", "name": "Script", "version": "1", "api": 1,
                "entry": { "script": { "path": "draw.py", "interpreter": "python3" } },
                "capabilities": { "renderer": { "label": "Script" } },
            })),
        ],
    );
    let listing = Listing {
        entries,
        platform: "linux-x86_64".into(),
        ..Listing::default()
    };

    let shown = view(&listing, Tab::Renderers, "", FILTERED, None);
    assert_eq!(ids(&listing, &shown), vec!["tight", "script"]);
    assert_eq!(shown.hidden, 2);

    let all = view(&listing, Tab::Renderers, "", EVERYTHING, None);
    assert_eq!(ids(&listing, &all), vec!["tight", "script", "loose", "far"]);
}

#[test]
fn a_package_on_this_computer_says_what_it_reaches() {
    let radio = local_entry(&on_disk(serde_json::json!({
        "id": "radio", "name": "Radio", "version": "1", "api": 1,
        "entry": { "native": { "linux-x86_64": "bin/radio" } },
        "capabilities": {
            "sandbox": { "network": ["api.example.org"], "read": ["music"] },
        },
    })))
    .unwrap();

    assert_eq!(radio.kind, Kind::Plugin);
    assert_eq!(
        radio.tier,
        Some(Tier::Asks(wire::Asks {
            network: true,
            hosts: vec!["api.example.org".into()],
            read: vec!["music".into()],
        }))
    );
}

#[test]
fn a_package_on_this_computer_is_cleaned_and_capped_like_an_index_entry() {
    let long = "word ".repeat(2000);
    let ember = local_entry(&on_disk(serde_json::json!({
        "id": "ember", "name": "\u{202E}Ember\u{0007}", "version": "1", "api": 1,
        "meta": { "author": "\u{202E}", "description": long, "website": "javascript:alert(1)" },
        "entry": { "native": { "linux-x86_64": "bin/ember" } },
        "capabilities": { "renderer": { "label": "Ember" } },
    })))
    .unwrap();

    assert_eq!(ember.name, "Ember");
    assert_eq!(ember.author, "");
    assert!(ember.summary.chars().count() <= SUMMARY_MAX);

    let detail = &ember.local.as_ref().unwrap().detail;
    assert!(detail.description.chars().count() <= DESCRIPTION_MAX);
    assert!(detail.homepage.is_none());
    assert!(detail.previews.is_empty());
}

#[test]
fn a_picture_from_this_computer_is_kept_apart_from_one_from_addons() {
    let loaded = renderer("ember", serde_json::json!({ "label": "Ember" }));
    let ember = local_entry(&loaded).unwrap();
    let catalogued = entry(&summary("ember", "renderer", serde_json::json!({})));

    assert!(picture_of(&ember, 0, "previews/a.webp").is_none());
    assert_eq!(
        picture_of(&catalogued, 0, "previews/a.webp").unwrap().key(),
        "previews/a.webp"
    );

    let mut document = loaded.document.clone();
    document["meta"]["previews"] = serde_json::json!([{ "file": "previews/a.webp" }]);
    let with_previews = local_entry(&on_disk(document)).unwrap();
    let local = picture_of(&with_previews, 0, "previews/a.webp").unwrap();
    assert!(matches!(local, Picture::Local { .. }));
    assert_ne!(local.key(), "previews/a.webp");
    assert!(local.key().contains("beef"));
}

fn counted() -> Listing {
    use serde_json::json;

    let mut listing = listed(&[
        ("quiet", "renderer", json!({ "sandbox": "sandboxed" })),
        (
            "loved",
            "renderer",
            json!({ "sandbox": "sandboxed", "downloads": 40, "stars": 90 }),
        ),
        (
            "busy",
            "renderer",
            json!({ "sandbox": "sandboxed", "downloads": 900, "stars": 3 }),
        ),
        (
            "elsewhere",
            "renderer",
            json!({ "sandbox": "sandboxed", "downloads": 5000, "platforms": ["macos-aarch64"] }),
        ),
    ]);
    add_local(
        &mut listing.entries,
        &[renderer("ember", json!({ "label": "Ember" }))],
    );

    listing
}

fn sorted(sort: Sort) -> Shows {
    Shows {
        sort,
        descending: sort.descends_first(),
        ..EVERYTHING
    }
}

#[test]
fn a_count_puts_the_most_first_and_what_has_none_after() {
    let listing = counted();

    let downloads = view(&listing, Tab::Renderers, "", sorted(Sort::Downloads), None);
    assert_eq!(
        ids(&listing, &downloads),
        vec!["elsewhere", "busy", "loved", "ember", "quiet"]
    );

    let stars = view(&listing, Tab::Renderers, "", sorted(Sort::Stars), None);
    assert_eq!(
        ids(&listing, &stars),
        vec!["loved", "busy", "elsewhere", "ember", "quiet"]
    );
}

#[test]
fn the_name_sort_still_puts_what_doesnt_build_here_last() {
    let listing = counted();

    let named = view(&listing, Tab::All, "", sorted(Sort::Name), None);
    assert_eq!(
        ids(&listing, &named),
        vec!["busy", "ember", "loved", "quiet", "elsewhere"]
    );
}

#[test]
fn hiding_what_is_only_here_counts_it_and_keeps_a_selected_one() {
    let listing = counted();
    let hiding = Shows {
        only_here: false,
        ..EVERYTHING
    };

    let shown = view(&listing, Tab::Renderers, "", hiding, None);
    assert!(!ids(&listing, &shown).contains(&"ember".to_string()));
    assert_eq!(shown.hidden, 1);

    let picked = view(&listing, Tab::All, "", hiding, Some("renderer/ember"));
    assert!(ids(&listing, &picked).contains(&"ember".to_string()));
    assert_eq!(picked.hidden, 0);

    let default = view(&listing, Tab::Renderers, "", EVERYTHING, None);
    assert!(ids(&listing, &default).contains(&"ember".to_string()));
}

#[test]
fn the_menu_says_when_a_filter_is_on() {
    assert!(!Shows::default().filtered());
    assert!(!EVERYTHING.filtered());
    assert!(FILTERED.filtered());
    assert!(UNSANDBOXED.filtered());
    assert!(
        !Shows {
            sort: Sort::Downloads,
            descending: true,
            ..EVERYTHING
        }
        .filtered()
    );
}

#[test]
fn a_package_on_this_computer_is_found_by_its_file_or_its_folder() {
    use serde_json::json;

    let folder = renderer("ember", json!({ "label": "Ember" }));
    let mut packed = renderer("bars", json!({ "label": "Bars" }));
    packed.origin = rox_plugins::Origin::Package("/data/renderers/bars.roxr".into());

    let paths = disk_paths(&[folder, packed]);

    let ember = &paths["renderer/ember"];
    assert_eq!(ember.path, PathBuf::from("/data/renderers/x"));
    assert!(!ember.package);
    assert_eq!(ember.kind, rox_plugins::Kind::Renderer);

    let bars = &paths["renderer/bars"];
    assert_eq!(bars.path, PathBuf::from("/data/renderers/bars.roxr"));
    assert!(bars.package);
}

#[test]
fn the_view_menu_opens_as_it_was_saved() {
    // Settings written before the menu existed open with no filter on.
    assert_eq!(Shows::saved(&Settings::default()), Shows::default());

    let mut saved = Settings::default();
    saved.addons_sort = "stars".into();
    saved.addons_descending = true;
    saved.addons_sandboxed_only = true;
    saved.addons_hide_local = true;

    let expected = Shows {
        unsandboxed: false,
        other_systems: true,
        only_here: false,
        sort: Sort::Stars,
        descending: true,
    };
    assert_eq!(Shows::saved(&saved), expected);

    for sort in Sort::ALL {
        assert_eq!(Sort::from_stored(sort.stored()), sort);
    }
    assert_eq!(Sort::from_stored("newest"), Sort::Name);
}

#[test]
fn a_view_pick_saves_only_what_it_changed() {
    let was = Shows::default();
    let mut file = Settings::default();
    file.addons_runs_here_only = true;

    let picked = Shows {
        sort: Sort::Stars,
        descending: true,
        ..was
    };
    picked.put(was, &mut file);

    let expected = Shows {
        other_systems: false,
        ..picked
    };
    assert_eq!(Shows::saved(&file), expected);
}

#[test]
fn the_pictures_sit_beside_the_words_on_a_wide_pane() {
    assert_eq!(beside(799.), None);

    let (pictures, words) = beside(800.).unwrap();
    assert_eq!(words, 340.);
    assert_eq!(pictures + words + 16. + 24., 800.);

    // The words stop growing, and the pictures take the rest.
    let (pictures, words) = beside(1460.).unwrap();
    assert_eq!(words, 520.);
    assert_eq!(pictures, 900.);
}

#[test]
fn a_row_of_pictures_fills_the_width_or_scrolls() {
    let wide = 16. / 9.;

    // Two pictures under the first grow to share the width.
    let (tall, scrolls) = strip_height(&[wide, wide], 696., 400.);
    assert!(!scrolls);
    assert_eq!(tall, 193.);

    // A short pane holds the row down, and it still doesn't scroll.
    assert_eq!(strip_height(&[wide, wide], 696., 120.), (120., false));

    // Five don't fit, so the row keeps its height and scrolls.
    assert_eq!(strip_height(&[wide; 5], 696., 400.), (STRIP_H, true));
}

#[test]
fn either_order_keeps_what_has_no_count_last() {
    let listing = counted();
    let most = view(&listing, Tab::Renderers, "", sorted(Sort::Downloads), None);
    let least = Shows {
        descending: false,
        ..sorted(Sort::Downloads)
    };
    let least = view(&listing, Tab::Renderers, "", least, None);

    let (most, least) = (ids(&listing, &most), ids(&listing, &least));
    let counted = listing
        .entries
        .iter()
        .filter(|entry| entry.downloads.is_some())
        .count();
    assert!(counted > 1 && counted < most.len());

    // The counted ones turn round, and the rest stay where they were, after them.
    let turned: Vec<String> = most[..counted].iter().rev().cloned().collect();
    assert_eq!(least[..counted], turned[..]);
    assert_eq!(least[counted..], most[counted..]);

    // Under Name what doesn't build here stays last, and the rest turn round.
    let z_first = Shows {
        descending: true,
        ..sorted(Sort::Name)
    };
    let a_first = ids(
        &listing,
        &view(&listing, Tab::All, "", sorted(Sort::Name), None),
    );
    let z_first = ids(&listing, &view(&listing, Tab::All, "", z_first, None));
    assert_eq!(a_first, ["busy", "ember", "loved", "quiet", "elsewhere"]);
    assert_eq!(z_first, ["quiet", "loved", "ember", "busy", "elsewhere"]);
}

#[test]
fn an_unstable_note_shows_only_where_it_applies() {
    let mut glass = summary("glass", "renderer", serde_json::json!({}));
    glass.platforms = Some(vec!["linux-x86_64".into(), "windows-x86_64".into()]);
    glass.unstable = [("windows-x86_64", "It flickers."), ("macos-aarch64", "No.")]
        .map(|(key, note)| (key.to_string(), note.to_string()))
        .into();
    let glass = entry(&glass);

    let words = unstable_words(&glass, "windows-x86_64").expect("a note for Windows");
    assert!(
        words.contains("Windows") && words.contains("It flickers."),
        "{words}"
    );
    assert!(unstable_words(&glass, "linux-x86_64").is_none());
    assert!(
        unstable_words(&glass, "macos-aarch64").is_none(),
        "the missing build is what's said there"
    );
}
