use super::*;
use std::collections::{HashMap, HashSet};

fn named_bundle(name: &str) -> WorkspaceBundle {
    WorkspaceBundle {
        name: name.into(),
        ..Default::default()
    }
}

/// Nothing is saved in this folder, so a card never reads the real one.
fn apply_card(bundle: &WorkspaceBundle) -> ApplyCard {
    ApplyCard::of_in(&std::env::temp_dir().join("rox-ws-nothing-saved"), bundle)
}

/// A data folder and its `workspaces` folder, for the 1.x conversion.
fn scratch_data(tmp: &tempfile::TempDir, tag: &str) -> (PathBuf, PathBuf) {
    let data = scratch(tmp, tag);
    let dir = data.join("workspaces");
    std::fs::create_dir_all(&dir).unwrap();
    (data, dir)
}

fn scratch(tmp: &tempfile::TempDir, tag: &str) -> PathBuf {
    let dir = tmp
        .path()
        .join(format!("rox-ws-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn every_shipped_asset_parses() {
    let files = rox_design::assets::shipped_workspaces();
    assert!(!files.is_empty());
    let parsed = shipped();
    assert_eq!(
        parsed.len(),
        files.len(),
        "a shipped workspace file failed to parse: {:?} vs {:?}",
        files.iter().map(|(stem, _)| stem).collect::<Vec<_>>(),
        parsed.iter().map(|e| &e.name).collect::<Vec<_>>()
    );
}

#[test]
fn every_shipped_track_info_config_reads() {
    fn walk(node: &serde_json::Value, stem: &str) {
        if node.get("panel_name").and_then(|name| name.as_str()) == Some("track info") {
            let info = &node["info"]["panel"];
            let read: Result<rox_panels::transport::TrackInfoConfig, _> =
                serde_json::from_value(info.clone());
            assert!(read.is_ok(), "{stem}: {info}");
        }
        for child in node
            .get("children")
            .and_then(|kids| kids.as_array())
            .into_iter()
            .flatten()
        {
            walk(child, stem);
        }
    }
    for (stem, bytes) in rox_design::assets::shipped_workspaces() {
        let bundle: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        for layout in bundle["layouts"].as_array().into_iter().flatten() {
            walk(&layout["dump"]["center"], &stem);
        }
    }
}

#[test]
fn every_shipped_seek_and_library_config_reads() {
    fn walk(node: &serde_json::Value, stem: &str) {
        let info = &node["info"]["panel"];
        match node.get("panel_name").and_then(|name| name.as_str()) {
            Some("seek") => {
                let read: Result<rox_panels::transport::SeekConfig, _> =
                    serde_json::from_value(info.clone());
                assert!(read.is_ok(), "{stem}: {info}");
            }

            Some("library") => {
                let read: Result<rox_panels::library::LibraryConfig, _> =
                    serde_json::from_value(info.clone());
                assert!(read.is_ok(), "{stem}: {info}");
            }

            _ => {}
        }

        for child in node
            .get("children")
            .and_then(|kids| kids.as_array())
            .into_iter()
            .flatten()
        {
            walk(child, stem);
        }
    }

    for (stem, bytes) in rox_design::assets::shipped_workspaces() {
        let bundle: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        for layout in bundle["layouts"].as_array().into_iter().flatten() {
            walk(&layout["dump"]["center"], &stem);
        }
    }
}

#[test]
fn every_shipped_window_controls_is_current() {
    fn walk(node: &serde_json::Value, stem: &str) {
        match node {
            serde_json::Value::Object(map) => {
                let name = map.get("panel_name").and_then(|name| name.as_str());
                assert_ne!(name, Some("mini toggle"), "{stem}: a retired mini toggle");
                if name == Some("window controls") {
                    let info = &node["info"]["panel"];
                    assert!(info.get("items").is_some(), "{stem}: legacy shape {info}");
                    let read: Result<crate::panels::window_controls::WindowControlsConfig, _> =
                        serde_json::from_value(info.clone());
                    assert!(read.is_ok(), "{stem}: {info}");
                }
                map.values().for_each(|value| walk(value, stem));
            }
            serde_json::Value::Array(values) => {
                values.iter().for_each(|value| walk(value, stem));
            }
            _ => {}
        }
    }
    for (stem, bytes) in rox_design::assets::shipped_workspaces() {
        let bundle: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        walk(&bundle, &stem);
    }
}

#[test]
fn every_shipped_shader_splits_and_finds_its_images() {
    for (stem, bytes) in assets::shipped_workspaces() {
        let bundle: WorkspaceBundle =
            serde_json::from_slice(&bytes).unwrap_or_else(|err| panic!("{stem}: {err}"));
        assert_eq!(
            bundle.version, WORKSPACE_VERSION,
            "{stem}: a shipped bundle is the current version"
        );
        for pool in &bundle.shaders {
            let where_ = format!("{stem}: shader '{}'", pool.name);
            let spec =
                shader::parse_chain(&pool.source).unwrap_or_else(|err| panic!("{where_}: {err}"));
            assert!(
                !spec.passes.is_empty(),
                "{where_}: a program needs at least one pass"
            );
            for asset in &spec.assets {
                if asset.is_cover() {
                    continue;
                }
                let carried = pool
                    .assets
                    .iter()
                    .find(|held| held.file == asset.file)
                    .unwrap_or_else(|| {
                        panic!("{where_}: declares {} and doesn't carry it", asset.file)
                    });
                assert!(
                    carried.data.is_empty(),
                    "{where_}: {} is inline",
                    asset.file
                );
                let entry = bundle
                    .assets
                    .iter()
                    .find(|entry| entry.id == carried.asset)
                    .unwrap_or_else(|| {
                        panic!("{where_}: {} names no asset {}", asset.file, carried.asset)
                    });
                let bytes = shipped_asset(&stem, entry)
                    .unwrap_or_else(|err| panic!("{where_}: {}: {err}", asset.file));
                let image = image::load_from_memory(&bytes)
                    .unwrap_or_else(|err| panic!("{where_}: {} won't decode: {err}", asset.file));
                assert!(
                    image.width() > 0 && image.height() > 0,
                    "{where_}: {} decoded to nothing",
                    asset.file
                );
            }
        }

        let Some(post) = &bundle.post_shader else {
            continue;
        };
        let source = match post.name.as_deref() {
            Some(name) => bundle
                .shaders
                .iter()
                .find(|entry| entry.name == name)
                .map(|entry| entry.source.clone())
                .unwrap_or_else(|| panic!("{stem}: overlay shader '{name}' isn't in the pool")),
            None => post.source.clone(),
        };
        if source.trim().is_empty() {
            continue;
        }
        assert!(
            shader::overlay(&source),
            "{stem}: the overlay shader covers the window; it needs `// @overlay` \
                 (and to actually leave the app readable)"
        );
    }
}

#[test]
fn slugs_match_the_keys_the_locales_carry() {
    assert_eq!(shipped_slug("(Default)"), "default");
    assert_eq!(shipped_slug("Llama (WinAmp)"), "llama-winamp");
    assert_eq!(shipped_slug("CaTRoX"), "catrox");
    assert_eq!(shipped_slug("Foobar"), "foobar");
}

#[test]
fn only_the_word_is_translated() {
    assert_eq!(display_title("Foobar"), "Foobar");
    assert_eq!(display_title("Phosphor"), "Phosphor");
    assert_eq!(display_title("Someone Else's Look"), "Someone Else's Look");
    assert_eq!(
        display_title("(Default)"),
        rox_i18n::t!("workspace-shipped-default")
    );
}

#[test]
fn every_shipped_bundle_has_a_translated_blurb() {
    for entry in shipped() {
        let key = format!("workspace-shipped-{}-blurb", shipped_slug(&entry.name));
        assert!(
            rox_i18n::try_translate(&key).is_some(),
            "{} ships without {key}",
            entry.name
        );
    }
}

#[test]
fn every_shipped_asset_matches_its_table() {
    for (stem, bytes) in assets::shipped_workspaces() {
        let bundle: WorkspaceBundle = serde_json::from_slice(&bytes).unwrap();
        for entry in &bundle.assets {
            shipped_asset(&stem, entry).unwrap_or_else(|err| panic!("{stem}: {err}"));
        }
    }
}

#[test]
fn every_shipped_bundle_has_both_previews() {
    for (stem, _) in assets::shipped_workspaces() {
        for (mode, side) in [
            (palette::Mode::Dark, "dark"),
            (palette::Mode::Light, "light"),
        ] {
            assert!(
                assets::workspace_preview(&stem, mode).is_some(),
                "{stem} has no {side} preview"
            );
        }
    }
}

fn panel_names(node: &serde_json::Value, out: &mut Vec<String>) {
    if let Some(name) = node.get("panel_name").and_then(|name| name.as_str()) {
        out.push(name.to_string());
    }

    for child in node
        .get("children")
        .and_then(|kids| kids.as_array())
        .into_iter()
        .flatten()
    {
        panel_names(child, out);
    }
}

#[test]
fn every_shipped_layout_restores_from_panels_this_build_has() {
    for (stem, bytes) in assets::shipped_workspaces() {
        let bundle: WorkspaceBundle = serde_json::from_slice(&bytes).unwrap();

        for layout in &bundle.layouts {
            let dump: rox_dock::DockAreaState = serde_json::from_value(layout.dump.clone())
                .unwrap_or_else(|err| panic!("{stem}/{}: {err}", layout.name));
            assert_eq!(
                dump.version,
                Some(crate::workspace::LAYOUT_VERSION),
                "{stem}/{}",
                layout.name
            );
            assert!(
                matches!(dump.center.info, rox_dock::PanelInfo::Stack { .. }),
                "{stem}/{}: the root isn't a stack",
                layout.name
            );

            let mut names = Vec::new();
            panel_names(&layout.dump["center"], &mut names);
            for name in names {
                let known = matches!(name.as_str(), "StackPanel" | "TabPanel")
                    || crate::panel_catalog::def_for(&name).is_some();
                assert!(known, "{stem}/{}: no {name} panel", layout.name);
            }
        }
    }
}

#[test]
fn the_shipped_default_carries_cinema_beside_its_roles() {
    let (bundle, _) = shipped_bundle("(Default)").expect("Default ships");

    let names: Vec<&str> = bundle.layouts.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Default", "Default Mini", "Cinema"]);
    assert_eq!(bundle.primary_layout.as_deref(), Some("Default"));
    assert_eq!(bundle.mini_layout.as_deref(), Some("Default Mini"));

    // A layout with no size swaps the dock and leaves the window where it is.
    let cinema = &bundle.layouts[2];
    assert!(cinema.size.is_none());
}

#[test]
fn a_click_on_every_shipped_title_jumps_to_a_list_its_layout_holds() {
    use rox_panels::transport::TrackInfoConfig;

    /// Every panel of the layout, the ones in a canvas included, and every name in it.
    fn collect(
        node: &serde_json::Value,
        titles: &mut Vec<serde_json::Value>,
        names: &mut Vec<String>,
    ) {
        if node["panel_name"] == "track info" {
            titles.push(node["info"]["panel"].clone());
        }

        for key in ["panel_name", "title", "name"] {
            names.extend(node[key].as_str().map(str::to_string));
        }

        match node {
            serde_json::Value::Object(fields) => {
                fields.values().for_each(|v| collect(v, titles, names));
            }

            serde_json::Value::Array(items) => {
                items.iter().for_each(|v| collect(v, titles, names));
            }

            _ => {}
        }
    }

    for (stem, bytes) in assets::shipped_workspaces() {
        let bundle: WorkspaceBundle = serde_json::from_slice(&bytes).unwrap();
        let layouts = bundle.layouts.iter().filter(|layout| {
            Some(&layout.name) == bundle.primary_layout.as_ref() || layout.name == "Cinema"
        });

        for layout in layouts {
            let (mut titles, mut names) = (Vec::new(), Vec::new());
            collect(&layout.dump["center"], &mut titles, &mut names);
            assert!(!titles.is_empty(), "{stem} has no track info");

            for title in titles {
                let press = &title["piece_actions"]["title"];
                assert_eq!(press["click"], "single", "{stem}");

                let view = press["action"]
                    .as_str()
                    .and_then(|action| action.strip_prefix("jump_to_playing:"))
                    .unwrap_or_else(|| panic!("{stem}'s title jumps nowhere"));
                assert!(
                    names.iter().any(|name| name == view),
                    "{stem} holds no {view}"
                );

                let read: TrackInfoConfig = serde_json::from_value(title.clone()).unwrap();
                assert_eq!(
                    serde_json::to_value(&read.piece_actions).unwrap(),
                    title["piece_actions"]
                );
            }
        }
    }
}

#[test]
fn every_shipped_role_keeps_its_size() {
    for (stem, bytes) in assets::shipped_workspaces() {
        let bundle: WorkspaceBundle = serde_json::from_slice(&bytes).unwrap();

        for role in [&bundle.primary_layout, &bundle.mini_layout] {
            let Some(name) = role else {
                continue;
            };
            let layout = bundle.layouts.iter().find(|l| &l.name == name);
            assert!(
                layout.is_some_and(|l| l.size.is_some()),
                "{stem}'s {name} lost its window size"
            );
        }
    }
}

#[test]
fn a_visit_to_cinema_leaves_it_without_a_size() {
    use rox_core::settings::layouts::{arrival_size, left_size};
    use rox_core::settings::{LayoutEdit, LayoutSize, Settings};

    let (bundle, _) = shipped_bundle("(Default)").expect("Default ships");
    let mut settings = Settings::default();
    bundle.apply_to(&mut settings);
    let look = &mut settings.look;

    let left_default = LayoutSize {
        width: 1700.0,
        height: 1000.0,
        ..Default::default()
    };
    let in_cinema = LayoutSize {
        width: 2400.0,
        height: 1300.0,
        ..Default::default()
    };

    // Default to Cinema: Default keeps where it was left, and Cinema leaves the window alone.
    let size = left_size(look, "Default", left_default, false);
    let dump = serde_json::Value::Null;
    look.layout_edits
        .insert("Default".into(), LayoutEdit { dump, size });
    assert!(arrival_size(look, "Cinema", false).is_none());

    // Cinema back to Default, after the window was resized in Cinema.
    let size = left_size(look, "Cinema", in_cinema, false);
    let dump = serde_json::Value::Null;
    look.layout_edits
        .insert("Cinema".into(), LayoutEdit { dump, size });
    let back = arrival_size(look, "Default", false).map(|z| (z.width, z.height));
    assert_eq!(back, Some((left_default.width, left_default.height)));

    let cinema = look.bundle.layouts.iter().find(|l| l.name == "Cinema");
    assert!(cinema.is_some_and(|l| l.size.is_none()));
    assert!(look.layout_edits["Cinema"].size.is_none());
}

#[test]
fn the_shipped_strips_open_search_and_switch_to_cinema() {
    use crate::panels::controls::ControlsConfig;

    let (bundle, _) = shipped_bundle("(Default)").expect("Default ships");

    fn controls(node: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
        if node.get("panel_name").and_then(|name| name.as_str()) == Some("custom controls") {
            out.push(node["info"]["panel"].clone());
        }

        for child in node
            .get("children")
            .and_then(|kids| kids.as_array())
            .into_iter()
            .flatten()
        {
            controls(child, out);
        }
    }

    for name in ["Default", "Cinema"] {
        let layout = bundle.layouts.iter().find(|l| l.name == name).unwrap();
        let mut found = Vec::new();
        controls(&layout.dump["center"], &mut found);
        let strips: Vec<ControlsConfig> = found
            .into_iter()
            .map(|config| serde_json::from_value(config).unwrap())
            .collect();
        let [search, cinema] = strips.as_slice() else {
            panic!("{name} carries a strip for Search and one for Cinema");
        };

        let [search] = search.buttons.as_slice() else {
            panic!("{name}'s search strip holds one button");
        };
        assert_eq!(search.action, "open_quick_play");
        assert!(crate::keymap::dispatches(&search.action));

        let [button] = cinema.buttons.as_slice() else {
            panic!("{name}'s Cinema strip holds one button");
        };
        assert_eq!(button.action, "switch_layout:Cinema");
        assert_eq!(button.state, rox_panel_api::buttons::LAYOUT_STATE);
        assert!(crate::keymap::dispatches(&button.action));

        let spec = crate::panels::controls::state_spec(&button.state).expect("a known state");
        for case in spec.cases {
            assert!(
                button.cases.iter().any(|held| held.when == case.id),
                "{name}'s button has no look for {}",
                case.id
            );
        }
    }
}

/// Every panel named `name` under a node, as its saved config, without the mutable walk.
fn configs_named(node: &serde_json::Value, name: &str, out: &mut Vec<serde_json::Value>) {
    if node.get("panel_name").and_then(|n| n.as_str()) == Some(name) {
        out.push(node["info"]["panel"].clone());
    }

    for child in node
        .get("children")
        .and_then(|kids| kids.as_array())
        .into_iter()
        .flatten()
    {
        configs_named(child, name, out);
    }
}

#[test]
fn evergreen_ships_its_two_layouts_and_the_surface_tint() {
    use rox_design::palette::ArtTint;

    let (bundle, _) = shipped_bundle("Evergreen").expect("Evergreen ships");

    let names: Vec<&str> = bundle.layouts.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Evergreen", "Evergreen Mini"]);
    assert_eq!(bundle.primary_layout.as_deref(), Some("Evergreen"));
    assert_eq!(bundle.mini_layout.as_deref(), Some("Evergreen Mini"));

    assert!(bundle.appearance.art_theming);
    assert_eq!(bundle.appearance.art_tint, ArtTint::Surfaces);
    assert_eq!(bundle.meta.author, "zealsprince");
    assert_eq!(
        bundle.appearance.app_font.as_deref(),
        Some(rox_design::fonts::INTER),
        "Evergreen names the face rox ships"
    );

    // Both palettes name every role, so neither side falls back to the stock ladder.
    for side in [&bundle.palette_dark, &bundle.palette_light] {
        for role in palette::ROLES {
            assert!(side.contains_key(role.name), "no {}", role.name);
        }
    }
}

#[test]
fn evergreens_search_entry_opens_quick_play() {
    use crate::panels::navigation::{NavEdge, NavigationConfig, StripEntry};

    let (bundle, _) = shipped_bundle("Evergreen").expect("Evergreen ships");
    let mut navs = Vec::new();
    configs_named(&bundle.layouts[0].dump["center"], "navigation", &mut navs);
    let rail: NavigationConfig = navs
        .into_iter()
        .map(|saved| serde_json::from_value::<NavigationConfig>(saved).unwrap())
        .find(|nav| nav.edge == NavEdge::Left)
        .expect("Evergreen has a rail");

    let commands: Vec<&str> = rail
        .strip
        .iter()
        .filter_map(|entry| match entry {
            StripEntry::Command { command, .. } => Some(command.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(commands, ["open_quick_play"]);
    assert!(crate::keymap::global_commands().any(|c| c.id == "open_quick_play"));
    assert!(
        rail.views.iter().all(|view| view.name != "Search"),
        "the rail entry replaces the Search view"
    );
}

#[test]
fn evergreens_bar_buttons_show_the_side_columns_views() {
    use crate::panels::controls::ControlsConfig;
    use crate::panels::navigation::{NavEdge, NavigationConfig};

    let (bundle, _) = shipped_bundle("Evergreen").expect("Evergreen ships");
    let layout = &bundle.layouts[0];

    let mut navs = Vec::new();
    configs_named(&layout.dump["center"], "navigation", &mut navs);
    let navs: Vec<NavigationConfig> = navs
        .into_iter()
        .map(|saved| serde_json::from_value(saved).unwrap())
        .collect();
    let [rail, side] = navs.as_slice() else {
        panic!("Evergreen holds the rail and the side column");
    };
    assert_eq!(rail.edge, NavEdge::Left);
    assert_eq!(side.edge, NavEdge::None);

    // Both titles, the bar's and the side column's, jump to a view only the rail holds.
    let mut titles = Vec::new();
    configs_named(&layout.dump["center"], "track info", &mut titles);
    let jumps: Vec<&str> = titles
        .iter()
        .filter_map(|title| title.pointer("/piece_actions/title/action")?.as_str())
        .collect();
    assert_eq!(jumps, ["jump_to_playing:Songs"; 2]);
    assert!(crate::keymap::dispatches(jumps[0]));
    assert!(rail.views.iter().any(|v| v.name == "Songs"));
    assert!(side.views.iter().all(|v| v.name != "Songs"));

    let side_views: Vec<&str> = side.views.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(side_views, ["Now Playing", "Lyrics", "Queue"]);

    let mut found = Vec::new();
    configs_named(&layout.dump["center"], "custom controls", &mut found);
    let [_speed, controls] = found.as_slice() else {
        panic!("Evergreen's bar holds the Speed popover's strip and the view buttons");
    };
    let config: ControlsConfig = serde_json::from_value(controls.clone()).unwrap();
    let actions: Vec<&str> = config.buttons.iter().map(|b| b.action.as_str()).collect();
    assert_eq!(
        actions,
        [
            "show_view:Now Playing",
            "show_view:Lyrics",
            "show_view:Queue"
        ]
    );

    let spec = crate::panels::controls::state_spec(rox_panel_api::buttons::VIEW_STATE)
        .expect("a known state");
    for button in &config.buttons {
        assert_eq!(button.state, rox_panel_api::buttons::VIEW_STATE);
        assert!(crate::keymap::dispatches(&button.action));

        for case in spec.cases {
            assert!(
                button.cases.iter().any(|held| held.when == case.id),
                "{} has no look for {}",
                button.action,
                case.id
            );
        }
    }

    // Every view the rail's strip names is one of its own.
    let rail_views: Vec<&str> = rail.views.iter().map(|v| v.name.as_str()).collect();
    for entry in &rail.strip {
        if let crate::panels::navigation::StripEntry::View { view } = entry {
            assert!(
                rail_views.contains(&view.as_str()),
                "the strip names {view}"
            );
        }
    }
}

#[test]
fn evergreens_speed_button_opens_its_controls() {
    use crate::panels::controls::{ControlsConfig, Slider, WellItem, state_spec};
    use crate::panels::popover::PopoverConfig;

    let (bundle, _) = shipped_bundle("Evergreen").expect("Evergreen ships");
    let popovers = |layout: &rox_core::settings::NamedLayout| {
        let mut found = Vec::new();
        configs_named(&layout.dump["center"], "popover", &mut found);
        found
    };
    assert!(
        popovers(&bundle.layouts[1]).is_empty(),
        "the mini has no room for it"
    );

    let found = popovers(&bundle.layouts[0]);
    let [popover] = found.as_slice() else {
        panic!("Evergreen's bar holds one popover");
    };
    let popover: PopoverConfig = serde_json::from_value(popover.clone()).unwrap();
    assert_eq!(popover.chrome.title.as_deref(), Some("Speed"));
    assert!(rox_design::assets::icons::CATALOG.contains(&popover.icon.as_str()));

    let mut strips = Vec::new();
    configs_named(
        &bundle.layouts[0].dump["center"],
        "custom controls",
        &mut strips,
    );
    let strip: ControlsConfig = serde_json::from_value(strips[0].clone()).unwrap();
    assert_eq!(
        strip.items,
        [
            WellItem::Button(1),
            WellItem::Button(2),
            WellItem::Button(3),
            WellItem::Slider(Slider::Speed),
            WellItem::Button(4),
        ]
    );

    let actions: Vec<&str> = strip.buttons.iter().map(|b| b.action.as_str()).collect();
    assert_eq!(
        actions,
        ["daycore", "normal_speed", "nightcore", "toggle_keep_pitch"]
    );
    for button in &strip.buttons {
        assert!(crate::keymap::dispatches(&button.action));

        let spec = state_spec(&button.state).expect("a known state");
        assert_eq!(spec.action, button.action, "it lights for its own command");
        for case in spec.cases {
            assert!(button.cases.iter().any(|held| held.when == case.id));
        }
    }
}

/// Every Milkdrop panel's config under a node, however deep a drawer or canvas holds it.
fn milkdrop_configs(node: &serde_json::Value, out: &mut Vec<rox_panels::milkdrop::MilkdropConfig>) {
    match node {
        serde_json::Value::Object(map) => {
            if map.get("panel_name").and_then(|name| name.as_str()) == Some("milkdrop") {
                let info = map["info"]["panel"].clone();
                out.push(serde_json::from_value(info).expect("a Milkdrop config reads"));
            }
            map.values().for_each(|value| milkdrop_configs(value, out));
        }

        serde_json::Value::Array(items) => {
            items.iter().for_each(|item| milkdrop_configs(item, out))
        }

        _ => {}
    }
}

#[test]
fn a_workspace_saved_with_the_old_milkdrop_color_loads_to_the_same_look() {
    use rox_core::settings::{LookState, MilkdropColors, MilkdropGround, MilkdropTone};

    let theme = MilkdropTone {
        colors: MilkdropColors::Preset,
        ground: MilkdropGround::Theme,
    };

    // Default as 21b03593 shipped it, with the one `color` field the split replaced.
    let text = include_str!("../../tests/fixtures/Default-21b03593.json");
    assert!(
        text.contains(r#""color": "theme""#),
        "the fixture carries the old field"
    );
    let old: WorkspaceBundle = serde_json::from_str(text).unwrap();
    let mut panels = Vec::new();
    for layout in &old.layouts {
        milkdrop_configs(&layout.dump, &mut panels);
    }
    assert!(!panels.is_empty(), "Cinema's Milkdrop panel");
    assert!(panels.iter().all(|config| config.tone == theme));

    let (shipped, _) = shipped_bundle("(Default)").expect("Default ships");
    let mut panels = Vec::new();
    for layout in &shipped.layouts {
        milkdrop_configs(&layout.dump, &mut panels);
    }
    assert!(!panels.is_empty());

    // Default went to the cover's colours after the split, over the same ground.
    let cover = MilkdropTone {
        colors: MilkdropColors::Cover,
        ground: MilkdropGround::Theme,
    };
    assert!(
        panels.iter().all(|config| config.tone == cover),
        "the shipped Default paints in the cover's colours"
    );

    let look: LookState = serde_json::from_str(include_str!(
        "../../tests/fixtures/look-1.36.5-default.json"
    ))
    .unwrap();
    assert_eq!(
        look.bundle.appearance.milkdrop.tone, theme,
        "the backdrop's look"
    );
}

#[test]
fn the_shipped_cinema_plays_milkdrop_on_a_canvas_under_one_line_of_lyrics() {
    use rox_canvas::{Anchor, Content, Length};

    let (bundle, _) = shipped_bundle("(Default)").expect("Default ships");
    let cinema = bundle
        .layouts
        .iter()
        .find(|l| l.name == "Cinema")
        .expect("Cinema ships");

    let mut names = Vec::new();
    panel_names(&cinema.dump["center"], &mut names);
    let renderer = crate::panels::renderer::PANEL_NAME;
    assert!(!names.iter().any(|n| n == "milkdrop"), "{names:?}");
    assert!(!names.iter().any(|n| n == renderer));
    assert!(required(&bundle).is_empty(), "{:?}", required(&bundle));

    fn found<'a>(node: &'a serde_json::Value, name: &str) -> Option<&'a serde_json::Value> {
        if node.get("panel_name").and_then(|name| name.as_str()) == Some(name) {
            return Some(node);
        }

        node.get("children")?
            .as_array()?
            .iter()
            .find_map(|child| found(child, name))
    }
    let canvas = found(&cinema.dump["center"], crate::panels::canvas::PANEL_NAME)
        .expect("a canvas in Cinema");
    let config: crate::panels::canvas::CanvasConfig =
        serde_json::from_value(canvas["info"]["panel"].clone()).expect("the canvas reads");

    let ids: Vec<&str> = config.canvas.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(
        ids,
        ["milkdrop", "lyrics", "cover"],
        "the lyrics and the cover paint over the visual"
    );

    // Each item is a grid holding one panel: dig it out and read its config.
    let panel = |id: &str, name: &str| {
        let item = config.canvas.items.iter().find(|i| i.id == id).unwrap();
        let Content::Grid { dock } = &item.content else {
            panic!("{id} isn't a grid");
        };
        let node = found(&dock["center"], name).unwrap_or_else(|| panic!("no {name} in {id}"));
        (item, node["info"]["panel"].clone())
    };

    let (milkdrop, info) = panel("milkdrop", "milkdrop");
    assert_eq!(milkdrop.place.anchor, Anchor::Center);
    assert_eq!(milkdrop.place.size, [Length::Stage(1.), Length::Stage(1.)]);
    let read: Result<rox_panels::milkdrop::MilkdropConfig, _> = serde_json::from_value(info);
    assert!(read.is_ok());

    let (lyrics, info) = panel("lyrics", "lyrics");
    assert_eq!(lyrics.place.anchor, Anchor::Bottom);
    let read: rox_panels::lyrics::LyricsConfig = serde_json::from_value(info).unwrap();
    assert!(read.one_line);
    assert_eq!(read.chrome.theme.surface_opacity, Some(0.));
    assert_eq!(read.chrome.theme.text_shadow, Some(true));

    let (cover, info) = panel("cover", "cover art");
    assert_eq!(cover.place.anchor, Anchor::Center);
    assert!(cover.place.linked);
    assert_eq!(
        cover.place.aspect(),
        Some(1.),
        "the box hugs a square cover"
    );

    // Half the stage's height, unless the stage is narrower than that.
    for (stage, side) in [
        ([1270., 1090.], 545.),
        ([2560., 1088.], 544.),
        ([400., 1000.], 400.),
    ] {
        assert_eq!(cover.place.size_in(stage), [side, side], "{stage:?}");
    }

    assert_eq!(info["source"], "playing");
    assert_eq!(info["align"], "center");
    assert_eq!(info["theme"]["surface_opacity"], 0.0);
}

fn staged() -> (WorkspaceBundle, serde_json::Value) {
    let bundle: WorkspaceBundle =
        serde_json::from_str(include_str!("../../tests/fixtures/staged-canvas.json")).unwrap();
    let canvas = staged_canvas(&bundle);
    (bundle, canvas)
}

fn staged_canvas(bundle: &WorkspaceBundle) -> serde_json::Value {
    assert_eq!(bundle.layouts.len(), 1);
    let center = &bundle.layouts[0].dump["center"];
    let groups = center["children"].as_array().expect("a stack");
    assert_eq!(groups.len(), 1, "one tab group fills the window");
    let panels = groups[0]["children"].as_array().expect("a tab group");
    assert_eq!(panels.len(), 1, "the tab group holds one panel");
    assert_eq!(panels[0]["panel_name"], crate::panels::canvas::PANEL_NAME);
    panels[0]["info"]["panel"].clone()
}

#[test]
fn a_canvas_reads_every_item_as_a_kind_this_build_draws() {
    let (_, canvas) = staged();
    let state: rox_canvas::CanvasState = serde_json::from_value(canvas.clone()).unwrap();

    fn count(items: &serde_json::Value) -> usize {
        items.as_array().map_or(0, |items| {
            items
                .iter()
                .map(|item| 1 + count(&item["content"]["items"]))
                .sum()
        })
    }
    let mut parsed = 0;
    state.walk(&mut |item, _| {
        parsed += 1;
        assert!(
            !matches!(item.content, rox_canvas::Content::Unknown(_)),
            "{} didn't parse",
            item.id
        );
    });
    assert_eq!(parsed, count(&canvas["items"]));
}

#[test]
fn a_canvas_pools_a_beat_and_every_route_reads_the_pool() {
    let (bundle, canvas) = staged();
    let pooled: HashSet<u64> = bundle.signals.iter().map(|s| s.id).collect();

    assert!(
        bundle
            .signals
            .iter()
            .any(|s| matches!(s.source, rox_viz::signal::Source::Beat { .. }))
    );

    let routes: Vec<rox_viz::signal::Route> =
        serde_json::from_value(canvas["routes"].clone()).unwrap();
    assert!(!routes.is_empty());
    for route in &routes {
        assert!(
            route.time.is_some() || pooled.contains(&route.signal),
            "{} reads nothing",
            route.target
        );
    }
}

#[test]
fn a_canvas_routes_reach_its_items_and_every_button_lights_up() {
    let (_, canvas) = staged();
    let state: rox_canvas::CanvasState = serde_json::from_value(canvas.clone()).unwrap();
    let routes: Vec<rox_viz::signal::Route> =
        serde_json::from_value(canvas["routes"].clone()).unwrap();

    for route in &routes {
        let (id, _) = route.target.rsplit_once('.').expect("item.property");
        assert!(state.find(id).is_some(), "{} names no item", route.target);
    }
    assert!(routes.iter().any(|route| route.time.is_some()));

    let mut buttons = 0;
    state.walk(&mut |item, _| {
        if item.action.is_empty() {
            return;
        }
        buttons += 1;
        assert!(
            crate::canvas::looks::worn(item),
            "{} shows no look under the pointer",
            item.id
        );
        swaps_in_every_case(item);
    });
    assert!(buttons > 0);
}

fn swaps_in_every_case(item: &rox_canvas::CanvasItem) {
    let swaps =
        |look: &Option<rox_canvas::Look>| look.as_ref().is_some_and(|look| !look.asset.is_empty());

    if swaps(&item.hover) || swaps(&item.pressed) {
        assert!(
            swaps(&item.hover) && swaps(&item.pressed),
            "{} swaps its picture for only one look",
            item.id
        );
        assert_eq!(item.hit, rox_canvas::Hit::Picture, "{}", item.id);
        for case in item.cases.iter().filter(|case| !case.asset.is_empty()) {
            assert!(
                swaps(&case.hover) && swaps(&case.pressed),
                "{} lights the wrong picture in {}",
                item.id,
                case.when
            );
        }
    }

    if let rox_canvas::Content::Group { items } = &item.content {
        for child in items.iter().filter(|child| child.action.is_empty()) {
            swaps_in_every_case(child);
        }
    }
}

#[test]
fn a_canvas_weighs_under_every_warning_and_needs_nothing_installed() {
    let (bundle, _) = staged();
    let weight = crate::canvas::cost::heaviest(&bundle);

    assert!(
        crate::canvas::cost::warnings(&weight).is_empty(),
        "{}",
        crate::canvas::cost::tally(&weight)
    );
    assert!(bundle.requires.is_empty());
    assert!(required(&bundle).is_empty(), "{:?}", required(&bundle));
    assert_eq!(weight.cost.targets, 1);
}

#[test]
fn a_look_whose_backdrop_names_a_renderer_lists_it_on_the_apply_card() {
    rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

    let bundle: WorkspaceBundle = serde_json::from_value(serde_json::json!({
        "version": WORKSPACE_VERSION,
        "name": "Ember Night",
        "backdrop_renderer": { "enabled": true, "owner": "plugin:ember" },
        "appearance": {},
    }))
    .unwrap();

    assert_eq!(required(&bundle), ["renderer/ember"]);

    let mut off = bundle.clone();
    if let Some(config) = off.backdrop_renderer.as_mut() {
        config.enabled = false;
    }
    assert!(required(&off).is_empty());

    off.requires = vec!["ember".into(), "plugin/tones".into()];
    assert_eq!(
        required(&off),
        ["plugin/tones"],
        "a plain id names no kind, so it names nothing"
    );
}

#[test]
fn every_shipped_workspace_reads_and_writes_back_without_a_backdrop_renderer() {
    for (stem, bytes) in assets::shipped_workspaces() {
        let bundle: WorkspaceBundle =
            serde_json::from_slice(&bytes).unwrap_or_else(|err| panic!("{stem}: {err}"));
        assert!(bundle.backdrop_renderer.is_none(), "{stem}");

        let once = serde_json::to_string_pretty(&bundle).unwrap();
        assert!(!once.contains("backdrop_renderer"), "{stem}");
        let again: WorkspaceBundle = serde_json::from_str(&once).unwrap();
        assert_eq!(
            serde_json::to_string_pretty(&again).unwrap(),
            once,
            "{stem}"
        );
    }
}

#[test]
fn a_canvas_fades_with_the_theme_as_one() {
    let (bundle, canvas) = staged();
    let ease = bundle
        .appearance
        .theme_ease
        .expect("the look sets a theme ease");
    assert!((350..=5000).contains(&ease), "a theme ease of {ease} ms");

    let state: rox_canvas::CanvasState = serde_json::from_value(canvas).unwrap();
    let mut themed = 0;
    state.walk(&mut |item, _| {
        if item.state != "app.theme" {
            return;
        }

        themed += 1;
        assert_eq!(item.ease, None, "{} fades on its own", item.id);
    });
    assert!(themed > 0);
}

#[test]
fn a_canvas_pane_reaches_past_its_box_by_its_shadow() {
    let (_, canvas) = staged();
    let state: rox_canvas::CanvasState = serde_json::from_value(canvas).unwrap();

    let mut panes = 0;
    state.walk(&mut |item, _| {
        let rox_canvas::Content::Image { slice: Some(_), .. } = &item.content else {
            return;
        };

        panes += 1;
        let place = &item.place;
        assert_eq!(place.anchor, rox_canvas::Anchor::Center, "{}", item.id);
        assert_eq!(
            place.position.xy,
            [rox_canvas::Length::Units(0.); 2],
            "{}",
            item.id
        );
        assert_eq!(place.size[0], place.size[1], "{}", item.id);
        assert!(
            matches!(
                place.size[0],
                rox_canvas::Length::Mixed { stage, units } if stage == 1. && units > 0.
            ),
            "{} is sized {:?}",
            item.id,
            place.size[0]
        );
    });
    assert!(panes >= 4, "{panes} panes");
}

const WINDOWS: &[([f32; 2], &[&str])] = &[
    ([1100., 700.], &["wide"]),
    ([1440., 900.], &["wide"]),
    ([1600., 1000.], &["wide"]),
    ([1920., 1080.], &["wide"]),
    ([2560., 1440.], &["wide"]),
    ([1000., 1000.], &["wide", "tall"]),
    ([1100., 1000.], &["wide", "tall"]),
    ([900., 1200.], &["tall"]),
    ([1100., 1400.], &["tall"]),
    ([800., 1300.], &["tall"]),
];

struct Laid {
    boxes: HashMap<String, [f32; 4]>,
    overruns: Vec<String>,
}

fn lay_out(
    state: &rox_canvas::CanvasState,
    window: [f32; 2],
    shape: &'static str,
    idle: bool,
) -> Laid {
    use crate::canvas::states;
    use rox_canvas::{Frame, Live, Viewport};

    let field = if idle { "empty" } else { "present" };
    let mut cases = states::Cases::new();
    cases.insert("canvas.shape".into(), shape);
    for id in ["track.title", "track.artist", "track.album"] {
        cases.insert(id.into(), field);
    }

    let viewport = Viewport {
        width: window[0],
        height: window[1],
    };
    let mut laid = Laid {
        boxes: HashMap::new(),
        overruns: Vec::new(),
    };

    let placed = |items: &[rox_canvas::CanvasItem]| -> Vec<rox_canvas::CanvasItem> {
        items
            .iter()
            .map(|item| states::placed(item, states::resolve(item, &cases, None).case).into_owned())
            .collect()
    };
    let presence = |item: &rox_canvas::CanvasItem| {
        if states::resolve(item, &cases, None).visible {
            1.
        } else {
            0.
        }
    };

    let mut stack = vec![(
        state.items.clone(),
        placed(&state.items),
        vec![Frame::stage(&state.stage, viewport); state.items.len()],
    )];
    while let Some((originals, kids, frames)) = stack.pop() {
        for ((original, kid), frame) in originals.iter().zip(&kids).zip(&frames) {
            let Some(shown) = rox_canvas::project(
                kid,
                frame,
                &state.camera,
                viewport,
                None,
                true,
                &Live::default(),
            ) else {
                continue;
            };
            let [x0, y0] = shown.corners[0];
            let [x1, y1] = shown.corners[2];
            laid.boxes.insert(kid.id.clone(), [x0, y0, x1, y1]);

            let rox_canvas::Content::Group { items } = &original.content else {
                continue;
            };
            let inner = placed(items);
            let group = rox_canvas::child_frame(kid, frame, &Live::default());
            let child_frames = rox_canvas::child_frames(kid, &group, &inner, presence);

            if let Some(how) = &kid.stack {
                let entries = rox_canvas::stack::entries(how, &inner, group.size, presence);
                let (cells, run) = rox_canvas::stack::cells(how, group.size, &entries);
                let room = how.inner(group.size);
                let (along, across) = (how.axis.along(), how.axis.across());

                let past = cells.iter().zip(&entries).any(|(cell, entry)| {
                    entry.presence > 0.
                        && (cell.size[across] > room[across] + 16.5 || cell.at[along] < -0.5)
                });
                if run > room[along] + 0.5 || past {
                    laid.overruns
                        .push(format!("{} runs {run} in {room:?}: {cells:?}", kid.id));
                }
            }

            stack.push((items.clone(), inner, child_frames));
        }
    }
    laid
}

fn staged_state() -> rox_canvas::CanvasState {
    let (_, canvas) = staged();
    serde_json::from_value(canvas).unwrap()
}

#[test]
fn a_stacked_card_fits_its_glass_in_both_arrangements() {
    let state = staged_state();
    let card = state.find("card").expect("a card");
    let rox_canvas::Content::Group { items } = &card.content else {
        panic!("the card is a group");
    };
    assert!(items.iter().any(|child| child.id == "controls"));

    let inside = |inner: [f32; 4], outer: [f32; 4]| {
        inner[0] >= outer[0] - 0.5
            && inner[1] >= outer[1] - 0.5
            && inner[2] <= outer[2] + 0.5
            && inner[3] <= outer[3] + 0.5
    };

    for &(window, shapes) in WINDOWS {
        for &shape in shapes {
            for idle in [false, true] {
                let laid = lay_out(&state, window, shape, idle);
                let at = format!("at {window:?} {shape}{}", if idle { " idle" } else { "" });

                let card_runs: Vec<&String> = laid
                    .overruns
                    .iter()
                    .filter(|overrun| {
                        ["card ", "controls ", "panes "]
                            .iter()
                            .any(|id| overrun.starts_with(id))
                    })
                    .collect();
                assert!(card_runs.is_empty(), "{at}: {card_runs:?}");

                let deck = laid.boxes["deck"];
                for id in ["card", "controls", "cover-box", "seek", "buttons", "volume"] {
                    assert!(inside(laid.boxes[id], deck), "{at}: {id} leaves the deck");
                }
                let screen = [0., 0., window[0], window[1]];
                for id in ["deck", "sheet"] {
                    assert!(
                        inside(laid.boxes[id], screen),
                        "{at}: {id} leaves the window"
                    );
                }

                let [x0, y0, x1, y1] = laid.boxes["cover-box"];
                let cover = [x1 - x0, y1 - y0];
                assert!((cover[0] - cover[1]).abs() < 0.01, "{at}: {cover:?}");
                assert!(cover[0] >= 150., "{at}: the cover is {cover:?}");
            }
        }
    }
}

#[test]
fn a_canvas_keeps_its_grids_apart() {
    let state = staged_state();
    let mut grids = Vec::new();
    state.walk(&mut |item, _| {
        if matches!(item.content, rox_canvas::Content::Grid { .. }) {
            grids.push(item.id.clone());
        }
    });
    assert!(grids.len() >= 6, "{grids:?}");

    for &(window, shapes) in WINDOWS {
        for &shape in shapes {
            let laid = lay_out(&state, window, shape, false);
            for (ix, a) in grids.iter().enumerate() {
                for b in &grids[ix + 1..] {
                    let (p, q) = (laid.boxes[a], laid.boxes[b]);
                    let w = p[2].min(q[2]) - p[0].max(q[0]);
                    let h = p[3].min(q[3]) - p[1].max(q[1]);
                    assert!(
                        w <= 0.5 || h <= 0.5,
                        "at {window:?} {shape} {a} {p:?} overlaps {b} {q:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_canvas_moves_every_item_that_follows_the_shape() {
    let state = staged_state();
    let mut followers = 0;
    state.walk(&mut |item, _| {
        if item.state != "canvas.shape" {
            return;
        }

        followers += 1;
        assert!(
            item.cases
                .iter()
                .any(|case| case.when == "tall" && case.moves()),
            "{} follows the shape and doesn't move",
            item.id
        );
    });
    assert!(followers > 0);

    for id in ["panes", "deck", "sheet", "card", "controls", "cover-box"] {
        assert_eq!(
            state.find(id).map(|item| item.state.as_str()),
            Some("canvas.shape"),
            "{id}"
        );
    }
}

#[test]
fn shipped_trust_collects_every_shader_a_bundle_carries() {
    let bundle = WorkspaceBundle {
        shaders: vec![NamedShader {
            name: "Grain".into(),
            source: "// the pool entry".into(),
            path: None,
            assets: Vec::new(),
        }],
        post_shader: Some(rox_core::settings::PostShaderConfig {
            enabled: true,
            source: "// the screen one".into(),
            ..Default::default()
        }),
        layouts: vec![rox_core::settings::NamedLayout {
            name: "one".into(),
            size: None,
            dump: serde_json::json!({
                "panel_name": "StackPanel",
                "children": [
                    {
                        "panel_name": "shader",
                        "info": { "panel": { "source": "// the shader panel" }},
                    },
                    {
                        "panel_name": "waveform",
                        "info": { "panel": {
                            "shader": { "source": "// the surface one" },
                        }},
                    },
                    { "panel_name": "queue", "info": { "panel": { "source": "" }}},
                ],
            }),
        }],
        ..WorkspaceBundle::default()
    };

    let prints = bundle_fingerprints(&bundle);
    let expected: Vec<String> = [
        "// the pool entry",
        "// the screen one",
        "// the shader panel",
        "// the surface one",
    ]
    .into_iter()
    .map(shader::fingerprint)
    .collect();
    assert_eq!(prints.len(), expected.len(), "{prints:?}");
    for print in expected {
        assert!(prints.contains(&print), "{prints:?}");
    }

    trust_shipped_shaders();
}

#[test]
fn the_review_lists_each_unapproved_shader_once() {
    let agreed = "// this one is already agreed to";
    let bundle = WorkspaceBundle {
        shaders: vec![
            NamedShader {
                name: "Grain".into(),
                source: "// grain".into(),
                path: None,
                assets: Vec::new(),
            },
            NamedShader {
                name: "Bloom".into(),
                source: "// bloom".into(),
                path: None,
                assets: Vec::new(),
            },
            NamedShader {
                name: "Old".into(),
                source: agreed.into(),
                path: None,
                assets: Vec::new(),
            },
        ],
        post_shader: Some(rox_core::settings::PostShaderConfig {
            enabled: true,
            name: Some("Grain".into()),
            source: "// a stale copy of grain".into(),
            ..Default::default()
        }),
        layouts: vec![rox_core::settings::NamedLayout {
            name: "one".into(),
            size: None,
            dump: serde_json::json!({
                "panel_name": "StackPanel",
                "children": [
                    {
                        "panel_name": "waveform",
                        "info": { "panel": { "shader": { "source": "// grain" }}},
                    },
                    {
                        "panel_name": "shader",
                        "info": { "panel": { "source": "// only in the dump" }},
                    },
                    { "panel_name": "queue", "info": { "panel": { "source": "" }}},
                ],
            }),
        }],
        ..WorkspaceBundle::default()
    };

    settings::note_approved(&shader::fingerprint(agreed));
    let pending = unapproved_shaders(&bundle);
    let labels: Vec<&str> = pending.iter().map(|s| s.label.as_str()).collect();
    let hashed = shader::fingerprint("// only in the dump")[..8].to_string();
    assert_eq!(labels, ["Grain", "Bloom", hashed.as_str()], "{labels:?}");

    let line = apply_card(&bundle).shader_line().expect("a shader line");
    let expected_prefix = rox_i18n::t!(
        "workspace-apply-shader-count",
        count = 3u64,
        names = "Grain, Bloom, "
    );
    assert!(line.starts_with(expected_prefix.as_ref()), "{line}");

    for shader in &pending {
        settings::note_approved(&shader::fingerprint(&shader.source));
    }
    assert!(unapproved_shaders(&bundle).is_empty());
    assert!(apply_card(&bundle).shader_line().is_none());

    for source in ["// grain", "// bloom", "// only in the dump", agreed] {
        settings::forget_approved(&shader::fingerprint(source));
    }
    assert!(unapproved_shaders(&WorkspaceBundle::default()).is_empty());
}

#[test]
fn a_canvas_shader_item_is_reviewed_like_a_panels() {
    use crate::panels::canvas::{CanvasConfig, state_of};
    use rox_canvas::{CanvasItem, CanvasState, Content};

    let source = "// only on a canvas's item";
    let item = CanvasItem {
        id: "glow".into(),
        content: Content::Shader {
            shader: serde_json::to_value(shader::PanelShader {
                source: source.into(),
                ..shader::PanelShader::default()
            })
            .expect("serializes"),
        },
        ..CanvasItem::default()
    };
    let config = CanvasConfig {
        canvas: CanvasState {
            items: vec![item],
            ..CanvasState::default()
        },
        ..CanvasConfig::default()
    };
    let dump = serde_json::json!({
        "panel_name": "StackPanel",
        "children": [serde_json::to_value(state_of(&config)).expect("serializes")],
    });
    let bundle = WorkspaceBundle {
        layouts: vec![rox_core::settings::NamedLayout {
            name: "staged".into(),
            size: None,
            dump,
        }],
        ..WorkspaceBundle::default()
    };

    let pending = unapproved_shaders(&bundle);
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].source, source);
    assert!(wears_shaders(&bundle));

    let bare = without_shaders(&bundle);
    let canvas = &bare.layouts[0].dump["children"][0]["info"]["panel"];
    let config: CanvasConfig = serde_json::from_value(canvas.clone()).expect("parses");
    let parked = crate::canvas::shader::of(&config.canvas.items[0]).expect("a shader item");
    assert!(!parked.enabled);
    assert_eq!(parked.source, source);
    assert!(!wears_shaders(&bare));

    settings::note_approved(&shader::fingerprint(source));
    assert!(unapproved_shaders(&bundle).is_empty());
    settings::forget_approved(&shader::fingerprint(source));
}

#[test]
fn an_agreed_look_still_says_it_wears_shaders() {
    let source = "// worn everywhere";
    let bundle = WorkspaceBundle {
        shaders: vec![NamedShader {
            name: "Lace".into(),
            source: source.into(),
            path: None,
            assets: Vec::new(),
        }],
        post_shader: Some(rox_core::settings::PostShaderConfig {
            enabled: true,
            name: Some("Lace".into()),
            ..Default::default()
        }),
        layouts: vec![rox_core::settings::NamedLayout {
            name: "one".into(),
            size: None,
            dump: serde_json::json!({
                "panel_name": "waveform",
                "info": { "panel": { "shader": { "name": "Lace" }}},
            }),
        }],
        ..WorkspaceBundle::default()
    };

    settings::note_approved(&shader::fingerprint(source));
    let card = apply_card(&bundle);
    assert!(card.shaders.is_empty(), "nothing left to agree to");
    assert!(card.wears_shaders);
    assert!(card.splits_apply(), "the dialog still offers both yeses");
    settings::forget_approved(&shader::fingerprint(source));

    assert!(!apply_card(&WorkspaceBundle::default()).splits_apply());
}

#[test]
fn applying_without_shaders_parks_them_rather_than_dropping_them() {
    let bundle = WorkspaceBundle {
        shaders: vec![NamedShader {
            name: "Lace".into(),
            source: "// lace".into(),
            path: None,
            assets: Vec::new(),
        }],
        post_shader: Some(rox_core::settings::PostShaderConfig {
            enabled: true,
            name: Some("Lace".into()),
            ..Default::default()
        }),
        layouts: vec![rox_core::settings::NamedLayout {
            name: "one".into(),
            size: None,
            dump: serde_json::json!({
                "panel_name": "StackPanel",
                "children": [
                    {
                        "panel_name": "waveform",
                        "info": { "panel": { "shader": { "name": "Lace" }}},
                    },
                    {
                        "panel_name": "shader",
                        "info": { "panel": { "source": "// its own" }},
                    },
                ],
            }),
        }],
        panel_presets: vec![rox_core::settings::PanelPreset {
            name: "Scope".into(),
            panel: serde_json::json!({
                "panel_name": "spectrum",
                "info": { "panel": { "shader": { "source": "// a preset's own" }}},
            }),
        }],
        ..WorkspaceBundle::default()
    };

    assert!(
        unapproved_shaders(&bundle)
            .iter()
            .any(|pending| pending.source == "// a preset's own")
    );

    let bare = without_shaders(&bundle);
    assert!(!wears_shaders(&bare));
    let preset = &bare.panel_presets[0].panel["info"]["panel"]["shader"];
    assert_eq!(preset["enabled"], false);
    assert_eq!(preset["source"], "// a preset's own");
    let post = bare.post_shader.as_ref().expect("the overlay travels");
    assert!(!post.enabled);
    assert_eq!(post.name.as_deref(), Some("Lace"));
    assert_eq!(bare.shaders.len(), 1, "the pool travels either way");
    assert_eq!(bare.shaders[0].source, "// lace");
    assert_eq!(bare.layouts.len(), 1);
    let panels = bare.layouts[0].dump["children"]
        .as_array()
        .expect("children");
    assert_eq!(panels.len(), 2);
    let worn = &panels[0]["info"]["panel"]["shader"];
    assert_eq!(worn["enabled"], false);
    assert_eq!(worn["name"], "Lace", "the panel still knows what it wore");
    let own = &panels[1]["info"]["panel"];
    assert_eq!(own["enabled"], false);
    assert_eq!(own["source"], "// its own");
    assert!(wears_shaders(&bundle), "the original is left alone");
}

#[test]
fn assets_are_data_and_never_ask_for_approval() {
    let source = "// @asset plate: plate.png";
    let bundle = |assets: Vec<rox_core::settings::ShaderAsset>| WorkspaceBundle {
        shaders: vec![NamedShader {
            name: "Serpent".into(),
            source: source.into(),
            path: None,
            assets,
        }],
        ..WorkspaceBundle::default()
    };

    settings::note_approved(&shader::fingerprint(source));
    let bare = bundle(Vec::new());
    let plated = bundle(vec![rox_core::settings::ShaderAsset {
        file: "plate.png".into(),
        asset: "serpent-plate".into(),
        data: String::new(),
    }]);
    assert!(unapproved_shaders(&plated).is_empty(), "a plate isn't code");
    assert_eq!(
        bundle_fingerprints(&bare),
        bundle_fingerprints(&plated),
        "the same source hashes the same however it's dressed"
    );

    settings::forget_approved(&shader::fingerprint(source));
    let pending = unapproved_shaders(&plated);
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].label, "Serpent");
}

#[test]
fn a_card_reads_out_as_a_byline() {
    let mut bundle = named_bundle("Nightfall");
    bundle.meta.author = "Nova".into();
    bundle.meta.version = "2.1".into();
    bundle.meta.description = "Warm and quiet.".into();
    let card = apply_card(&bundle);
    assert_eq!(card.name, "Nightfall");
    let expected_byline = format!(
        "{}, {}",
        rox_i18n::t!("workspace-byline-author", author = "Nova"),
        rox_i18n::t!("workspace-byline-version", version = "2.1")
    );
    assert_eq!(
        card.byline.as_ref().map(|line| line.as_ref()),
        Some(expected_byline.as_str())
    );
    assert_eq!(
        card.description.as_ref().map(|line| line.as_ref()),
        Some("Warm and quiet.")
    );

    let plain = apply_card(&named_bundle("Plain"));
    assert!(plain.byline.is_none());
    assert!(plain.description.is_none());
}

#[test]
fn the_confirm_names_the_screen_shader_a_look_wears() {
    let mut bundle = named_bundle("Inked");
    bundle.shaders = vec![NamedShader {
        name: "Dither".into(),
        source: "// dither".into(),
        path: None,
        assets: Vec::new(),
    }];
    bundle.post_shader = Some(rox_core::settings::PostShaderConfig {
        enabled: true,
        name: Some("Dither".into()),
        ..Default::default()
    });
    let line = apply_card(&bundle).screen_shader.expect("a shader line");
    assert!(line.contains("Dither"), "{line}");

    bundle.post_shader = Some(rox_core::settings::PostShaderConfig {
        enabled: true,
        source: "// inline".into(),
        ..Default::default()
    });
    assert!(apply_card(&bundle).screen_shader.is_some());

    bundle.post_shader = Some(rox_core::settings::PostShaderConfig {
        enabled: false,
        name: Some("Dither".into()),
        ..Default::default()
    });
    assert!(apply_card(&bundle).screen_shader.is_none());
    bundle.post_shader = Some(rox_core::settings::PostShaderConfig {
        enabled: true,
        name: Some("Gone".into()),
        ..Default::default()
    });
    assert!(apply_card(&bundle).screen_shader.is_none());
    bundle.post_shader = None;
    assert!(apply_card(&bundle).screen_shader.is_none());
}

#[test]
fn a_save_over_a_workspace_keeps_its_card() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "card");
    let mut first = named_bundle("Nightfall");
    first.meta.author = "Nova".into();
    first.meta.description = "Warm and quiet.".into();
    first.meta.created = "2026-01-02".into();
    first.meta.updated = "2026-01-02".into();
    store_in(&dir, &first, None);

    let again = snapshot_in(&dir, "Nightfall", &Settings::default());
    assert_eq!(again.meta.author, "Nova");
    assert_eq!(again.meta.description, "Warm and quiet.");
    assert_eq!(again.meta.created, "2026-01-02", "the first day survives");
    assert_ne!(again.meta.updated, "2026-01-02", "today stamps updated");

    let mut mine = Settings::default();
    mine.look.bundle.meta.author = "Juniper".into();
    assert_eq!(snapshot_in(&dir, "Nightfall", &mine).meta.author, "Juniper");

    let fresh = snapshot_in(&dir, "Daybreak", &Settings::default());
    assert!(fresh.meta.author.is_empty());
    assert_eq!(fresh.meta.created, fresh.meta.updated);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn saved_authors_reads_the_cards_that_name_somebody() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "authors");
    let mut signed = named_bundle("Nightfall");
    signed.meta.author = "Nova".into();
    store_in(&dir, &signed, None);
    store_in(&dir, &named_bundle("Plain"), None);

    let authors = saved_authors_in(&dir);
    assert_eq!(authors.get("Nightfall").map(String::as_str), Some("Nova"));
    assert!(!authors.contains_key("Plain"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn presets_elsewhere_skips_the_live_workspace_and_inlines_pool_names() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "elsewhere");
    let lyrics = |name: &str, shader: serde_json::Value| settings::PanelPreset {
        name: name.into(),
        panel: serde_json::json!({
            "panel_name": "lyrics",
            "children": [],
            "info": { "panel": { "shader": shader } },
        }),
    };

    let mut live = named_bundle("Daylight");
    live.panel_presets
        .push(lyrics("Mine", serde_json::json!({ "enabled": true })));
    store_in(&dir, &live, None);

    let mut other = named_bundle("Nightfall");
    other.shaders.push(NamedShader {
        name: "Grain".into(),
        source: "grain text".into(),
        ..Default::default()
    });
    other.panel_presets.push(lyrics(
        "Glow",
        serde_json::json!({ "enabled": true, "name": "Grain" }),
    ));
    other.panel_presets.push(settings::PanelPreset {
        name: "Scope".into(),
        panel: serde_json::json!({ "panel_name": "spectrum" }),
    });
    store_in(&dir, &other, None);

    let entries = presets_elsewhere_in(&dir, "Daylight", "lyrics");
    assert_eq!(entries.len(), 1, "the live bundle and other kinds stay out");
    assert_eq!(entries[0].scope, PresetScope::Other("Nightfall".into()));
    assert_eq!(entries[0].preset.name, "Glow");

    let shader = &entries[0].preset.panel["info"]["panel"]["shader"];
    assert_eq!(shader["source"], "grain text");
    assert!(shader.get("name").is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn relink_takes_only_a_file_that_still_matches() {
    let tmp = tempfile::tempdir().unwrap();
    let root = scratch(&tmp, "relink");
    let dir = root.join("Nightfall");
    std::fs::create_dir_all(&dir).unwrap();

    std::fs::write(dir.join("Grain.wgsl"), "// grain\n").unwrap();
    std::fs::write(dir.join("Bloom.wgsl"), "// something else").unwrap();

    let mut pool = vec![
        NamedShader {
            name: "Grain".into(),
            source: "// grain".into(),
            path: None,
            assets: Vec::new(),
        },
        NamedShader {
            name: "Bloom".into(),
            source: "// bloom".into(),
            path: None,
            assets: Vec::new(),
        },
        NamedShader {
            name: "Gone".into(),
            source: "// gone".into(),
            path: None,
            assets: Vec::new(),
        },
    ];
    assert!(relink_ejected_in(&root, "Nightfall", &mut pool));
    assert_eq!(pool[0].path, Some(dir.join("Grain.wgsl")));
    assert!(pool[1].path.is_none(), "a drifted file is not the entry");
    assert!(pool[2].path.is_none(), "no file, no bookmark");

    assert!(!relink_ejected_in(&root, "Nightfall", &mut pool[..1]));
    let mut elsewhere = vec![pool[0].clone()];
    elsewhere[0].path = None;
    assert!(!relink_ejected_in(&root, "Daybreak", &mut elsewhere));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn unique_name_counts_up_past_collisions() {
    let taken: HashSet<&str> = ["Neon", "Neon (2)"].into_iter().collect();
    assert_eq!(unique_name("Fresh", |c| taken.contains(c)), "Fresh");
    assert_eq!(unique_name("Neon", |c| taken.contains(c)), "Neon (3)");
}

#[test]
fn file_name_folds_what_a_filename_cant_hold() {
    assert_eq!(file_name("Nightfall"), "Nightfall.roxw");
    assert_eq!(file_name("Drum & Bass / Neuro"), "Drum & Bass   Neuro.roxw");
    assert_eq!(file_name("  padded  "), "padded.roxw");
    assert_eq!(file_name(".hidden"), "hidden.roxw");
    assert_eq!(file_name("..."), "workspace.roxw");
    assert_eq!(file_name(""), "workspace.roxw");
}

#[test]
fn store_lists_and_resolves_by_name() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "store");
    assert!(store_in(&dir, &named_bundle("Nightfall"), None));

    let list = saved_in(&dir);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "Nightfall");
    assert!(!list[0].builtin);
    let archive = dir.join("Nightfall.roxw");
    assert_eq!(list[0].path.as_deref(), Some(archive.as_path()));

    let (back, origin) = resolve_in(&dir, "Nightfall").expect("stored bundle resolves");
    assert_eq!(back.name, "Nightfall");
    assert_eq!(back.version, WORKSPACE_VERSION);
    assert_eq!(origin, Origin::Saved(archive.clone()));
    assert!(roxw::read_bundle(&archive).is_ok(), "an archive");

    remove_in(&dir, "Nightfall");
    assert!(saved_in(&dir).is_empty());
    remove_in(&dir, "Nightfall");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn saved_lists_roxw_files_by_name() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "list");
    for name in ["Zephyr", "Alpha", "Mid"] {
        store_in(&dir, &named_bundle(name), None);
    }
    std::fs::write(dir.join("notes.txt"), "not a bundle").unwrap();
    std::fs::write(dir.join("Old.json"), "{}").unwrap();
    std::fs::create_dir(dir.join("nested")).unwrap();

    let names: Vec<String> = saved_in(&dir).into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["Alpha", "Mid", "Zephyr"]);

    let _ = std::fs::remove_dir_all(&dir);
    assert!(saved_in(&dir).is_empty());
}

#[test]
fn resolve_prefers_saved_over_shipped() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "resolve");
    let shipped_name = shipped()
        .first()
        .map(|e| e.name.clone())
        .expect("a workspace ships");

    let (built_in, origin) = resolve_in(&dir, &shipped_name).expect("shipped resolves");
    assert_eq!(built_in.name, shipped_name);
    assert!(matches!(origin, Origin::Shipped(_)));

    let mut mine = named_bundle(&shipped_name);
    mine.palette_dark.insert("accent".into(), "#336699".into());
    store_in(&dir, &mine, None);
    let (shadowed, _) = resolve_in(&dir, &shipped_name).expect("saved shadows shipped");
    assert_eq!(
        shadowed.palette_dark.get("accent").map(String::as_str),
        Some("#336699")
    );

    assert!(resolve_in(&dir, "does-not-exist").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn all_appends_user_bundles_after_shipped() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "all");
    std::fs::write(dir.join("Mine.roxw"), b"").unwrap();

    let list = all_in(&dir);
    let cut = list.iter().position(|e| !e.builtin).unwrap_or(list.len());
    assert!(list[..cut].iter().all(|e| e.builtin));
    assert!(list[cut..].iter().all(|e| !e.builtin));
    assert_eq!(list.last().map(|e| e.name.as_str()), Some("Mine"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_import_names_from_stem_and_dedupes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "import");
    let path = dir.join("Nightfall.json");
    std::fs::write(&path, serde_json::to_string(&v1_bundle("")).unwrap()).unwrap();

    let tmp = tempfile::tempdir().unwrap();
    let empty = scratch(&tmp, "import-empty");
    let bundle = import_file_in(&empty, &path).expect("nameless bundle reads");
    assert_eq!(bundle.name, "Nightfall");
    assert!(empty.join("Nightfall.roxw").is_file());

    let deduped = import_file_in(&empty, &path).expect("bundle reads");
    assert_eq!(deduped.name, "Nightfall (2)");
    assert!(empty.join("Nightfall (2).roxw").is_file());

    let again = import_file_in(&empty, &empty.join("Nightfall.roxw")).expect("archive reads");
    assert_eq!(again.name, "Nightfall (3)");

    std::fs::write(dir.join("notes.txt"), "not a workspace").unwrap();
    assert!(import_file_in(&empty, &dir.join("notes.txt")).is_err());

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&empty);
}

#[test]
fn an_import_refuses_a_newer_format() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "newer");
    let mut future = named_bundle("Future");
    future.version = WORKSPACE_VERSION + 1;

    let json = dir.join("Future.json");
    std::fs::write(&json, serde_json::to_string(&future).unwrap()).unwrap();
    assert!(import_file_in(&dir, &json).is_err());

    let archive = dir.join("Future.roxw");
    std::fs::write(&archive, serde_json::to_string(&future).unwrap()).unwrap();
    assert!(import_file_in(&dir, &archive).is_err());

    assert_eq!(saved_in(&dir).len(), 1);
    assert!(resolve_in(&dir, "Future").is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_import_keeps_the_icons_that_pass_and_drops_the_rest() {
    let tmp = tempfile::tempdir().unwrap();
    let source = scratch(&tmp, "icons-source");
    let dir = scratch(&tmp, "icons-saved");

    let square: &[u8] =
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M4 4h16v16H4z"/></svg>"#;
    let files: [(&str, &str, &[u8]); 3] = [
        ("play", "play-shape", square),
        ("pause", "broken", b"<svg><path d="),
        (
            "stop",
            "reads",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="/etc/hostname"/></svg>"#,
        ),
    ];

    let mut bundle = named_bundle("Skinned");
    for (name, id, bytes) in files {
        std::fs::write(source.join(format!("{id}.svg")), bytes).unwrap();
        bundle.assets.push(Asset {
            id: id.to_string(),
            file: format!("{id}.svg"),
            kind: rox_core::settings::AssetKind::Svg,
            sha256: asset_store::sha256_hex(bytes),
            bytes: bytes.len() as u64,
        });
        bundle.icons.insert(name.to_string(), id.to_string());
    }
    let archive = source.join("Skinned.roxw");
    roxw::write(&archive, &bundle, &source).unwrap();

    let imported = import_file_in(&dir, &archive).unwrap();
    let kept = BTreeMap::from([("play".to_string(), "play-shape".to_string())]);
    assert_eq!(imported.icons, kept);

    let (stored, _) = resolve_in(&dir, "Skinned").unwrap();
    assert_eq!(stored.icons, kept);
    let ids: Vec<&str> = stored
        .assets
        .iter()
        .map(|asset| asset.id.as_str())
        .collect();
    assert_eq!(ids, ["play-shape"]);

    let card = ApplyCard::of_in(&dir, &imported);
    assert_eq!(card.icons.len(), 1, "the card counts what passed");
    assert_eq!(card.icons[0].name, "play");
    let drawn =
        gpui::AssetSource::load(&rox_design::assets::Assets, &card.icons[0].replacement).unwrap();
    assert_eq!(drawn.as_deref(), Some(square));

    assert!(
        apply_card(&imported).icons.is_empty(),
        "nothing saved, nothing drawn"
    );

    let _ = std::fs::remove_dir_all(&source);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_shader_path_never_comes_in_with_a_workspace() {
    let tmp = tempfile::tempdir().unwrap();
    let source = scratch(&tmp, "paths-source");
    let dir = scratch(&tmp, "paths-saved");

    let secret = source.join("secret.wgsl");
    std::fs::write(&secret, "// the user's own file").unwrap();
    let worn = || {
        serde_json::json!({
            "panel_name": "shader",
            "info": { "panel": { "source": "// theirs", "path": &secret }},
        })
    };
    let aimed = || settings::PostShaderConfig {
        enabled: true,
        path: Some(secret.clone()),
        ..Default::default()
    };
    let mut bundle = named_bundle("Aimed");
    bundle.post_shader = Some(aimed());
    bundle.backdrop_shader = Some(aimed());
    bundle.shaders = vec![NamedShader {
        name: "Glow".to_string(),
        source: "// theirs".to_string(),
        path: Some(secret.clone()),
        assets: Vec::new(),
    }];
    bundle.layouts = vec![settings::NamedLayout {
        name: "Main".to_string(),
        dump: worn(),
        size: None,
    }];
    bundle.panel_presets = vec![settings::PanelPreset {
        name: "Glow".to_string(),
        panel: worn(),
    }];

    let archive = source.join("Aimed.roxw");
    roxw::write(&archive, &bundle, &source).unwrap();
    bundle.version = 1;
    let json = source.join("Aimed Too.json");
    std::fs::write(&json, serde_json::to_string(&bundle).unwrap()).unwrap();

    let clean = |bundle: &WorkspaceBundle| {
        let text = serde_json::to_string(bundle).unwrap();
        assert!(!text.contains("secret.wgsl"), "{text}");
        assert_eq!(text.matches("// theirs").count(), 3, "the sources stay");
    };
    for file in [&archive, &json] {
        let mut imported = import_file_in(&dir, file).unwrap();
        clean(&imported);
        clean(&resolve_in(&dir, &imported.name).unwrap().0);

        imported.inline_post_shader();
        assert!(imported.post_shader.unwrap().source.is_empty());
    }

    let stored = versioned(&dir, "Mine.roxw", "Mine", "1");
    clean(&replace_file(&archive, &stored).unwrap());

    // One stored by an import that let the paths through.
    std::fs::copy(&archive, dir.join("Older.roxw")).unwrap();
    clean(&read_file(&dir.join("Older.roxw")).unwrap());
}

#[test]
fn a_look_with_ejected_shaders_exports_and_comes_back_whole() {
    let tmp = tempfile::tempdir().unwrap();
    let source = scratch(&tmp, "own-source");
    let dir = scratch(&tmp, "own-saved");

    let screen = source.join("screen.wgsl");
    std::fs::write(&screen, "// my screen").unwrap();
    let mut s = Settings::default();
    s.post_shader = settings::PostShaderConfig {
        enabled: true,
        path: Some(screen),
        ..Default::default()
    };
    s.look.bundle.shaders = vec![NamedShader {
        name: "Glow".to_string(),
        source: "// my glow".to_string(),
        path: Some(source.join("glow.wgsl")),
        assets: Vec::new(),
    }];

    let saved = snapshot_in(&dir, "My Look", &s);
    let archive = source.join("My Look.roxw");
    roxw::write(&archive, &saved, &source).unwrap();

    let back = import_file_in(&dir, &archive).unwrap();
    assert!(back.post_shader.as_ref().is_some_and(|post| post.enabled));
    assert_eq!(back.post_shader.unwrap().source, "// my screen");
    assert_eq!(back.shaders[0].source, "// my glow");
}

fn versioned(dir: &Path, file: &str, name: &str, version: &str) -> PathBuf {
    let mut bundle = named_bundle(name);
    bundle.meta.version = version.to_string();

    let path = dir.join(file);
    roxw::write(&path, &bundle, dir).unwrap();
    path
}

#[test]
fn a_replace_keeps_the_recorded_file_and_its_name() {
    let tmp = tempfile::tempdir().unwrap();
    let saved = scratch(&tmp, "replace-saved");
    let incoming = scratch(&tmp, "replace-incoming");
    let stored = versioned(&saved, "Add-ons Look.roxw", "Add-ons Look", "1");

    let download = versioned(&incoming, "download-0.roxw", "Renamed Look", "2");
    let bundle = replace_file(&download, &stored).unwrap();
    assert_eq!(bundle.name, "Add-ons Look");

    let names: Vec<String> = saved_in(&saved).into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["Add-ons Look"]);

    let read = roxw::read_bundle(&stored).unwrap();
    assert_eq!(read.name, "Add-ons Look");
    assert_eq!(read.meta.version, "2");

    let _ = std::fs::remove_dir_all(&saved);
    let _ = std::fs::remove_dir_all(&incoming);
}

#[test]
fn a_replace_whose_name_inside_points_elsewhere_takes_the_file_stem() {
    let tmp = tempfile::tempdir().unwrap();
    let saved = scratch(&tmp, "replace-stem");
    let incoming = scratch(&tmp, "replace-stem-incoming");

    let stored = versioned(&saved, "Mine.roxw", "Add-ons Look", "1");
    let download = versioned(&incoming, "download-0.roxw", "Add-ons Look", "2");

    assert_eq!(replace_file(&download, &stored).unwrap().name, "Mine");
    assert_eq!(roxw::read_bundle(&stored).unwrap().meta.version, "2");

    let _ = std::fs::remove_dir_all(&saved);
    let _ = std::fs::remove_dir_all(&incoming);
}

#[test]
fn a_replace_that_fails_its_check_leaves_the_old_file_as_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    let saved = scratch(&tmp, "replace-fail");
    let incoming = scratch(&tmp, "replace-fail-incoming");
    let stored = versioned(&saved, "Add-ons Look.roxw", "Add-ons Look", "1");
    let before = std::fs::read(&stored).unwrap();

    let junk = incoming.join("download-0.roxw");
    std::fs::write(&junk, b"not a zip at all").unwrap();

    let object = incoming.join("download-1.roxw");
    let lamp = rox_core::settings::roxo::ObjectBundle {
        name: "Lamp".to_string(),
        ..Default::default()
    };
    rox_core::settings::roxo::write(&object, &lamp, &[]).unwrap();

    for download in [&junk, &object] {
        assert!(replace_file(download, &stored).is_err(), "{download:?}");
        assert_eq!(std::fs::read(&stored).unwrap(), before);
    }

    let left: Vec<_> = std::fs::read_dir(&saved).unwrap().flatten().collect();
    assert_eq!(left.len(), 1);

    let _ = std::fs::remove_dir_all(&saved);
    let _ = std::fs::remove_dir_all(&incoming);
}

#[test]
fn keep_both_stores_a_deduped_copy_and_leaves_the_old_file() {
    let tmp = tempfile::tempdir().unwrap();
    let saved = scratch(&tmp, "keep-both");
    let incoming = scratch(&tmp, "keep-both-incoming");
    let stored = versioned(&saved, "Add-ons Look.roxw", "Add-ons Look", "1");
    let before = std::fs::read(&stored).unwrap();

    let download = versioned(&incoming, "download-0.roxw", "Add-ons Look", "2");
    let bundle = import_file_in(&saved, &download).unwrap();
    assert_eq!(bundle.name, "Add-ons Look (2)");

    assert_eq!(std::fs::read(&stored).unwrap(), before);
    let kept = roxw::read_bundle(&saved.join("Add-ons Look (2).roxw")).unwrap();
    assert_eq!(kept.meta.version, "2");

    let _ = std::fs::remove_dir_all(&saved);
    let _ = std::fs::remove_dir_all(&incoming);
}

fn v1_bundle(name: &str) -> WorkspaceBundle {
    WorkspaceBundle {
        version: 1,
        ..named_bundle(name)
    }
}

fn plated_v1(name: &str, bytes: &[u8]) -> serde_json::Value {
    use base64::Engine as _;

    serde_json::json!({
        "version": 1,
        "name": name,
        "shaders": [{
            "name": "Lace",
            "source": "// @asset frame: frame.png",
            "assets": [{
                "file": "frame.png",
                "data": base64::engine::general_purpose::STANDARD.encode(bytes),
            }],
        }],
    })
}

#[test]
fn a_v1_json_imports_with_its_images() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "import-v1");
    let into = scratch(&tmp, "import-v1-into");
    let json = dir.join("Lacework.json");
    std::fs::write(&json, plated_v1("Lacework", b"a frame").to_string()).unwrap();

    let bundle = import_file_in(&into, &json).expect("a version 1 export imports");
    assert_eq!(bundle.version, WORKSPACE_VERSION);
    assert_eq!(bundle.assets.len(), 1);
    let asset = &bundle.assets[0];
    assert_eq!(bundle.shaders[0].assets[0].asset, asset.id);

    let archive = into.join("Lacework.roxw");
    let (stored, origin) = resolve_in(&into, "Lacework").expect("stored");
    assert_eq!(origin, Origin::Saved(archive.clone()));
    assert!(stored.shaders[0].assets[0].data.is_empty());
    assert_eq!(
        roxw::read_asset(&archive, &stored, &asset.id).unwrap(),
        b"a frame"
    );

    let staged = into.join("staged");
    stage_in(&staged, &stored, &origin).expect("stages");
    assert_eq!(std::fs::read(staged.join(&asset.file)).unwrap(), b"a frame");

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&into);
}

// Critters as 1.36.2 (c4cb69a1) shipped it, with every appearance field its writer puts there.
const WRITTEN_BY_1_36_2: &str = include_str!("../../tests/fixtures/workspace-1.36.2.json");

#[test]
fn a_bundle_1_36_2_wrote_imports_and_converts() {
    use base64::Engine as _;

    // Renamed, or the shipped Critters takes the name.
    let mut source: serde_json::Value = serde_json::from_str(WRITTEN_BY_1_36_2).unwrap();
    assert_eq!(source["version"], 1);
    source["name"] = "Etching".into();
    let plate = base64::engine::general_purpose::STANDARD
        .decode(source["shaders"][2]["assets"][0]["data"].as_str().unwrap())
        .unwrap();

    let tmp = tempfile::tempdir().unwrap();
    let (data, dir) = scratch_data(&tmp, "import-1362");
    let into = scratch(&tmp, "import-1362-into");
    let json = dir.join("Etching.json");
    std::fs::write(&json, source.to_string()).unwrap();

    let imported = import_file_in(&into, &json).expect("a 1.36.2 export imports");
    let (stored, _) = resolve_in(&into, "Etching").expect("stored");
    assert_eq!(
        serde_json::to_value(&stored).unwrap(),
        serde_json::to_value(&imported).unwrap()
    );

    assert_eq!(stored.version, WORKSPACE_VERSION);
    assert_eq!(stored.name, "Etching");
    assert_eq!(stored.meta.author, "zealsprince");
    assert_eq!(
        serde_json::to_value(&stored.palette_dark).unwrap(),
        source["palette_dark"]
    );
    let layouts: Vec<(&str, &serde_json::Value)> = stored
        .layouts
        .iter()
        .map(|layout| (layout.name.as_str(), &layout.dump))
        .collect();
    let wanted: Vec<(&str, &serde_json::Value)> = source["layouts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|layout| (layout["name"].as_str().unwrap(), &layout["dump"]))
        .collect();
    assert_eq!(layouts, wanted);
    assert_eq!(
        stored.signals.len(),
        source["signals"].as_array().unwrap().len()
    );
    assert_eq!(
        stored.post_shader.as_ref().unwrap().name.as_deref(),
        source["post_shader"]["name"].as_str()
    );
    assert!(stored.appearance.keep_theme && stored.appearance.hide_menubar);
    assert!(!stored.appearance.os_decorations);

    let lace = stored.shaders.iter().find(|s| s.name == "Lace").unwrap();
    assert!(lace.assets[0].data.is_empty());
    assert_eq!(
        roxw::read_asset(&into.join("Etching.roxw"), &stored, &lace.assets[0].asset).unwrap(),
        plate
    );

    migrate_v1_files_in(&data);
    let (migrated, _) = resolve_in(&dir, "Etching").expect("converted in place");
    assert_eq!(
        serde_json::to_value(&migrated).unwrap(),
        serde_json::to_value(&stored).unwrap()
    );
    assert!(data.join("backup/1.36.5/workspaces/Etching.json").is_file());

    let _ = std::fs::remove_dir_all(&data);
    let _ = std::fs::remove_dir_all(&into);
}

#[test]
fn a_card_edit_keeps_the_files_of_a_workspace_that_isnt_live() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "card-files");
    let json = dir.join("Lacework.json");
    std::fs::write(&json, plated_v1("Lacework", b"a frame").to_string()).unwrap();
    import_file_in(&dir, &json).unwrap();

    let (mut bundle, _) = resolve_in(&dir, "Lacework").unwrap();
    bundle.meta.author = "Nova".into();
    let tmp = tempfile::tempdir().unwrap();
    let live = scratch(&tmp, "card-files-live");
    assert!(
        store_in(&dir, &bundle, Some(&live)),
        "the old archive has the file"
    );

    let (back, _) = resolve_in(&dir, "Lacework").unwrap();
    assert_eq!(back.meta.author, "Nova");
    let id = &back.assets[0].id;
    assert_eq!(
        roxw::read_asset(&dir.join("Lacework.roxw"), &back, id).unwrap(),
        b"a frame"
    );

    let mut orphan = back.clone();
    orphan.assets[0].sha256 = "00".repeat(32);
    assert!(!store_in(&dir, &orphan, Some(&live)));
    assert!(resolve_in(&dir, "Lacework").is_some());

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&live);
}

#[test]
fn the_folder_migration_converts_once_and_keeps_the_json() {
    let tmp = tempfile::tempdir().unwrap();
    let (data, dir) = scratch_data(&tmp, "migrate-v1");
    let json = dir.join("Lacework.json");
    let text = plated_v1("Lacework", b"a frame").to_string();
    std::fs::write(&json, &text).unwrap();
    std::fs::write(
        dir.join("Plain.json"),
        serde_json::to_string(&v1_bundle("")).unwrap(),
    )
    .unwrap();

    migrate_v1_files_in(&data);

    let names: Vec<String> = saved_in(&dir).into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["Lacework", "Plain"]);
    assert!(!json.exists());
    assert_eq!(
        std::fs::read_to_string(data.join("backup/1.36.5/workspaces/Lacework.json")).unwrap(),
        text
    );
    assert!(data.join("backup/1.36.5/workspaces/Plain.json").is_file());

    let (bundle, _) = resolve_in(&dir, "Lacework").unwrap();
    let id = &bundle.assets[0].id;
    assert_eq!(
        roxw::read_asset(&dir.join("Lacework.roxw"), &bundle, id).unwrap(),
        b"a frame"
    );

    let before = std::fs::read(dir.join("Lacework.roxw")).unwrap();
    migrate_v1_files_in(&data);
    assert_eq!(std::fs::read(dir.join("Lacework.roxw")).unwrap(), before);
    assert_eq!(saved_in(&dir).len(), 2);

    std::fs::write(&json, &text).unwrap();
    migrate_v1_files_in(&data);
    assert_eq!(saved_in(&dir).len(), 2);
    assert!(!json.exists());
    assert!(
        !data
            .join("backup/1.36.5/workspaces/Lacework (2).json")
            .exists(),
        "the same bytes aren't kept twice"
    );

    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn a_filename_collision_survives_the_migration() {
    let tmp = tempfile::tempdir().unwrap();
    let (data, dir) = scratch_data(&tmp, "migrate-v1-collide");
    let mut theirs = named_bundle("Nightfall");
    theirs
        .palette_dark
        .insert("accent".into(), "#111111".into());
    store_in(&dir, &theirs, None);

    let mut mine = v1_bundle("Nightfall");
    mine.palette_dark.insert("accent".into(), "#222222".into());
    std::fs::write(
        dir.join("Nightfall.json"),
        serde_json::to_string(&mine).unwrap(),
    )
    .unwrap();

    migrate_v1_files_in(&data);

    let names: Vec<String> = saved_in(&dir).into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["Nightfall", "Nightfall (2)"]);
    let accent = |name: &str| {
        resolve_in(&dir, name)
            .unwrap()
            .0
            .palette_dark
            .get("accent")
            .cloned()
    };
    assert_eq!(accent("Nightfall").as_deref(), Some("#111111"));
    assert_eq!(accent("Nightfall (2)").as_deref(), Some("#222222"));
    assert!(
        data.join("backup/1.36.5/workspaces/Nightfall.json")
            .is_file()
    );

    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn nothing_converts_when_the_original_has_nowhere_to_go() {
    let tmp = tempfile::tempdir().unwrap();
    let (data, dir) = scratch_data(&tmp, "migrate-v1-blocked");
    let json = dir.join("Lacework.json");
    let text = plated_v1("Lacework", b"a frame").to_string();
    std::fs::write(&json, &text).unwrap();
    std::fs::write(data.join("backup"), "in the way").unwrap();

    migrate_v1_files_in(&data);

    assert_eq!(std::fs::read_to_string(&json).unwrap(), text);
    assert!(saved_in(&dir).is_empty(), "no .roxw without a backup");
    assert_eq!(
        std::fs::read_to_string(data.join("backup")).unwrap(),
        "in the way"
    );
}

#[test]
fn a_folder_among_the_workspaces_stays_where_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let (data, dir) = scratch_data(&tmp, "migrate-v1-folder");
    let old = dir.join("kept");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("Lacework.json"), "not a workspace").unwrap();
    std::fs::write(
        dir.join("Plain.json"),
        serde_json::to_string(&v1_bundle("Plain")).unwrap(),
    )
    .unwrap();

    migrate_v1_files_in(&data);

    assert_eq!(
        std::fs::read_to_string(old.join("Lacework.json")).unwrap(),
        "not a workspace"
    );
    assert!(data.join("backup/1.36.5/workspaces/Plain.json").is_file());
    assert!(!data.join("backup/1.36.5/workspaces/Lacework.json").exists());
}

/// A copy of the folder 1.36.5's own code wrote, stamp included, with a library at the schema it
/// leaves.
fn data_1_36_5(tmp: &tempfile::TempDir) -> (PathBuf, PathBuf) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/data-1.36.5");
    let data = scratch(tmp, "data-1365");
    std::fs::create_dir_all(data.join("workspaces")).unwrap();
    for rel in rox_core::settings::backup::SETTINGS
        .iter()
        .copied()
        .chain([rox_core::settings::stamp::FILE, "workspaces/Etching.json"])
    {
        std::fs::copy(fixture.join(rel), data.join(rel)).unwrap();
    }

    let conn = rox_library::store::open(&data.join("library.db")).unwrap();
    conn.execute_batch(rox_library::store::SCHEMA_1_36_4)
        .unwrap();
    conn.pragma_update(None, "user_version", 31).unwrap();
    (fixture, data)
}

fn library_version(data: &Path) -> i64 {
    let conn = rox_library::store::open(&data.join("library.db")).unwrap();
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap()
}

#[test]
fn a_1_36_5_folder_is_backed_up_before_its_library_steps_on() {
    use crate::startup::adopt::{Shape, classify};

    let tmp = tempfile::tempdir().unwrap();
    let (fixture, data) = data_1_36_5(&tmp);
    assert_eq!(classify(&data), Shape::LastV1);

    // main's order: the backup after the claim, then the library's open in prestart.
    crate::startup::adopt::back_up(&data).unwrap();
    assert_eq!(
        std::fs::read(data.join("backup/1.36.5/settings.json")).unwrap(),
        std::fs::read(fixture.join("settings.json")).unwrap()
    );
    assert_eq!(library_version(&data), 31, "the backup opens no library");

    let conn = rox_library::store::open(&data.join("library.db")).unwrap();
    rox_library::store::init_schema(&conn).unwrap();
    assert_eq!(library_version(&data), rox_library::store::latest_version());
    assert_eq!(
        library_version(&data.join("backup/1.36.5")),
        31,
        "the kept library"
    );
    assert_eq!(
        classify(&data),
        Shape::LastV1,
        "still 1.36.5's until the stamp"
    );
}

#[test]
fn the_1_36_5_folder_is_adopted_with_its_originals_in_backup_v1() {
    use crate::startup::adopt::{Shape, classify};

    let tmp = tempfile::tempdir().unwrap();
    let (fixture, data) = data_1_36_5(&tmp);
    assert_eq!(classify(&data), Shape::LastV1);

    let original = std::fs::read(data.join("library.db")).unwrap();
    crate::startup::adopt::back_up(&data).unwrap();
    migrate_v1_files_in(&data);

    let backup = data.join("backup/1.36.5");
    assert_eq!(std::fs::read(backup.join("library.db")).unwrap(), original);
    for rel in rox_core::settings::backup::SETTINGS
        .iter()
        .copied()
        .chain(["workspaces/Etching.json"])
    {
        assert_eq!(
            std::fs::read(backup.join(rel)).unwrap(),
            std::fs::read(fixture.join(rel)).unwrap(),
            "{rel}"
        );
    }

    let (bundle, _) = resolve_in(&data.join("workspaces"), "Etching").expect("converted");
    let lace = bundle.shaders.iter().find(|s| s.name == "Lace").unwrap();
    assert!(lace.assets[0].data.is_empty());
    assert!(!data.join("workspaces/Etching.json").exists());
}

#[test]
fn a_1_36_5_run_after_adoption_never_touches_the_first_backup() {
    let tmp = tempfile::tempdir().unwrap();
    let (fixture, data) = data_1_36_5(&tmp);
    crate::startup::adopt::back_up(&data).unwrap();
    migrate_v1_files_in(&data);
    let conn = rox_library::store::open(&data.join("library.db")).unwrap();
    rox_library::store::init_schema(&conn).unwrap();
    drop(conn);
    rox_core::settings::stamp::write(&data).unwrap();

    // 1.36.5 again: it saves its settings and a workspace json of the same name, and leaves rox
    // 2's stamp alone.
    std::fs::write(data.join("settings.json"), "{\"language\":\"de\"}").unwrap();
    std::fs::copy(
        fixture.join("workspaces/Etching.json"),
        data.join("workspaces/Etching.json"),
    )
    .unwrap();
    assert_eq!(
        crate::startup::adopt::classify(&data),
        crate::startup::adopt::Shape::Adopted
    );

    crate::startup::adopt::back_up(&data).unwrap();
    migrate_v1_files_in(&data);

    assert_eq!(library_version(&data.join("backup/1.36.5")), 31);
    assert_eq!(
        std::fs::read(data.join("backup/1.36.5/settings.json")).unwrap(),
        std::fs::read(fixture.join("settings.json")).unwrap()
    );
    assert!(
        !data.join("workspaces/Etching.json").exists(),
        "converted again"
    );
    assert_eq!(
        std::fs::read(data.join("backup/1.36.5/workspaces/Etching.json")).unwrap(),
        std::fs::read(fixture.join("workspaces/Etching.json")).unwrap(),
        "the first original stays"
    );
    assert!(
        !data
            .join("backup/1.36.5/workspaces/Etching (2).json")
            .exists(),
        "the same bytes aren't kept twice"
    );

    // A workspace of that name that 1.36.5 changed is kept beside the first.
    std::fs::write(data.join("workspaces/Etching.json"), "{}").unwrap();
    rox_core::settings::backup::take(&data, Path::new("workspaces/Etching.json")).unwrap();
    assert_eq!(
        std::fs::read(data.join("backup/1.36.5/workspaces/Etching (2).json")).unwrap(),
        b"{}"
    );
}

#[test]
fn applying_a_workspace_swaps_its_files_in() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "apply-files");
    let json = dir.join("Lacework.json");
    std::fs::write(&json, plated_v1("Lacework", b"a frame").to_string()).unwrap();
    import_file_in(&dir, &json).unwrap();
    let (bundle, origin) = resolve_in(&dir, "Lacework").unwrap();

    let live = dir.join("assets");
    std::fs::create_dir_all(&live).unwrap();
    std::fs::write(live.join("old.png"), b"the last look").unwrap();
    let staged = dir.join("assets.incoming");
    let mut table = None;
    swap_in_files_with(&staged, &bundle, &origin, |from, assets| {
        std::fs::remove_dir_all(&live).unwrap();
        std::fs::rename(from, &live).unwrap();
        table = Some(assets);
        Ok(())
    })
    .expect("swaps");

    assert_eq!(table.as_deref(), Some(bundle.assets.as_slice()));
    assert!(!live.join("old.png").exists());
    assert_eq!(
        std::fs::read(live.join(&bundle.assets[0].file)).unwrap(),
        b"a frame"
    );

    let mut broken = bundle.clone();
    broken.assets[0].sha256 = "00".repeat(32);
    let failed = swap_in_files_with(&staged, &broken, &origin, |_, _| {
        panic!("a failed stage never swaps")
    });
    assert!(failed.is_err());
    assert!(!staged.exists());

    let (critters, origin) = resolve_in(&dir, "Critters").expect("Critters ships");
    assert_eq!(origin, Origin::Shipped("Critters".into()));
    assert!(!critters.assets.is_empty());
    stage_in(&staged, &critters, &origin).expect("stages");
    for asset in &critters.assets {
        let (bytes, sha256) = asset_store::sha256_file(&staged.join(&asset.file)).unwrap();
        assert_eq!(
            (bytes, sha256.as_str()),
            (asset.bytes, asset.sha256.as_str())
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_look_an_apply_replaces_is_kept_and_taken_back_once() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "previous");
    let assets = dir.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("plate.png"), b"a plate").unwrap();

    let mut s = Settings::default();
    s.look.bundle.name = "Nightfall".into();
    s.look.bundle.meta.updated = "2026-01-02".into();
    s.look
        .bundle
        .palette_dark
        .insert("accent".into(), "#336699".into());
    s.look.bundle.assets = vec![Asset {
        id: "plate".into(),
        file: "plate.png".into(),
        sha256: asset_store::sha256_hex(b"a plate"),
        bytes: 7,
        ..Asset::default()
    }];

    let path = dir.join(PREVIOUS_FILE);
    assert_eq!(
        keep_previous_in(&path, &s, &assets).as_deref(),
        Some("Nightfall")
    );

    let (kept, aside) = take_previous_in(&path).expect("a look is kept");
    assert!(!path.exists(), "taken once");
    assert_eq!(kept.name, "Nightfall");
    assert_eq!(kept.meta.updated, "2026-01-02", "the card isn't restamped");
    assert_eq!(
        kept.palette_dark.get("accent").map(String::as_str),
        Some("#336699")
    );
    assert_eq!(
        roxw::read_asset(&aside, &kept, "plate").unwrap(),
        b"a plate"
    );
    assert!(take_previous_in(&path).is_none());

    std::fs::write(&path, b"an older copy").unwrap();
    std::fs::remove_file(assets.join("plate.png")).unwrap();
    assert!(keep_previous_in(&path, &s, &assets).is_none());
    assert!(!path.exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_very_large_look_is_not_kept_to_restore() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "previous-large");
    let mut s = Settings::default();
    s.look.bundle.name = "Huge".into();
    s.look.bundle.assets = vec![Asset {
        id: "film".into(),
        file: "film.png".into(),
        bytes: PREVIOUS_MAX + 1,
        ..Asset::default()
    }];

    let path = dir.join(PREVIOUS_FILE);
    std::fs::write(&path, b"an older copy").unwrap();
    assert!(keep_previous_in(&path, &s, &dir).is_none());
    assert!(!path.exists(), "the older copy goes too");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_look_edit_shows_only_what_it_changed_over_what_runs() {
    use rox_core::settings::AppearanceBundle;
    use rox_design::palette::Sides;

    let was = AppearanceBundle::default();
    let mut edited = was.clone();
    edited.frame.margin = Sides::all(6.0);

    // The rounding is a slider ahead of its save.
    let mut running = was.frame;
    running.rounding = 9.0;

    let frame = part_laid(Some(&was), &edited, |a| &a.frame, || running).unwrap();
    assert_eq!((frame.margin, frame.rounding), (Sides::all(6.0), 9.0));

    assert!(part_laid(Some(&was), &edited, |a| &a.slider, || was.slider).is_none());
    assert!(!part_moved(Some(&was), &edited, |a| &a.surface_opacity));
    assert!(
        part_moved(None, &edited, |a| &a.surface_opacity),
        "all of it"
    );
}

#[test]
fn an_edited_table_names_the_files_that_dont_match() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "live-assets");
    std::fs::write(dir.join("plate.png"), b"plate").unwrap();
    std::fs::write(dir.join("moved.png"), b"other bytes").unwrap();

    let entry = |file: &str, bytes: &[u8]| Asset {
        id: file.split('.').next().unwrap().to_string(),
        file: file.to_string(),
        sha256: asset_store::sha256_hex(bytes),
        bytes: bytes.len() as u64,
        ..Asset::default()
    };
    let table = [
        entry("plate.png", b"plate"),
        entry("moved.png", b"moved"),
        entry("gone.png", b"gone"),
        entry("../up.png", b"up"),
    ];

    let problems = asset_problems(&dir, &table);
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems.iter().all(|p| !p.contains("plate.png")));
    let _ = std::fs::remove_dir_all(&dir);
}

mod live_watch {
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    use notify_debouncer_full::DebouncedEvent;
    use notify_debouncer_full::notify::event::{
        CreateKind, DataChange, ModifyKind, RemoveKind, RenameMode,
    };
    use notify_debouncer_full::notify::{Event, EventKind};

    use super::super::{Touched, touched_by};

    fn event(kind: EventKind, paths: &[&Path]) -> DebouncedEvent {
        let event = paths.iter().fold(Event::new(kind), |event, path| {
            event.add_path(path.to_path_buf())
        });
        DebouncedEvent::new(event, Instant::now())
    }

    fn files() -> (PathBuf, PathBuf, PathBuf) {
        let dir = Path::new("/nowhere/rox");
        (
            dir.join("workspace.json"),
            dir.join("settings.json"),
            dir.join("settings.json.tmp"),
        )
    }

    fn saved() -> PathBuf {
        Path::new("/nowhere/rox/workspaces").to_path_buf()
    }

    const CORE: Touched = Touched {
        look: false,
        core: true,
        archives: Vec::new(),
    };

    #[test]
    fn a_save_by_rename_touches_the_settings() {
        let saved = saved();
        let (look, core, tmp) = files();
        let renamed = EventKind::Modify(ModifyKind::Name(RenameMode::Both));
        let batch = [
            event(EventKind::Create(CreateKind::File), &[&tmp]),
            event(renamed, &[&tmp, &core]),
        ];

        assert_eq!(touched_by(&batch, &look, &core, &saved), CORE);
    }

    #[test]
    fn a_save_in_place_touches_the_settings() {
        let saved = saved();
        let (look, core, _) = files();
        let written = EventKind::Modify(ModifyKind::Data(DataChange::Content));
        let batch = [event(written, &[&core]), event(written, &[&core])];

        assert_eq!(touched_by(&batch, &look, &core, &saved), CORE);
    }

    #[test]
    fn a_delete_or_another_file_touches_nothing() {
        let saved = saved();
        let (look, core, tmp) = files();
        let batch = [
            event(EventKind::Remove(RemoveKind::File), &[&core]),
            event(EventKind::Create(CreateKind::File), &[&tmp]),
        ];

        assert_eq!(touched_by(&batch, &look, &core, &saved), Touched::default());
    }

    #[test]
    fn a_saved_workspace_is_named_and_a_look_in_the_data_folder_is_not() {
        let saved = saved();
        let (look, core, _) = files();
        let archive = saved.join(format!("Critters.{}", rox_core::settings::roxw::EXT));
        let stray = Path::new("/nowhere/rox").join(format!("x.{}", rox_core::settings::roxw::EXT));
        let written = EventKind::Modify(ModifyKind::Data(DataChange::Content));
        let batch = [event(written, &[&archive]), event(written, &[&stray])];

        let touched = touched_by(&batch, &look, &core, &saved);
        assert_eq!(touched.archives, vec![archive]);
        assert!(!touched.look && !touched.core);
    }
}

mod hand_written {
    use gpui::{App, TestAppContext};
    use rox_core::settings::{self, Settings};

    use super::super::reseed_hand_written;

    /// Edits that change one thing from a base every other key already runs as. The Add-ons address
    /// stays rox's own, since moving it reloads the Add-ons files in the data folder. The language
    /// stays on choices that read as the source locale, so tests running beside these keep their
    /// strings. "System" would follow whatever the machine speaks.
    fn base(cx: &mut App) -> Settings {
        let base = edited(&Settings::default(), |s| {
            s.language = Some(rox_i18n::SOURCE_LOCALE.to_string());
        });
        // Every key differs from this one, so each is brought to the base.
        let other = edited(&base, |s| {
            s.language = None;
            s.tempo_analysis = !s.tempo_analysis;
            s.acoustic_analysis = !s.acoustic_analysis;
            s.acoustic_model.clear();
        });
        reseed_hand_written(&other, &base, cx);
        base
    }

    fn edited(from: &Settings, change: impl FnOnce(&mut Settings)) -> Settings {
        let mut edited = from.clone();
        change(&mut edited);
        edited
    }

    fn applies(before: &Settings, after: &Settings, key: &str, cx: &mut App) -> bool {
        let applied = reseed_hand_written(before, after, cx);
        assert!(applied.len() <= 1, "{applied:?}");
        applied.contains(&key)
    }

    // One test, since what runs is process-wide and two tests would race over it.
    #[gpui::test]
    fn a_hand_edit_applies_each_setting_once(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let base = base(cx);

            let on = edited(&base, |s| s.tempo_analysis = !s.tempo_analysis);
            assert!(applies(&base, &on, "tempo_analysis", cx));
            assert_eq!(settings::tempo_analysis(), on.tempo_analysis);
            assert!(!applies(&base, &on, "tempo_analysis", cx));
            assert!(applies(&on, &base, "tempo_analysis", cx));

            let switched = cx.default_global::<settings::LanguageSwitch>().0;
            let english = edited(&base, |s| s.language = Some("en".to_string()));
            assert!(applies(&base, &english, "language", cx));
            assert_eq!(
                cx.default_global::<settings::LanguageSwitch>().0,
                switched + 1
            );
            assert!(!applies(&base, &english, "language", cx));
            assert!(applies(&english, &base, "language", cx));

            let analysing = edited(&base, |s| s.acoustic_analysis = !s.acoustic_analysis);
            assert!(applies(&base, &analysing, "acoustic_analysis", cx));
            assert_eq!(settings::acoustic_analysis(), analysing.acoustic_analysis);
            assert!(!applies(&base, &analysing, "acoustic_analysis", cx));
            assert!(applies(&analysing, &base, "acoustic_analysis", cx));
        });
    }
}

mod playback {
    use rox_core::settings::{GainModeSetting, ReplayGainSave, Settings};

    use super::super::Playback;

    type Edit = fn(&mut Settings);

    #[test]
    fn each_playback_value_is_seen_changing_alone() {
        let base = Settings::default();
        let edits: [(Playback, Edit); 13] = [
            (Playback::GainMode, |s| {
                s.replay_gain.mode = GainModeSetting::Album
            }),
            (Playback::GainPreamp, |s| s.replay_gain.preamp_db += 1.0),
            (Playback::GainFallback, |s| s.replay_gain.fallback_db += 1.0),
            (Playback::GainSave, |s| {
                s.replay_gain.save = ReplayGainSave::Tags
            }),
            (Playback::GainAuto, |s| {
                s.replay_gain.auto = !s.replay_gain.auto
            }),
            (Playback::Crossfade, |s| s.crossfade_secs += 1.0),
            (Playback::CrossfadeAlbums, |s| {
                s.crossfade_albums = !s.crossfade_albums
            }),
            (Playback::Speed, |s| s.speed += 0.25),
            (Playback::KeepPitch, |s| {
                s.speed_keep_pitch = !s.speed_keep_pitch
            }),
            (Playback::Pitch, |s| s.pitch += 1.0),
            (Playback::Step, |s| s.step_ms += 1.0),
            (Playback::StepPreview, |s| s.step_preview_ms += 1.0),
            (Playback::LiveBuffer, |s| s.live_buffer_secs += 1),
        ];
        assert_eq!(edits.len(), Playback::ALL.len());

        for (value, edit) in edits {
            let mut edited = base.clone();
            edit(&mut edited);

            let seen: Vec<Playback> = Playback::ALL
                .into_iter()
                .filter(|playback| playback.differs(&base, &edited))
                .collect();
            assert_eq!(seen, vec![value]);
        }
    }
}

/// Every key of `saved` that `written` holds has the same value there, the named sort
/// aside, and what `written` leaves out is a default: reading it back writes it again.
fn kept(saved: &serde_json::Value, written: &serde_json::Value) {
    for (key, value) in saved.as_object().unwrap() {
        if let Some(wrote) = written.get(key) {
            assert_eq!(wrote, value, "{key}");
        }
    }

    let again: rox_panels::grid::GridConfig = serde_json::from_value(written.clone()).unwrap();
    assert_eq!(&serde_json::to_value(&again).unwrap(), written);
}

#[test]
fn a_shipped_album_grid_opens_in_the_order_it_saved_with_its_config_kept() {
    use rox_panels::grid::GridConfig;

    let mut seen = 0;
    for (stem, bytes) in assets::shipped_workspaces() {
        let mut bundle: serde_json::Value = serde_json::from_slice(&bytes).unwrap();

        panels_named(&mut bundle, "album grid", &mut |saved| {
            let config: GridConfig =
                serde_json::from_value(saved.clone()).unwrap_or_else(|err| panic!("{stem}: {err}"));
            let written = serde_json::to_value(&config).unwrap();

            // A shelf saves the order it shows; every other grid opens in base order.
            match saved.get("order") {
                Some(order) => {
                    assert!(!config.order.is_base(), "{stem}");
                    assert_eq!(written.get("order"), Some(order), "{stem}");
                }

                None => {
                    assert!(config.order.is_base(), "{stem}");
                    assert!(written.get("order").is_none(), "{stem}");
                }
            }

            kept(saved, &written);
            seen += 1;
        });
    }

    assert!(seen > 0, "a shipped workspace holds an album grid");
}

#[test]
fn an_archive_holding_a_named_grid_sort_opens_with_that_order() {
    use rox_library::order::Order;
    use rox_library::projection::SortKey;
    use rox_panels::grid::GridConfig;

    let (_, bytes) = assets::shipped_workspaces()
        .into_iter()
        .find(|(stem, _)| stem == "Default")
        .unwrap();
    let mut saved: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let mut configs = Vec::new();
    panels_named(&mut saved, "album grid", &mut |config| {
        config["sort"] = "added".into();
        configs.push(config.clone());
    });
    assert!(!configs.is_empty());

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "grid-sort");
    let archive = dir.join("Saved.roxw");
    let bundle: WorkspaceBundle = serde_json::from_value(saved).unwrap();
    roxw::write(&archive, &bundle, &dir).unwrap();

    let mut opened = serde_json::to_value(roxw::read_bundle(&archive).unwrap()).unwrap();
    let mut read = Vec::new();
    panels_named(&mut opened, "album grid", &mut |config| {
        read.push(config.clone())
    });
    assert_eq!(read, configs, "the archive hands the config back as saved");

    for saved in read {
        let config: GridConfig = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(config.order, Order::by(SortKey::Added, true));

        let written = serde_json::to_value(&config).unwrap();
        assert!(written.get("sort").is_none());
        kept(&saved, &written);

        let again: GridConfig = serde_json::from_value(written).unwrap();
        assert_eq!(again.order, config.order);
    }
}

/// Every panel named `name` under `node`, as its saved config.
fn panels_named(
    node: &mut serde_json::Value,
    name: &str,
    visit: &mut dyn FnMut(&mut serde_json::Value),
) {
    match node {
        serde_json::Value::Object(map) => {
            if map.get("panel_name").and_then(|held| held.as_str()) == Some(name) {
                visit(&mut map["info"]["panel"]);
            }
            map.values_mut()
                .for_each(|value| panels_named(value, name, visit));
        }

        serde_json::Value::Array(values) => {
            values
                .iter_mut()
                .for_each(|value| panels_named(value, name, visit));
        }

        _ => {}
    }
}

/// Whether two saved values are the same, a number being the same within what an `f32`
/// keeps of it: a config holds its fractions as `f32` and a file as written decimals.
fn alike(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    use serde_json::Value;

    match (a, b) {
        (Value::Number(a), Value::Number(b)) => match (a.as_f64(), b.as_f64()) {
            (Some(a), Some(b)) => (a - b).abs() <= 1e-6 * a.abs().max(1.),

            _ => a == b,
        },

        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| alike(a, b))
        }

        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, a)| b.get(key).is_some_and(|b| alike(a, b)))
        }

        _ => a == b,
    }
}

/// What the library table writes for `saved`, and a check that the written config reads
/// back as itself.
fn library_written(saved: &serde_json::Value, stem: &str) -> serde_json::Value {
    use rox_panels::library::LibraryConfig;

    let config: LibraryConfig =
        serde_json::from_value(saved.clone()).unwrap_or_else(|err| panic!("{stem}: {err}"));
    let written = serde_json::to_value(config.folded()).unwrap();

    let again: LibraryConfig = serde_json::from_value(written.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(again.folded()).unwrap(),
        written,
        "{stem}"
    );

    written
}

#[test]
fn every_shipped_library_table_opens_unsorted_under_its_saved_headings() {
    let mut seen = Vec::new();
    for (stem, bytes) in assets::shipped_workspaces() {
        let mut bundle: serde_json::Value = serde_json::from_slice(&bytes).unwrap();

        panels_named(&mut bundle, "library", &mut |saved| {
            let written = library_written(saved, &stem);

            assert!(
                written.get("orders").is_none(),
                "{stem}: a shipped table sorts by nothing"
            );
            assert!(written.get("similar").is_none(), "{stem}");

            for (key, value) in saved.as_object().unwrap() {
                match written.get(key) {
                    Some(wrote) => assert!(alike(wrote, value), "{stem}: {key} reads {wrote}"),

                    None => assert!(
                        matches!(key.as_str(), "sort_key" | "sort_desc"),
                        "{stem}: {key} is written back"
                    ),
                }
            }
            assert_eq!(saved["sort_key"], serde_json::Value::Null, "{stem}");

            seen.push(stem.clone());
        });
    }
    seen.sort();

    assert_eq!(
        seen,
        [
            "CaTRoX",
            "Critters",
            "Default",
            "Default",
            "Diffuse",
            "Evergreen",
            "Evergreen",
            "Evergreen",
            "Foobar",
            "Llama",
            "Metro",
            "Metro",
            "Metro",
            "Phosphor"
        ]
    );
}

#[test]
fn the_sort_button_shows_in_the_shipped_panels_that_have_a_row_for_it() {
    let mut shown = Vec::new();
    for (stem, bytes) in assets::shipped_workspaces() {
        let mut bundle: serde_json::Value = serde_json::from_slice(&bytes).unwrap();

        for name in [
            "album grid",
            "art view",
            "artist grid",
            "genre grid",
            "library",
        ] {
            panels_named(&mut bundle, name, &mut |saved| {
                let on = match name {
                    "album grid" => {
                        serde_json::from_value::<rox_panels::grid::GridConfig>(saved.clone())
                            .unwrap()
                            .sort_button
                    }

                    "art view" => {
                        serde_json::from_value::<rox_panels::art::ArtConfig>(saved.clone())
                            .unwrap()
                            .sort_button
                    }

                    "artist grid" => {
                        serde_json::from_value::<rox_panels::artist_grid::ArtistGridConfig>(
                            saved.clone(),
                        )
                        .unwrap()
                        .sort_button
                    }

                    "genre grid" => {
                        serde_json::from_value::<rox_panels::genre_grid::GenreGridConfig>(
                            saved.clone(),
                        )
                        .unwrap()
                        .sort_button
                    }

                    _ => {
                        serde_json::from_value::<rox_panels::library::LibraryConfig>(saved.clone())
                            .unwrap()
                            .sort_button
                    }
                };

                shown.push((stem.clone(), name, on));
            });
        }
    }
    shown.sort();

    let expected = [
        ("CaTRoX", "library", false),
        ("Critters", "art view", false),
        ("Critters", "library", false),
        ("Default", "album grid", false),
        ("Default", "art view", false),
        ("Default", "library", false),
        ("Default", "library", true),
        ("Diffuse", "library", true),
        ("Evergreen", "album grid", false),
        ("Evergreen", "album grid", false),
        ("Evergreen", "album grid", false),
        ("Evergreen", "artist grid", false),
        ("Evergreen", "library", false),
        ("Evergreen", "library", false),
        ("Evergreen", "library", false),
        ("Foobar", "library", false),
        ("Llama", "library", false),
        ("Metro", "album grid", true),
        ("Metro", "artist grid", true),
        ("Metro", "genre grid", true),
        ("Metro", "library", true),
        ("Metro", "library", true),
        ("Metro", "library", true),
        ("Phosphor", "library", false),
    ];
    let shown: Vec<(&str, &str, bool)> = shown
        .iter()
        .map(|(stem, name, on)| (stem.as_str(), *name, *on))
        .collect();
    assert_eq!(shown, expected);
}

#[test]
fn an_archive_holding_a_column_sort_opens_with_the_order_it_folds_to() {
    let (_, bytes) = assets::shipped_workspaces()
        .into_iter()
        .find(|(stem, _)| stem == "Default")
        .unwrap();

    // Under album headings a sort by year keeps each album whole, and one by title
    // scatters them.
    for (column, descending, headers, orders) in [
        (
            "year",
            true,
            "expanded",
            serde_json::json!({"album": [{"key": "Year", "descending": true}]}),
        ),
        (
            "title",
            false,
            "off",
            serde_json::json!({"track": [{"key": "Title"}]}),
        ),
    ] {
        let mut saved: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let mut configs = Vec::new();
        panels_named(&mut saved, "library", &mut |config| {
            config["sort_key"] = column.into();
            config["sort_desc"] = descending.into();
            configs.push(config.clone());
        });
        assert_eq!(configs.len(), 2);

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "table-sort");
        let archive = dir.join("Saved.roxw");
        let bundle: WorkspaceBundle = serde_json::from_value(saved).unwrap();
        roxw::write(&archive, &bundle, &dir).unwrap();

        let mut opened = serde_json::to_value(roxw::read_bundle(&archive).unwrap()).unwrap();
        let mut read = Vec::new();
        panels_named(&mut opened, "library", &mut |config| {
            read.push(config.clone())
        });
        assert_eq!(read, configs, "the archive hands the config back as saved");

        let written = library_written(&read[0], column);
        assert_eq!(written["headers"], headers, "{column}");
        assert_eq!(written["orders"], orders, "{column}");
        assert_eq!(written["group_by"], "album", "{column}");
        assert!(written.get("sort_key").is_none(), "{column}");
        assert!(written.get("sort_desc").is_none(), "{column}");
    }
}

/// A look whose source browser remembers an order for a typed search.
fn browsing() -> Settings {
    let mut s = Settings::default();
    s.look.bundle.name = "Browsing".into();
    s.look.layout = Some(serde_json::json!({
        "panel_name": "source browser",
        "info": { "panel": {
            "source": "plugin:tones",
            "orders": [{ "source": "plugin:tones", "search": "something typed" }],
        }},
    }));
    s
}

fn holds_places(bundle: &WorkspaceBundle) -> bool {
    bundle
        .layouts
        .iter()
        .any(|layout| layout.dump.to_string().contains("something typed"))
}

fn png() -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbaImage::new(4, 4)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

#[test]
fn a_saved_workspace_and_the_look_kept_to_restore_hold_the_places_browsed() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "places-kept");
    let s = browsing();

    assert!(store_in(&dir, &snapshot_in(&dir, "Browsing", &s), None));
    let (saved, _) = resolve_in(&dir, "Browsing").expect("the workspace is saved");
    assert!(holds_places(&saved), "a switch back finds them");

    let path = dir.join(PREVIOUS_FILE);
    assert!(keep_previous_in(&path, &s, &dir).is_some());
    let (kept, _) = take_previous_in(&path).expect("a look is kept");
    assert!(holds_places(&kept), "taking the old look back finds them");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_exported_workspace_leaves_the_places_browsed_behind() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "places-export");
    assert!(store_in(
        &dir,
        &snapshot_in(&dir, "Browsing", &browsing()),
        None
    ));
    let saved = dir.join(file_name("Browsing"));
    let origin = Origin::Saved(saved.clone());

    let copied = dir.join("copied.roxw");
    export_to("Browsing", &origin, &copied, None, Vec::new()).expect("it exports");
    let out = roxw::read_bundle(&copied).unwrap();
    assert!(!holds_places(&out));
    assert!(out.layouts[0].dump.to_string().contains("plugin:tones"));

    let picture = Preview {
        file: "previews/look.png".into(),
        ..Preview::default()
    };
    let pictured = dir.join("pictured.roxw");
    export_to("Browsing", &origin, &pictured, None, vec![(picture, png())]).expect("it exports");
    let out = roxw::read_bundle(&pictured).unwrap();
    assert!(!holds_places(&out));
    assert_eq!(out.meta.previews.len(), 1);

    // Under other details, with the pictures it already had.
    let details = Details {
        name: "Shared".into(),
        meta: WorkspaceMeta {
            description: "For a wide window".into(),
            ..WorkspaceMeta::default()
        },
        ..Details::default()
    };
    let shared = dir.join("shared.roxw");
    let from = Origin::Saved(pictured.clone());
    export_to("Browsing", &from, &shared, Some(&details), Vec::new()).expect("it exports");
    let out = roxw::read_bundle(&shared).unwrap();
    assert_eq!(out.name, "Shared");
    assert_eq!(out.meta.description, "For a wide window");
    assert!(!out.meta.created.is_empty(), "the dates stay");
    assert_eq!(out.meta.previews.len(), 1);

    let (still, _) = resolve_in(&dir, "Browsing").unwrap();
    assert!(holds_places(&still), "the saved file keeps them");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn saving_details_changes_nothing_else_in_the_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "details");
    let assets = dir.join("live-assets");
    std::fs::create_dir_all(&assets).unwrap();
    assert!(store_in(
        &dir,
        &snapshot_in(&dir, "Browsing", &browsing()),
        None
    ));
    let picture = Preview {
        file: "previews/look.png".into(),
        ..Preview::default()
    };
    picture_in(&dir, "Browsing", vec![(picture, png())]).unwrap();
    let (before, _) = resolve_in(&dir, "Browsing").unwrap();

    let meta = WorkspaceMeta {
        author: "Someone".into(),
        license: "CC0".into(),
        ..WorkspaceMeta::default()
    };
    assert!(save_details_in(&dir, &assets, "Browsing", &meta));

    let (after, origin) = resolve_in(&dir, "Browsing").unwrap();
    assert_eq!(after.meta.author, "Someone");
    assert_eq!(after.meta.license, "CC0");
    assert_eq!(after.meta.created, before.meta.created);
    assert_eq!(after.meta.previews, before.meta.previews);
    assert_eq!(after.meta.previews.len(), 1);
    assert_eq!(after.layouts[0].dump, before.layouts[0].dump);
    assert!(matches!(origin, Origin::Saved(_)));

    // A shipped workspace has no copy to change, and doesn't get one.
    assert!(!save_details_in(&dir, &assets, "Evergreen", &meta));
    assert!(matches!(
        resolve_in(&dir, "Evergreen"),
        Some((_, Origin::Shipped(_)))
    ));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn exporting_the_running_look_takes_what_the_saved_copy_lacks() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "running-export");
    let assets = dir.join("live-assets");
    std::fs::create_dir_all(&assets).unwrap();

    let mut s = browsing();
    assert!(store_in(&dir, &snapshot_in(&dir, "Browsing", &s), None));
    let saved = std::fs::read(dir.join(file_name("Browsing"))).unwrap();

    // Changed since: a file only the live asset folder has, and another panel.
    let bytes = png();
    std::fs::write(assets.join("frame.png"), &bytes).unwrap();
    s.look.bundle.assets.push(Asset {
        id: "frame".into(),
        file: "frame.png".into(),
        bytes: bytes.len() as u64,
        sha256: asset_store::sha256_hex(&bytes),
        ..Asset::default()
    });
    s.look.layout.as_mut().unwrap()["info"]["panel"]["source"] = "plugin:chimes".into();

    let running = snapshot_in(&dir, "Browsing", &s);
    let to = dir.join("out.roxw");
    let mut meta = running.meta.clone();
    meta.author = "Someone".into();
    let details = Details {
        name: "Shared".into(),
        meta,
        ..Details::default()
    };
    export_running_in(&dir, &assets, running, &to, &details, Vec::new()).expect("it exports");

    let out = roxw::read_bundle(&to).unwrap();
    assert_eq!(out.name, "Shared");
    assert_eq!(out.meta.author, "Someone");
    assert!(out.layouts[0].dump.to_string().contains("plugin:chimes"));
    assert!(!holds_places(&out));
    assert_eq!(roxw::read_asset(&to, &out, "frame").unwrap(), bytes);
    assert_eq!(
        std::fs::read(dir.join(file_name("Browsing"))).unwrap(),
        saved,
        "the saved copy stays as it was"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_fork_credits_its_source_and_takes_none_of_its_details() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "fork-export");
    let (shipped, origin) = resolve_in(&dir, "Evergreen").unwrap();
    assert!(!shipped.meta.description.is_empty());

    let details = Details {
        name: "Mossy".into(),
        meta: WorkspaceMeta {
            author: "Sam".into(),
            ..WorkspaceMeta::default()
        },
        forked: true,
        ..Details::default()
    };
    let to = dir.join("fork.roxw");
    export_to("Evergreen", &origin, &to, Some(&details), Vec::new()).expect("it exports");

    let out = roxw::read_bundle(&to).unwrap();
    assert_eq!(out.name, "Mossy");
    assert_eq!(out.meta.author, "Sam");
    assert!(out.meta.description.is_empty());
    assert_eq!(out.meta.created, settings::local_today());
    let source = out.meta.forked_from.expect("it names its source");
    assert_eq!(source.name, "Evergreen");
    assert_eq!(source.author, shipped.meta.author);

    // The look on screen the same way, with the picture taken for it.
    let assets = dir.join("live-assets");
    std::fs::create_dir_all(&assets).unwrap();
    let mut running = snapshot_in(&dir, "Evergreen", &browsing());
    running.meta = shipped.meta.clone();
    let picture = Preview {
        file: "previews/look.png".into(),
        ..Preview::default()
    };
    export_running_in(
        &dir,
        &assets,
        running,
        &to,
        &details,
        vec![(picture, png())],
    )
    .expect("it exports");
    let out = roxw::read_bundle(&to).unwrap();
    assert!(out.meta.description.is_empty());
    assert_eq!(out.meta.forked_from.unwrap().name, "Evergreen");
    assert_eq!(out.meta.previews.len(), 1);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_picture_taken_at_a_save_replaces_the_ones_the_archive_had() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "save-picture");
    assert!(store_in(&dir, &named_bundle("Pictured"), None));
    let saved = dir.join(file_name("Pictured"));

    let picture = |file: &str| Preview {
        file: file.into(),
        ..Preview::default()
    };
    picture_in(&dir, "Pictured", vec![(picture("previews/old.png"), png())]).expect("it packs");
    picture_in(
        &dir,
        "Pictured",
        vec![(picture("previews/dark.png"), png())],
    )
    .expect("it packs");

    let out = roxw::read_bundle(&saved).unwrap();
    let files: Vec<&str> = out
        .meta
        .previews
        .iter()
        .map(|held| held.file.as_str())
        .collect();
    assert_eq!(files, ["previews/dark.png"]);

    let set = crate::previews::Set::of_workspace(&dir, "Pictured").expect("it carries a picture");
    assert_eq!(set.read(set.first()).unwrap(), png());

    // No capture leaves the archive alone.
    let before = std::fs::read(&saved).unwrap();
    picture_in(&dir, "Pictured", Vec::new()).expect("nothing to do");
    assert_eq!(std::fs::read(&saved).unwrap(), before);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_saved_workspace_with_no_places_is_exported_as_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "places-none");
    assert!(store_in(&dir, &named_bundle("Plain"), None));
    let saved = dir.join(file_name("Plain"));

    let copied = dir.join("copied.roxw");
    export_to(
        "Plain",
        &Origin::Saved(saved.clone()),
        &copied,
        None,
        Vec::new(),
    )
    .expect("it exports");
    assert_eq!(
        std::fs::read(&copied).unwrap(),
        std::fs::read(&saved).unwrap()
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// Every "folder tree" panel config in `value`, however deep.
fn tree_configs(value: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
    match value {
        serde_json::Value::Object(map) => {
            if map.get("panel_name").and_then(|name| name.as_str()) == Some("folder tree")
                && let Some(config) = map.get("info").and_then(|info| info.get("panel"))
            {
                out.push(config.clone());
            }
            map.values().for_each(|child| tree_configs(child, out));
        }
        serde_json::Value::Array(items) => items.iter().for_each(|item| tree_configs(item, out)),
        _ => {}
    }
}

#[test]
fn every_shipped_tree_opens_by_file_name() {
    let mut configs = Vec::new();
    for shipped in shipped_bundles() {
        for layout in &shipped.bundle.layouts {
            tree_configs(&layout.dump, &mut configs);
        }
    }
    assert!(!configs.is_empty(), "some shipped workspace holds a tree");

    let by_name = rox_library::order::Order::by(rox_library::projection::SortKey::FileName, false);
    for config in configs {
        let tree: rox_panels::folder_tree::FolderTreeConfig =
            serde_json::from_value(config).unwrap();
        assert_eq!(tree.order, by_name);
    }
}

#[test]
fn a_staged_canvas_saved_before_pivots_writes_back_what_it_read() {
    let (_, canvas) = staged();
    let state: rox_canvas::CanvasState = serde_json::from_value(canvas.clone()).unwrap();

    state.walk(&mut |item, _| assert_eq!(item.place.pivot(), [0.5, 0.5], "{}", item.id));

    let written = serde_json::to_string(&state).unwrap();
    assert!(!written.contains("\"pivot\""));
    let again: rox_canvas::CanvasState = serde_json::from_str(&written).unwrap();
    assert_eq!(serde_json::to_string(&again).unwrap(), written);
}

#[test]
fn every_shipped_layout_without_the_systems_frame_can_be_closed() {
    for (stem, bytes) in rox_design::assets::shipped_workspaces() {
        let bundle: WorkspaceBundle = serde_json::from_slice(&bytes).unwrap();
        // A menu bar that's always there has the buttons a layout lacks.
        if bundle.appearance.os_decorations || !bundle.appearance.hide_menubar {
            continue;
        }

        // Mini layouts are left out: Metro's has none, and its menu bar slides in on Alt.
        let mini = bundle.mini_layout.as_deref();
        for layout in &bundle.layouts {
            if mini == Some(layout.name.as_str()) {
                continue;
            }

            let dump = serde_json::to_string(&layout.dump).unwrap();
            assert!(
                dump.contains(r#""panel_name":"window controls""#),
                "{stem}: {} has no window buttons",
                layout.name
            );
        }
    }
}
