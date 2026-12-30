use super::*;

fn base(mode: Mode) -> Base {
    Base {
        dark: Palette::default(),
        light: Palette::light(),
        mode,
        art_theming: false,
        art_tint: ArtTint::Palette,
        keep_theme: false,
        surface_opacity: 1.0,
        backdrop_strength: 1.0,
        backdrop_all_windows: true,
        window_background: WindowBackground::Solid,
        font_size: FONT_SIZE_DEFAULT,
    }
}

#[test]
fn a_child_window_keeps_its_surfaces_under_a_see_through_look() {
    assert_eq!(window_opacity(true, true, None, 0.0), 0.0);
    assert_eq!(window_opacity(true, false, None, 0.5), 0.5);

    assert_eq!(window_opacity(false, true, None, 0.0), CHILD_SURFACE_FLOOR);
    assert_eq!(window_opacity(false, true, None, 0.9), 0.9);
    assert_eq!(window_opacity(false, true, Some(0.2), 0.0), 0.2);

    assert_eq!(window_opacity(false, false, Some(0.2), 0.0), 1.0);
}

#[test]
fn a_child_window_shows_the_desktop_only_while_its_surfaces_can() {
    use WindowBackground::*;
    use WindowBackgroundAppearance::*;

    assert_eq!(appearance_of(Solid, true, true), Opaque);
    assert_eq!(appearance_of(Clear, true, false), Transparent);
    assert_eq!(appearance_of(Frosted, true, false), Blurred);

    assert_eq!(appearance_of(Frosted, false, true), Blurred);
    assert_eq!(appearance_of(Frosted, false, false), Opaque);
}

#[test]
fn a_theme_switch_eases_over_its_length_and_a_zero_one_lands() {
    let mut tint = Tint::settled(Palette::default());

    tint.retarget(&base(Mode::Light), Duration::from_secs(60));
    assert!(tint.progress() < 0.01, "a minute-long run has barely moved");
    assert_eq!(tint.snapshot().bg_root, Palette::default().bg_root);
    assert_eq!(tint.target.bg_root, Palette::light().bg_root);

    tint.retarget(&base(Mode::Dark), Duration::ZERO);
    assert_eq!(tint.progress(), 1.0);
    assert_eq!(tint.snapshot().bg_root, Palette::default().bg_root);
}

fn read_through(tint: &Tint, pick: fn(&Palette) -> Rgba) -> (f32, f32, f32) {
    let step = 0.0002;
    let turn = tint.ink.unwrap_or((0.0, 0.0));
    let (mut outside, mut under_3, mut under_45) = (f32::MAX, 0.0, 0.0);
    let mut at = 0.0;
    while at <= tint.length {
        let palette = tint.snapshot_at(at);
        let ratio = contrast(pick(&palette), palette.bg_panel);
        if at < turn.0 || at > turn.0 + turn.1 {
            outside = outside.min(ratio);
        }
        if ratio < 3.0 {
            under_3 += step * 1000.0;
        }
        if ratio < 4.5 {
            under_45 += step * 1000.0;
        }
        at += step;
    }
    (outside, under_3, under_45)
}

fn switch(from: Mode, length: f32) -> Tint {
    let to = match from {
        Mode::Dark => Mode::Light,
        Mode::Light => Mode::Dark,
    };
    let mut tint = Tint::settled(*base(from).active());
    tint.retarget(&base(to), Duration::from_secs_f32(length));
    tint
}

#[test]
fn a_theme_switch_turns_the_text_over_once_the_ground_has_crossed() {
    for from in [Mode::Dark, Mode::Light] {
        for length in [0.35, 0.6, 5.0] {
            let tint = switch(from, length);
            let (start, span) = tint.ink.expect("dark on light turns to light on dark");
            assert!(span <= INK_SPAN.max(length * INK_SLOW_SHARE) && start + span <= length);

            let (title, title_3, _) = read_through(&tint, |p| p.text_bright);
            let (body, body_3, _) = read_through(&tint, |p| p.text);
            assert!(title >= 3.0, "{length}: title {title}");
            assert!(body >= 2.0, "{length}: body {body}");

            let mut plain = tint;
            plain.ink = None;
            let (_, plain_3, _) = read_through(&plain, |p| p.text_bright);
            let (_, plain_body_3, _) = read_through(&plain, |p| p.text);
            assert!(title_3 < span * 1000.0 * 0.65, "{length}: {title_3} ms");
            assert!(
                title_3 < plain_3 * 0.6,
                "{length}: {title_3} against {plain_3}"
            );
            assert!(
                body_3 < plain_body_3 * 0.7,
                "{length}: {body_3} against {plain_body_3}"
            );
        }
    }
}

#[test]
fn a_tint_within_one_theme_keeps_the_one_curve() {
    let seed = Seed {
        primary: Some(rgb(0xc0392b)),
        secondary: None,
        lightness: 0.4,
        parts: Parts::default(),
    };
    let mut tint = Tint::settled(Palette::default());
    tint.seed = Some(seed);
    let mut themed = base(Mode::Dark);
    themed.art_theming = true;
    tint.retarget(&themed, Duration::from_secs_f32(EASE_SECS));
    assert!(tint.ink.is_none());

    let at = EASE_SECS / 3.0;
    let u = smooth(at / EASE_SECS);
    let plain = Palette::blended(&tint.from, &tint.target, u, u);
    assert_eq!(tint.snapshot_at(at).text, plain.text);
    assert_eq!(tint.snapshot_at(at).bg_panel, plain.bg_panel);
}

#[test]
fn a_second_switch_turns_back_from_where_each_role_is() {
    let length = 0.6;
    let (start, span) = switch(Mode::Dark, length).ink.expect("turns");

    for at in [0.1, start + span / 2.0, start + span + 0.05, 0.5] {
        let mut tint = switch(Mode::Dark, length);
        tint.eased_at = Instant::now() - Duration::from_secs_f32(at);
        let before = tint.snapshot();

        tint.retarget(&base(Mode::Dark), Duration::from_secs_f32(length));
        let after = tint.snapshot_at(0.0);
        for role in ROLES {
            let (a, b) = ((role.get)(&before), (role.get)(&after));
            let off = (a.r - b.r)
                .abs()
                .max((a.g - b.g).abs())
                .max((a.b - b.b).abs());
            assert!(off < 0.01, "{at}: {} jumped {off}", role.name);
        }

        if (start..start + span).contains(&at) {
            assert_eq!(tint.ink.map(|(start, _)| start), Some(0.0));
        }
        assert_eq!(tint.target.text, Palette::default().text);
    }
}

#[test]
fn the_stock_widget_set_flips_inside_the_ink_turn() {
    for from in [Mode::Dark, Mode::Light] {
        let tint = switch(from, 0.6);
        let (start, span) = tint.ink.expect("turns");
        let starts_light = tint.stock_light_at(0.0);

        let mut at = 0.0;
        while tint.stock_light_at(at) == starts_light {
            at += 0.001;
            assert!(at <= tint.length, "never flipped");
        }
        assert!(
            at >= start && at <= start + span + 0.001,
            "{at} outside {start}+{span}"
        );
    }
}

#[test]
fn reduce_motion_cuts_the_art_tint() {
    assert_eq!(ease_for(true), Duration::ZERO);
    assert_eq!(ease_for(false), Duration::from_secs_f32(EASE_SECS));
}

#[test]
fn a_looks_theme_ease_is_held_in_range() {
    set_theme_ease(Some(600));
    assert_eq!(theme_ease(), Duration::from_millis(600));
    set_theme_ease(Some(u32::MAX));
    assert_eq!(
        theme_ease(),
        Duration::from_millis(u64::from(THEME_EASE_MAX_MS))
    );
    set_theme_ease(None);
    assert_eq!(theme_ease(), THEME_EASE_DEFAULT);
    assert_eq!(THEME_EASE_DEFAULT, Duration::from_millis(350));
}

#[test]
fn oklch_roundtrips() {
    for hex in [
        0xfdcb00, 0x121212, 0xe0e0e0, 0x4a6a55, 0x808080, 0xff0000, 0x00ff00, 0x0000ff, 0xffffff,
        0x000000,
    ] {
        let color = rgb(hex);
        let (l, c, h) = rgba_to_oklch(color);
        let back = oklch_to_rgba(l, c, h, 1.0);
        for (a, b) in [(color.r, back.r), (color.g, back.g), (color.b, back.b)] {
            assert!((a - b).abs() < 0.005, "{hex:06x} drifted: {a} vs {b}");
        }
    }
}

#[test]
fn the_stock_panels_read_as_their_theme() {
    assert!(!reads_light(Palette::default().bg_panel));
    assert!(reads_light(Palette::light().bg_panel));
}

#[test]
fn map_roundtrips() {
    let palette = Palette {
        accent: rgb(0x336699),
        ..Default::default()
    };
    let back = Palette::from_map(&palette.to_map());
    for role in ROLES {
        let (a, b) = ((role.get)(&palette), (role.get)(&back));
        for (a, b) in [(a.r, b.r), (a.g, b.g), (a.b, b.b)] {
            assert!((a - b).abs() < 0.003, "{} drifted: {a} vs {b}", role.name);
        }
    }
}

#[test]
fn sides_parse() {
    let theme: PanelTheme =
        serde_json::from_str(r#"{"margin": 4.0, "padding": {"top": 2.0, "left": 8.0}}"#).unwrap();
    assert_eq!(theme.margin, Some(Sides::all(4.0)));
    let padding = theme.padding.unwrap();
    assert_eq!((padding.top, padding.left), (2.0, 8.0));

    assert_eq!((padding.right, padding.bottom), (0.0, 0.0));

    let json = serde_json::to_string(&theme).unwrap();
    assert!(json.contains(r#""margin":4.0"#), "{json}");
    assert!(json.contains(r#""padding":{"#), "{json}");
    let back: PanelTheme = serde_json::from_str(&json).unwrap();
    assert_eq!(back.margin, theme.margin);
    assert_eq!(back.padding, theme.padding);
}

/// The render-time mask as 336fbe54 drew it, kept to check the fold against.
fn masked_before(theme: &serde_json::Value, app: Sides) -> Sides {
    let sides = match theme.get("border") {
        Some(border) => serde_json::from_value(border.clone()).unwrap(),
        None => app,
    };
    match theme.get("border_edges") {
        Some(edges) => sides.masked(serde_json::from_value(edges.clone()).unwrap()),
        None => sides,
    }
}

fn read_theme(json: &serde_json::Value) -> PanelTheme {
    serde_json::from_value(json.clone()).unwrap()
}

#[test]
fn a_mask_over_its_own_border_folds_into_per_side_widths() {
    let themes = [
        serde_json::json!({ "border": 2.0, "border_edges": { "top": false } }),
        serde_json::json!({
            "border": { "top": 1.0, "right": 2.0, "bottom": 3.0, "left": 4.0 },
            "border_edges": { "right": false, "left": false },
        }),
        serde_json::json!({
            "border": 1.0,
            "border_edges": { "top": false, "right": true, "bottom": false, "left": false },
        }),
    ];

    for json in themes {
        let theme = read_theme(&json);
        assert!(theme.border_edges.is_none(), "{json}");

        for app in [Sides::all(1.0), Sides::all(3.0)] {
            assert_eq!(theme.border_sides(app), masked_before(&json, app), "{json}");
        }

        let saved = serde_json::to_value(&theme).unwrap();
        assert!(saved.get("border_edges").is_none(), "{saved}");
        assert!(saved["border"].is_object(), "{saved}");

        let again = read_theme(&saved);
        assert_eq!(
            again.border_sides(Sides::all(5.0)),
            theme.border_sides(Sides::all(5.0))
        );
    }
}

#[test]
fn a_mask_over_the_app_border_keeps_following_it_through_a_save() {
    let json = serde_json::json!({ "border_edges": { "top": false, "right": false } });
    let theme = read_theme(&json);
    let apps = [Sides::all(1.0), Sides::all(3.0)];

    for app in apps {
        assert_eq!(theme.border_sides(app), masked_before(&json, app));
    }

    let saved = serde_json::to_value(&theme).unwrap();
    assert!(saved.get("border").is_none(), "{saved}");
    assert_eq!(saved["border_edges"]["top"], false, "{saved}");

    let again = read_theme(&saved);
    for app in apps {
        assert_eq!(again.border_sides(app), masked_before(&json, app));
    }
}

#[test]
fn a_theme_with_no_mask_saves_without_one() {
    for json in [
        serde_json::json!({}),
        serde_json::json!({ "border": 2.0 }),
        serde_json::json!({ "border": 2.0, "border_edges": {
            "top": true, "right": true, "bottom": true, "left": true,
        } }),
    ] {
        let saved = serde_json::to_value(read_theme(&json)).unwrap();
        assert!(
            saved.get("border_edges").is_none(),
            "{json} saved as {saved}"
        );
    }
}

/// Every panel of every shipped workspace whose border draws anything, with the sides 336fbe54
/// drew. Every other panel draws none.
const SHIPPED_BORDERS: &[(&str, &str, [f32; 4])] = &[
    (
        "CaTRoX.json",
        "/center/children/1/children/0/children/0",
        [0.0, 1.0, 0.0, 0.0],
    ),
    (
        "CaTRoX.json",
        "/center/children/1/children/0/children/1",
        [0.0, 1.0, 0.0, 0.0],
    ),
    (
        "CaTRoX.json",
        "/center/children/1/children/0/children/2",
        [0.0, 1.0, 0.0, 0.0],
    ),
    (
        "CaTRoX.json",
        "/center/children/1/children/0/children/3",
        [0.0, 1.0, 0.0, 0.0],
    ),
    (
        "CaTRoX.json",
        "/center/children/1/children/1/children/0/children/0",
        [0.0, 0.0, 0.0, 1.0],
    ),
    // Cinema's cover art on the canvas.
    (
        "Default.json",
        "/center/children/1/children/0/children/0/children/0/children/0/children/0/children/0/info/panel/items/2/content/dock/center/children/0/children/0",
        [2.0, 2.0, 2.0, 2.0],
    ),
];

#[test]
fn every_shipped_panel_keeps_the_border_sides_it_had() {
    fn walk(node: &serde_json::Value, at: String, out: &mut Vec<(String, serde_json::Value)>) {
        match node {
            serde_json::Value::Object(map) => {
                if let Some(panel) = node.pointer("/info/panel").filter(|p| p.is_object()) {
                    let theme = panel.get("theme").cloned();
                    out.push((at.clone(), theme.unwrap_or_else(|| serde_json::json!({}))));
                }
                for (key, child) in map {
                    walk(child, format!("{at}/{key}"), out);
                }
            }
            serde_json::Value::Array(items) => {
                for (i, child) in items.iter().enumerate() {
                    walk(child, format!("{at}/{i}"), out);
                }
            }
            _ => {}
        }
    }

    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../rox/assets/workspaces");
    let mut drawn = Vec::new();
    let mut panels = 0;

    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }

        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        let bundle: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let app: Sides =
            serde_json::from_value(bundle["appearance"]["frame"]["border"].clone()).unwrap();

        for layout in bundle["layouts"].as_array().unwrap() {
            let mut themes = Vec::new();
            walk(&layout["dump"], String::new(), &mut themes);

            for (at, theme) in themes {
                panels += 1;
                let sides = read_theme(&theme).border_sides(app);
                let sides = [sides.top, sides.right, sides.bottom, sides.left];
                if sides != [0.0; 4] {
                    drawn.push((file.clone(), at, sides));
                }
            }
        }
    }

    drawn.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    let pinned: Vec<_> = SHIPPED_BORDERS
        .iter()
        .map(|(file, at, sides)| (file.to_string(), at.to_string(), *sides))
        .collect();
    assert_eq!(drawn, pinned);
    assert!(panels > 100, "only {panels} panels found");
}

fn dark_seed(color: Rgba) -> Seed {
    Seed {
        primary: Some(color),
        secondary: None,
        lightness: 0.3,
        parts: Parts::default(),
    }
}

fn test_base(keep_theme: bool) -> Base {
    Base {
        dark: Palette::default(),
        light: Palette::light(),
        mode: Mode::Dark,
        art_theming: true,
        art_tint: ArtTint::Palette,
        keep_theme,
        surface_opacity: 1.0,
        backdrop_strength: 1.0,
        backdrop_all_windows: true,
        window_background: WindowBackground::Solid,
        font_size: FONT_SIZE_DEFAULT,
    }
}

#[test]
fn derivation_preserves_lightness() {
    let base = Palette::default();
    for seed in [rgb(0xff2200), rgb(0x2244ff), rgb(0x88ff00), rgb(0xfdcb00)] {
        let derived = derive(&test_base(false), Some(dark_seed(seed)));
        for (before, after) in [
            (base.bg_root, derived.bg_root),
            (base.bg_menu, derived.bg_menu),
            (base.text, derived.text),
            (base.text_muted, derived.text_muted),
            (base.accent, derived.accent),
            (base.border, derived.border),
        ] {
            let (l_before, ..) = rgba_to_oklch(before);
            let (l_after, ..) = rgba_to_oklch(after);
            assert!(
                (l_before - l_after).abs() < 0.02,
                "lightness drifted: {l_before} vs {l_after}"
            );
        }
    }
}

#[test]
fn borders_outrun_the_gray_cap() {
    let base = Palette::default();
    let seed = rgb(0x88ff00);
    let (.., seed_h) = rgba_to_oklch(seed);
    let derived = derive(&test_base(false), Some(dark_seed(seed)));
    let (l, c, h) = rgba_to_oklch(derived.border);
    let (base_l, ..) = rgba_to_oklch(base.border);
    assert!((l - base_l).abs() < 0.02, "border lightness drifted");
    assert!(c > TINT_CAP + 0.02, "border stuck at the gray cap: {c}");
    assert!((h - seed_h).abs() < 0.05, "border missed the hue");
}

#[test]
fn achromatic_cover_neutralizes_accent() {
    let base = Palette::default();
    let (accent_l, accent_c, _) = rgba_to_oklch(base.accent);
    assert!(
        accent_c > CHROMATIC,
        "premise: the default accent is colorful"
    );
    let derived = derive(
        &test_base(false),
        Some(Seed {
            primary: None,
            secondary: None,
            lightness: 0.3,
            parts: Parts::default(),
        }),
    );
    for role in [derived.accent, derived.accent_hover] {
        let (_, c, _) = rgba_to_oklch(role);
        assert!(c < 0.02, "colorful role kept its chroma: {c}");
    }
    let (l, ..) = rgba_to_oklch(derived.accent);
    assert!((l - accent_l).abs() < 0.02, "accent lightness drifted");
    let (text_l, ..) = rgba_to_oklch(derived.text);
    let (base_text_l, ..) = rgba_to_oklch(base.text);
    assert!((text_l - base_text_l).abs() < 0.02, "text drifted");
}

const EVERGREEN_DARK: [(&str, &str); 25] = [
    ("accent", "#34c27a"),
    ("accent_hover", "#4fd790"),
    ("bg_control", "#17241d"),
    ("bg_control_active", "#24372c"),
    ("bg_control_hover", "#1d2c24"),
    ("bg_elevated", "#132019"),
    ("bg_header", "#0f1813"),
    ("bg_input", "#09100c"),
    ("bg_menu", "#15221b"),
    ("bg_menu_hover", "#1d2d24"),
    ("bg_menubar", "#0a110d"),
    ("bg_panel", "#0f1813"),
    ("bg_root", "#0a110d"),
    ("bg_toolbar", "#0d1511"),
    ("border", "#1d2b23"),
    ("border_light", "#283b30"),
    ("gridline", "#18251e"),
    ("highlight", "#cdeedc"),
    ("text", "#e2ebe5"),
    ("text_bright", "#f3f8f4"),
    ("text_dim", "#6c7d72"),
    ("text_faint", "#4b5a50"),
    ("text_muted", "#899a8f"),
    ("text_on_accent", "#03130a"),
    ("text_secondary", "#b6c5bb"),
];

const EVERGREEN_LIGHT: [(&str, &str); 25] = [
    ("accent", "#1d8a52"),
    ("accent_hover", "#167444"),
    ("bg_control", "#e3ebe5"),
    ("bg_control_active", "#cbd9cf"),
    ("bg_control_hover", "#d8e3db"),
    ("bg_elevated", "#ffffff"),
    ("bg_header", "#f6f9f7"),
    ("bg_input", "#ffffff"),
    ("bg_menu", "#f3f7f4"),
    ("bg_menu_hover", "#e2ebe5"),
    ("bg_menubar", "#e9f0eb"),
    ("bg_panel", "#f6f9f7"),
    ("bg_root", "#e9f0eb"),
    ("bg_toolbar", "#eef3ef"),
    ("border", "#c8d6cc"),
    ("border_light", "#d8e3db"),
    ("gridline", "#dbe5de"),
    ("highlight", "#cdeedb"),
    ("text", "#16211a"),
    ("text_bright", "#0a110d"),
    ("text_dim", "#738379"),
    ("text_faint", "#9aa89f"),
    ("text_muted", "#5a6a60"),
    ("text_on_accent", "#ffffff"),
    ("text_secondary", "#38483e"),
];

fn evergreen(roles: &[(&str, &str)]) -> Palette {
    let mut palette = Palette::default();
    for (role, hex) in roles {
        let role = ROLES.iter().find(|r| r.name == *role).unwrap();
        (role.set)(&mut palette, parse_hex(hex).unwrap());
    }
    palette
}

fn surfaces_base() -> Base {
    Base {
        dark: evergreen(&EVERGREEN_DARK),
        light: evergreen(&EVERGREEN_LIGHT),
        art_tint: ArtTint::Surfaces,
        ..test_base(true)
    }
}

fn surfaces_day() -> Base {
    Base {
        mode: Mode::Light,
        ..surfaces_base()
    }
}

fn hue_gap(from: f32, to: f32) -> f32 {
    (to - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

fn leans(role: &Role) -> bool {
    matches!(role.group, "surfaces" | "tints") || matches!(role.name, "border" | "border_light")
}

fn turns(role: &Role) -> bool {
    matches!(
        role.name,
        "accent" | "accent_hover" | "highlight" | "text_on_accent"
    )
}

/// Red, orange, blue, violet, yellow and magenta, then a dark, a pale and a light one.
const COVERS: [u32; 9] = [
    0xd03020, 0xe07818, 0x2050e0, 0x7a3cd8, 0xe0c000, 0xd020a0, 0x4a1810, 0xdca0b8, 0xf4e8a0,
];

#[test]
fn a_surfaces_tint_keeps_the_text() {
    for base in [surfaces_base(), surfaces_day()] {
        let seed = Seed {
            primary: Some(rgb(0xd03020)),
            secondary: Some(rgb(0x2050e0)),
            lightness: 0.4,
            parts: Parts::default(),
        };
        let derived = derive(&base, Some(seed));

        for role in ROLES.iter().filter(|role| !leans(role) && !turns(role)) {
            assert_eq!(
                to_hex((role.get)(&derived)),
                to_hex((role.get)(base.active())),
                "{} moved",
                role.name
            );
        }
    }
}

#[test]
fn a_surfaces_tint_turns_the_accent_to_the_cover() {
    for base in [surfaces_base(), surfaces_day()] {
        for cover in COVERS.map(rgb) {
            let (_, _, cover_h) = rgba_to_oklch(cover);
            let derived = derive(&base, Some(dark_seed(cover)));

            for role in ROLES.iter().filter(|role| turns(role)) {
                let (_, chroma, hue) = rgba_to_oklch((role.get)(&derived));
                // White ink on the accent has no hue to turn.
                if chroma < 0.01 {
                    continue;
                }
                assert!(
                    hue_gap(hue, cover_h).abs() < 0.12,
                    "{} sits {} off {}",
                    role.name,
                    hue_gap(hue, cover_h),
                    to_hex(cover)
                );
            }
        }
    }
}

#[test]
fn a_turned_accent_holds_its_contrast_floors() {
    for base in [surfaces_base(), surfaces_day()] {
        for cover in COVERS.map(rgb) {
            let derived = derive(&base, Some(dark_seed(cover)));

            for (name, accent) in [
                ("accent", derived.accent),
                ("accent_hover", derived.accent_hover),
            ] {
                for ground in [derived.bg_panel, derived.bg_elevated] {
                    let ratio = contrast(accent, ground);
                    assert!(
                        ratio >= ACCENT_ON_GROUND,
                        "{name} on {} is {ratio} under {}",
                        to_hex(ground),
                        to_hex(cover)
                    );
                }
                let ink = contrast(derived.text_on_accent, accent);
                assert!(
                    ink >= INK_ON_ACCENT,
                    "ink on {name} is {ink} under {}",
                    to_hex(cover)
                );
            }

            // The playing row washes the highlight over the panel, and the text has to hold on it.
            let wash = mix(derived.bg_panel, derived.highlight, 0x12 as f32 / 255.0);
            let ratio = contrast(derived.text, wash);
            assert!(
                ratio >= 4.5,
                "text on the highlight is {ratio} under {}",
                to_hex(cover)
            );
        }
    }
}

#[test]
fn a_turned_accent_keeps_the_looks_lightness_where_it_can() {
    let base = surfaces_base();
    let derived = derive(&base, Some(dark_seed(rgb(0xd03020))));
    let (look_l, look_c, _) = rgba_to_oklch(base.dark.accent);
    let (l, c, _) = rgba_to_oklch(derived.accent);
    assert!(
        (l - look_l).abs() < 0.01,
        "the accent moved off {look_l} to {l}"
    );
    assert!(
        (c - look_c).abs() < 0.03,
        "the accent's chroma went from {look_c} to {c}"
    );

    let (look_l, ..) = rgba_to_oklch(base.dark.highlight);
    let (l, ..) = rgba_to_oklch(derived.highlight);
    assert!(
        (l - look_l).abs() < 0.01,
        "the highlight moved off {look_l} to {l}"
    );
}

#[test]
fn a_near_grey_cover_keeps_the_looks_green() {
    for base in [surfaces_base(), surfaces_day()] {
        for grey in [0x808080, 0x9a8a74, 0x8a7a8e, 0x6e8290] {
            let cover = rgb(grey);
            let (_, chroma, _) = rgba_to_oklch(cover);
            assert!(
                chroma < ACCENT_COVER_CHROMA,
                "premise: {grey:06x} is near grey"
            );

            let derived = derive(&base, Some(dark_seed(cover)));
            for role in ROLES.iter().filter(|role| turns(role)) {
                assert_eq!(
                    to_hex((role.get)(&derived)),
                    to_hex((role.get)(base.active())),
                    "{} moved under {grey:06x}",
                    role.name
                );
            }
        }
    }
}

#[test]
fn the_whole_palette_tint_turns_the_accent_as_before() {
    let seed = dark_seed(rgb(0x2050e0));
    let whole = derive(
        &Base {
            art_tint: ArtTint::Palette,
            ..surfaces_base()
        },
        Some(seed),
    );
    let look = surfaces_base().dark;
    let (look_l, ..) = rgba_to_oklch(look.accent);
    let (l, _, h) = rgba_to_oklch(whole.accent);
    let (.., seed_h) = rgba_to_oklch(rgb(0x2050e0));
    assert!((l - look_l).abs() < 0.02, "the accent's lightness moved");
    assert!(hue_gap(h, seed_h).abs() < 0.05, "the accent missed the hue");
}

#[test]
fn a_surfaces_tint_pulls_toward_the_cover_and_keeps_the_lightness() {
    let base = surfaces_base();
    for cover in [rgb(0xd03020), rgb(0x2050e0), rgb(0xe0b000), rgb(0xd020a0)] {
        let (_, _, seed_h) = rgba_to_oklch(cover);
        let derived = derive(&base, Some(dark_seed(cover)));

        for role in ROLES.iter().filter(|role| leans(role)) {
            let (l0, _, h0) = rgba_to_oklch((role.get)(&base.dark));
            let (l1, c1, h1) = rgba_to_oklch((role.get)(&derived));

            assert!((l1 - l0).abs() < 0.01, "{} lightness drifted", role.name);
            // A role the look left grey has no hue of its own to turn from.
            if rgba_to_oklch((role.get)(&base.dark)).1 > 0.01 {
                assert!(
                    hue_gap(h1, seed_h).abs() < hue_gap(h0, seed_h).abs(),
                    "{} didn't turn toward the cover",
                    role.name
                );
            }
            assert!(
                c1 < SURFACE_CHROMA_DARK + 0.01,
                "{} took on {c1} chroma",
                role.name
            );
        }
    }
}

#[test]
fn a_red_cover_clearly_warms_a_green_look() {
    let base = surfaces_base();
    let derived = derive(&base, Some(dark_seed(rgb(0xdc0a0a))));
    assert_eq!(to_hex(base.dark.bg_panel), "#0f1813");
    assert_eq!(to_hex(derived.bg_panel), "#1c130f");

    let mut day = Palette::light();
    day.bg_panel = parse_hex("#f6f9f7").unwrap();
    let leaned = lean_surfaces(&day, rgb(0xdc0a0a));
    assert_eq!(to_hex(leaned.bg_panel), "#fff6f4");

    let (_, chroma, hue) = rgba_to_oklch(derived.bg_panel);
    let (_, _, red) = rgba_to_oklch(rgb(0xdc0a0a));
    assert!(
        hue_gap(hue, red).abs() < 0.35,
        "the panel sits off red by {hue}"
    );
    assert!(chroma > 0.015, "the panel carries only {chroma} chroma");
}

#[test]
fn a_cover_across_the_wheel_lands_on_its_own_hue() {
    let base = surfaces_base();
    let (_, _, green) = rgba_to_oklch(base.dark.bg_panel);
    let (_, _, magenta) = rgba_to_oklch(rgb(0xd020a0));
    assert!(
        hue_gap(green, magenta).abs() > 2.5,
        "premise: across the wheel"
    );

    let derived = derive(&base, Some(dark_seed(rgb(0xd020a0))));
    let (_, chroma, leaned) = rgba_to_oklch(derived.bg_panel);
    assert!(
        hue_gap(leaned, magenta).abs() < 0.35,
        "the panel sits off magenta by {}",
        hue_gap(leaned, magenta)
    );
    assert!(chroma > 0.01, "the panel went grey at {chroma}");
}

#[test]
fn a_surfaces_tint_leaves_a_grey_cover_and_a_bare_one_alone() {
    let base = surfaces_base();
    for seed in [
        dark_seed(rgb(0x808080)),
        dark_seed(rgb(0x9a8a74)),
        Seed {
            primary: None,
            secondary: None,
            lightness: 0.3,
            parts: Parts::default(),
        },
    ] {
        let derived = derive(&base, Some(seed));
        for role in ROLES {
            assert_eq!(
                to_hex((role.get)(&derived)),
                to_hex((role.get)(&base.dark)),
                "{} moved",
                role.name
            );
        }
    }
}

#[test]
fn the_whole_palette_tint_is_still_the_default() {
    assert_eq!(ArtTint::default(), ArtTint::Palette);

    let seed = dark_seed(rgb(0xd03020));
    let whole = derive(&test_base(false), Some(seed));
    let (.., accent_h) = rgba_to_oklch(whole.accent);
    let (.., seed_h) = rgba_to_oklch(rgb(0xd03020));
    assert!((accent_h - seed_h).abs() < 0.05, "the accent kept its hue");
}

#[test]
fn bright_cover_goes_light() {
    for primary in [Some(rgb(0xff2200)), None] {
        let derived = derive(
            &test_base(false),
            Some(Seed {
                primary,
                secondary: None,
                lightness: 0.9,
                parts: Parts::default(),
            }),
        );
        let (root_l, ..) = rgba_to_oklch(derived.bg_root);
        let (text_l, ..) = rgba_to_oklch(derived.text);
        assert!(root_l > 0.8, "root stayed dark: {root_l}");
        assert!(text_l < 0.5, "text stayed light: {text_l}");
    }
}

#[test]
fn bright_cover_uses_light_theme_palette() {
    let mut base = test_base(false);
    base.light.bg_root = rgb(0xc9c9c9);
    let derived = derive(
        &base,
        Some(Seed {
            primary: Some(rgb(0xff2200)),
            secondary: None,
            lightness: 0.9,
            parts: Parts::default(),
        }),
    );
    let (root_l, ..) = rgba_to_oklch(derived.bg_root);
    let (edit_l, ..) = rgba_to_oklch(base.light.bg_root);
    let (stock_l, ..) = rgba_to_oklch(Palette::light().bg_root);
    assert!(
        (root_l - edit_l).abs() < 0.02,
        "root ignored the light theme's edit: {root_l}"
    );
    assert!((edit_l - stock_l).abs() > 0.04, "premise: the edit moved");
}

#[test]
fn dark_cover_flips_a_light_theme_dark() {
    let mut base = test_base(false);
    base.mode = Mode::Light;
    let derived = derive(&base, Some(dark_seed(rgb(0xff2200))));
    let (root_l, ..) = rgba_to_oklch(derived.bg_root);
    let (text_l, ..) = rgba_to_oklch(derived.text);
    assert!(root_l < 0.3, "root stayed light: {root_l}");
    assert!(text_l > 0.5, "text stayed dark: {text_l}");
}

#[test]
fn keep_theme_holds_the_active_palette() {
    let base = Palette::default();
    let derived = derive(
        &test_base(true),
        Some(Seed {
            primary: Some(rgb(0xff2200)),
            secondary: None,
            lightness: 0.9,
            parts: Parts::default(),
        }),
    );
    let (root_l, ..) = rgba_to_oklch(derived.bg_root);
    let (text_l, ..) = rgba_to_oklch(derived.text);
    let (base_root_l, ..) = rgba_to_oklch(base.bg_root);
    let (base_text_l, ..) = rgba_to_oklch(base.text);
    assert!(
        (root_l - base_root_l).abs() < 0.02,
        "root left the dark ladder: {root_l}"
    );
    assert!(
        (text_l - base_text_l).abs() < 0.02,
        "text left the dark ladder: {text_l}"
    );
}

#[test]
fn inverse_lands_on_designed_ladder() {
    let dark = Palette::default();
    let light = Palette::light();
    let flipped = dark.inverse();

    for role in ROLES {
        let flip = (role.get)(&flipped);
        let want = (role.get)(&light);
        assert!(
            (flip.r - want.r).abs() < 0.02
                && (flip.g - want.g).abs() < 0.02
                && (flip.b - want.b).abs() < 0.02,
            "role {} didn't land on the light ladder",
            role.name
        );
    }

    assert!(rgba_to_oklch(flipped.bg_root).0 > rgba_to_oklch(dark.bg_root).0);
    assert!(rgba_to_oklch(flipped.text).0 < rgba_to_oklch(dark.text).0);

    let round = flipped.inverse();
    for role in ROLES {
        let (rl, ..) = rgba_to_oklch((role.get)(&round));
        let (dl, ..) = rgba_to_oklch((role.get)(&dark));
        assert!(
            (rl - dl).abs() < 0.02,
            "round trip drifted on {}",
            role.name
        );
    }

    let mut edited = dark;
    edited.bg_panel = rgb(0x0a1a2e);
    let flipped = edited.inverse();
    let (edited_l, ..) = rgba_to_oklch(edited.bg_panel);
    let (dark_l, ..) = rgba_to_oklch(dark.bg_panel);
    let (light_l, light_c, _) = rgba_to_oklch(light.bg_panel);
    let (flip_l, flip_c, _) = rgba_to_oklch(flipped.bg_panel);
    assert!(
        (flip_l - (light_l + (edited_l - dark_l))).abs() < 0.02,
        "edit lightness didn't carry"
    );
    assert!(flip_c > light_c, "edit chroma didn't carry");
}

#[test]
fn secondary_takes_highlight() {
    let blue = rgb(0x2244ff);
    let (.., blue_h) = rgba_to_oklch(blue);
    let derived = derive(
        &test_base(false),
        Some(Seed {
            secondary: Some(blue),
            ..dark_seed(rgb(0xff2200))
        }),
    );
    let (l, c, h) = rgba_to_oklch(derived.highlight);
    let (lo, hi) = HIGHLIGHT_DARK_BAND;
    assert!(
        (lo - 0.01..=hi + 0.01).contains(&l),
        "highlight left the dark band: {l}"
    );
    assert!((h - blue_h).abs() < 0.05, "highlight missed the hue");
    assert!(c > 0.1, "highlight barely tinted: {c}");
}

fn assert_rgb_eq(a: Rgba, b: Rgba, what: &str) {
    for (a, b) in [(a.r, b.r), (a.g, b.g), (a.b, b.b)] {
        assert!((a - b).abs() < 0.003, "{what} drifted: {a} vs {b}");
    }
}

#[test]
fn scope_overrides_and_falls_through() {
    let mut theme = PanelTheme::default();
    theme.set_color("accent", Some(rgb(0x2244ff)));
    theme.surface_opacity = Some(0.5);
    let scope = theme.scope().unwrap();

    let outside_accent = accent();
    let outside_text = text();
    scoped(&scope, || {
        assert_rgb_eq(accent(), rgb(0x2244ff), "overridden accent");
        let root = bg_root();
        assert!((root.a - 0.5).abs() < 0.001, "surface kept app opacity");
        assert_rgb_eq(text(), mix(outside_text, text_bright(), 0.5), "lifted ink");
    });
    assert_rgb_eq(accent(), outside_accent, "accent after the scope");
    assert!((bg_root().a - 1.0).abs() < 0.001, "opacity after the scope");
}

#[test]
fn muted_ink_keeps_its_contrast_on_a_clear_surface() {
    let theme = PanelTheme {
        surface_opacity: Some(0.0),
        ..Default::default()
    };
    let scope = theme.scope().unwrap();

    let outside_muted = text_muted();
    scoped(&scope, || {
        assert_rgb_eq(text_muted(), text_bright(), "lifted all the way");
        assert_rgb_eq(text_muted_opaque(), outside_muted, "unlifted");
    });
}

#[test]
fn a_sent_panel_loses_its_surfaces_and_keeps_its_ink() {
    let (muted, faint) = (text_muted(), text_faint());

    cleared(|| {
        assert_eq!(bg_root().a, 0.0);
        assert_rgb_eq(text_muted(), muted, "muted");
        assert_rgb_eq(text_faint(), faint, "faint");
    });
}

#[test]
fn scope_reference_follows_role() {
    let mut theme = PanelTheme::default();
    theme.set_reference("bg_root", "accent");
    theme.set_reference("border", "no_such_role");
    assert_eq!(theme.reference("bg_root"), Some("accent"));
    assert_eq!(theme.reference("border"), None);
    assert_eq!(theme.reference("accent"), None);
    assert_rgb_eq(
        theme.color("bg_root").unwrap(),
        resolved().accent,
        "seed resolve",
    );

    let scope = theme.scope().unwrap();
    let outside_border = border();
    scoped(&scope, || {
        assert_rgb_eq(bg_root(), accent(), "referenced root");
        assert_rgb_eq(border(), outside_border, "bad reference fell through");
    });
}

#[test]
fn panel_theme_roundtrips() {
    let mut theme = PanelTheme::default();
    theme.set_color("accent", Some(rgb(0x336699)));
    theme.surface_opacity = Some(0.8);
    let json = serde_json::to_string(&theme).unwrap();
    let back: PanelTheme = serde_json::from_str(&json).unwrap();
    assert_rgb_eq(
        back.color("accent").unwrap(),
        rgb(0x336699),
        "accent override",
    );
    assert_eq!(back.surface_opacity, Some(0.8));

    theme.set_color("accent", None);
    theme.surface_opacity = None;
    assert!(theme.is_empty());
    assert!(theme.scope().is_none());
    assert_eq!(serde_json::to_string(&theme).unwrap(), "{}");
}

#[test]
fn a_themes_letter_case_round_trips() {
    for case in [LetterCase::Upper, LetterCase::AsWritten] {
        let theme = PanelTheme {
            letter_case: Some(case),
            ..Default::default()
        };
        let json = serde_json::to_string(&theme).unwrap();
        let back: PanelTheme = serde_json::from_str(&json).unwrap();
        assert_eq!(back.letter_case, Some(case));
        assert!(!back.is_empty(), "an explicit case is a setting of its own");
    }

    let upper = PanelTheme {
        letter_case: Some(LetterCase::Upper),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_string(&upper).unwrap(),
        r#"{"letter_case":"upper"}"#
    );
    assert_eq!(LetterCase::Upper.text_case(), gpui::TextCase::Upper);
    assert_eq!(LetterCase::AsWritten.text_case(), gpui::TextCase::AsWritten);
}

#[test]
fn a_themes_edge_fade_round_trips() {
    let theme = PanelTheme {
        edge_fade: Some(false),
        edge_fade_size: Some(64.),
        edge_fade_style: Some(EdgeFadeStyle::Items),
        ..Default::default()
    };
    let json = serde_json::to_string(&theme).unwrap();
    assert_eq!(
        json,
        r#"{"edge_fade":false,"edge_fade_size":64.0,"edge_fade_style":"items"}"#
    );

    let back: PanelTheme = serde_json::from_str(&json).unwrap();
    assert!(back == theme);
    assert!(!back.fades_edges());

    // On is the default, so a saved `true` isn't kept.
    let on: PanelTheme = serde_json::from_str(r#"{"edge_fade":true}"#).unwrap();
    assert!(on.is_empty());
    assert!(on.fades_edges());
}

#[test]
fn a_theme_from_before_letter_case_saves_byte_for_byte() {
    let older = r##"{"colors":{"accent":"#336699"},"rounding":6.0,"font":"Noto Sans","font_scale":1.25,"text_shadow":true}"##;
    let theme: PanelTheme = serde_json::from_str(older).unwrap();
    assert_eq!(theme.letter_case, None);
    assert_eq!(serde_json::to_string(&theme).unwrap(), older);
}

#[test]
fn text_shadow_starts_off_and_draws_nothing() {
    let theme = PanelTheme::default();
    assert_eq!(theme.text_shadow, None);
    assert_eq!(theme.shadow_strength(), 1.0);
    assert_eq!(theme.shadow_pick(), ShadowPick::Background);
    assert_eq!(
        theme.text_shadow().color.a,
        0.0,
        "transparent turns a cascade off"
    );
}

#[test]
fn default_strength_draws_the_lyrics_shadow_it_replaced() {
    let theme = PanelTheme {
        text_shadow: Some(true),
        ..Default::default()
    };
    let shadow = theme.text_shadow();
    assert_rgb_eq(shadow.color.to_rgb(), bg_root_solid(), "background");
    assert_eq!(shadow.color.a, 1.0);
    assert_eq!(shadow.offset, gpui::point(0.08, 0.08));
    assert_eq!(shadow.blur, 0.3);
    assert_eq!(shadow.gain, 1.0);
}

#[test]
fn shadow_strength_fades_below_full_and_thickens_above() {
    let at = |strength: f32| {
        PanelTheme {
            text_shadow: Some(true),
            shadow_strength: Some(strength),
            ..Default::default()
        }
        .text_shadow()
    };

    let faint = at(0.25);
    assert_eq!((faint.color.a, faint.gain), (0.25, 1.0));

    let heavy = at(3.0);
    assert_eq!((heavy.color.a, heavy.gain), (1.0, 3.0));

    assert_eq!(at(99.0).gain, SHADOW_STRENGTH_MAX, "clamped");
    assert_eq!(at(f32::NAN).gain, 1.0, "a bad value falls back");
}

#[test]
fn shadow_settings_round_trip_and_pick_their_colour() {
    let theme = PanelTheme {
        text_shadow: Some(true),
        shadow_strength: Some(2.5),
        shadow_color: Some("#336699".into()),
        ..Default::default()
    };
    let json = serde_json::to_string(&theme).unwrap();
    let back: PanelTheme = serde_json::from_str(&json).unwrap();
    assert!(back == theme);
    assert!(!back.is_empty());
    assert_eq!(back.shadow_pick(), ShadowPick::Custom(rgb(0x336699)));
    assert_rgb_eq(back.text_shadow().color.to_rgb(), rgb(0x336699), "custom");

    let black = PanelTheme {
        shadow_color: Some(SHADOW_BLACK.into()),
        ..Default::default()
    };
    assert_eq!(black.shadow_pick(), ShadowPick::Black);

    let junk = PanelTheme {
        shadow_color: Some("plum".into()),
        ..Default::default()
    };
    assert_eq!(junk.shadow_pick(), ShadowPick::Background);
}

#[test]
fn a_tinted_window_settles_on_its_own_colours_with_no_window_focused() {
    let mut base = base(Mode::Dark);
    base.art_theming = true;
    let seed = Seed {
        primary: Some(rgb(0x1a2448)),
        secondary: None,
        lightness: 0.2,
        parts: Parts::default(),
    };
    let navy = derive(&base, Some(seed));
    assert_ne!(to_hex(navy.bg_root), to_hex(Palette::default().bg_root));

    let mut tint = Tint {
        seed: Some(seed),
        ..Tint::settled(Palette::default())
    };
    tint.retarget(&base, Duration::from_secs(10));
    assert!(focused_player().is_none());

    let (painted, landed) = tinted(tint, || (bg_root(), settled()));
    assert_ne!(to_hex(painted), to_hex(navy.bg_root));
    assert_eq!(to_hex(landed.bg_root), to_hex(navy.bg_root));
    assert_eq!(to_hex(landed.bg_elevated), to_hex(navy.bg_elevated));

    let mut theme = PanelTheme::default();
    theme.set_color("bg_root", Some(rgb(0x336699)));
    let scope = theme.scope().unwrap();
    let root = tinted(tint, || scoped(&scope, || settled().bg_root));
    assert_eq!(to_hex(root), "#336699");
}

#[test]
fn a_held_palette_paints_later_in_the_colours_it_was_built_under() {
    let mut base = base(Mode::Dark);
    base.art_theming = true;
    let seed = Seed {
        primary: Some(rgb(0x1a4448)),
        secondary: None,
        lightness: 0.2,
        parts: Parts::default(),
    };
    let teal = derive(&base, Some(seed));
    let mut tint = Tint {
        seed: Some(seed),
        ..Tint::settled(Palette::default())
    };
    tint.retarget(&base, Duration::ZERO);

    let mut theme = PanelTheme::default();
    theme.set_color("accent", Some(rgb(0x22d3ee)));
    let scope = theme.scope().unwrap();

    // Built inside the window's tint and the panel's scope, painted after both have gone, the
    // way a deferred draw is.
    let held = tinted(tint, || scoped(&scope, Held::here));
    assert_eq!(to_hex(accent()), to_hex(Palette::default().accent));

    assert_eq!(held.enter(|| to_hex(accent())), "#22d3ee");
    assert_eq!(
        held.enter(|| to_hex(settled().bg_root)),
        to_hex(teal.bg_root)
    );
}

#[test]
fn high_contrast_lifts_a_colour_only_as_far_as_its_floor() {
    let dark = rgb(0x181818);
    let light = rgb(0xf6f6f6);

    for (color, ground) in [(rgb(0x707070), dark), (rgb(0x9a9a9a), light)] {
        let lifted = lift(color, ground, 7.0);
        let held = contrast(lifted, ground);
        assert!((7.0..7.2).contains(&held), "{held}");
    }

    // One that's clear enough already keeps its colour.
    assert_eq!(lift(rgb(0xffb300), dark, 4.5), rgb(0xffb300));

    // A see-through colour is measured as it shows on the ground.
    let faint = Rgba {
        a: 0.3,
        ..rgb(0xffffff)
    };
    let lifted = lift(faint, dark, 7.0);
    assert!(contrast(lifted, dark) >= 7.0 && lifted.a == 1.0);
}

#[test]
fn off_leaves_a_whole_palette_as_it_was() {
    let plain = Palette::default();
    let read = contrasted_palette(plain);
    for role in ROLES {
        assert_eq!((role.get)(&read), (role.get)(&plain), "{}", role.name);
    }
}
