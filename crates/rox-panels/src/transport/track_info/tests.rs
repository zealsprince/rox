use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Context, FocusHandle, IntoElement, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    Render, SharedString, TestAppContext, Window, div, point, prelude::*, px,
};

use rox_panel_api::piece_actions::{PieceClick, PieceSlot};

use super::{
    CountText, DividerStyle, GapLength, InfoPiece, MarqueeScroll, Motion, PiecePress, PieceTexts,
    Presses, RowBit, RowCycle, ScrobbleStyle, Segment, TrackInfoConfig, cut_to_lines, editor_rows,
    heart, opening_alpha, refusal_face, refusal_lines, reveal_alphas, row_bits, run_line,
};
use rox_services::play_error::Refusal;
use rox_services::plugins::NoticeLink;

use crate::marks::Marks;
use crate::panel::Align;

fn read(run: &[Segment]) -> Vec<(String, bool)> {
    run.iter()
        .map(|segment| (segment.text(), segment.muted))
        .collect()
}

fn texts() -> PieceTexts {
    PieceTexts {
        trackno: Some("05.".into()),
        title: Some("Level Up".into()),
        duration: Some("(2:17)".into()),
        artist: Some("USAO".into()),
        album: Some("REVOLUTION BEATZ".into()),
        year: None,
        genre: None,
        quality: None,
        next: None,
        queued: None,
        artist_scrobbles: None,
        track_scrobbles: None,
    }
}

fn counted(line: &str, count: &str) -> Option<CountText> {
    Some(CountText {
        line: line.into(),
        count: count.into(),
    })
}

const ARTIST_TEXT: InfoPiece = InfoPiece::ArtistScrobbles(ScrobbleStyle::Text);
const TRACK_TEXT: InfoPiece = InfoPiece::TrackScrobbles(ScrobbleStyle::Text);

#[test]
fn scrobble_counts_join_the_byline_and_drop_out_until_known() {
    let pieces = [InfoPiece::Artist, ARTIST_TEXT, TRACK_TEXT];

    let bits = row_bits(&pieces, &texts(), None);
    assert!(
        matches!(&bits[..], [RowBit::Run(run)] if read(run) == vec![("USAO".to_string(), true)])
    );

    let mut known = texts();
    known.artist_scrobbles = counted("1,364 artist scrobbles", "1,364");
    known.track_scrobbles = counted("42 track scrobbles", "42");
    let bits = row_bits(&pieces, &known, None);
    let [RowBit::Run(run)] = &bits[..] else {
        panic!("expected one run");
    };
    assert!(
        read(run)
            == vec![(
                "USAO - 1,364 artist scrobbles - 42 track scrobbles".to_string(),
                true
            )]
    );
}

#[test]
fn scrobble_pieces_save_and_load_by_name() {
    let config: TrackInfoConfig =
        serde_json::from_str(r#"{"items": ["title", "artistscrobbles", "trackscrobbles"]}"#)
            .unwrap();
    assert!(config.items == vec![InfoPiece::Title, ARTIST_TEXT, TRACK_TEXT]);
}

#[test]
fn a_list_from_before_variants_loads_on_every_default() {
    let config: TrackInfoConfig = serde_json::from_str(
        r#"{"items": ["title", "artistscrobbles", "break", "trackscrobbles", "output"]}"#,
    )
    .unwrap();
    assert!(
        config.items
            == vec![
                InfoPiece::Title,
                ARTIST_TEXT,
                InfoPiece::Break,
                TRACK_TEXT,
                InfoPiece::Output,
            ]
    );

    let saved = serde_json::to_value(&config).unwrap();
    assert_eq!(
        saved["items"],
        serde_json::json!([
            "title",
            "artistscrobbles",
            "break",
            "trackscrobbles",
            "output"
        ])
    );
}

#[test]
fn only_a_non_default_variant_writes_the_richer_form() {
    let config = TrackInfoConfig {
        items: vec![
            InfoPiece::ArtistScrobbles(ScrobbleStyle::Badge),
            TRACK_TEXT,
            InfoPiece::TrackScrobbles(ScrobbleStyle::LabelledBadge),
        ],
        ..TrackInfoConfig::default()
    };
    let saved = serde_json::to_value(&config).unwrap();
    assert_eq!(
        saved["items"],
        serde_json::json!([
            { "item": "artistscrobbles", "variant": "badge" },
            "trackscrobbles",
            { "item": "trackscrobbles", "variant": "labelled-badge" },
        ])
    );

    let back: TrackInfoConfig = serde_json::from_value(saved).unwrap();
    assert!(back.items == vec![InfoPiece::ArtistScrobbles(ScrobbleStyle::Badge), TRACK_TEXT]);
}

#[test]
fn a_divider_saves_bare_until_it_leaves_its_default() {
    let config = TrackInfoConfig {
        items: vec![
            InfoPiece::Artist,
            InfoPiece::Divider(DividerStyle::Stretch),
            InfoPiece::Title,
            InfoPiece::Divider(DividerStyle::Bar),
            InfoPiece::Album,
        ],
        ..TrackInfoConfig::default()
    };
    let saved = serde_json::to_value(&config).unwrap();
    assert_eq!(
        saved["items"],
        serde_json::json!([
            "artist",
            "divider",
            "title",
            { "item": "divider", "variant": "bar" },
            "album",
        ])
    );

    let back: TrackInfoConfig = serde_json::from_value(saved).unwrap();
    assert!(back.items == config.items);
}

#[test]
fn a_track_number_reads_from_any_release_and_saves_bare() {
    let bare: TrackInfoConfig = serde_json::from_str(r#"{"items": ["trackno", "title"]}"#).unwrap();
    assert!(bare.items == vec![InfoPiece::TrackNo, InfoPiece::Title]);

    for style in ["plain", "padded"] {
        let legacy =
            format!(r#"{{"items": [{{"item": "trackno", "variant": "{style}"}}, "title"]}}"#);
        let config: TrackInfoConfig = serde_json::from_str(&legacy).unwrap();
        assert!(config.items == vec![InfoPiece::TrackNo, InfoPiece::Title]);
    }

    let saved = serde_json::to_value(&bare).unwrap();
    assert_eq!(saved["items"], serde_json::json!(["trackno", "title"]));

    let sparkle = r#"{"items": [{"item": "trackno", "variant": "sparkle"}]}"#;
    assert!(serde_json::from_str::<TrackInfoConfig>(sparkle).is_err());
}

#[test]
fn an_unknown_variant_fails_the_config_like_an_unknown_item() {
    let unknown_item = r#"{"items": ["title", "nosuchpiece"]}"#;
    assert!(serde_json::from_str::<TrackInfoConfig>(unknown_item).is_err());

    let unknown_variant = r#"{"items": [{"item": "artistscrobbles", "variant": "sparkle"}]}"#;
    assert!(serde_json::from_str::<TrackInfoConfig>(unknown_variant).is_err());

    let no_variants = r#"{"items": [{"item": "title", "variant": "badge"}]}"#;
    assert!(serde_json::from_str::<TrackInfoConfig>(no_variants).is_err());
}

#[test]
fn a_panel_wide_scrobble_style_migrates_onto_both_counts() {
    let config: TrackInfoConfig = serde_json::from_str(
        r#"{"scrobble_style": "badge", "items": ["artistscrobbles", "title", "trackscrobbles"]}"#,
    )
    .unwrap();
    assert!(
        config.items
            == vec![
                InfoPiece::ArtistScrobbles(ScrobbleStyle::Badge),
                InfoPiece::Title,
                InfoPiece::TrackScrobbles(ScrobbleStyle::Badge),
            ]
    );

    let saved = serde_json::to_value(&config).unwrap();
    assert!(saved.get("scrobble_style").is_none());
}

#[test]
fn each_count_draws_its_own_variant() {
    let pieces = [
        InfoPiece::Artist,
        InfoPiece::ArtistScrobbles(ScrobbleStyle::Badge),
        TRACK_TEXT,
    ];
    let mut known = texts();
    known.artist_scrobbles = counted("1,364 artist scrobbles", "1,364");
    known.track_scrobbles = counted("42 track scrobbles", "42");

    let bits = row_bits(&pieces, &known, None);
    assert!(matches!(
        &bits[..],
        [
            RowBit::Run(artist),
            RowBit::Badge(InfoPiece::ArtistScrobbles(ScrobbleStyle::Badge), count),
            RowBit::Run(track),
        ] if count == "1,364"
            && read(artist) == vec![("USAO".to_string(), true)]
            && read(track) == vec![("42 track scrobbles".to_string(), true)]
    ));
}

#[test]
fn legacy_shapes_fold_into_the_piece_list() {
    let config: TrackInfoConfig = serde_json::from_str("{}").unwrap();
    assert!(config.items == TrackInfoConfig::default().items);
    assert!(config.items.contains(&InfoPiece::Output));

    let config: TrackInfoConfig = serde_json::from_str(r#"{"show_output": false}"#).unwrap();
    assert!(
        config.items
            == vec![
                InfoPiece::TrackNo,
                InfoPiece::Title,
                InfoPiece::Duration,
                InfoPiece::Artist,
                InfoPiece::Album,
            ]
    );

    let config: TrackInfoConfig = serde_json::from_str(r#"{"align": "center"}"#).unwrap();
    assert!(config.align == Align::Center);
    assert!(config.items.first() == Some(&InfoPiece::Spacer(GapLength::Stretch)));
}

#[test]
fn legacy_swap_folds_into_two_rows() {
    let config: TrackInfoConfig =
        serde_json::from_str(r#"{"swap": true, "show_output": false}"#).unwrap();
    assert!(config.swap);
    assert!(
        config.items
            == vec![
                InfoPiece::TrackNo,
                InfoPiece::Title,
                InfoPiece::Duration,
                InfoPiece::Break,
                InfoPiece::Artist,
                InfoPiece::Album,
            ]
    );

    let config: TrackInfoConfig = serde_json::from_str(r#"{"swap": true}"#).unwrap();
    let rows = editor_rows(&config.items);
    assert!(rows.len() == 2);
    assert!(rows.iter().all(|row| row.contains(&InfoPiece::Output)));

    assert!(rows.iter().all(|row| {
        row.iter().position(|p| matches!(p, InfoPiece::Spacer(_)))
            < row.iter().position(|p| *p == InfoPiece::Output)
    }));
}

#[test]
fn item_lists_read_ordered_and_deduped() {
    let config: TrackInfoConfig =
        serde_json::from_str(r#"{"items": ["title", "artist", "title"]}"#).unwrap();
    assert!(config.items == vec![InfoPiece::Title, InfoPiece::Artist]);

    let config: TrackInfoConfig =
        serde_json::from_str(r#"{"items": ["title", "break", "title"]}"#).unwrap();
    assert!(config.items == vec![InfoPiece::Title, InfoPiece::Break, InfoPiece::Title]);

    let saved = serde_json::to_value(&config).unwrap();
    let back: TrackInfoConfig = serde_json::from_value(saved).unwrap();
    assert!(back.items == config.items);
}

#[test]
fn badged_counts_cut_the_byline_and_drop_out_until_known() {
    let badge = InfoPiece::ArtistScrobbles(ScrobbleStyle::Badge);
    let bits = row_bits(
        &[InfoPiece::Artist, badge, InfoPiece::Album],
        &texts(),
        None,
    );
    assert!(matches!(&bits[..], [RowBit::Run(run)] if run.len() == 1));

    let labelled = InfoPiece::ArtistScrobbles(ScrobbleStyle::LabelledBadge);
    let mut known = texts();
    known.artist_scrobbles = counted("1,364 artist scrobbles", "1,364");
    let bits = row_bits(
        &[InfoPiece::Artist, labelled, InfoPiece::Album],
        &known,
        None,
    );
    assert!(matches!(
        &bits[..],
        [
            RowBit::Run(_),
            RowBit::Badge(InfoPiece::ArtistScrobbles(ScrobbleStyle::LabelledBadge), count),
            RowBit::Run(_)
        ] if count == "1,364"
    ));
}

#[test]
fn the_stock_row_reads_as_the_classic_line() {
    let pieces = [
        InfoPiece::TrackNo,
        InfoPiece::Title,
        InfoPiece::Duration,
        InfoPiece::Artist,
        InfoPiece::Album,
    ];
    let bits = row_bits(&pieces, &texts(), None);
    assert!(bits.len() == 1);
    let RowBit::Run(run) = &bits[0] else {
        panic!("expected a run");
    };
    assert!(
        read(run)
            == vec![
                ("05. Level Up (2:17)".to_string(), false),
                ("USAO - REVOLUTION BEATZ".to_string(), true),
            ]
    );
}

#[test]
fn fixed_pieces_cut_runs_and_empty_fields_drop() {
    let pieces = [
        InfoPiece::Title,
        InfoPiece::Spacer(GapLength::Stretch),
        InfoPiece::Year,
        InfoPiece::Artist,
    ];
    let bits = row_bits(&pieces, &texts(), None);
    assert!(bits.len() == 3);
    assert!(matches!(&bits[0], RowBit::Run(run) if run.len() == 1));
    assert!(matches!(&bits[1], RowBit::Fixed(InfoPiece::Spacer(_))));
    let RowBit::Run(run) = &bits[2] else {
        panic!("expected a run");
    };

    assert!(read(run) == vec![("USAO".to_string(), true)]);
}

#[test]
fn a_placed_source_icon_shows_only_for_a_track_with_one() {
    let pieces = [InfoPiece::Artist, InfoPiece::Source, InfoPiece::Album];

    let bits = row_bits(&pieces, &texts(), Some(InfoPiece::Source));
    assert!(matches!(
        &bits[..],
        [RowBit::Run(_), RowBit::Glyph, RowBit::Run(_)]
    ));

    let bits = row_bits(&pieces, &texts(), None);
    assert!(matches!(&bits[..], [RowBit::Run(_)]));
}

#[test]
fn the_source_mark_trails_the_row_it_marks() {
    let pieces = [InfoPiece::Title, InfoPiece::Artist, InfoPiece::Album];

    let bits = row_bits(&pieces, &texts(), Some(InfoPiece::Album));
    assert!(bits.len() == 2);
    let RowBit::Run(run) = &bits[0] else {
        panic!("expected a run");
    };
    assert!(
        read(run)
            == vec![
                ("Level Up".to_string(), false),
                ("USAO - REVOLUTION BEATZ".to_string(), true),
            ]
    );
    assert!(matches!(&bits[1], RowBit::Glyph));

    let trailing = [InfoPiece::Title, InfoPiece::Album, InfoPiece::Output];
    let bits = row_bits(&trailing, &texts(), Some(InfoPiece::Album));
    assert!(matches!(&bits[1], RowBit::Glyph));
    assert!(matches!(&bits[2], RowBit::Fixed(InfoPiece::Output)));

    let mut known = texts();
    known.artist_scrobbles = counted("1,364 artist scrobbles", "1,364");
    let split = [
        InfoPiece::Title,
        InfoPiece::Album,
        InfoPiece::Output,
        ARTIST_TEXT,
    ];
    let bits = row_bits(&split, &known, Some(InfoPiece::Album));
    assert!(matches!(
        &bits[..],
        [
            RowBit::Run(_),
            RowBit::Glyph,
            RowBit::Fixed(InfoPiece::Output),
            RowBit::Run(_)
        ]
    ));

    let elsewhere = [InfoPiece::Title, InfoPiece::Artist];
    let bits = row_bits(&elsewhere, &texts(), Some(InfoPiece::Album));
    assert!(bits.len() == 1);

    let bits = row_bits(&pieces, &texts(), None);
    assert!(bits.len() == 1);
}

#[test]
fn editor_rows_keep_empties_and_rejoin() {
    let items = vec![InfoPiece::Title, InfoPiece::Break];
    let rows = editor_rows(&items);
    assert!(rows == vec![vec![InfoPiece::Title], vec![]]);
    assert!(rows.join(&InfoPiece::Break) == items);
}

#[test]
fn reduce_motion_swaps_rows_with_a_cut_on_the_same_period() {
    let mut cycle = RowCycle::new();
    let (ix, wait) = cycle.hold(4.8, 3);
    assert_eq!(ix, 0);
    assert!(wait > 4.7 && wait <= 4.8);

    cycle.at = Instant::now() - Duration::from_secs(5);
    assert_eq!(cycle.hold(4.8, 3), (1, 4.8));

    cycle.ix = 5;
    assert_eq!(cycle.hold(4.8, 3).0, 0);
}

#[test]
fn a_crawl_outranks_a_rest_and_the_soonest_rest_wins() {
    assert_eq!(
        Motion::Still.and(Motion::Resting(2.0)),
        Motion::Resting(2.0)
    );
    assert_eq!(
        Motion::Resting(2.0).and(Motion::Resting(0.5)),
        Motion::Resting(0.5)
    );
    assert_eq!(Motion::Resting(0.5).and(Motion::Crawling), Motion::Crawling);
    assert_eq!(Motion::Still.and(Motion::Still), Motion::Still);
}

#[test]
fn one_late_frame_ends_a_rest() {
    let mut marquee = MarqueeScroll::new();
    marquee.last_tick = Instant::now() - Duration::from_secs_f32(marquee.hold + 0.5);
    marquee.advance(100.0, 30.0, false);
    assert_eq!(marquee.motion(), Motion::Crawling);
    assert_eq!(marquee.offset, 0.0);
}

#[test]
fn reaching_the_end_rests_for_the_delay() {
    let mut marquee = MarqueeScroll::new();
    marquee.hold = 0.0;
    marquee.offset = 99.0;
    marquee.last_tick = Instant::now() - Duration::from_millis(100);
    marquee.advance(100.0, 30.0, false);
    assert_eq!(marquee.offset, 100.0);
    assert_eq!(marquee.motion(), Motion::Resting(marquee.delay));
}

#[test]
fn a_crawl_parked_by_the_cycle_asks_for_nothing() {
    let mut marquee = MarqueeScroll::new();
    marquee.hold = 0.0;
    marquee.offset = 100.0;
    marquee.advance(100.0, 30.0, true);
    assert_eq!(marquee.motion(), Motion::Still);
}

#[test]
fn builtin_presets_round_trip_through_the_dump() {
    let presets = super::builtin_presets();
    let keys: std::collections::HashSet<_> = presets.iter().map(|(key, _)| *key).collect();
    assert_eq!(keys.len(), presets.len());

    for (key, config) in presets {
        let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
        let back: TrackInfoConfig = crate::panel::config_from_info(&info);

        assert!(back.align == config.align, "{key}");
        assert!(back.marquee == config.marquee, "{key}");
        assert_eq!(back.marquee_speed, config.marquee_speed, "{key}");
        assert_eq!(back.swap, config.swap, "{key}");
        assert_eq!(back.swap_secs, config.swap_secs, "{key}");
        assert!(back.items == config.items, "{key}");
        assert_eq!(back.scales, config.scales, "{key}");
        assert!(back.chrome.title.is_none(), "{key}");
    }
}

#[test]
fn spacers_and_dividers_load_every_saved_form() {
    let saved = serde_json::json!([
        "spacer",
        { "item": "spacer", "variant": "small" },
        "divider",
        { "item": "divider", "variant": "large" },
        { "item": "divider", "variant": "bar" },
    ]);
    let config: TrackInfoConfig =
        serde_json::from_value(serde_json::json!({ "items": saved.clone() })).unwrap();
    assert!(
        config.items
            == vec![
                InfoPiece::Spacer(GapLength::Stretch),
                InfoPiece::Spacer(GapLength::Small),
                InfoPiece::Divider(DividerStyle::Stretch),
                InfoPiece::Divider(DividerStyle::Large),
                InfoPiece::Divider(DividerStyle::Bar),
            ]
    );
    assert_eq!(serde_json::to_value(&config).unwrap()["items"], saved);
}

#[test]
fn the_opening_line_holds_back_then_eases_in() {
    let ms = Duration::from_millis;
    assert_eq!(opening_alpha(ms(0), false), 0.0);
    assert_eq!(opening_alpha(ms(149), false), 0.0);
    assert_eq!(opening_alpha(ms(150), false), 0.0);

    let partway = opening_alpha(ms(300), false);
    assert!(partway > 0.0 && partway < 1.0, "{partway}");
    assert!(opening_alpha(ms(400), false) > partway);
    assert_eq!(opening_alpha(ms(2_000), false), 1.0);
}

#[test]
fn reduce_motion_shows_the_opening_line_whole_once_held_back() {
    let ms = Duration::from_millis;
    assert_eq!(opening_alpha(ms(100), true), 0.0);
    assert_eq!(opening_alpha(ms(151), true), 1.0);
}

#[test]
fn the_opening_line_leaves_before_the_track_arrives() {
    assert_eq!(reveal_alphas(0.0), (0.0, 1.0));
    assert_eq!(reveal_alphas(0.5), (0.0, 0.0));
    assert_eq!(reveal_alphas(1.0), (1.0, 0.0));

    for step in 0..=20 {
        let (track, line) = reveal_alphas(step as f32 / 20.0);
        assert!(track == 0.0 || line == 0.0, "both show at step {step}");
    }
}

struct HeartBar {
    marks: Marks,
    focus: FocusHandle,
    toggles: Rc<Cell<usize>>,
}

impl Render for HeartBar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let toggles = self.toggles.clone();
        let toggle = self
            .marks
            .id
            .map(|_| move |_: &_, _: &mut _, _: &mut _| toggles.set(toggles.get() + 1));
        div().track_focus(&self.focus).size(px(200.)).child(heart(
            self.marks,
            1.,
            &self.focus,
            None,
            toggle,
        ))
    }
}

#[gpui::test]
fn a_press_on_the_heart_still_focuses_its_panel(cx: &mut TestAppContext) {
    for id in [Some(1), None] {
        let toggles = Rc::new(Cell::new(0));
        let (bar, cx) = cx.add_window_view(|_, cx| HeartBar {
            marks: Marks {
                id,
                ..Marks::default()
            },
            focus: cx.focus_handle(),
            toggles: toggles.clone(),
        });
        let focus = bar.read_with(cx, |bar, _| bar.focus.clone());
        assert!(!cx.update(|window, _| focus.is_focused(window)));

        cx.simulate_click(point(px(8.), px(8.)), Modifiers::none());
        assert!(cx.update(|window, _| focus.is_focused(window)));
        assert_eq!(toggles.get(), usize::from(id.is_some()));
    }
}

#[test]
fn a_saved_panel_without_actions_stays_as_it_is() {
    let config: TrackInfoConfig = serde_json::from_str("{}").unwrap();
    assert!(config.piece_actions.is_empty());

    let saved = serde_json::to_value(&config).unwrap();
    assert!(saved.get("piece_actions").is_none());

    let mut set = config;
    set.piece_actions
        .set_action(PieceSlot::readout("title"), "jump_to_playing:Songs".into());
    let saved = serde_json::to_value(&set).unwrap();
    let back: TrackInfoConfig = serde_json::from_value(saved).unwrap();
    assert!(back.piece_actions == set.piece_actions);
}

#[test]
fn a_piece_saves_its_action_under_its_own_name() {
    for spec in super::ITEMS {
        let Some(slot) = spec.value.action_slot() else {
            continue;
        };
        let saved = serde_json::to_value(spec.value).unwrap();
        let own = saved
            .as_str()
            .map(str::to_string)
            .or_else(|| saved.as_object()?.keys().next().cloned());
        assert_eq!(own.as_deref(), Some(slot.name));
    }
}

thread_local! {
    static RUNS: Cell<usize> = const { Cell::new(0) };
}

/// A title on an anchored panel, which zooms the window on a second press.
struct TitleBar {
    piece: &'static str,
    click: PieceClick,
    focus: FocusHandle,
    firsts: Rc<Cell<usize>>,
    zooms: Rc<Cell<usize>>,
}

impl Render for TitleBar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let press = PiecePress {
            action: "jump_to_playing".into(),
            click: self.click,
            tip: "Double-click: Jump to Playing".into(),
            run: |_, _: &mut Window, _: &mut App| {
                RUNS.set(RUNS.get() + 1);
                true
            },
        };
        let (firsts, zooms) = (self.firsts.clone(), self.zooms.clone());
        let presses = Presses(vec![(self.piece, press)]);
        let segments = [
            Segment {
                muted: false,
                parts: vec![(Some(InfoPiece::Title), "Level Up".into())],
            },
            Segment {
                muted: true,
                parts: vec![
                    (Some(InfoPiece::Artist), "USAO".into()),
                    (Some(InfoPiece::Album), "REVOLUTION BEATZ".into()),
                ],
            },
        ];

        div()
            .track_focus(&self.focus)
            .size(px(300.))
            .on_mouse_down(MouseButton::Left, move |event, _, _| {
                let count = if event.click_count == 2 {
                    &zooms
                } else {
                    &firsts
                };
                count.set(count.get() + 1);
            })
            .child(run_line(&segments, &presses, 0))
    }
}

#[gpui::test]
fn a_double_click_on_the_title_runs_once_and_leaves_the_window_alone(cx: &mut TestAppContext) {
    let (firsts, zooms) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (bar, cx) = cx.add_window_view(|_, cx| TitleBar {
        piece: "title",
        click: PieceClick::Double,
        focus: cx.focus_handle(),
        firsts: firsts.clone(),
        zooms: zooms.clone(),
    });
    let focus = bar.read_with(cx, |bar, _| bar.focus.clone());
    let press = |x: f32, click_count: usize| MouseDownEvent {
        button: MouseButton::Left,
        position: point(px(x), px(8.)),
        click_count,
        ..MouseDownEvent::default()
    };
    RUNS.set(0);

    // The panel under the title still gets the first press, for its focus and its drag.
    cx.simulate_event(press(6., 1));
    assert_eq!((RUNS.get(), firsts.get(), zooms.get()), (0, 1, 0));
    assert!(cx.update(|window, _| focus.is_focused(window)));

    cx.simulate_event(press(6., 2));
    assert_eq!((RUNS.get(), firsts.get(), zooms.get()), (1, 1, 0));

    // Off the title the panel keeps its own double-click.
    cx.simulate_event(press(290., 2));
    assert_eq!((RUNS.get(), zooms.get()), (1, 1));
}

#[gpui::test]
fn a_picked_press_is_the_only_one_that_runs(cx: &mut TestAppContext) {
    for click in [PieceClick::Single, PieceClick::Middle] {
        let (firsts, zooms) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (_, cx) = cx.add_window_view(|_, cx| TitleBar {
            piece: "title",
            click,
            focus: cx.focus_handle(),
            firsts: firsts.clone(),
            zooms: zooms.clone(),
        });
        let mut press = |button: MouseButton, up: f32, click_count: usize| {
            RUNS.set(0);
            cx.simulate_event(MouseDownEvent {
                button,
                position: point(px(6.), px(8.)),
                click_count,
                ..MouseDownEvent::default()
            });
            cx.simulate_event(MouseUpEvent {
                button,
                position: point(px(up), px(8.)),
                click_count,
                ..MouseUpEvent::default()
            });
            RUNS.get()
        };

        let (left, middle) = match click {
            PieceClick::Middle => (0, 1),
            _ => (1, 0),
        };
        assert_eq!(press(MouseButton::Left, 6., 1), left);
        assert_eq!(press(MouseButton::Middle, 6., 1), middle);
        assert_eq!(press(MouseButton::Right, 6., 1), 0);
        assert_eq!(
            firsts.get(),
            1,
            "the panel gets the left press for its drag"
        );

        // Let go off the piece, as after a drag.
        assert_eq!(press(MouseButton::Left, 290., 1), 0);

        // A quick second click is one more click on the piece, and the window's own otherwise.
        assert_eq!(press(MouseButton::Left, 6., 2), left);
        assert_eq!(zooms.get(), 1 - left);
    }
}

#[gpui::test]
fn each_piece_of_one_text_runs_only_its_own_action(cx: &mut TestAppContext) {
    let (firsts, zooms) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (_, cx) = cx.add_window_view(|_, cx| TitleBar {
        piece: "artist",
        click: PieceClick::Double,
        focus: cx.focus_handle(),
        firsts: firsts.clone(),
        zooms: zooms.clone(),
    });
    RUNS.set(0);

    // Across the title, the artist and the album in steps finer than any of them.
    let mut ran = Vec::new();
    for step in 0..75 {
        let before = RUNS.get();
        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: point(px(step as f32 * 4.), px(8.)),
            click_count: 2,
            ..MouseDownEvent::default()
        });
        ran.push(RUNS.get() > before);
    }

    let first = ran.iter().position(|ran| *ran).unwrap();
    let last = ran.iter().rposition(|ran| *ran).unwrap();
    assert!(first > 0, "the title before it has no action");
    assert!(last < 74, "nor has the album after it");
    assert!(ran[first..=last].iter().all(|ran| *ran));
    assert_eq!(zooms.get(), 75 - (last - first + 1));
}

#[test]
fn a_refusal_stacks_only_where_a_line_and_the_button_fit() {
    let at = |height: f32| refusal_lines(gpui::size(px(200.), px(height)), 1.);

    assert_eq!(at(0.), None, "not drawn yet");
    assert_eq!(at(36.), None);
    assert_eq!(at(60.), Some(1));
    assert_eq!(at(80.), Some(2));
    assert_eq!(at(900.), Some(5));

    let scaled = refusal_lines(gpui::size(px(200.), px(60.)), 2.);
    assert_eq!(scaled, None, "larger text needs more height");
}

struct RefusalBar {
    refusal: Refusal,
    lines: Option<usize>,
    width: f32,
}

impl Render for RefusalBar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(self.width))
            .h(px(100.))
            .flex()
            .child(refusal_face(
                &self.refusal,
                self.refusal.short(),
                "The whole message".into(),
                self.lines,
                Align::Left,
            ))
    }
}

#[gpui::test]
fn a_refusals_button_stays_inside_the_panel(cx: &mut TestAppContext) {
    let link = NoticeLink {
        url: "https://example.com/device".into(),
        label: "Sign In".into(),
    };

    for link in [Some(link), None] {
        for lines in [None, Some(2)] {
            for width in [60., 120., 320.] {
                let refusal = Refusal {
                    source: "plugin:demo".into(),
                    name: "A Service With a Long Name".into(),
                    message: "Sign in with the code ABCDE. ".repeat(6).into(),
                    link: link.clone(),
                    off: false,
                };
                let (_, cx) = cx.add_window_view(|_, _| RefusalBar {
                    refusal,
                    lines,
                    width,
                });

                let text = cx.debug_bounds("refusal-text").unwrap();
                let button = cx.debug_bounds("refusal-button").unwrap();
                let case = format!("{width} wide, {lines:?} lines, link {}", link.is_some());

                assert!(button.right() <= px(width + 0.5), "{case}: {button:?}");
                assert!(button.size.width > px(20.), "{case}: {button:?}");
                match lines {
                    Some(_) => assert!(button.top() >= text.bottom(), "{case}"),
                    None => assert!(button.left() >= text.right(), "{case}"),
                }
            }
        }
    }
}

#[gpui::test]
fn a_cut_message_ends_in_an_ellipsis_and_keeps_to_its_lines(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();

    cx.update(|window, _| {
        let font = window.text_style().font();
        let cut = |text: &str, lines| {
            let text = SharedString::from(text.to_string());
            cut_to_lines(text, lines, px(120.), font.clone(), px(16.), window)
        };
        let long = "Sign in with the code ABCDE at https://example.com/device. ".repeat(6);

        assert_eq!(cut("Short", 2), "Short");
        for lines in 1..=4 {
            let kept = cut(&long, lines);
            assert!(kept.ends_with('…'), "{lines}: {kept}");
            assert_eq!(cut(&kept, lines), kept, "{lines}: it fits once cut");
        }
        assert!(cut(&long, 3).len() > cut(&long, 2).len());
    });
}
