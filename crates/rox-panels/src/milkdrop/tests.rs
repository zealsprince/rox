use super::*;

#[test]
fn builtin_presets_round_trip_through_the_dump() {
    let presets = builtin_presets();
    let mut keys: Vec<_> = presets.iter().map(|(key, _)| *key).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), presets.len(), "preset keys repeat");

    for (key, config) in presets {
        let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
        let back: MilkdropConfig = panel::config_from_info(&info);

        assert_eq!(back.duration_secs, config.duration_secs, "{key}");
        assert_eq!(back.beat_sensitivity, config.beat_sensitivity, "{key}");
        assert_eq!(back.hard_cuts, config.hard_cuts, "{key}");
        assert_eq!(back.fps, config.fps, "{key}");
        assert_eq!(back.scale, config.scale, "{key}");
        assert_eq!(back.show_preset_name, config.show_preset_name, "{key}");
        assert_eq!(back.name_always, config.name_always, "{key}");
        assert_eq!(back.show_controls, config.show_controls, "{key}");
        assert_eq!(back.fade, config.fade, "{key}");
        assert_eq!(back.fade_secs, config.fade_secs, "{key}");
        assert_eq!(back.tint_strength, config.tint_strength, "{key}");
        assert_eq!(back.tone, config.tone, "{key}");
        assert!(back.preset.is_none(), "{key}");
        assert!(back.rotation_folder.is_none(), "{key}");
        assert!(!back.locked, "{key}");
        assert!(back.chrome.title.is_none(), "{key}");
    }
}

fn tuned() -> MilkdropConfig {
    MilkdropConfig {
        chrome: PanelChrome {
            title: Some("Wall".to_string()),
            locked: true,
            ..PanelChrome::default()
        },
        preset: Some("Geiss - Spiral Artifact.milk".to_string()),
        flip_horizontal: true,
        flip_vertical: false,
        locked: true,
        duration_secs: 12.0,
        beat_sensitivity: 2.5,
        hard_cuts: false,
        fps: 30,
        scale: 0.75,
        show_preset_name: false,
        name_always: true,
        show_controls: false,
        fade: true,
        fade_secs: 2.5,
        run_focused: true,
        tint_strength: 0.6,
        rotation_folder: Some("cream/Fractal".to_string()),
        favorites_only: true,
        tone: MilkdropTone {
            colors: MilkdropColors::Palette,
            ground: MilkdropGround::Dark,
        },
        show_frame_rate: true,
    }
}

#[test]
fn config_round_trips_through_a_dump() {
    let config = tuned();
    let dumped = serde_json::to_value(config.clone()).expect("dump");
    assert_eq!(dumped["locked"], true, "the dock pin keeps the shared key");
    assert_eq!(dumped["preset_locked"], true, "the preset lock is its own");

    assert_eq!(dumped["colors"], "palette");
    assert_eq!(dumped["ground"], "dark");
    assert!(dumped.get("color").is_none(), "saving writes the new pair");
    let read: MilkdropConfig = serde_json::from_value(dumped).expect("read back");

    assert_eq!(read.chrome.title.as_deref(), Some("Wall"));
    assert!(read.chrome.locked);
    assert_eq!(read.preset, config.preset);
    assert!(read.flip_horizontal);
    assert!(!read.flip_vertical);

    assert!(read.locked);
    assert_eq!(read.duration_secs, 12.0);
    assert_eq!(read.beat_sensitivity, 2.5);
    assert!(!read.hard_cuts);
    assert_eq!(read.fps, 30);
    assert_eq!(read.scale, 0.75);
    assert!(!read.show_preset_name);
    assert!(read.name_always);
    assert!(!read.show_controls);
    assert!(read.fade);
    assert_eq!(read.fade_secs, 2.5);
    assert!(read.run_focused);
    assert_eq!(read.tint_strength, 0.6);
    assert_eq!(read.rotation_folder, config.rotation_folder);
    assert!(read.favorites_only);
    assert_eq!(read.tone, config.tone);
    assert!(read.show_frame_rate);
}

#[test]
fn the_frame_rate_is_off_and_unwritten_until_switched_on() {
    let dumped = serde_json::to_value(MilkdropConfig::default()).expect("dump");
    assert!(dumped.get("show_frame_rate").is_none());

    let read: MilkdropConfig = serde_json::from_value(dumped).expect("read back");
    assert!(!read.show_frame_rate);
}

#[test]
fn a_dump_without_favorites_or_a_color_reads_as_before() {
    let mut dumped = serde_json::to_value(tuned()).expect("dump");
    let object = dumped.as_object_mut().expect("object");
    object.remove("favorites_only").expect("written");
    object.remove("colors").expect("written");
    object.remove("ground").expect("written");

    let read: MilkdropConfig = serde_json::from_value(dumped).expect("read back");
    assert!(!read.favorites_only);
    assert_eq!(
        read.tone,
        MilkdropTone {
            colors: MilkdropColors::Preset,
            ground: MilkdropGround::Theme,
        },
        "the old default, Theme"
    );
    assert_eq!(read.rotation_folder, tuned().rotation_folder);
}
#[test]
fn a_hue_turns_the_short_way_round() {
    use std::f32::consts::{PI, TAU};

    assert_eq!(turned_hue(1.0, 2.5, 0.0), 1.0);
    assert!((turned_hue(1.0, 2.5, 1.0) - 2.5).abs() < 1e-5);
    assert!((turned_hue(1.0, 2.0, 0.5) - 1.5).abs() < 1e-5);

    let turned = turned_hue(TAU - 0.1, 0.1, 1.0);
    assert!(turned > TAU - 0.1, "went the long way: {turned}");
    assert!((turned - (TAU + 0.1)).abs() < 1e-5);

    let back = turned_hue(0.1, TAU - 0.1, 1.0);
    assert!(back < 0.1, "went the long way: {back}");

    let opposite = turned_hue(0.0, PI, 1.0);
    assert!((opposite.abs() - PI).abs() < 1e-5, "moved {opposite}");

    assert!((turned_hue(1.0, 2.0, 5.0) - 2.0).abs() < 1e-5);
    assert!((turned_hue(1.0, 2.0, -5.0) - 1.0).abs() < 1e-5);
}

#[test]
fn the_tint_eases_in_across_and_out() {
    use std::f32::consts::PI;

    let first = ease_tint(TintAim::default(), Some(2.0), 0.25);
    assert_eq!(first.hue, 2.0);
    assert_eq!(first.amount, 0.25);

    let showing = TintAim {
        hue: 0.0,
        amount: 1.0,
    };
    let moved = ease_tint(showing, Some(1.0), 0.1);
    assert!(
        (moved.hue - 0.1 * PI).abs() < 1e-5,
        "a tenth of the ease is a tenth of a half turn: {}",
        moved.hue
    );
    assert_eq!(moved.amount, 1.0, "a full tint has nowhere left to ramp");

    let landed = ease_tint(showing, Some(1.0), 1.0);
    assert_eq!(landed.hue, 1.0);

    let letting_go = ease_tint(showing, None, 0.25);
    assert_eq!(letting_go.hue, 0.0);
    assert_eq!(letting_go.amount, 0.75);

    assert_eq!(ease_tint(showing, None, 10.0).amount, 0.0);
    assert_eq!(ease_tint(showing, Some(0.0), 10.0).amount, 1.0);
    assert_eq!(ease_tint(TintAim::default(), None, 0.5).amount, 0.0);
}

#[test]
fn a_dump_without_a_fade_reads_as_the_default() {
    let mut dumped = serde_json::to_value(tuned()).expect("dump");
    let object = dumped.as_object_mut().expect("object");
    object.remove("fade_secs").expect("the fade was written");

    let read: MilkdropConfig = serde_json::from_value(dumped).expect("read back");
    assert_eq!(read.fade_secs, 1.0);
    assert_eq!(read.scale, 0.75);
}

#[test]
fn a_dump_without_the_fade_switch_keeps_its_duration() {
    let mut dumped = serde_json::to_value(tuned()).expect("dump");
    let object = dumped.as_object_mut().expect("object");
    object.remove("fade").expect("the switch was written");

    let read: MilkdropConfig = serde_json::from_value(dumped).expect("read back");
    assert!(!read.fade);
    assert_eq!(read.fade_secs, 2.5);
}

#[test]
fn a_dump_without_a_tint_reads_as_the_default() {
    let mut dumped = serde_json::to_value(tuned()).expect("dump");
    let object = dumped.as_object_mut().expect("object");
    object
        .remove("tint_strength")
        .expect("the tint was written");

    let read: MilkdropConfig = serde_json::from_value(dumped).expect("read back");
    assert_eq!(read.tint_strength, TINT_DEFAULT);
}

#[test]
fn a_dump_without_a_field_reads_as_the_default() {
    let mut dumped = serde_json::to_value(tuned()).expect("dump");
    let object = dumped.as_object_mut().expect("object");
    object.remove("fps").expect("fps was written");

    let read: MilkdropConfig = serde_json::from_value(dumped).expect("read back");
    assert_eq!(read.fps, 60);
    assert_eq!(read.duration_secs, 12.0);
}

#[test]
fn no_preset_writes_no_key() {
    let dumped = serde_json::to_value(MilkdropConfig::default()).expect("dump");
    assert!(dumped.get("preset").is_none());
    assert!(dumped.get("rotation_folder").is_none());
}

#[test]
fn a_rotation_folder_is_named_under_its_root() {
    let roots = vec![
        PathBuf::from("/home/me/.local/share/rox/milkdrop/presets"),
        PathBuf::from("/mnt/packs"),
    ];
    assert_eq!(
        folder_label(
            Path::new("/home/me/.local/share/rox/milkdrop/presets/cream/Fractal"),
            &roots,
        ),
        "cream/Fractal"
    );
    assert_eq!(
        folder_label(Path::new("/mnt/packs/Dancer"), &roots),
        "Dancer"
    );

    assert_eq!(
        folder_label(Path::new("/elsewhere/Fractal"), &roots),
        "/elsewhere/Fractal"
    );

    assert_eq!(folder_label(Path::new("/mnt/packs"), &roots), "/mnt/packs");
}

#[test]
fn the_config_round_trips_through_a_panel_state() {
    use rox_dock::{PanelInfo, PanelState};

    let dump = serde_json::to_value(PanelState {
        panel_name: "StackPanel".to_string(),
        children: vec![PanelState {
            panel_name: "milkdrop".to_string(),
            children: Vec::new(),
            info: PanelInfo::panel(serde_json::to_value(tuned()).expect("dump")),
        }],
        info: PanelInfo::stack(Vec::new(), gpui::Axis::Vertical),
    })
    .expect("dump the dock state");

    let read: PanelState = serde_json::from_value(dump).expect("read the dock state");
    let PanelInfo::Panel(config) = &read.children[0].info else {
        panic!("the milkdrop panel's config should still be a panel dump");
    };
    let config: MilkdropConfig = serde_json::from_value(config.clone()).expect("read");
    assert_eq!(
        config.preset.as_deref(),
        Some("Geiss - Spiral Artifact.milk")
    );
    assert_eq!(config.fps, 30);
    assert!(config.locked);
}

#[test]
fn the_frame_pass_compiles_with_the_grade_in_scope() {
    crate::panel::shader::validate_frame_pass(
        &grade::wgsl(FRAME_WGSL),
        &["frame", grade::RAMP_ASSET],
    )
    .expect("the Milkdrop panel's pass validates");
}

#[test]
fn a_saved_color_reads_as_the_colors_and_ground_that_look_the_same() {
    use MilkdropColors as C;
    use MilkdropGround as G;

    for (word, colors, ground, mode) in [
        ("preset", C::Preset, G::Dark, GradeMode::Preset),
        ("theme", C::Preset, G::Theme, GradeMode::Preset),
        ("palette", C::Palette, G::Theme, GradeMode::Palette),
        ("cover", C::Cover, G::Theme, GradeMode::Cover),
    ] {
        let mut dumped = serde_json::to_value(tuned()).expect("dump");
        let object = dumped.as_object_mut().expect("object");
        object.remove("colors");
        object.remove("ground");
        object.insert("color".to_string(), serde_json::Value::from(word));
        let read: MilkdropConfig = serde_json::from_value(dumped).expect("read back");

        assert_eq!(read.tone, MilkdropTone { colors, ground }, "{word}");
        assert_eq!(grade_mode(read.tone.colors), mode, "{word}");
        assert_eq!(read.fps, 30, "{word}: the fields beside it still read");
    }
}

#[test]
fn the_theme_ground_is_the_background_the_panel_draws_with() {
    // A cover-tinted window reaches the panel the same way a panel theme does: through the
    // palette in scope while it renders.
    let teal = gpui::rgb(0x0f2a2c);
    let mut theme = palette::PanelTheme::default();
    theme.set_color("bg_root", Some(teal));
    let scope = theme.scope().expect("a colour makes a scope");

    let ground = palette::scoped(&scope, || ground_for(MilkdropGround::Theme));
    assert_eq!(ground, Ground::of(teal));
    assert!(
        ground.back[2] > ground.back[0] && ground.back[1] > 0.01,
        "a teal ground, not black: {:?}",
        ground.back
    );

    let dark = palette::scoped(&scope, || ground_for(MilkdropGround::Dark));
    assert_eq!(dark, Ground::dark(), "Dark ignores the theme");
}

#[test]
fn a_cover_mode_paints_from_the_covers_parts_and_eases_to_the_next() {
    let accent = gpui::rgb(0xffb300);
    let highlight = gpui::rgb(0xfacc15);
    let seed = |rgba: [u8; 4]| rox_design::palette::Seed {
        primary: None,
        secondary: None,
        lightness: 0.5,
        parts: rox_design::cover::parts(&rgba.repeat(128 * 128)),
    };
    let ramp = |seed: &rox_design::palette::Seed| {
        grade::ramp::source(GradeMode::Cover, Some(seed), false, accent, highlight)
    };
    let (blue, red) = (seed([30, 70, 220, 255]), seed([220, 40, 30, 255]));

    let mut ease = RampEase::default();
    ease.aim(ramp(&blue));
    let first = ease.now().expect("a cover gives a ramp");
    let texels = first.texels();
    assert!(
        texels[2] > texels[0],
        "a blue cover paints blue: {:?}",
        &texels[..4]
    );

    ease.aim(ramp(&red));
    assert!(ease.easing(), "a track change eases");
    let landed = ease
        .step(grade::ramp::EASE.as_secs_f32())
        .expect("still a ramp");
    let texels = landed.texels();
    assert!(
        texels[0] > texels[2],
        "the next cover paints red: {:?}",
        &texels[..4]
    );
    assert!(!ease.easing());

    ease.aim(grade::ramp::source(
        GradeMode::Preset,
        Some(&red),
        false,
        accent,
        highlight,
    ));
    assert_eq!(ease.now(), None, "the own-colour modes read no ramp");
    let grade = Grade::new(
        GradeMode::Cover,
        Ground::of(gpui::rgb(0x121212)),
        ease.now().is_some(),
    );
    assert_eq!(
        grade.mode,
        GradeMode::Preset,
        "and a ramp mode without one keeps the preset's own colours"
    );
}

#[test]
fn the_render_size_clamps_both_sides() {
    assert_eq!(render_size(800.0, 450.0, 2.0, 1.0), (1600, 900));
    assert_eq!(render_size(800.0, 400.0, 1.0, 0.5), (400, 200));
    assert_eq!(render_size(4000.0, 3.0, 1.0, 1.0), (4000, MIN_SIDE));
    assert_eq!(render_size(6000.0, 6000.0, 2.0, 1.0), (MAX_SIDE, MAX_SIDE));
    assert_eq!(render_size(0.0, -10.0, 1.0, 1.0), (MIN_SIDE, MIN_SIDE));
}

#[test]
fn a_preset_is_carried_as_its_path_under_the_root() {
    let roots = vec![
        PathBuf::from("/home/me/rox/milkdrop/presets"),
        PathBuf::from("/mnt"),
    ];
    assert_eq!(
        relative_to_roots(
            Path::new("/home/me/rox/milkdrop/presets/cream/Fractal/Geiss.milk"),
            &roots
        )
        .as_deref(),
        Some("cream/Fractal/Geiss.milk")
    );
    assert_eq!(
        relative_to_roots(Path::new("/elsewhere/a.milk"), &roots),
        None
    );
}

#[test]
fn a_preset_is_kept_by_name_and_an_old_path_reads_as_its_name() {
    assert_eq!(preset_name("Geiss - Spiral.milk"), "Geiss - Spiral.milk");
    assert_eq!(
        preset_name("/home/me/packs/cream/Fractal/Geiss - Spiral.milk"),
        "Geiss - Spiral.milk"
    );
    let dumped = serde_json::to_value(tuned()).expect("dump");
    assert!(!dumped["preset"].as_str().unwrap().contains('/'));
    assert!(!dumped["rotation_folder"].as_str().unwrap().starts_with('/'));
}

#[test]
fn a_saved_preset_is_found_again_by_name() {
    let presets = vec![
        PathBuf::from("/Users/them/packs/cream/Fractal/Geiss.milk"),
        PathBuf::from("/Users/them/packs/other/Rovastar.milk"),
    ];
    assert_eq!(
        find_by_name(&presets, "Rovastar.milk"),
        Some(PathBuf::from("/Users/them/packs/other/Rovastar.milk"))
    );
    assert_eq!(find_by_name(&presets, "Nope.milk"), None);
}

#[test]
fn a_saved_rotation_folder_is_found_again_under_another_root() {
    let roots = vec![PathBuf::from("/Users/them/packs")];
    let folders = vec![
        PathBuf::from("/Users/them/packs/cream/Fractal"),
        PathBuf::from("/Users/them/packs/cream/Dancer"),
        PathBuf::from("/Users/them/packs/other/Waveform"),
    ];
    assert_eq!(
        find_folder_by_relative(&folders, &roots, "cream/Dancer"),
        Some(PathBuf::from("/Users/them/packs/cream/Dancer"))
    );
    assert_eq!(
        find_folder_by_relative(&folders, &roots, "original/Waveform"),
        Some(PathBuf::from("/Users/them/packs/other/Waveform"))
    );
    assert_eq!(
        find_folder_by_relative(&folders, &roots, "cream/Nope"),
        None
    );
}

#[test]
fn a_panel_gets_its_grace_before_it_counts_as_unseen() {
    assert_eq!(grace_left(Duration::ZERO), Some(UNSEEN_GRACE));
    assert_eq!(
        grace_left(Duration::from_millis(400)),
        Some(Duration::from_millis(600))
    );

    assert_eq!(grace_left(UNSEEN_GRACE), None);
    assert_eq!(grace_left(Duration::from_secs(60)), None);
}

#[test]
fn the_lowest_frame_rate_limit_draws_well_inside_the_grace() {
    let frame = Duration::from_secs(1) / visuals::FPS_MIN;
    assert!(frame * 5 < UNSEEN_GRACE);
}
