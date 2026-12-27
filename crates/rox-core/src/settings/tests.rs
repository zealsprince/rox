use super::*;

#[test]
fn reduce_motion_follows_the_system_only_where_the_platform_reports() {
    assert!(resolve_reduce_motion(ReduceMotion::On, false));
    assert!(!resolve_reduce_motion(ReduceMotion::Off, true));
    assert_eq!(
        resolve_reduce_motion(ReduceMotion::System, true),
        SYSTEM_REPORTS_MOTION
    );
    assert!(!resolve_reduce_motion(ReduceMotion::System, false));
}

#[test]
fn reduce_motion_lands_a_transition_in_its_first_frame() {
    let second = std::time::Duration::from_secs(1);
    assert_eq!(progress(std::time::Duration::ZERO, 1.0, true), 1.0);
    assert_eq!(progress(std::time::Duration::ZERO, 1.0, false), 0.0);
    assert_eq!(progress(second / 2, 1.0, false), 0.5);
    assert_eq!(progress(second * 3, 1.0, false), 1.0);
    assert_eq!(progress(std::time::Duration::ZERO, 0.0, false), 1.0);
}

#[test]
fn reduce_motion_saves_by_name_and_a_stray_value_reads_as_the_default() {
    let saved = serde_json::to_value(Settings {
        reduce_motion: ReduceMotion::On,
        ..Settings::default()
    })
    .expect("settings serialize");
    assert_eq!(saved["reduce_motion"], "on");

    let read: Settings =
        serde_json::from_value(serde_json::json!({ "reduce_motion": "sometimes" }))
            .expect("a stray value doesn't fail the file");
    assert_eq!(read.reduce_motion, ReduceMotion::System);
}

#[test]
fn rating_style_saves_by_name_and_an_older_file_reads_as_it_did() {
    for (style, name) in [
        (RatingStyle::Stars, "stars"),
        (RatingStyle::HalfStars, "halfstars"),
        (RatingStyle::Numeric, "numeric"),
    ] {
        let saved = serde_json::to_value(AppearanceBundle {
            rating_style: style,
            ..AppearanceBundle::default()
        })
        .unwrap();
        assert_eq!(saved["rating_style"], name);

        let read: AppearanceBundle =
            serde_json::from_value(serde_json::json!({ "rating_style": name })).unwrap();
        assert!(read.rating_style == style, "{name}");
    }
}

#[test]
fn an_older_addons_address_becomes_the_only_listing() {
    let read = |json: serde_json::Value| -> Settings {
        let mut settings: Settings = serde_json::from_value(json).unwrap();
        settings.fold_legacy_addons();
        settings
    };

    let moved = read(serde_json::json!({ "addons_origin": "https://addons.example" }));
    assert_eq!(moved.addons_listings, ["https://addons.example"]);

    for own in [
        serde_json::json!({ "addons_origin": "" }),
        serde_json::json!({ "addons_origin": "  " }),
        serde_json::json!({}),
    ] {
        assert_eq!(read(own).addons_listings, [ADDONS_ORIGIN]);
    }

    let saved = serde_json::to_value(&moved).unwrap();
    assert!(saved.get("addons_origin").is_none());
    assert_eq!(
        saved["addons_listings"],
        serde_json::json!(["https://addons.example"])
    );

    let none = read(serde_json::json!({ "addons_listings": [] }));
    assert!(none.addons_listings.is_empty());
    assert_eq!(
        serde_json::to_value(&none).unwrap()["addons_listings"],
        serde_json::json!([])
    );

    let edited = Settings::from_edit(r#"{ "addons_origin": "https://addons.example" }"#).unwrap();
    assert_eq!(edited.addons_listings, ["https://addons.example"]);
}

#[test]
fn nothing_from_a_link_on_is_a_flag() {
    let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();

    assert_eq!(
        flags_before_link(args(&[
            "--portable",
            "ROX://install/x",
            "--fresh",
            "--portable"
        ])),
        args(&["--portable"])
    );
    assert_eq!(flags_before_link(args(&["--fresh"])), args(&["--fresh"]));
    assert!(flags_before_link(args(&["rox://x", "--new-instance"])).is_empty());
}

fn scratch(tmp: &tempfile::TempDir, tag: &str) -> PathBuf {
    let dir = tmp
        .path()
        .join(format!("rox-portable-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(unix)]
#[test]
fn a_link_planted_at_the_json_temp_name_is_not_followed() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "json-link");
    let path = dir.join("settings.json");
    let target = dir.join("target");
    std::fs::write(&target, b"not yours").unwrap();
    std::os::unix::fs::symlink(&target, path.with_extension("json.tmp")).unwrap();

    assert!(write_json(&path, &serde_json::json!({ "a": 1 }), "test"));

    assert_eq!(std::fs::read(&target).unwrap(), b"not yours");
    let back: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(back, serde_json::json!({ "a": 1 }));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_stale_json_temp_file_is_replaced() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "json-stale");
    let path = dir.join("settings.json");
    std::fs::write(path.with_extension("json.tmp"), b"{ \"half\": ").unwrap();

    assert!(write_json(&path, &serde_json::json!({ "a": 1 }), "test"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\n  \"a\": 1\n}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn program_folders_split_like_path_and_drop_empty_entries() {
    let joined = std::env::join_paths(["/opt/homebrew/bin", "", " /usr/local/bin "]).unwrap();
    let text = format!("  {}  ", joined.to_str().unwrap());

    assert_eq!(
        split_folders(&text),
        [
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin")
        ]
    );
    assert!(split_folders("   ").is_empty());
}

#[test]
fn portable_takes_a_writable_exe_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "writable");
    let (chosen, portable) = choose_data_dir(true, Some(&dir));
    assert!(portable);
    assert_eq!(chosen, dir.join(PORTABLE_DATA));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_stock_run_ignores_the_exe_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "stock");
    let (chosen, portable) = choose_data_dir(false, Some(&dir));
    assert!(!portable);
    assert!(!chosen.starts_with(&dir));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn portable_falls_back_when_the_exe_folder_is_read_only() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "readonly");
    let original = std::fs::metadata(&dir).unwrap().permissions();
    let mut perms = original.clone();
    perms.set_readonly(true);
    std::fs::set_permissions(&dir, perms).unwrap();

    if dir_writable(&dir) {
        let _ = std::fs::set_permissions(&dir, original);
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }

    let (chosen, portable) = choose_data_dir(true, Some(&dir));
    assert!(!portable);
    assert!(!chosen.starts_with(&dir));

    let _ = std::fs::set_permissions(&dir, original);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn portable_without_an_exe_folder_falls_back() {
    let (_, portable) = choose_data_dir(true, None);
    assert!(!portable);
}

#[test]
fn milkdrop_picker_state_reads_size_only_entry() {
    let state: MilkdropPickerWindowState =
        serde_json::from_str(r#"{"width": 560.0, "height": 640.0}"#).unwrap();
    assert_eq!(state.width, 560.0);
    assert_eq!(state.height, 640.0);
    assert!(!state.favorites_only);
    assert!(state.nested);
}

#[test]
fn the_icons_window_opens_as_a_list_until_it_was_left_as_a_grid() {
    let state: IconsWindowState =
        serde_json::from_str(r#"{"width": 640.0, "height": 600.0}"#).unwrap();
    assert_eq!(state.view, IconsView::List);

    let state: IconsWindowState = serde_json::from_str(r#"{"view": "grid"}"#).unwrap();
    assert_eq!(state.view, IconsView::Grid);

    let windows: WindowsState = serde_json::from_str(r#"{"icons": {"view": "tiles"}}"#).unwrap();
    assert!(
        windows.icons.is_none(),
        "an unknown view reads as no saved state"
    );

    let windows: WindowsState = serde_json::from_str(r#"{"assets": "grid"}"#).unwrap();
    assert_eq!(windows.assets, IconsView::Grid);
    let windows: WindowsState = serde_json::from_str(r#"{"assets": "tiles"}"#).unwrap();
    assert_eq!(windows.assets, IconsView::List);
}

#[test]
fn the_tag_editors_column_order_round_trips() {
    let older: WindowsState =
        serde_json::from_str(r#"{"tag_editor": {"width": 900.0, "columns": [220.0]}}"#).unwrap();
    let mut state = older.tag_editor.expect("the older state reads");
    assert_eq!(state.columns, [220.0]);
    assert!(state.column_order.is_empty());

    state.column_order = vec!["title".to_owned(), "tag:MOOD".to_owned(), "file".to_owned()];
    let json = serde_json::to_string(&state).unwrap();
    let back: TagEditorState = serde_json::from_str(&json).unwrap();
    assert_eq!(back.column_order, state.column_order);
}

fn dressed() -> Settings {
    let mut src = Settings {
        theme: Theme::Light,
        app_font_size: 20.0,
        ..Default::default()
    };
    let look = &mut src.look.bundle;
    look.primary_layout = Some("one".into());
    look.palette_dark.insert("accent".into(), "#336699".into());
    look.palette_light.insert("accent".into(), "#663399".into());
    look.layouts.push(NamedLayout {
        name: "one".into(),
        dump: serde_json::json!({ "k": "v" }),
        size: None,
    });
    look.appearance.surface_opacity = 0.5;
    look.appearance.frame = Frame {
        margin: Sides::all(4.0),
        padding: Sides::all(8.0),
        rounding: 12.0,
        border: Sides::all(1.0),
    };
    look.appearance.art_theming = true;
    look.appearance.keep_theme = true;
    look.appearance.rating_style = RatingStyle::Numeric;
    look.appearance.rating_dots = true;
    look.appearance.hide_menubar = true;
    src
}

#[test]
fn workspace_bundle_roundtrips() {
    let src = dressed();
    let bundle = WorkspaceBundle::from_settings("mine".into(), &src);
    let json = serde_json::to_string(&bundle).unwrap();
    let back: WorkspaceBundle = serde_json::from_str(&json).unwrap();

    let mut dst = Settings::default();
    back.apply_to(&mut dst);
    let look = &dst.look.bundle;
    assert_eq!(look.name, "mine");
    assert_eq!(look.appearance.surface_opacity, 0.5);
    assert_eq!(look.appearance.frame.rounding, 12.0);
    assert_eq!(look.appearance.frame.padding, Sides::all(8.0));
    assert!(dst.theme == Theme::default());
    assert_eq!(dst.app_font_size, Settings::default().app_font_size);
    assert!(look.appearance.art_theming);
    assert!(look.appearance.keep_theme);
    assert!(look.appearance.rating_style == RatingStyle::Numeric);
    assert!(look.appearance.rating_dots);
    assert!(look.appearance.hide_menubar);
    assert_eq!(
        look.palette_dark.get("accent").map(String::as_str),
        Some("#336699")
    );
    assert_eq!(
        look.palette_light.get("accent").map(String::as_str),
        Some("#663399")
    );
    assert_eq!(look.layouts.len(), 1);
    assert_eq!(look.primary_layout.as_deref(), Some("one"));
}

#[test]
fn a_looks_theme_ease_round_trips_and_stays_out_of_older_files() {
    let mut appearance = AppearanceBundle {
        theme_ease: Some(600),
        ..AppearanceBundle::default()
    };
    let json = serde_json::to_value(&appearance).unwrap();
    assert_eq!(json["theme_ease"], serde_json::json!(600));
    let back: AppearanceBundle = serde_json::from_value(json).unwrap();
    assert_eq!(back.theme_ease, Some(600));

    appearance.theme_ease = None;
    let bare = serde_json::to_value(&appearance).unwrap();
    assert!(bare.get("theme_ease").is_none());

    let older: AppearanceBundle = serde_json::from_str(r#"{"keep_theme":true}"#).unwrap();
    assert_eq!(older.theme_ease, None);
}

#[test]
fn an_older_look_loads_with_the_whole_palette_tint() {
    let text = r#"{"art_theming":true,"keep_theme":false,"seams":true}"#;
    let older: AppearanceBundle = serde_json::from_str(text).unwrap();
    assert!(older.art_theming);
    assert_eq!(older.art_tint, rox_design::palette::ArtTint::Palette);

    let saved = serde_json::to_value(&older).unwrap();
    assert_eq!(saved["art_tint"], serde_json::json!("palette"));

    let junk: AppearanceBundle = serde_json::from_str(r#"{"art_tint":"sideways"}"#).unwrap();
    assert_eq!(junk.art_tint, rox_design::palette::ArtTint::Palette);
}

#[test]
fn a_looks_surfaces_tint_round_trips() {
    let appearance = AppearanceBundle {
        art_theming: true,
        art_tint: rox_design::palette::ArtTint::Surfaces,
        ..AppearanceBundle::default()
    };
    let json = serde_json::to_value(&appearance).unwrap();
    assert_eq!(json["art_tint"], serde_json::json!("surfaces"));

    let back: AppearanceBundle = serde_json::from_value(json).unwrap();
    assert_eq!(back.art_tint, rox_design::palette::ArtTint::Surfaces);
    assert!(back.art_theming);
}

#[test]
fn a_saved_app_font_loads_as_it_was_saved() {
    for saved in ["Noto Sans", ".SystemUIFont", "Inter"] {
        let text = format!(r#"{{"app_font":"{saved}"}}"#);
        let appearance: AppearanceBundle = serde_json::from_str(&text).unwrap();
        assert_eq!(appearance.app_font.as_deref(), Some(saved));

        let json = serde_json::to_value(&appearance).unwrap();
        assert_eq!(json["app_font"], serde_json::json!(saved));
    }

    // Unset stays unset, so the default it draws in can move without rewriting anyone's file.
    let unset: AppearanceBundle = serde_json::from_str(r#"{"keep_theme":true}"#).unwrap();
    assert_eq!(unset.app_font, None);
    let json = serde_json::to_value(&unset).unwrap();
    assert!(json.get("app_font").is_none());
}

#[test]
fn a_saved_display_font_loads_as_it_was_saved_and_leaves_the_app_font_alone() {
    for saved in ["Noto Serif", "Martian Grotesk", "Inter"] {
        let text = format!(r#"{{"display_font":"{saved}"}}"#);
        let appearance: AppearanceBundle = serde_json::from_str(&text).unwrap();
        assert_eq!(appearance.display_font.as_deref(), Some(saved));
        assert_eq!(appearance.app_font, None);

        let json = serde_json::to_value(&appearance).unwrap();
        assert_eq!(json["display_font"], serde_json::json!(saved));
        assert!(json.get("app_font").is_none());
    }

    // Unset stays out of the file, so a look saved before the setting existed reads the same.
    let unset: AppearanceBundle = serde_json::from_str(r#"{"app_font":"Inter"}"#).unwrap();
    assert_eq!(unset.display_font, None);
    let json = serde_json::to_value(&unset).unwrap();
    assert!(json.get("display_font").is_none());
}

#[test]
fn workspace_bundle_omits_machine_state() {
    let bundle = WorkspaceBundle::from_settings("mine".into(), &Settings::default());
    let json = serde_json::to_string(&bundle).unwrap();
    assert!(!json.contains("library_root"));
    assert!(!json.contains("lastfm"));
    assert!(!json.contains("session_key"));
    assert!(!json.contains("last_track"));
}

#[test]
fn a_session_belongs_to_the_key_that_minted_it() {
    let mut lastfm = Lastfm::default();
    lastfm.connect("nix-key", "sk-nix".into(), "zealsprince".into());
    assert_eq!(
        lastfm.session("nix-key").map(|s| s.key.as_str()),
        Some("sk-nix")
    );
    assert!(lastfm.session("release-key").is_none());
    assert!(lastfm.connected_elsewhere("release-key"));

    lastfm.connect("release-key", "sk-release".into(), "zealsprince".into());
    assert_eq!(
        lastfm.session("nix-key").map(|s| s.key.as_str()),
        Some("sk-nix")
    );
    assert_eq!(
        lastfm.session("release-key").map(|s| s.key.as_str()),
        Some("sk-release")
    );
}

#[test]
fn each_account_carries_its_own_import_bound() {
    let mut lastfm = Lastfm::default();
    assert_eq!(lastfm.imported_through("catlinman"), None);

    lastfm.note_import("zealsprince", 1_700_000_000);
    assert_eq!(
        lastfm.imported_through("catlinman"),
        None,
        "one account's history says nothing about another's"
    );
    assert_eq!(lastfm.imported_through("zealsprince"), Some(1_700_000_000));
    assert_eq!(
        lastfm.imported_through("ZealSprince"),
        Some(1_700_000_000),
        "and Last.fm's own casing of a name is the same account"
    );

    lastfm.note_import("zealsprince", 1_600_000_000);
    assert_eq!(lastfm.imported_through("zealsprince"), Some(1_700_000_000));

    lastfm.forget_imports();
    assert_eq!(lastfm.imported_through("zealsprince"), None);
}

#[test]
fn the_unattributed_session_goes_to_whoever_proves_it_works() {
    let mut lastfm: Lastfm = serde_json::from_value(serde_json::json!({
        "sessions": { "": { "key": "sk-old", "username": "zealsprince" } },
    }))
    .unwrap();
    assert_eq!(
        lastfm.session("nix-key").map(|s| s.key.as_str()),
        Some("sk-old")
    );
    assert_eq!(
        lastfm.session("release-key").map(|s| s.key.as_str()),
        Some("sk-old")
    );

    assert!(lastfm.attribute("nix-key"));
    assert_eq!(
        lastfm.session("nix-key").map(|s| s.key.as_str()),
        Some("sk-old")
    );
    assert!(lastfm.session("release-key").is_none());
    assert!(
        !lastfm.attribute("release-key"),
        "there is nothing left to claim"
    );
}

#[test]
fn a_refused_key_stops_reaching_for_a_session_that_isnt_its_own() {
    let mut lastfm: Lastfm = serde_json::from_value(serde_json::json!({
        "sessions": { "": { "key": "sk-old", "username": "zealsprince" } },
    }))
    .unwrap();
    lastfm.clear_session("release-key");
    assert!(lastfm.session("release-key").is_none());
    assert_eq!(
        lastfm.session("nix-key").map(|s| s.key.as_str()),
        Some("sk-old")
    );

    let back: Lastfm = serde_json::from_str(&serde_json::to_string(&lastfm).unwrap()).unwrap();
    assert!(back.session("release-key").is_none());
}

#[test]
fn disconnecting_doesnt_fall_back_to_someone_elses_session() {
    let mut lastfm: Lastfm = serde_json::from_value(serde_json::json!({
        "sessions": { "": { "key": "sk-old", "username": "zealsprince" } },
    }))
    .unwrap();
    lastfm.connect("release-key", "sk-release".into(), "zealsprince".into());
    lastfm.clear_session("release-key");
    assert!(lastfm.session("release-key").is_none());
}

#[test]
fn a_plugin_record_round_trips_through_the_accounts_file() {
    let mut accounts = AccountsState::default();
    accounts.plugins.push(PluginRecord {
        id: "demo".into(),
        kind: Kind::Renderer,
        enabled: true,
        label: "Demo".into(),
        hash: "ab12".into(),
        approved_manifest: serde_json::json!({ "id": "demo", "api": 0 }),
        sandbox: "sandboxed network".into(),
        scrobble: true,
        lyrics: true,
        metadata: true,
        artist: true,
        synced: vec![SyncedCollection {
            id: "likes".into(),
            title: "Liked".into(),
            subtitle: "Example Artist, 2024".into(),
            kind: "album".into(),
            art: "album:7".into(),
            token: "t-1".into(),
        }],
        config: serde_json::json!({ "region": "ca" }),
    });

    let back: AccountsState =
        serde_json::from_str(&serde_json::to_string(&accounts).unwrap()).unwrap();

    assert_eq!(back.plugins, accounts.plugins);
    assert!(back.plugins[0].metadata);
    assert!(back.plugins[0].artist);
}

#[test]
fn a_plugin_record_reads_past_a_field_it_doesnt_have() {
    let record: PluginRecord = serde_json::from_value(serde_json::json!({
        "id": "demo",
        "enabled": true,
        "sandbox_note_hidden": true,
    }))
    .unwrap();

    assert_eq!(record.id, "demo");
    assert!(record.enabled);
}

#[test]
fn a_broken_plugin_record_drops_without_its_siblings() {
    let accounts: AccountsState = serde_json::from_value(serde_json::json!({
        "plugins": [
            { "id": "first", "enabled": true },
            { "id": 7, "enabled": "yes" },
            { "id": "last" },
        ],
    }))
    .unwrap();

    let ids: Vec<&str> = accounts.plugins.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["first", "last"]);

    assert!(accounts.plugins[0].enabled);
    assert!(
        !accounts.plugins[1].enabled,
        "a missing switch reads as off"
    );
    assert!(!accounts.plugins[1].scrobble, "and so does scrobbling");
    assert!(accounts.plugins[1].config.is_null());
}

#[test]
fn a_subsonic_server_is_labelled_by_name_then_host() {
    let mut account = SubsonicAccount {
        url: "https://music.example.com:4533/navidrome/".into(),
        ..SubsonicAccount::default()
    };
    assert_eq!(account.label(), "music.example.com:4533");

    account.name = "  Home  ".into();
    assert_eq!(account.label(), "Home");

    let bare = SubsonicAccount {
        url: "music.example.com/rest".into(),
        ..SubsonicAccount::default()
    };
    assert_eq!(bare.label(), "music.example.com");
    assert_eq!(SubsonicAccount::default().label(), "");
}

#[test]
fn a_server_saved_before_its_switches_existed_has_them_on() {
    let old: SubsonicAccount = serde_json::from_value(serde_json::json!({
        "enabled": true, "url": "http://127.0.0.1:4533", "user": "admin"
    }))
    .unwrap();

    assert!(old.report_plays);
    assert!(old.sync_at_launch);
    assert!(old.enabled);
}

#[test]
fn no_api_key_means_no_session() {
    let mut lastfm = Lastfm::default();
    lastfm.connect("nix-key", "sk-nix".into(), "zealsprince".into());
    assert!(lastfm.session("").is_none());
    assert_eq!(lastfm.username(""), "");

    let mut carried: Lastfm = serde_json::from_value(serde_json::json!({
        "sessions": { "": { "key": "sk-old" } },
    }))
    .unwrap();
    carried.clear_session("");
    assert_eq!(
        carried.session("nix-key").map(|s| s.key.as_str()),
        Some("sk-old")
    );
}

#[test]
fn workspace_bundle_carries_its_shader_pool() {
    let mut bundle = WorkspaceBundle {
        shaders: vec![
            NamedShader {
                name: "Grain".to_string(),
                source: "fn fs_user(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(1.0); }"
                    .to_string(),
                path: Some(PathBuf::from("/home/someone/grain.wgsl")),
                assets: Vec::new(),
            },
            NamedShader {
                name: "Bloom".to_string(),
                source: "// bloom".to_string(),
                path: None,
                assets: Vec::new(),
            },
        ],
        ..WorkspaceBundle::default()
    };

    let live = serde_json::to_value(&bundle).unwrap();
    assert_eq!(live["shaders"][0]["path"], "/home/someone/grain.wgsl");
    assert!(
        live["shaders"][1].get("path").is_none(),
        "an unejected entry writes no bookmark: {live}"
    );

    bundle.scrub_paths();
    let json = serde_json::to_string(&bundle).unwrap();
    let back: WorkspaceBundle = serde_json::from_str(&json).unwrap();
    assert_eq!(back.shaders.len(), 2);
    assert_eq!(back.shaders[0].name, "Grain");
    assert!(back.shaders[0].source.contains("fs_user"));
    assert!(
        back.shaders[0].path.is_none(),
        "the bookmark shouldn't have travelled"
    );
    assert_eq!(back.shaders[1].name, "Bloom");
}

#[test]
fn a_broken_pool_entry_costs_only_itself() {
    let json = serde_json::json!({
        "shaders": [
            { "name": "Grain", "source": "// grain" },
            { "name": "Bloom", "source": 7 },
        ],
    });
    let bundle: WorkspaceBundle = serde_json::from_value(json).unwrap();
    assert_eq!(bundle.shaders.len(), 1);
    assert_eq!(bundle.shaders[0].name, "Grain");
}

#[test]
fn shader_assets_ride_the_pool_entry() {
    let plain = serde_json::to_value(NamedShader {
        name: "Grain".to_string(),
        source: "// grain".to_string(),
        path: None,
        assets: Vec::new(),
    })
    .unwrap();
    assert!(
        plain.get("assets").is_none(),
        "a shader with no plates writes no key: {plain}"
    );

    let mut bundle = WorkspaceBundle {
        shaders: vec![NamedShader {
            name: "Serpent".to_string(),
            source: "// @asset plate: plate.png".to_string(),
            path: Some(PathBuf::from("/home/someone/serpent.wgsl")),
            assets: vec![ShaderAsset {
                file: "plate.png".to_string(),
                asset: "serpent-plate".to_string(),
                data: String::new(),
            }],
        }],
        ..WorkspaceBundle::default()
    };

    bundle.scrub_paths();
    let json = serde_json::to_string(&bundle).unwrap();
    let back: WorkspaceBundle = serde_json::from_str(&json).unwrap();
    let entry = &back.shaders[0];
    assert!(
        entry.path.is_none(),
        "the bookmark shouldn't have travelled"
    );
    assert_eq!(entry.assets.len(), 1);
    assert_eq!(entry.assets[0].file, "plate.png");
    assert_eq!(entry.assets[0].asset, "serpent-plate");
}

#[test]
fn a_bundle_carries_its_asset_table() {
    let plain = serde_json::to_value(WorkspaceBundle::default()).unwrap();
    assert!(
        plain.get("assets").is_none(),
        "an empty table writes no key"
    );

    let asset = Asset {
        id: "serpent-plate".to_string(),
        file: "serpent-plate.png".to_string(),
        kind: AssetKind::Image,
        sha256: "ab".repeat(32),
        bytes: 10,
    };
    let bundle = WorkspaceBundle {
        assets: vec![asset.clone()],
        ..WorkspaceBundle::default()
    };

    let json = serde_json::to_value(&bundle).unwrap();
    assert_eq!(json["assets"][0]["kind"], "image");
    let back: WorkspaceBundle = serde_json::from_value(json).unwrap();
    assert_eq!(back.assets, [asset]);

    let json = serde_json::json!({
        "assets": [
            { "id": "a", "file": "a.png", "kind": "image", "sha256": "", "bytes": 1 },
            { "id": "b", "file": "b.png", "kind": "hologram" },
        ],
    });
    let back: WorkspaceBundle = serde_json::from_value(json).unwrap();
    assert_eq!(back.assets.len(), 1);
    assert_eq!(back.assets[0].id, "a");
}

#[test]
fn a_v1_bundle_still_reads_its_data() {
    let json = serde_json::json!({
        "version": 1,
        "shaders": [{
            "name": "Serpent",
            "source": "// serpent",
            "assets": [{ "file": "plate.png", "data": "AAEC" }],
        }],
    });
    let bundle: WorkspaceBundle = serde_json::from_value(json).unwrap();
    let carried = &bundle.shaders[0].assets[0];
    assert_eq!(carried.decode().unwrap(), vec![0u8, 1, 2]);

    let written = serde_json::to_string(&bundle).unwrap();
    assert!(!written.contains("AAEC"), "{written}");
    assert!(!written.contains("\"data\""), "{written}");
}

#[test]
fn a_broken_asset_costs_only_itself() {
    let json = serde_json::json!({
        "shaders": [{
            "name": "Serpent",
            "source": "// serpent",
            "assets": [
                { "file": "plate.png", "data": "AAEC" },
                { "file": "dither.png", "data": 7 },
            ],
        }],
    });
    let bundle: WorkspaceBundle = serde_json::from_value(json).unwrap();
    let assets = &bundle.shaders[0].assets;
    assert_eq!(assets.len(), 1);
    assert_eq!(assets[0].decode().unwrap(), vec![0u8, 1, 2]);

    let bad = ShaderAsset {
        file: "plate.png".to_string(),
        asset: String::new(),
        data: "not base64!".to_string(),
    };
    assert!(bad.decode().is_err());
}

#[test]
fn workspace_meta_and_post_shader_ride_the_bundle() {
    let plain = serde_json::to_value(WorkspaceBundle::default()).unwrap();
    assert!(plain.get("meta").is_none(), "an empty card writes no key");
    assert!(
        plain.get("post_shader").is_none(),
        "no screen shader writes no key"
    );
    assert!(
        plain.get("shaders").is_none(),
        "an empty pool writes no key"
    );

    let bundle = WorkspaceBundle {
        meta: WorkspaceMeta {
            author: "Andrew".to_string(),
            description: "Warm and quiet.".to_string(),
            website: "https://zealsprince.com".to_string(),
            version: "2".to_string(),
            license: "CC BY 4.0".to_string(),
            created: "2026-01-02".to_string(),
            updated: "2026-08-07".to_string(),
            previews: Vec::new(),
            forked_from: None,
        },
        post_shader: Some(PostShaderConfig {
            enabled: true,
            source: "// crt".to_string(),
            name: Some("Grain".to_string()),
            all_windows: true,
            ..PostShaderConfig::default()
        }),
        ..WorkspaceBundle::default()
    };
    let json = serde_json::to_string(&bundle).unwrap();
    let back: WorkspaceBundle = serde_json::from_str(&json).unwrap();
    assert_eq!(back.meta.author, "Andrew");
    assert_eq!(back.meta.website, "https://zealsprince.com");
    assert_eq!(back.meta.license, "CC BY 4.0");
    assert_eq!(back.meta.created, "2026-01-02");
    assert_eq!(back.meta.updated, "2026-08-07");
    let post = back.post_shader.expect("the screen shader travels");
    assert!(post.enabled);
    assert!(post.all_windows);
    assert_eq!(post.source, "// crt");
    assert_eq!(post.name.as_deref(), Some("Grain"));

    let older: WorkspaceBundle =
        serde_json::from_value(serde_json::json!({ "version": 1, "name": "old" })).unwrap();
    assert!(older.shaders.is_empty());
    assert!(older.meta.is_empty());
    assert!(older.post_shader.is_none());
}

#[test]
fn a_card_is_created_once_and_updated_always() {
    let mut meta = WorkspaceMeta::default();
    assert!(meta.is_empty());

    meta.stamp("2026-01-02");
    assert_eq!(meta.created, "2026-01-02");
    assert_eq!(meta.updated, "2026-01-02");
    assert!(!meta.is_empty(), "a stamped card is a card");

    meta.stamp("2026-08-07");
    assert_eq!(meta.created, "2026-01-02");
    assert_eq!(meta.updated, "2026-08-07");

    let described = WorkspaceMeta {
        description: "Warm and quiet.".to_string(),
        ..WorkspaceMeta::default()
    };
    assert!(!described.is_empty());
}

#[test]
fn carry_forward_keeps_a_card_through_an_overwrite() {
    let prior = WorkspaceMeta {
        author: "Nova".into(),
        description: "Warm and quiet.".into(),
        website: "example.com".into(),
        version: "1.0".into(),
        license: "CC BY".into(),
        created: "2026-01-02".into(),
        updated: "2026-03-04".into(),
        previews: Vec::new(),
        forked_from: None,
    };

    let mut fresh = WorkspaceMeta::default();
    fresh.stamp("2026-08-07");
    fresh.carry_forward(&prior);
    assert_eq!(fresh.author, "Nova");
    assert_eq!(fresh.description, "Warm and quiet.");
    assert_eq!(fresh.website, "example.com");
    assert_eq!(fresh.version, "1.0");
    assert_eq!(fresh.license, "CC BY");
    assert_eq!(fresh.created, "2026-01-02", "the first day survives");
    assert_eq!(fresh.updated, "2026-08-07", "today stays on updated");

    let mut mine = WorkspaceMeta {
        author: "Juniper".into(),
        version: "2".into(),
        ..WorkspaceMeta::default()
    };
    mine.stamp("2026-08-07");
    mine.carry_forward(&prior);
    assert_eq!(mine.author, "Juniper");
    assert_eq!(mine.version, "2");
    assert_eq!(mine.license, "CC BY");

    let mut alone = WorkspaceMeta::default();
    alone.stamp("2026-08-07");
    alone.carry_forward(&WorkspaceMeta::default());
    assert_eq!(alone.created, "2026-08-07");
    assert!(alone.author.is_empty());
}

#[test]
fn a_save_under_a_new_name_starts_a_card_that_names_its_source() {
    let mut worn = Settings::default();
    worn.look.bundle.name = "Default".into();
    worn.look.bundle.meta = WorkspaceMeta {
        author: "Nova".into(),
        description: "What rox looks like out of the box.".into(),
        version: "3".into(),
        created: "2026-01-02".into(),
        updated: "2026-03-04".into(),
        previews: vec![rox_package::preview::Preview {
            file: "previews/dark.png".into(),
            caption: String::new(),
            theme: None,
        }],
        ..WorkspaceMeta::default()
    };

    let fork = WorkspaceBundle::from_settings("Mine".into(), &worn).meta;
    let source = fork
        .forked_from
        .as_ref()
        .expect("the fork names its source");
    assert_eq!(
        (source.name.as_str(), source.author.as_str()),
        ("Default", "Nova")
    );
    assert!(fork.author.is_empty() && fork.description.is_empty() && fork.version.is_empty());
    assert!(
        fork.previews.is_empty(),
        "the source's pictures show the source"
    );
    assert_eq!(
        fork.created, fork.updated,
        "a fork is made the day it's saved"
    );
    assert_ne!(fork.created, "2026-01-02");

    let same = WorkspaceBundle::from_settings("Default".into(), &worn).meta;
    assert_eq!(same.forked_from, None);
    assert_eq!(same.author, "Nova");
    assert_eq!(same.created, "2026-01-02");

    let mut unnamed = Settings::default();
    unnamed.look.bundle.meta.author = "Juniper".into();
    let first = WorkspaceBundle::from_settings("Mine".into(), &unnamed).meta;
    assert_eq!(
        first.forked_from, None,
        "a look with no name is nobody's source"
    );
    assert_eq!(first.author, "Juniper");
}

#[test]
fn carry_forward_keeps_where_a_workspace_came_from() {
    let source = |name: &str| {
        Some(ForkedFrom {
            name: name.into(),
            author: String::new(),
        })
    };
    let prior = WorkspaceMeta {
        author: "Nova".into(),
        forked_from: source("Default"),
        ..WorkspaceMeta::default()
    };

    let mut resaved = WorkspaceMeta::default();
    resaved.carry_forward(&prior);
    assert_eq!(resaved.forked_from, source("Default"));

    let mut over = WorkspaceMeta::default().forked("Nightfall");
    over.carry_forward(&prior);
    assert_eq!(
        over.forked_from,
        source("Nightfall"),
        "the look saved over it is its source"
    );
    assert_eq!(over.author, "Nova", "the card that was there stays");
}

#[test]
fn a_card_reads_past_a_forked_from_it_cant_parse() {
    let meta: WorkspaceMeta =
        serde_json::from_str(r#"{ "author": "Nova", "forked_from": 7 }"#).unwrap();
    assert_eq!(meta.author, "Nova");
    assert_eq!(meta.forked_from, None);

    let meta: WorkspaceMeta =
        serde_json::from_str(r#"{ "forked_from": { "name": "Default" } }"#).unwrap();
    assert_eq!(meta.forked_from.unwrap().name, "Default");
    assert!(!WorkspaceMeta::default().forked("Default").is_empty());
}

#[test]
fn from_settings_lists_the_plugins_its_panels_came_from() {
    let panel = |owner: &str| {
        serde_json::json!({
            "panel_name": "source browser",
            "children": [],
            "info": { "panel": { "source": "plugin:x", "owner": owner } },
        })
    };
    let mut settings = Settings::default();
    settings.look.bundle.layouts.push(NamedLayout {
        name: "Main".into(),
        dump: serde_json::json!({
            "center": { "panel_name": "stack", "children": [
                panel("plugin:streamer"),
                panel("plugin:tones"),
                panel("plugin:streamer"),
                panel(""),
                panel("local"),
            ], "info": { "stack": { "sizes": [], "axis": 0 } } },
        }),
        size: None,
    });
    settings.look.bundle.panel_presets.push(PanelPreset {
        name: "Radio".into(),
        panel: panel("plugin:radio"),
    });

    let bundle = WorkspaceBundle::from_settings("mine".into(), &settings);
    assert_eq!(
        bundle.requires,
        vec!["plugin/radio", "plugin/streamer", "plugin/tones"]
    );

    let empty = WorkspaceBundle::from_settings("bare".into(), &Settings::default());
    assert!(empty.requires.is_empty());
    let json = serde_json::to_value(&empty).unwrap();
    assert!(
        json.get("requires").is_none(),
        "an empty list stays off the file"
    );
}

#[test]
fn from_settings_stamps_the_card() {
    let bundle = WorkspaceBundle::from_settings("mine".into(), &Settings::default());
    let today = local_today();
    assert_eq!(bundle.meta.created, today);
    assert_eq!(bundle.meta.updated, today);

    assert_eq!(today.len(), 10);
    assert!(today.chars().all(|c| c.is_ascii_digit() || c == '-'));
}

#[test]
fn from_settings_takes_the_screen_shader_along() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("rox-test-from-settings-shader.wgsl");
    std::fs::write(&file, "// scanlines\n").expect("write the working copy");

    let src = Settings {
        post_shader: PostShaderConfig {
            enabled: true,
            path: Some(file.clone()),
            all_windows: true,
            ..PostShaderConfig::default()
        },
        ..Settings::default()
    };
    let post = WorkspaceBundle::from_settings("mine".into(), &src)
        .post_shader
        .expect("the screen shader travels");
    assert_eq!(post.source, "// scanlines\n");
    assert!(post.path.is_none(), "the bookmark doesn't travel");
    assert!(post.enabled);
    assert!(post.all_windows);

    let parked = Settings {
        post_shader: PostShaderConfig {
            path: Some(file.clone()),
            ..PostShaderConfig::default()
        },
        ..Settings::default()
    };
    assert!(
        WorkspaceBundle::from_settings("mine".into(), &parked)
            .post_shader
            .is_some()
    );

    assert!(
        WorkspaceBundle::from_settings("mine".into(), &Settings::default())
            .post_shader
            .is_none(),
        "an untouched default is nothing to carry"
    );

    std::fs::remove_file(&file).ok();
}

#[test]
fn shader_ejects_under_its_workspace() {
    let root = Path::new("/tmp/rox-shaders");
    assert_eq!(
        shader_eject_path_in(root, "Nightfall", "Grain"),
        root.join("Nightfall").join("Grain.wgsl")
    );
    assert_eq!(
        shader_eject_path_in(root, "Live/Studio", "Grain / Fine"),
        root.join("Live Studio").join("Grain   Fine.wgsl")
    );
    assert_eq!(
        shader_eject_path_in(root, "", "Grain"),
        root.join("_local").join("Grain.wgsl")
    );
    assert_eq!(
        shader_eject_path_in(root, "...", "..."),
        root.join("_local").join("shader.wgsl")
    );
    assert_eq!(safe_file_stem("  padded  ", "fallback"), "padded");
    assert_eq!(safe_file_stem(".hidden", "fallback"), "hidden");
}

#[test]
fn dump_shader_sources_finds_both_shapes() {
    let dump = serde_json::json!({
        "panel_name": "StackPanel",
        "children": [
            {
                "panel_name": "shader",
                "info": { "panel": {
                    "source": "// the shader panel",
                    "path": "/home/someone/panel.wgsl",
                }},
            },
            {
                "panel_name": "folder tree",
                "info": { "panel": {
                    "path": "/home/someone/Music",
                    "shader": { "enabled": true, "source": "// the surface one" },
                }},
            },
        ],
    });
    let mut found = dump_shader_sources(&dump);
    found.sort();
    assert_eq!(found, ["// the shader panel", "// the surface one"]);
}

fn in_a_canvas(panels: serde_json::Value, more_items: serde_json::Value) -> serde_json::Value {
    let tabs = |children| {
        serde_json::json!({
            "panel_name": "TabPanel",
            "children": children,
            "info": { "tabs": { "active_index": 0 } },
        })
    };
    let stack = |children| {
        serde_json::json!({
            "panel_name": "StackPanel",
            "children": children,
            "info": { "stack": { "sizes": [], "axis": 1 } },
        })
    };

    let mut items = vec![serde_json::json!({
        "id": "grid",
        "content": {
            "kind": "grid",
            "dock": { "version": 1, "center": stack(serde_json::json!([tabs(panels)])) },
        },
    })];
    items.extend(more_items.as_array().cloned().unwrap_or_default());

    let canvas = serde_json::json!({
        "panel_name": "canvas",
        "children": [],
        "info": { "panel": { "version": 1, "items": items } },
    });
    stack(serde_json::json!([tabs(serde_json::json!([canvas]))]))
}

#[test]
fn a_canvas_gives_up_its_grids_shaders() {
    let dump = in_a_canvas(
        serde_json::json!([
            {
                "panel_name": "shader",
                "info": { "panel": { "source": "// the shader panel" }},
            },
            {
                "panel_name": "folder tree",
                "info": { "panel": {
                    "shader": { "enabled": true, "source": "// the surface one" },
                }},
            },
        ]),
        serde_json::json!([{
            "id": "glow",
            "content": { "kind": "shader", "shader": { "source": "// a shader item" } },
        }]),
    );

    let mut found = dump_shader_sources(&dump);
    found.sort();
    assert_eq!(
        found,
        [
            "// a shader item",
            "// the shader panel",
            "// the surface one"
        ]
    );
}

#[test]
fn a_layout_knows_when_a_canvas_in_it_wears_a_shader() {
    let worn = in_a_canvas(
        serde_json::json!([{
            "panel_name": "folder tree",
            "info": { "panel": { "shader": { "enabled": true, "name": "Lace" } }},
        }]),
        serde_json::json!([]),
    );
    assert!(dump_wears_shader(&worn));

    let plain = in_a_canvas(
        serde_json::json!([{
            "panel_name": "folder tree",
            "info": { "panel": { "path": "/home/someone/Music" }},
        }]),
        serde_json::json!([]),
    );
    assert!(!dump_wears_shader(&plain));
}

#[test]
fn stripping_reaches_a_grid_inside_a_canvas() {
    let mut dump = in_a_canvas(
        serde_json::json!([
            {
                "panel_name": "shader",
                "info": { "panel": { "source": "// the shader panel" }},
            },
            {
                "panel_name": "folder tree",
                "info": { "panel": { "shader": { "enabled": true, "name": "Lace" } }},
            },
        ]),
        serde_json::json!([]),
    );
    assert!(dump_wears_shader(&dump));

    strip_dump_shaders(&mut dump);

    assert!(!dump_wears_shader(&dump));
    let grid = &dump["children"][0]["children"][0]["info"]["panel"]["items"][0];
    let panels = &grid["content"]["dock"]["center"]["children"][0]["children"];
    assert_eq!(panels[0]["info"]["panel"]["enabled"], false);
    assert_eq!(panels[1]["info"]["panel"]["shader"]["enabled"], false);
    assert_eq!(panels[1]["info"]["panel"]["shader"]["name"], "Lace");
}

#[test]
fn a_canvas_names_the_plugins_its_panels_came_from() {
    let bundle = WorkspaceBundle {
        layouts: vec![NamedLayout {
            name: "staged".to_string(),
            size: None,
            dump: in_a_canvas(
                serde_json::json!([{
                    "panel_name": "source browser",
                    "info": { "panel": { "owner": "plugin:tones" }},
                }]),
                serde_json::json!([]),
            ),
        }],
        ..WorkspaceBundle::default()
    };

    assert_eq!(bundle.required_plugins(), ["plugin/tones"]);
}

#[test]
fn a_canvas_names_the_renderers_its_targets_draw_with() {
    let target = |id: &str, owner: &str| {
        serde_json::json!({
            "id": id,
            "content": { "kind": "target", "owner": owner, "width": 1280, "height": 720 },
        })
    };
    let bundle = WorkspaceBundle {
        layouts: vec![NamedLayout {
            name: "staged".to_string(),
            size: None,
            dump: in_a_canvas(
                serde_json::json!([]),
                serde_json::json!([
                    target("bars", "plugin:bars"),
                    {
                        "id": "g",
                        "content": { "kind": "group", "items": [target("deep", "plugin:waves")] },
                    },
                    target("blank", ""),
                ]),
            ),
        }],
        ..WorkspaceBundle::default()
    };

    assert_eq!(
        bundle.required_plugins(),
        ["renderer/bars", "renderer/waves"]
    );
}

#[test]
fn a_plugin_and_a_renderer_sharing_an_id_are_both_required() {
    let bundle = WorkspaceBundle {
        layouts: vec![NamedLayout {
            name: "staged".to_string(),
            size: None,
            dump: in_a_canvas(
                serde_json::json!([
                    {
                        "panel_name": "source browser",
                        "info": { "panel": { "owner": "plugin:aero" }},
                    },
                    {
                        "panel_name": RENDERER_PANEL,
                        "info": { "panel": { "owner": "plugin:glow" }},
                    },
                ]),
                serde_json::json!([{
                    "id": "t",
                    "content": { "kind": "target", "owner": "plugin:aero" },
                }]),
            ),
        }],
        ..WorkspaceBundle::default()
    };

    assert_eq!(
        bundle.required_plugins(),
        ["plugin/aero", "renderer/aero", "renderer/glow"]
    );
}

#[test]
fn a_backdrop_renderer_is_required_while_it_draws() {
    let mut bundle = WorkspaceBundle {
        backdrop_renderer: Some(BackdropRendererConfig {
            enabled: true,
            owner: "plugin:ember".into(),
            ..BackdropRendererConfig::default()
        }),
        ..WorkspaceBundle::default()
    };
    assert_eq!(bundle.required_plugins(), ["renderer/ember"]);
    assert_eq!(bundle.backdrop_renderer_id(), Some("ember"));

    if let Some(config) = bundle.backdrop_renderer.as_mut() {
        config.enabled = false;
    }
    assert!(bundle.required_plugins().is_empty());
    if let Some(config) = bundle.backdrop_renderer.as_mut() {
        config.enabled = true;
        config.owner = "plugin:".into();
    }
    assert!(bundle.required_plugins().is_empty());
}

#[test]
fn a_workspace_without_a_backdrop_renderer_writes_back_as_it_was() {
    let written = serde_json::json!({
        "version": WORKSPACE_VERSION,
        "name": "Plain",
        "backdrop_shader": { "enabled": true, "source": "// wash" },
        "appearance": { "surface_opacity": 0.8 },
    });
    let bundle: WorkspaceBundle = serde_json::from_value(written).unwrap();
    assert!(bundle.backdrop_renderer.is_none());

    let once = serde_json::to_string_pretty(&bundle).unwrap();
    assert!(!once.contains("backdrop_renderer"), "{once}");
    let again: WorkspaceBundle = serde_json::from_str(&once).unwrap();
    assert_eq!(serde_json::to_string_pretty(&again).unwrap(), once);
}

#[test]
fn a_look_names_its_backdrop_renderer_in_a_few_keys() {
    let written = serde_json::json!({
        "version": WORKSPACE_VERSION,
        "name": "Ember Night",
        "backdrop_renderer": {
            "enabled": true,
            "owner": "plugin:ember",
            "settings": { "look": "coals" },
        },
        "appearance": {},
    });
    let bundle: WorkspaceBundle = serde_json::from_value(written).unwrap();
    let config = bundle.backdrop_renderer.clone().unwrap();

    assert_eq!(config.renderer(), Some("ember"));
    assert_eq!(config.scale, BACKDROP_RENDERER_SCALE);
    assert_eq!(config.strength, 1.0);
    assert!(!config.rests && !config.all_windows);
    assert_eq!(config.settings, serde_json::json!({ "look": "coals" }));

    let saved = serde_json::to_value(&bundle).unwrap();
    let block = saved["backdrop_renderer"].as_object().unwrap();
    assert!(!block.contains_key("aside"));
    let back: WorkspaceBundle = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(back.backdrop_renderer, bundle.backdrop_renderer);

    let odd = BackdropRendererConfig {
        scale: 33,
        strength: f32::NAN,
        ..config
    }
    .clamped();
    assert_eq!(odd.scale, BACKDROP_RENDERER_SCALE);
    assert_eq!(odd.strength, 1.0);
}

#[test]
fn applying_a_look_with_a_backdrop_renderer_switches_nothing_on() {
    let mut s = Settings::default();
    s.accounts.plugins = vec![PluginRecord {
        id: "ember".into(),
        enabled: false,
        hash: "old".into(),
        ..PluginRecord::default()
    }];
    let before = serde_json::to_value(&s.accounts.plugins).unwrap();

    let bundle = WorkspaceBundle {
        backdrop_renderer: Some(BackdropRendererConfig {
            enabled: true,
            owner: "plugin:ember".into(),
            ..BackdropRendererConfig::default()
        }),
        ..WorkspaceBundle::default()
    };
    bundle.apply_to(&mut s);

    assert_eq!(serde_json::to_value(&s.accounts.plugins).unwrap(), before);
    assert!(!settings_approves("ember", &s));
    assert_eq!(
        s.look.bundle.backdrop_renderer_id(),
        Some("ember"),
        "it's named, and only named"
    );
}

fn settings_approves(id: &str, s: &Settings) -> bool {
    s.accounts
        .plugins
        .iter()
        .any(|record| record.id == id && record.enabled)
}

#[test]
fn scrubbing_reaches_a_grid_inside_a_canvas() {
    let mut bundle = WorkspaceBundle {
        layouts: vec![NamedLayout {
            name: "staged".to_string(),
            size: None,
            dump: in_a_canvas(
                serde_json::json!([
                    {
                        "panel_name": "shader",
                        "info": { "panel": {
                            "source": "// the panel's own",
                            "path": "/home/someone/panel.wgsl",
                        }},
                    },
                    {
                        "panel_name": "folder tree",
                        "info": { "panel": {
                            "path": "/home/someone/Music",
                            "shader": {
                                "source": "// the surface one",
                                "path": "/home/someone/surface.wgsl",
                            },
                        }},
                    },
                ]),
                serde_json::json!([]),
            ),
        }],
        ..WorkspaceBundle::default()
    };

    bundle.scrub_paths();

    let dump = &bundle.layouts[0].dump;
    let grid = &dump["children"][0]["children"][0]["info"]["panel"]["items"][0];
    let panels = &grid["content"]["dock"]["center"]["children"][0]["children"];
    assert!(panels[0]["info"]["panel"].get("path").is_none(), "{dump}");
    assert_eq!(panels[0]["info"]["panel"]["source"], "// the panel's own");
    assert!(
        panels[1]["info"]["panel"]["shader"].get("path").is_none(),
        "{dump}"
    );
    assert_eq!(panels[1]["info"]["panel"]["path"], "/home/someone/Music");
}

fn browsed_in_a_canvas() -> serde_json::Value {
    in_a_canvas(
        serde_json::json!([
            {
                "panel_name": "source browser",
                "info": { "panel": {
                    "source": "plugin:tones",
                    "orders": [{
                        "source": "plugin:tones",
                        "search": "something typed",
                        "order": [{ "key": "title", "descending": false }],
                    }],
                }},
            },
            {
                "panel_name": "history",
                "info": { "panel": { "orders": ["kept"] }},
            },
        ]),
        serde_json::json!([]),
    )
}

#[test]
fn a_saved_workspace_keeps_the_places_a_source_browser_remembers_orders_for() {
    let mut s = Settings::default();
    s.look.layout = Some(browsed_in_a_canvas());

    let saved = WorkspaceBundle::from_settings("Browsing".into(), &s);
    assert!(
        saved.layouts[0]
            .dump
            .to_string()
            .contains("something typed")
    );
}

#[test]
fn an_export_drops_the_places_a_source_browser_remembers_orders_for() {
    let mut bundle = WorkspaceBundle {
        layouts: vec![NamedLayout {
            name: "staged".to_string(),
            size: None,
            dump: browsed_in_a_canvas(),
        }],
        panel_presets: vec![PanelPreset {
            name: "Browser".to_string(),
            panel: serde_json::json!({
                "panel_name": "source browser",
                "info": { "panel": { "orders": [{ "search": "typed in a preset" }] }},
            }),
        }],
        ..WorkspaceBundle::default()
    };

    bundle.scrub_paths();
    assert!(
        bundle.layouts[0]
            .dump
            .to_string()
            .contains("something typed")
    );

    assert!(bundle.scrub_places());
    assert!(!bundle.scrub_places(), "nothing is left the second time");

    let dump = &bundle.layouts[0].dump;
    assert!(!dump.to_string().contains("something typed"), "{dump}");
    assert!(
        bundle.panel_presets[0].panel["info"]["panel"]
            .get("orders")
            .is_none()
    );

    let grid = &dump["children"][0]["children"][0]["info"]["panel"]["items"][0];
    let panels = &grid["content"]["dock"]["center"]["children"][0]["children"];
    assert!(panels[0]["info"]["panel"].get("orders").is_none(), "{dump}");
    assert_eq!(panels[0]["info"]["panel"]["source"], "plugin:tones");
    assert_eq!(panels[1]["info"]["panel"]["orders"][0], "kept");
}

#[test]
fn an_export_leaves_out_the_folded_playlist_folders_and_nothing_else_of_the_panel() {
    let mut bundle = WorkspaceBundle {
        panel_presets: vec![PanelPreset {
            name: "Lists".to_string(),
            panel: serde_json::json!({
                "panel_name": "playlists",
                "info": { "panel": { "expanded": [4], "folded_folders": [2, 3] } },
            }),
        }],
        ..WorkspaceBundle::default()
    };

    assert!(bundle.scrub_places());
    assert!(!bundle.scrub_places(), "nothing is left the second time");
    assert_eq!(
        bundle.panel_presets[0].panel["info"]["panel"],
        serde_json::json!({ "expanded": [4] })
    );
}

#[test]
fn a_panel_send_key_never_leaves_this_computer() {
    let key = "0123456789abcdef0123456789abcdef";
    let sent = |name: &str| {
        serde_json::json!({
            "panel_name": name,
            "info": { "panel": { "send": key, "font_size": 18.0 }},
        })
    };
    let mut bundle = WorkspaceBundle {
        layouts: vec![NamedLayout {
            name: "staged".to_string(),
            size: None,
            dump: serde_json::json!({
                "panel_name": "StackPanel",
                "children": [{ "panel_name": "TabPanel", "children": [sent("lyrics")] }],
            }),
        }],
        panel_presets: vec![PanelPreset {
            name: "Lyrics".to_string(),
            panel: sent("lyrics"),
        }],
        ..WorkspaceBundle::default()
    };

    assert!(bundle.scrub_places());
    assert!(!bundle.scrub_send_keys(), "nothing is left the second time");

    let out = serde_json::to_string(&bundle).unwrap();
    assert!(!out.contains(key), "{out}");
    assert!(out.contains("font_size"), "only the key goes: {out}");
}

#[test]
fn an_exported_object_drops_the_places_a_source_browser_remembers_orders_for() {
    let mut item = browsed_in_a_canvas();
    roxo::scrub(&mut item);
    assert!(!item.to_string().contains("something typed"), "{item}");
}

#[test]
fn a_dump_knows_when_it_wears_a_shader() {
    let worn = |shader: serde_json::Value| {
        serde_json::json!({
            "panel_name": "folder tree",
            "info": { "panel": { "shader": shader }},
        })
    };
    assert!(dump_wears_shader(&worn(
        serde_json::json!({ "enabled": true, "source": "// inline" })
    )));
    assert!(dump_wears_shader(&worn(
        serde_json::json!({ "enabled": true, "source": "", "name": "Lace" })
    )));
    assert!(!dump_wears_shader(&worn(
        serde_json::json!({ "enabled": false, "source": "// switched off" })
    )));
    assert!(!dump_wears_shader(&worn(
        serde_json::json!({ "enabled": true, "source": "  " })
    )));
    assert!(!dump_wears_shader(&serde_json::json!({
        "panel_name": "folder tree",
        "info": { "panel": { "path": "/home/someone/Music" }},
    })));
    assert!(dump_wears_shader(&serde_json::json!({
        "panel_name": "shader",
        "info": { "panel": {}},
    })));
}

#[test]
fn stripping_a_dump_parks_both_shapes() {
    let mut dump = serde_json::json!({
        "panel_name": "StackPanel",
        "children": [
            {
                "panel_name": "shader",
                "info": { "panel": {
                    "source": "// the shader panel",
                    "name": "Lace",
                    "run_when_idle": true,
                }},
            },
            {
                "panel_name": "folder tree",
                "info": { "panel": {
                    "path": "/home/someone/Music",
                    "shader": { "enabled": true, "name": "Lace" },
                }},
            },
        ],
    });
    strip_dump_shaders(&mut dump);
    assert!(!dump_wears_shader(&dump));

    assert_eq!(dump_shader_sources(&dump), vec!["// the shader panel"]);
    let panels = &dump["children"];
    assert_eq!(panels[0]["info"]["panel"]["enabled"], false);
    assert_eq!(panels[0]["info"]["panel"]["name"], "Lace");
    assert_eq!(panels[0]["info"]["panel"]["source"], "// the shader panel");
    assert_eq!(panels[0]["info"]["panel"]["run_when_idle"], true);
    assert_eq!(panels[1]["info"]["panel"]["shader"]["enabled"], false);
    assert_eq!(panels[1]["info"]["panel"]["shader"]["name"], "Lace");
    assert_eq!(panels[1]["info"]["panel"]["path"], "/home/someone/Music");
}

#[test]
fn stripping_parks_a_shader_panel_with_no_config() {
    let mut dump = serde_json::json!({ "panel_name": "shader" });
    strip_dump_shaders(&mut dump);
    assert!(!dump_wears_shader(&dump));
    assert_eq!(dump["info"]["panel"]["enabled"], false);
}

#[test]
fn an_export_inlines_the_screen_shader() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("rox-test-export-shader.wgsl");
    std::fs::write(&file, "// crt\n").expect("write the working copy");

    let mut bundle = WorkspaceBundle {
        post_shader: Some(PostShaderConfig {
            enabled: true,
            path: Some(file.clone()),
            ..PostShaderConfig::default()
        }),
        ..WorkspaceBundle::default()
    };
    bundle.inline_post_shader();
    bundle.scrub_paths();
    let post = bundle.post_shader.clone().expect("still there");
    assert_eq!(post.source, "// crt\n");
    assert!(post.path.is_none(), "the bookmark doesn't travel");

    let mut kept = WorkspaceBundle {
        post_shader: Some(PostShaderConfig {
            source: "// what runs".to_string(),
            path: Some(file.clone()),
            ..PostShaderConfig::default()
        }),
        ..WorkspaceBundle::default()
    };
    kept.inline_post_shader();
    assert_eq!(kept.post_shader.unwrap().source, "// what runs");

    std::fs::remove_file(&file).ok();

    let mut missing = WorkspaceBundle {
        post_shader: Some(PostShaderConfig {
            path: Some(file),
            ..PostShaderConfig::default()
        }),
        ..WorkspaceBundle::default()
    };
    missing.inline_post_shader();
    assert!(missing.post_shader.unwrap().source.is_empty());
}

#[test]
fn scrub_paths_takes_only_the_shader_bookmarks() {
    let mut bundle = WorkspaceBundle {
        layouts: vec![NamedLayout {
            name: "one".to_string(),
            size: None,
            dump: serde_json::json!({
                "panel_name": "StackPanel",
                "children": [
                    {
                        "panel_name": "shader",
                        "children": [],
                        "info": { "panel": {
                            "source": "// the panel's own",
                            "path": "/home/someone/panel.wgsl",
                            "routes": [],
                        }},
                    },
                    {
                        "panel_name": "folder tree",
                        "children": [],
                        "info": { "panel": {
                            "path": "/home/someone/Music",
                            "shader": {
                                "enabled": true,
                                "source": "// the surface one",
                                "path": "/home/someone/surface.wgsl",
                            },
                        }},
                    },
                ],
                "info": { "stack": { "sizes": [], "axis": 0 } },
            }),
        }],
        ..WorkspaceBundle::default()
    };
    bundle.scrub_paths();

    let dump = &bundle.layouts[0].dump;
    let shader_panel = &dump["children"][0]["info"]["panel"];
    assert!(shader_panel.get("path").is_none(), "{dump}");
    assert_eq!(shader_panel["source"], "// the panel's own");

    let folder = &dump["children"][1]["info"]["panel"];
    assert_eq!(
        folder["path"], "/home/someone/Music",
        "a folder panel's root is not a shader bookmark: {dump}"
    );
    assert!(folder["shader"].get("path").is_none(), "{dump}");
    assert_eq!(folder["shader"]["source"], "// the surface one");
}

// The pool is one process-wide list, so the tests that replace it take turns.
static POOL_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn the_shader_pool_answers_by_name_and_bumps_its_rev() {
    let _turn = POOL_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let before = shader_pool_rev();
    note_shader_pool(vec![NamedShader {
        name: "Grain".to_string(),
        source: "// grain".to_string(),
        path: None,
        assets: Vec::new(),
    }]);
    assert!(shader_pool_rev() > before, "a replacement is news");
    assert_eq!(shader_pool().len(), 1);
    assert_eq!(
        shader_pool_get("Grain").map(|s| s.source),
        Some("// grain".to_string())
    );
    assert!(shader_pool_get("Bloom").is_none());

    let between = shader_pool_rev();
    note_shader_pool(Vec::new());
    assert!(shader_pool_rev() > between);
    assert!(shader_pool().is_empty());
    assert!(shader_pool_get("Grain").is_none(), "an apply replaces it");
}

#[test]
fn loaded_settings_fill_the_approvals_and_the_pool() {
    let _turn = POOL_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let print = "note-loaded-approved-not-a-real-hash";
    let mut settings = Settings::default();
    settings.session.approved_shaders.insert(print.to_string());
    settings
        .session
        .approved_plugins
        .insert(Kind::Plugin.name("rox-note-loaded"), "f00d".to_string());
    settings.look.bundle.shaders.push(NamedShader {
        name: "Note Loaded Grain".to_string(),
        source: "// note loaded".to_string(),
        path: None,
        assets: Vec::new(),
    });

    note_loaded(&settings);

    assert!(shader_approved(print));
    assert!(plugin_approved(Kind::Plugin, "rox-note-loaded", "f00d"));
    assert_eq!(
        shader_pool_get("Note Loaded Grain").map(|s| s.source),
        Some("// note loaded".to_string())
    );

    forget_approved(print);
    take_approval(Kind::Plugin, "rox-note-loaded");
    note_shader_pool(Vec::new());
}

#[test]
fn shader_approved_trusts_what_the_build_ships() {
    let print = "shipped-with-the-binary-not-a-real-hash";
    assert!(!shader_approved(print));
    trust_shipped([print.to_string()]);
    assert!(shader_approved(print));
    assert!(!APPROVED_SHADERS.read().unwrap().contains(print));
}

#[test]
fn window_rounding_rides_the_look_whether_or_not_anything_draws_it() {
    let old: WorkspaceBundle =
        serde_json::from_value(serde_json::json!({ "appearance": { "os_decorations": false } }))
            .unwrap();
    assert_eq!(old.appearance.window_rounding, 0.0);

    // The system draws the frame here, as it does wherever the rounding has no effect.
    let carried: WorkspaceBundle = serde_json::from_value(serde_json::json!({
        "appearance": { "os_decorations": true, "window_rounding": 14.0 }
    }))
    .unwrap();
    let mut settings = Settings::default();
    carried.apply_to(&mut settings);
    assert!(!declared::bound_all(&mut settings, &Settings::default()));

    let saved = WorkspaceBundle::from_settings("kept".to_string(), &settings);
    let written = serde_json::to_value(&saved).unwrap();
    assert_eq!(written["appearance"]["window_rounding"], 14.0);
    assert_eq!(written["appearance"]["os_decorations"], true);
}

#[test]
fn the_window_background_rides_the_look_and_an_unknown_one_is_solid() {
    let read = |appearance: serde_json::Value| -> WorkspaceBundle {
        serde_json::from_value(serde_json::json!({ "appearance": appearance })).unwrap()
    };

    let old = read(serde_json::json!({}));
    assert_eq!(
        old.appearance.window_background,
        rox_design::palette::WindowBackground::Solid
    );
    let newer = read(serde_json::json!({ "window_background": "prism", "seams": false }));
    assert_eq!(
        newer.appearance.window_background,
        rox_design::palette::WindowBackground::Solid
    );
    assert!(!newer.appearance.seams, "the rest of the look still loads");

    let mut settings = Settings::default();
    read(serde_json::json!({ "window_background": "frosted" })).apply_to(&mut settings);
    let saved = WorkspaceBundle::from_settings("kept".to_string(), &settings);
    let written = serde_json::to_value(&saved).unwrap();
    assert_eq!(written["appearance"]["window_background"], "frosted");
}

#[test]
fn window_rounding_goes_past_the_slider_and_stays_a_number() {
    for (written, held) in [(80.0, 80.0), (1e9, 4096.0), (-3.0, 0.0), (f32::NAN, 0.0)] {
        let mut settings = Settings::default();
        declared::WINDOW_ROUNDING.write(&mut settings, written);
        let corrected = declared::bound_all(&mut settings, &Settings::default());
        assert_eq!(corrected, written != held, "{written}");
        assert_eq!(declared::WINDOW_ROUNDING.read(&settings), held);
    }
}

#[test]
fn frame_clamps_each_knob_to_its_ceiling() {
    let clamped = Frame {
        margin: Sides::all(MARGIN_MAX + 100.0),
        padding: Sides::all(-5.0),
        rounding: ROUNDING_MAX + 1.0,
        border: Sides::all(1.0).with(palette::Side::Top, BORDER_MAX + 10.0),
    }
    .clamped();
    assert_eq!(clamped.margin, Sides::all(MARGIN_MAX));
    assert_eq!(clamped.padding, Sides::ZERO);
    assert_eq!(clamped.rounding, ROUNDING_MAX);
    assert_eq!(
        clamped.border,
        Sides::all(1.0).with(palette::Side::Top, BORDER_MAX)
    );
}

#[test]
fn frame_resets_non_finite_knobs() {
    let clamped = Frame {
        margin: Sides::all(f32::NAN),
        padding: Sides::all(f32::INFINITY),
        rounding: 6.0,
        border: Sides::all(2.0),
    }
    .clamped();
    assert_eq!(clamped.margin, Sides::ZERO);
    assert_eq!(clamped.padding, Sides::ZERO);
    assert_eq!(clamped.rounding, 6.0);
    assert_eq!(clamped.border, Sides::all(2.0));
}

#[test]
fn settings_roundtrip_preserves_fields() {
    let mut src = Settings {
        theme: Theme::Light,
        app_font_size: 20.0,
        watch_library: false,
        fold_case: true,
        quit_to_tray: true,
        ..Default::default()
    };
    src.library_roots.push(PathBuf::from("/music"));

    let json = serde_json::to_string_pretty(&src).unwrap();
    let back: Settings = serde_json::from_str(&json).unwrap();
    assert!(back.theme == Theme::Light);
    assert_eq!(back.app_font_size, 20.0);
    assert!(!back.watch_library);
    assert!(back.fold_case);
    assert!(back.quit_to_tray);
    assert_eq!(back.library_roots, vec![PathBuf::from("/music")]);
}

#[test]
fn post_shader_round_trips_and_defaults_off() {
    let mut src = Settings::default();
    src.post_shader.enabled = true;
    src.post_shader.path = Some(PathBuf::from("/shaders/crt.wgsl"));
    src.post_shader.all_windows = true;
    let json = serde_json::to_string_pretty(&src).unwrap();
    let back: Settings = serde_json::from_str(&json).unwrap();
    assert!(back.post_shader.enabled);
    assert_eq!(
        back.post_shader.path,
        Some(PathBuf::from("/shaders/crt.wgsl"))
    );
    assert!(back.post_shader.all_windows);

    let older: Settings = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
    assert!(!older.post_shader.enabled);
    assert!(older.post_shader.path.is_none());
    assert!(!older.post_shader.all_windows);
    assert!(older.post_shader.routes.is_empty());
}

#[test]
fn post_shader_routes_round_trip_and_stay_out_of_older_files() {
    let mut src = Settings::default();
    src.post_shader.routes = vec![Route {
        enabled: true,
        signal: 7,
        target: "slot3".to_string(),
        from: 0.25,
        to: 1.5,
        ..Route::default()
    }];
    let json = serde_json::to_string_pretty(&src).unwrap();
    let back: Settings = serde_json::from_str(&json).unwrap();
    assert_eq!(back.post_shader.routes.len(), 1);
    assert_eq!(back.post_shader.routes[0].signal, 7);
    assert_eq!(back.post_shader.routes[0].target, "slot3");
    assert_eq!(back.post_shader.routes[0].to, 1.5);

    let bare = serde_json::to_string(&Settings::default()).unwrap();
    assert!(!bare.contains("routes"));

    let older: Settings = serde_json::from_str(r#"{"post_shader":{"enabled":true}}"#).unwrap();
    assert!(older.post_shader.routes.is_empty());
}

#[test]
fn replay_gain_save_round_trips_and_defaults_to_the_database() {
    let mut src = Settings::default();
    src.replay_gain.save = ReplayGainSave::Tags;
    let json = serde_json::to_string_pretty(&src).unwrap();
    assert!(json.contains("\"save\": \"tags\""), "{json}");
    let back: Settings = serde_json::from_str(&json).unwrap();
    assert_eq!(back.replay_gain.save, ReplayGainSave::Tags);

    let older: ReplayGainSettings = serde_json::from_str(r#"{"mode":"track"}"#).unwrap();
    assert_eq!(older.save, ReplayGainSave::Database);
}

#[test]
fn acoustic_save_round_trips_and_defaults_to_the_database() {
    let mut src = Settings::default();
    assert_eq!(src.acoustic_save, AcousticSave::Database);
    src.acoustic_save = AcousticSave::Tags;
    let json = serde_json::to_string_pretty(&src).unwrap();
    assert!(json.contains("\"acoustic_save\": \"tags\""), "{json}");
    let back: Settings = serde_json::from_str(&json).unwrap();
    assert_eq!(back.acoustic_save, AcousticSave::Tags);

    let older: Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(older.acoustic_save, AcousticSave::Database);
    let newer: Settings = serde_json::from_str(r#"{"acoustic_save":"cloud"}"#).unwrap();
    assert_eq!(newer.acoustic_save, AcousticSave::Database);
}

#[test]
fn replay_gain_auto_round_trips_and_defaults_to_off() {
    let mut src = Settings::default();
    assert!(!src.replay_gain.auto);
    src.replay_gain.auto = true;
    let json = serde_json::to_string_pretty(&src).unwrap();
    let back: Settings = serde_json::from_str(&json).unwrap();
    assert!(back.replay_gain.auto);

    let older: ReplayGainSettings = serde_json::from_str(r#"{"mode":"track"}"#).unwrap();
    assert!(!older.auto);
}

#[test]
fn shard_files_roundtrip() {
    let mut session = SessionState {
        volume: 1.5,
        muted: true,
        shuffle: true,
        last_scan: 12345,
        ..Default::default()
    };
    session.set_loop_mode(LoopMode::All);
    let back: SessionState =
        serde_json::from_str(&serde_json::to_string(&session).unwrap()).unwrap();
    assert_eq!(back.volume, 1.5);
    assert!(back.muted);
    assert!(back.shuffle);
    assert!(back.loop_mode() == LoopMode::All);
    assert_eq!(back.last_scan, 12345);

    let mut accounts = AccountsState::default();
    accounts
        .lastfm
        .connect("api-key", "sk".into(), "zealsprince".into());
    accounts.listenbrainz.token = "a-user-token".into();
    accounts.listenbrainz.username = Some("zealsprince".into());
    accounts.listenbrainz.url = "https://api.listenbrainz.org/1/".into();
    let back: AccountsState =
        serde_json::from_str(&serde_json::to_string(&accounts).unwrap()).unwrap();
    assert_eq!(back.lastfm.username("api-key"), "zealsprince");
    assert_eq!(back.listenbrainz.token, "a-user-token");
    assert_eq!(back.listenbrainz.username.as_deref(), Some("zealsprince"));
    assert_eq!(back.listenbrainz.url, "https://api.listenbrainz.org/1/");

    let windows = WindowsState {
        main: Some(WindowState {
            x: 10.0,
            y: 20.0,
            width: 800.0,
            height: 600.0,
            maximized: true,
            pinned: true,
            display: Some(DisplayKey::from_u128(7)),
        }),
        queue_view: Some(serde_json::json!({ "columns": ["title"] })),
        placements: BTreeMap::from([
            (
                "Mini".to_string(),
                LayoutPlacement {
                    origin: Some(WindowOrigin { x: 40.0, y: 50.0 }),
                    pinned: true,
                },
            ),
            ("Full".to_string(), LayoutPlacement::default()),
        ]),
        ..Default::default()
    };
    let back: WindowsState =
        serde_json::from_str(&serde_json::to_string(&windows).unwrap()).unwrap();
    assert_eq!(back.main.map(|w| w.width), Some(800.0));
    assert_eq!(back.main.map(|w| w.pinned), Some(true));
    assert_eq!(
        back.main.and_then(|w| w.display),
        Some(DisplayKey::from_u128(7))
    );
    assert!(back.queue_view.is_some());
    let mini = back.placements["Mini"];
    assert_eq!(mini.origin, Some(WindowOrigin { x: 40.0, y: 50.0 }));
    assert!(mini.pinned);
    assert_eq!(back.placements["Full"].origin, None);
}

#[test]
fn presets_shard_roundtrips() {
    let presets = PresetsState {
        panel_presets: vec![PanelPreset {
            name: "Big Cover".into(),
            panel: serde_json::json!({ "panel_name": "cover art" }),
        }],
    };
    let json = serde_json::to_string(&presets).unwrap();
    let back: PresetsState = serde_json::from_str(&json).unwrap();
    assert_eq!(back.panel_presets.len(), 1);
    assert_eq!(back.panel_presets[0].name, "Big Cover");
    assert_eq!(back.panel_presets[0].panel_name(), Some("cover art"));

    assert_eq!(
        serde_json::to_string(&PresetsState::default()).unwrap(),
        "{}"
    );
    let junk: PresetsState =
        serde_json::from_str(r#"{"panel_presets": [{"name": 3}, {"name": "Ok", "panel": {}}]}"#)
            .unwrap();
    assert_eq!(junk.panel_presets.len(), 1);
    assert_eq!(junk.panel_presets[0].name, "Ok");
}

#[test]
fn settings_file_carries_only_preferences() {
    let mut src = dressed();
    src.accounts
        .lastfm
        .connect("api-key", "a-real-secret".into(), "zealsprince".into());
    src.session.volume = 0.5;
    src.windows.main = Some(WindowState {
        x: 1.0,
        y: 2.0,
        width: 800.0,
        height: 600.0,
        maximized: false,
        pinned: false,
        display: None,
    });
    let json = serde_json::to_string(&src).unwrap();
    for key in [
        "look",
        "layouts",
        "palette_dark",
        "surface_opacity",
        "rating_style",
        "workspaces",
        "\"windows\"",
        "main",
        "tag_editor",
        "queue_view",
        "session",
        "\"volume\"",
        "muted",
        "shuffle",
        "last_queue",
        "last_scan",
        "accounts",
        "lastfm",
        "providers",
        "discord",
        "sessions",
        "a-real-secret",
    ] {
        assert!(!json.contains(key), "settings.json still carries {key}");
    }
}

// No test turns Volume Boost on, so its running copy is the default here.
#[test]
fn volume_boost_starts_off_and_holds_the_ceiling_at_100_percent() {
    assert!(!Settings::default().volume_boost);
    assert_eq!(volume_ceiling(), 1.0);
}

#[test]
fn look_file_roundtrips() {
    let mut src = dressed().look;
    src.active_layout = Some("one".into());
    src.layout = Some(serde_json::json!({ "dock": "live" }));
    src.layout_edits.insert(
        "two".into(),
        LayoutEdit {
            dump: serde_json::json!({ "k": "edited" }),
            size: None,
        },
    );

    let json = serde_json::to_string_pretty(&src).unwrap();
    let back: LookState = serde_json::from_str(&json).unwrap();
    assert_eq!(back.active_layout.as_deref(), Some("one"));
    assert_eq!(back.layout, src.layout);
    assert_eq!(back.layout_edits.len(), 1);
    assert_eq!(back.bundle.layouts.len(), 1);
    assert_eq!(back.bundle.appearance.surface_opacity, 0.5);
    assert!(back.bundle.appearance.rating_style == RatingStyle::Numeric);
    assert_eq!(
        back.bundle.palette_dark.get("accent").map(String::as_str),
        Some("#336699")
    );
}

#[test]
fn settings_deserialize_tolerates_drift() {
    let json = r#"{ "fold_case": true, "some_future_knob": 42, "quit_to_tray": true }"#;
    let s: Settings = serde_json::from_str(json).unwrap();
    assert!(s.fold_case);
    assert!(s.quit_to_tray);
    assert!(s.watch_library);
    assert!(s.theme == Theme::default());

    assert!(!s.design_mode);

    let session: SessionState = serde_json::from_str(r#"{ "muted": true }"#).unwrap();
    assert!(session.muted);
    assert_eq!(session.volume, SessionState::default().volume);
    assert!(session.loop_mode() == LoopMode::Off);
}

#[test]
fn loop_mode_wire_names_round_trip() {
    let mut s = SessionState::default();
    for (mode, wire) in [
        (LoopMode::Off, "off"),
        (LoopMode::All, "all"),
        (LoopMode::One, "one"),
    ] {
        s.set_loop_mode(mode);
        assert_eq!(s.loop_mode, wire);
        assert!(s.loop_mode() == mode);
    }
    s.loop_mode = "garbage".into();
    assert!(s.loop_mode() == LoopMode::Off);
}

#[test]
fn a_short_sub_object_costs_only_itself() {
    let json = serde_json::json!({
        "volume": 0.3,
        "shuffle": true,
        "last_scan": 12345,
        "update_cache": { "checked_at": 99, "latest": "1.9.0" },
    });
    let session: SessionState = serde_json::from_value(json).unwrap();
    assert_eq!(session.volume, 0.3);
    assert!(session.shuffle);
    assert_eq!(session.last_scan, 12345);
    assert_eq!(
        session.update_cache.map(|c| c.latest),
        Some("1.9.0".to_string())
    );

    let json = serde_json::json!({
        "window": { "x": 1.0, "y": 2.0, "width": 800.0, "height": 600.0 },
    });
    let windows: WindowsState = serde_json::from_value(json).unwrap();
    assert_eq!(windows.main.map(|w| w.height), Some(600.0));
}

#[test]
fn a_broken_preset_costs_only_that_preset() {
    let json = serde_json::json!({
        "layouts": [
            { "name": "good", "dump": { "k": "v" } },
            { "name": "broken" },
            { "name": "also good", "dump": { "k": "v2" } },
        ],
        "primary_layout": "good",
        "palette_dark": { "accent": "#336699" },
    });
    let bundle: WorkspaceBundle = serde_json::from_value(json).unwrap();
    let names: Vec<&str> = bundle.layouts.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["good", "also good"]);
    assert_eq!(bundle.primary_layout.as_deref(), Some("good"));
    assert_eq!(
        bundle.palette_dark.get("accent").map(String::as_str),
        Some("#336699")
    );
}

#[test]
fn a_broken_working_copy_costs_only_that_copy() {
    let json = serde_json::json!({
        "bundle": {
            "signals": [
                { "id": 1, "name": "Kick" },
                { "source": { "nonsense": true } },
            ],
        },
        "layout_edits": {
            "good": { "dump": { "k": "v" } },
            "broken": { "size": { "width": 100.0, "height": 100.0 } },
        },
        "active_layout": "good",
    });
    let look: LookState = serde_json::from_value(json).unwrap();
    assert_eq!(look.layout_edits.len(), 1);
    assert!(look.layout_edits.contains_key("good"));
    assert_eq!(look.bundle.signals.len(), 1);
    assert_eq!(look.bundle.signals[0].name, "Kick");
    assert_eq!(look.active_layout.as_deref(), Some("good"));
}

#[test]
fn a_signal_of_an_unknown_kind_costs_only_that_signal() {
    let json = serde_json::json!({
        "bundle": {
            "signals": [
                { "id": 1, "name": "Kick", "source": { "kind": "band", "lo": 30.0, "hi": 120.0 } },
                { "id": 2, "source": { "kind": "sparkle", "lo": 30.0, "hi": 120.0 } },
                { "id": 3, "source": { "kind": "beat", "lo": 30.0, "hi": 120.0 }, "threshold": 0.4 },
            ],
        },
        "active_layout": "good",
    });
    let look: LookState = serde_json::from_value(json).unwrap();

    let ids: Vec<u64> = look.bundle.signals.iter().map(|s| s.id).collect();
    assert_eq!(ids, [1, 3]);
    assert!(matches!(
        look.bundle.signals[1].source,
        rox_viz::signal::Source::Beat { lo, hi } if lo == 30.0 && hi == 120.0
    ));
    assert_eq!(look.active_layout.as_deref(), Some("good"));
}

#[test]
fn approved_shaders_ride_the_session_shard() {
    let mut session = SessionState::default();
    assert!(session.approved_shaders.is_empty());
    let written = serde_json::to_value(&session).expect("dump");
    assert!(
        written.get("approved_shaders").is_none(),
        "an empty list writes no key"
    );

    session.approved_shaders.insert("beef".to_string());
    session.approved_shaders.insert("cafe".to_string());
    let written = serde_json::to_value(&session).expect("dump");
    let read: SessionState = serde_json::from_value(written.clone()).expect("read back");
    assert!(read.approved_shaders.contains("beef"));
    assert!(read.approved_shaders.contains("cafe"));
    assert_eq!(read.approved_shaders.len(), 2);

    assert_eq!(
        written["approved_shaders"],
        serde_json::json!(["beef", "cafe"])
    );

    let older: SessionState =
        serde_json::from_value(serde_json::json!({ "volume": 0.4 })).expect("read");
    assert!(older.approved_shaders.is_empty());

    let bundle = serde_json::to_value(WorkspaceBundle::default()).expect("dump");
    assert!(bundle.get("approved_shaders").is_none());
}

#[test]
fn approved_plugins_ride_the_session_shard() {
    let mut session = SessionState::default();
    let written = serde_json::to_value(&session).expect("dump");
    assert!(
        written.get("approved_plugins").is_none(),
        "an empty map writes no key"
    );

    session
        .approved_plugins
        .insert("tones".to_string(), "beef".to_string());
    let written = serde_json::to_value(&session).expect("dump");
    let read: SessionState = serde_json::from_value(written.clone()).expect("read back");
    assert_eq!(
        read.approved_plugins.get("tones").map(String::as_str),
        Some("beef")
    );
    assert_eq!(
        written["approved_plugins"],
        serde_json::json!({ "tones": "beef" })
    );

    let older: SessionState =
        serde_json::from_value(serde_json::json!({ "volume": 0.4 })).expect("read");
    assert!(older.approved_plugins.is_empty());

    let settings = serde_json::to_value(Settings::default()).expect("dump");
    assert!(settings.get("approved_plugins").is_none());
    let bundle = serde_json::to_value(WorkspaceBundle::default()).expect("dump");
    assert!(bundle.get("approved_plugins").is_none());
}

#[test]
fn a_plugin_is_approved_for_one_hash_only() {
    APPROVED_PLUGINS
        .write()
        .unwrap()
        .insert("plugin/rox-test-plugin".to_string(), "beef".to_string());

    assert!(plugin_approved(Kind::Plugin, "rox-test-plugin", "beef"));
    assert!(!plugin_approved(Kind::Plugin, "rox-test-plugin", "cafe"));
    assert!(!plugin_approved(Kind::Plugin, "rox-test-plugin", ""));
    assert!(!plugin_approved(Kind::Plugin, "rox-other-plugin", "beef"));

    APPROVED_PLUGINS
        .write()
        .unwrap()
        .remove("plugin/rox-test-plugin");
}

#[test]
fn an_approval_counts_only_for_the_kind_it_was_given_to() {
    APPROVED_PLUGINS
        .write()
        .unwrap()
        .insert("renderer/rox-test-shared".to_string(), "beef".to_string());

    assert!(plugin_approved(Kind::Renderer, "rox-test-shared", "beef"));
    assert!(!plugin_approved(Kind::Plugin, "rox-test-shared", "beef"));

    APPROVED_PLUGINS
        .write()
        .unwrap()
        .remove("renderer/rox-test-shared");
    assert!(!plugin_approved(Kind::Renderer, "rox-test-shared", "beef"));
}

#[test]
fn an_approval_doesnt_survive_forgetting_the_plugin() {
    let name = Kind::Renderer.name("rox-test-gone");
    APPROVED_PLUGINS
        .write()
        .unwrap()
        .insert(name.clone(), "beef".to_string());

    let mut settings = Settings::default();
    settings
        .session
        .approved_plugins
        .insert(name.clone(), "beef".to_string());
    settings.accounts.plugins.push(PluginRecord {
        id: "rox-test-gone".into(),
        kind: Kind::Renderer,
        enabled: true,
        hash: "beef".into(),
        ..Default::default()
    });
    settings.accounts.plugins.push(PluginRecord {
        id: "rox-test-gone".into(),
        kind: Kind::Plugin,
        ..Default::default()
    });

    take_approval(Kind::Renderer, "rox-test-gone");
    forget_plugin_in(&mut settings, Kind::Renderer, "rox-test-gone");

    assert!(!plugin_approved(Kind::Renderer, "rox-test-gone", "beef"));
    assert!(!settings.session.approved_plugins.contains_key(&name));
    assert!(
        settings
            .accounts
            .plugins
            .iter()
            .all(|record| record.kind == Kind::Plugin),
        "the plugin sharing its id keeps its record"
    );
}

#[test]
fn the_approved_list_is_a_set() {
    let print = "0123456789abcdef-not-a-real-hash";
    assert!(!shader_approved(print));
    assert!(note_approved(print), "the first approval is news");
    assert!(shader_approved(print));
    assert!(
        !note_approved(print),
        "the second is not, so nothing writes"
    );
    forget_approved(print);
    assert!(!shader_approved(print));
}

#[test]
fn a_broken_queue_costs_only_the_queue() {
    let json = serde_json::json!({
        "volume": 0.4,
        "loop_mode": "all",
        "shuffle": true,
        "last_scan": 12345,
        "last_queue": { "entries": [{ "id": 1, "explicit": false }, { "id": "not a number" }] },
    });
    let session: SessionState = serde_json::from_value(json).unwrap();
    assert!(session.last_queue.is_none());
    assert_eq!(session.volume, 0.4);
    assert!(session.loop_mode() == LoopMode::All);
    assert!(session.shuffle);
    assert_eq!(session.last_scan, 12345);
}

#[test]
fn a_saved_entry_keeps_what_it_was_queued_from_and_an_old_file_reads_without_it() {
    let from = QueuedFrom {
        kind: "playlist".into(),
        id: "7".into(),
        name: "Mix".into(),
    };
    let queue = QueueState {
        entries: vec![
            QueuedTrack {
                id: 1,
                sub: 0,
                explicit: false,
                from: Some(from.clone()),
                origin: Some("Alpha".into()),
                refill: false,
            },
            QueuedTrack {
                id: 2,
                sub: 0,
                explicit: true,
                from: None,
                origin: None,
                refill: false,
            },
        ],
        ..QueueState::default()
    };

    let text = serde_json::to_value(&queue).unwrap();
    assert!(
        text["entries"][1].get("from").is_none(),
        "an untagged entry writes what an older rox wrote"
    );
    assert!(text["entries"][1].get("origin").is_none());
    let back: QueueState = serde_json::from_value(text).unwrap();
    assert_eq!(back.entries[0].from, Some(from));
    assert_eq!(back.entries[0].origin.as_deref(), Some("Alpha"));
    assert_eq!(back.entries[1].from, None);

    let old = serde_json::json!({ "entries": [{ "id": 3, "explicit": false }] });
    let old: QueueState = serde_json::from_value(old).unwrap();
    assert_eq!(old.entries[0].from, None);
    assert_eq!(old.entries[0].origin, None);

    let damaged = serde_json::json!({ "entries": [{ "id": 4, "explicit": false, "from": 5 }] });
    let damaged: QueueState = serde_json::from_value(damaged).unwrap();
    assert_eq!(
        damaged.entries.len(),
        1,
        "a damaged context drops, the entry stays"
    );
    assert_eq!(damaged.entries[0].from, None);
}

#[test]
fn a_saved_queue_round_trips_its_subs() {
    let state = SessionState {
        last_track: Some(LastTrack {
            id: 7,
            sub: 3,
            position_secs: 12.5,
        }),
        last_queue: Some(QueueState {
            entries: vec![
                QueuedTrack {
                    id: 7,
                    sub: 3,
                    explicit: false,
                    from: None,
                    origin: None,
                    refill: false,
                },
                QueuedTrack {
                    id: 8,
                    sub: 4,
                    explicit: true,
                    from: None,
                    origin: None,
                    refill: false,
                },
                QueuedTrack {
                    id: 9,
                    sub: 0,
                    explicit: false,
                    from: None,
                    origin: None,
                    refill: false,
                },
            ],
            cursor: 1,
            position_secs: 12.5,
            station: String::new(),
        }),
        ..SessionState::default()
    };
    let text = serde_json::to_string(&state).unwrap();
    let back: SessionState = serde_json::from_str(&text).unwrap();
    let queue = back.last_queue.expect("the queue survives the round trip");
    let subs: Vec<u16> = queue.entries.iter().map(|e| e.sub).collect();
    assert_eq!(subs, [3, 4, 0]);
    assert_eq!(queue.cursor, 1);
    assert!(queue.entries[1].explicit);
    let last = back.last_track.expect("the single-track fallback too");
    assert_eq!((last.id, last.sub), (7, 3));

    let json = serde_json::json!({
        "last_track": { "id": 7, "position_secs": 12.5 },
        "last_queue": {
            "entries": [{ "id": 7, "explicit": false }, { "id": 8, "explicit": true }],
            "cursor": 1,
        },
    });
    let old: SessionState = serde_json::from_value(json).unwrap();
    let queue = old
        .last_queue
        .expect("an entry without a sub still reads, so the queue survives");
    assert_eq!(queue.entries.len(), 2);
    assert!(
        queue.entries.iter().all(|e| e.sub == 0),
        "a missing sub reads as a plain file"
    );
    assert_eq!(old.last_track.map(|t| t.sub), Some(0));
}

#[test]
fn an_unknown_shuffle_mode_costs_only_the_mode() {
    let json = serde_json::json!({
        "volume": 0.4,
        "muted": true,
        "loop_mode": "all",
        "shuffle": true,
        "shuffle_mode": "genre",
        "last_scan": 12345,
        "last_queue": { "entries": [{ "id": 1, "explicit": false }], "cursor": 0 },
    });
    let session: SessionState = serde_json::from_value(json).unwrap();
    assert_eq!(session.shuffle_mode, ShuffleMode::Random);
    assert!(!session.keep_groupings);
    assert_eq!(session.volume, 0.4);
    assert!(session.muted);
    assert!(session.loop_mode() == LoopMode::All);
    assert!(session.shuffle);
    assert_eq!(session.last_scan, 12345);
    assert!(session.last_queue.is_some());

    let session: SessionState =
        serde_json::from_value(serde_json::json!({ "shuffle_mode": "similar" })).unwrap();
    assert_eq!(session.shuffle_mode, ShuffleMode::Similar);
    let session: SessionState =
        serde_json::from_value(serde_json::json!({ "shuffle_mode": "albums" })).unwrap();
    assert_eq!(session.shuffle_mode, ShuffleMode::Albums);
    let session: SessionState =
        serde_json::from_value(serde_json::json!({ "shuffle_mode": 7 })).unwrap();
    assert_eq!(session.shuffle_mode, ShuffleMode::Random);
}

#[test]
fn an_unknown_enum_word_costs_only_its_field() {
    let settings: Settings = serde_json::from_value(serde_json::json!({
        "theme": "midnight",
        "library_roots": ["/music"],
        "eq": { "enabled": true, "analyzer": "spectrogram" },
        "replay_gain": { "mode": "loudest", "save": "cloud", "preamp_db": 3.0 },
    }))
    .unwrap();
    assert!(settings.theme == Theme::default());
    assert_eq!(settings.library_roots, vec![PathBuf::from("/music")]);
    assert!(settings.eq.enabled);
    assert_eq!(settings.eq.analyzer, AnalyzerStyle::default());
    assert_eq!(settings.replay_gain.mode, GainModeSetting::default());
    assert_eq!(settings.replay_gain.save, ReplayGainSave::default());
    assert_eq!(settings.replay_gain.preamp_db, 3.0);

    let accounts: AccountsState = serde_json::from_value(serde_json::json!({
        "lastfm": { "sessions": { "api-key": { "key": "a-real-secret" } } },
        "providers": { "lyrics_save": "somewhere-else", "musicbrainz": false },
    }))
    .unwrap();
    assert!(accounts.providers.lyrics_save == LyricsSave::default());
    assert!(!accounts.providers.musicbrainz);
    assert_eq!(
        accounts.lastfm.session("api-key").map(|s| s.key.as_str()),
        Some("a-real-secret")
    );
    assert!(accounts.listenbrainz.token.is_empty());
    assert!(accounts.listenbrainz.username.is_none());
    assert!(accounts.listenbrainz.url.is_empty());

    let look: LookState = serde_json::from_value(serde_json::json!({
        "bundle": {
            "appearance": { "rating_style": "hearts", "rating_dots": true },
            "palette_dark": { "accent": "#336699" },
        },
    }))
    .unwrap();
    assert!(look.bundle.appearance.rating_style == RatingStyle::default());
    assert!(look.bundle.appearance.rating_dots);
    assert_eq!(
        look.bundle.palette_dark.get("accent").map(String::as_str),
        Some("#336699")
    );
}

#[test]
fn the_acoustid_provider_fields_round_trip_and_default() {
    let providers = Providers {
        acoustid: false,
        acoustid_key: "a-registered-application-key".to_string(),
        ..Providers::default()
    };
    let text = serde_json::to_string(&providers).unwrap();
    let read: Providers = serde_json::from_str(&text).unwrap();
    assert!(!read.acoustid);
    assert_eq!(read.acoustid_key, "a-registered-application-key");
    assert!(read.musicbrainz);

    let old: Providers = serde_json::from_value(serde_json::json!({
        "lrclib": true,
        "musicbrainz": false,
    }))
    .unwrap();
    assert!(old.acoustid);
    assert!(old.acoustid_key.is_empty());
    assert!(!old.musicbrainz);
}

#[test]
fn a_lookup_at_a_tracks_start_is_off_until_turned_on() {
    assert!(!Providers::default().lyrics_on_start);
    assert!(!AccountsState::lookups_off().providers.lyrics_on_start);

    let old: Providers = serde_json::from_value(serde_json::json!({ "lrclib": true })).unwrap();
    assert!(!old.lyrics_on_start);

    let on = Providers {
        lyrics_on_start: true,
        ..Providers::default()
    };
    let text = serde_json::to_string(&on).unwrap();
    let read: Providers = serde_json::from_str(&text).unwrap();
    assert!(read.lyrics_on_start);
}

#[test]
fn suggesting_covers_is_off_until_turned_on() {
    assert!(!Providers::default().suggest_covers);
    assert!(!AccountsState::lookups_off().providers.suggest_covers);

    let old: Providers = serde_json::from_value(serde_json::json!({ "itunes": true })).unwrap();
    assert!(!old.suggest_covers);

    let on = Providers {
        suggest_covers: true,
        ..Providers::default()
    };
    let text = serde_json::to_string(&on).unwrap();
    let read: Providers = serde_json::from_str(&text).unwrap();
    assert!(read.suggest_covers);
}

#[test]
fn the_discord_card_lines_round_trip_and_default() {
    let discord = DiscordSettings {
        enabled: true,
        first_line: "%title%".to_string(),
        second_line: String::new(),
        hover_line: "%genre%".to_string(),
        status_line: DiscordStatusLine::Second,
        ..DiscordSettings::default()
    };
    let text = serde_json::to_string(&discord).unwrap();
    let read: DiscordSettings = serde_json::from_str(&text).unwrap();
    assert_eq!(read.first_line, "%title%");
    assert!(read.second_line.is_empty());
    assert_eq!(read.hover_line, "%genre%");
    assert_eq!(read.status_line, DiscordStatusLine::Second);

    let old: DiscordSettings = serde_json::from_value(serde_json::json!({
        "enabled": true,
        "show_lastfm_button": false,
    }))
    .unwrap();
    assert_eq!(old.first_line, DEFAULT_PRESENCE_FIRST_LINE);
    assert_eq!(old.second_line, DEFAULT_PRESENCE_SECOND_LINE);
    assert_eq!(old.hover_line, DEFAULT_PRESENCE_HOVER);
    assert_eq!(old.status_line, DiscordStatusLine::First);
    assert!(old.enabled);
    assert!(!old.show_lastfm_button);

    let newer: DiscordSettings = serde_json::from_value(serde_json::json!({
        "enabled": true,
        "status_line": "third",
    }))
    .unwrap();
    assert_eq!(newer.status_line, DiscordStatusLine::First);
    assert!(newer.enabled);
}

#[test]
fn a_broken_window_shape_costs_only_that_window() {
    let json = serde_json::json!({
        "main": { "x": 1.0, "y": 2.0, "width": 800.0, "height": 600.0, "maximized": false },
        "stats": { "width": "wide" },
        "console": { "width": 700.0, "height": 300.0 },
    });
    let windows: WindowsState = serde_json::from_value(json).unwrap();
    assert!(windows.stats.is_none());
    assert!(windows.cover_inspector.is_none());
    assert_eq!(windows.main.map(|w| w.width), Some(800.0));
    assert_eq!(windows.console.map(|s| s.width), Some(700.0));
}

#[test]
fn a_rewritten_weights_file_stamps_differently() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(format!("rox-stamp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("weights.safetensors");
    std::fs::write(&path, b"one checkpoint").unwrap();
    let first = file_stamp(&path).unwrap();
    std::fs::write(&path, b"a different checkpoint").unwrap();
    assert_ne!(file_stamp(&path), Some(first));
    assert_eq!(file_stamp(&dir), None);
    assert_eq!(file_stamp(&dir.join("gone")), None);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_migrated_load_rewrites_an_unmoved_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(format!("rox-shard-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("shard.json");
    std::fs::write(&path, r#"{"stale": true}"#).unwrap();
    let print = serde_json::to_string(&SessionState::default()).ok();

    write_shard(
        path.clone(),
        "shard",
        &print,
        &print,
        false,
        &SessionState::default(),
    );
    assert!(std::fs::read_to_string(&path).unwrap().contains("stale"));

    write_shard(
        path.clone(),
        "shard",
        &print,
        &print,
        true,
        &SessionState::default(),
    );
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(!written.contains("stale"));
    assert!(written.contains("volume"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_v1_look_moves_its_assets_to_files_once() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(format!("rox-drain-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let shard = dir.join("workspace.json");
    let assets_dir = dir.join("assets");

    let v1 = serde_json::json!({
        "bundle": {
            "version": 1,
            "shaders": [{
                "name": "Serpent",
                "source": "// @asset plate: plate.png",
                "assets": [{ "file": "plate.png", "data": BASE64.encode(b"plate") }],
            }],
        },
    })
    .to_string();
    std::fs::write(&shard, &v1).unwrap();

    let mut look: LookState = serde_json::from_str(&v1).unwrap();
    assert!(drain_v1_look_in(&mut look, &assets_dir, &shard, false));

    let backup = dir.join("backup/1.36.5/workspace.json");
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), v1);
    assert_eq!(look.bundle.version, WORKSPACE_VERSION);
    let asset = &look.bundle.assets[0];
    assert_eq!(look.bundle.shaders[0].assets[0].asset, asset.id);
    assert_eq!(
        std::fs::read(assets_dir.join(&asset.file)).unwrap(),
        b"plate"
    );

    assert!(write_json(&shard, &look, "look"));
    let written = std::fs::read_to_string(&shard).unwrap();
    assert!(!written.contains("\"data\""), "{written}");

    let mut again: LookState = serde_json::from_str(&written).unwrap();
    assert!(!drain_v1_look_in(&mut again, &assets_dir, &shard, false));
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), v1);
    assert_eq!(again.bundle.assets, look.bundle.assets);

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_v1_look_backs_up_past_a_dangling_link_at_the_backup_name() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp
        .path()
        .join(format!("rox-drain-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let shard = dir.join("workspace.json");
    let backup = dir.join("backup/1.36.5/workspace.json");
    let target = dir.join("not-yet");
    std::fs::create_dir_all(dir.join("backup/1.36.5")).unwrap();
    std::os::unix::fs::symlink(&target, &backup).unwrap();

    let v1 = serde_json::json!({
        "bundle": {
            "version": 1,
            "shaders": [{
                "name": "Serpent",
                "source": "// @asset plate: plate.png",
                "assets": [{ "file": "plate.png", "data": BASE64.encode(b"plate") }],
            }],
        },
    })
    .to_string();
    std::fs::write(&shard, &v1).unwrap();

    let mut look: LookState = serde_json::from_str(&v1).unwrap();
    assert!(drain_v1_look_in(
        &mut look,
        &dir.join("assets"),
        &shard,
        false
    ));

    assert!(!target.exists(), "the link's target is never created");
    assert!(!backup.symlink_metadata().unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), v1);

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_v1_look_stays_as_it_is_when_its_backup_cant_be_made() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("rox");
    let elsewhere = tmp.path().join("elsewhere");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, dir.join("backup")).unwrap();
    let shard = dir.join("workspace.json");

    let v1 = serde_json::json!({
        "bundle": {
            "version": 1,
            "shaders": [{
                "name": "Serpent",
                "source": "// @asset plate: plate.png",
                "assets": [{ "file": "plate.png", "data": BASE64.encode(b"plate") }],
            }],
        },
    })
    .to_string();
    std::fs::write(&shard, &v1).unwrap();

    let mut look: LookState = serde_json::from_str(&v1).unwrap();
    assert!(!drain_v1_look_in(
        &mut look,
        &dir.join("assets"),
        &shard,
        false
    ));

    assert!(
        !look.bundle.shaders[0].assets[0].data.is_empty(),
        "the images stay inline"
    );
    assert!(!dir.join("assets").exists());
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
    assert_eq!(std::fs::read_to_string(&shard).unwrap(), v1);
}

#[test]
fn the_backdrop_visual_look_lives_in_the_bundle_not_the_machine_file() {
    let config = BackdropVisualConfig {
        enabled: true,
        strength: 0.8,
        tone: MilkdropTone {
            colors: MilkdropColors::Cover,
            ground: MilkdropGround::Dark,
        },
        locked: false,
        ..BackdropVisualConfig::default()
    };
    let machine = serde_json::to_value(&config).expect("serializes");
    assert!(machine.get("enabled").is_none());
    assert!(machine.get("strength").is_none());
    assert!(machine.get("colors").is_none());
    assert!(machine.get("ground").is_none());
    assert_eq!(machine["locked"], false);

    let look = config.look();
    let bundled = serde_json::to_value(look).expect("serializes");
    assert_eq!(bundled["enabled"], true);
    assert_eq!(bundled["colors"], "cover");
    assert_eq!(bundled["ground"], "dark");
    assert!(bundled.get("color").is_none(), "saving writes the new pair");

    let read: BackdropVisualConfig = serde_json::from_value(machine).expect("reads");
    assert!(!read.enabled, "the machine file says nothing about it");
    let merged = read.with_look(&look);
    assert!(merged.enabled);
    assert_eq!(merged.strength, 0.8);
    assert_eq!(merged.tone, look.tone);
    assert!(!merged.locked, "the machine's own field survives the merge");
}

#[test]
fn a_saved_milkdrop_color_loads_as_the_colors_and_ground_that_look_the_same() {
    let tone = |colors, ground| MilkdropTone { colors, ground };
    for (word, want) in [
        ("preset", tone(MilkdropColors::Preset, MilkdropGround::Dark)),
        ("theme", tone(MilkdropColors::Preset, MilkdropGround::Theme)),
        (
            "palette",
            tone(MilkdropColors::Palette, MilkdropGround::Theme),
        ),
        ("cover", tone(MilkdropColors::Cover, MilkdropGround::Theme)),
    ] {
        let look: MilkdropLook =
            serde_json::from_value(serde_json::json!({ "enabled": true, "color": word }))
                .expect("an old look reads");
        assert_eq!(look.tone, want, "{word}");
        assert!(look.enabled, "the fields beside it still read");
    }

    let nothing: MilkdropLook = serde_json::from_value(serde_json::json!({})).unwrap();
    assert_eq!(
        nothing.tone,
        tone(MilkdropColors::Preset, MilkdropGround::Theme),
        "the old default, Theme"
    );

    let both: MilkdropLook = serde_json::from_value(
        serde_json::json!({ "color": "preset", "colors": "cover", "ground": "theme" }),
    )
    .unwrap();
    assert_eq!(
        both.tone,
        tone(MilkdropColors::Cover, MilkdropGround::Theme),
        "the new pair wins"
    );

    let written = serde_json::to_value(MilkdropLook {
        tone: tone(MilkdropColors::Palette, MilkdropGround::Dark),
        ..MilkdropLook::default()
    })
    .unwrap();
    assert_eq!(written["colors"], "palette");
    assert_eq!(written["ground"], "dark");
    assert!(written.get("color").is_none());
    let back: MilkdropLook = serde_json::from_value(written).unwrap();
    assert_eq!(
        back.tone,
        tone(MilkdropColors::Palette, MilkdropGround::Dark)
    );
}

// No notice checks here: the DataDir notice is once per process and would hush every
// SaveFailed after it.
#[test]
fn the_data_folder_is_made_once_and_a_save_makes_it_again() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("rox");
    let made = AtomicBool::new(false);

    // A file in the way fails the make, and the next lookup tries again.
    std::fs::write(&dir, "").unwrap();
    make_once(&dir, &made);
    assert!(!made.load(Ordering::Relaxed));

    std::fs::remove_file(&dir).unwrap();
    make_once(&dir, &made);
    assert!(dir.is_dir());
    assert!(made.load(Ordering::Relaxed));

    std::fs::remove_dir(&dir).unwrap();
    make_once(&dir, &made);
    assert!(!dir.exists(), "made once, not at every lookup");

    assert!(write_json(
        &dir.join("session.json"),
        &SessionState::default(),
        "session"
    ));
    assert!(dir.join("session.json").is_file());
}

#[test]
fn a_damaged_settings_file_loads_as_defaults_and_keeps_its_text() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    let damaged = r#"{ "library_roots": ["/music"], "watch_library": "maybe" }"#;
    std::fs::write(&path, damaged).unwrap();

    let settings = Settings::read_core(&path);

    assert!(settings.library_roots.is_empty());

    let copies = guard::copies_in(tmp.path(), "settings.damaged-");
    assert_eq!(std::fs::read_to_string(&copies[0]).unwrap(), damaged);
}

#[test]
fn a_settings_file_that_parses_loads_with_its_text() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    std::fs::write(&path, r#"{ "library_roots": ["/music"] }"#).unwrap();

    let settings = Settings::read_core(&path);

    assert_eq!(settings.library_roots, [PathBuf::from("/music")]);
}

#[test]
fn a_damaged_accounts_file_holds_every_lookup_off_until_one_parses() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("accounts.json");
    std::fs::write(&path, "{ \"providers\": ").unwrap();

    let reset = Settings::read_accounts(&path);
    assert!(!reset.providers.musicbrainz && !reset.providers.lrclib);

    // Still off with the file moved aside, where a first run would read them as on.
    let again = Settings::read_accounts(&path);
    assert!(!again.providers.acoustid);

    assert!(write_json(&path, &AccountsState::default(), "accounts"));
    let saved = Settings::read_accounts(&path);
    assert!(saved.providers.musicbrainz);
}

#[test]
fn a_missing_accounts_file_is_still_a_first_run() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("accounts.json");

    let accounts = Settings::read_accounts(&path);
    assert!(accounts.providers.musicbrainz);
}

#[test]
fn a_held_file_is_never_written_over() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("session.json");
    std::fs::write(&path, "precious").unwrap();

    guard::hold(&path, "session", &std::io::Error::other("test"));

    assert!(!write_json(&path, &SessionState::default(), "session"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "precious");
}

#[cfg(unix)]
#[test]
fn an_unreadable_file_is_held_and_not_written_over() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("windows.json");
    std::fs::write(&path, r#"{ "main": null }"#).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();

    // Root reads it anyway, as inside the gate's namespace. The folder case in guard covers it.
    if std::fs::read(&path).is_ok() {
        return;
    }

    let _: WindowsState = load_shard(&path, "windows");
    assert!(!write_json(&path, &WindowsState::default(), "windows"));

    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        r#"{ "main": null }"#
    );
}

// A folder under a regular file can't be made, for root too.
#[test]
fn a_save_that_cannot_land_fails_and_leaves_no_temp_file() {
    let tmp = tempfile::tempdir().unwrap();
    let blocker = tmp.path().join("rox");
    std::fs::write(&blocker, "a file where the folder goes").unwrap();
    let path = blocker.join("settings.json");

    assert!(!write_json(&path, &SessionState::default(), "settings"));
    assert_eq!(
        std::fs::read_to_string(&blocker).unwrap(),
        "a file where the folder goes"
    );
}

#[test]
fn a_failed_rename_takes_its_temp_file_with_it() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("session.json");
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("inside"), "keeps the folder full").unwrap();

    assert!(!write_json(&path, &SessionState::default(), "session"));
    assert!(!path.with_extension("json.tmp").exists());
    assert!(path.join("inside").exists());
}

#[test]
fn a_bad_read_after_our_own_save_keeps_what_we_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("session.json");
    std::fs::write(&path, r#"{ "volume": 0.5 }"#).unwrap();
    let _: SessionState = load_shard(&path, "session");

    let saved = SessionState {
        volume: 0.25,
        ..SessionState::default()
    };
    assert!(write_json(&path, &saved, "session"));
    std::fs::write(&path, r#"{ "volu"#).unwrap();

    let read: SessionState = load_shard(&path, "session");
    assert_eq!(read.volume, 0.25);
}

#[test]
fn a_declared_number_comes_back_inside_its_bounds_on_load() {
    let stock = Settings::default();

    let mut big = Settings {
        app_font_size: 40.0,
        ..Default::default()
    };
    assert!(big.normalize());
    assert_eq!(big.app_font_size, rox_design::palette::FONT_SIZE_MAX);

    let mut lost = Settings {
        app_font_size: f32::NAN,
        ..Default::default()
    };
    lost.normalize();
    assert_eq!(lost.app_font_size, stock.app_font_size);

    let mut kept = Settings::default();
    kept.normalize();
    assert_eq!(kept.app_font_size, stock.app_font_size);
}

/// Shipped builds read the same session file, with the cache as they
/// knew it.
#[test]
fn an_update_cache_stays_readable_to_shipped_builds() {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Shipped {
        checked_at: u64,
        latest: String,
        url: String,
    }

    let marked = UpdateCache {
        checked_at: 99,
        latest: "2.0.0".to_string(),
        url: "https://x".to_string(),
        bridge_from: Some("1.36.5".to_string()),
    };
    let text = serde_json::to_string(&marked).unwrap();
    let shipped: Shipped = serde_json::from_str(&text).unwrap();
    assert_eq!(shipped.checked_at, 99);
    assert_eq!(shipped.latest, "2.0.0");
    assert_eq!(shipped.url, "https://x");

    let back: UpdateCache = serde_json::from_str(&text).unwrap();
    assert_eq!(back.bridge_from.as_deref(), Some("1.36.5"));

    let plain = UpdateCache {
        bridge_from: None,
        ..marked
    };
    let text = serde_json::to_string(&plain).unwrap();
    assert!(!text.contains("bridge_from"), "{text}");

    let old: UpdateCache =
        serde_json::from_str(r#"{ "checked_at": 99, "latest": "1.9.0", "url": "https://x" }"#)
            .unwrap();
    assert_eq!(old.bridge_from, None);
}

#[test]
fn a_contrast_choice_that_doesnt_read_is_off() {
    use rox_design::palette::HighContrast;

    let read = |value: &str| {
        serde_json::from_str::<Settings>(&format!(r#"{{"high_contrast": {value}}}"#))
            .unwrap()
            .high_contrast
    };

    assert_eq!(read("true"), HighContrast::Off);
    assert_eq!(read(r#""both""#), HighContrast::Both);
}
