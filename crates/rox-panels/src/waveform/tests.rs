use super::*;

fn feed_with(frames: usize, level: f32) -> AudioFeed {
    let feed = AudioFeed::new();
    feed.set_sample_rate(48_000);
    let samples: Vec<f32> = (0..frames)
        .flat_map(|i| {
            let v = if i % 2 == 0 { level } else { -level };
            [v, v]
        })
        .collect();
    feed.push(&samples);
    feed
}

#[test]
fn a_building_strip_draws_known_bins_and_the_stand_in_elsewhere() {
    let mut lanes = vec![vec![PeakBin::default(); 4]];
    lanes[0][1] = PeakBin {
        lo: -0.8,
        hi: 0.8,
        rms: 0.5,
    };
    let arrived = vec![None, Some(0.0), None, None];
    let shape = Shape::Building(Arc::new(lanes), Arc::new(arrived), None, false, 1.0);
    let layers = Layers {
        played: (palette::accent(), palette::accent()),
        unplayed: (palette::accent(), palette::accent()),
    };
    let bar = |i, t| {
        sample(
            &shape,
            0,
            1,
            i,
            4,
            i as f32 + 0.5,
            4.0,
            t,
            false,
            50.0,
            40.0,
            layers,
        )
    };

    assert_eq!(
        bar(0, 1.0).envelope,
        placeholder_tint(),
        "nothing came in here"
    );
    assert_eq!(
        bar(1, 1.0).envelope,
        palette::accent(),
        "a played bin in full"
    );
    assert!(bar(1, 1.0).top < 50.0 - 30.0, "at its own height");
}

#[test]
fn a_long_stand_in_slows_to_a_stop() {
    let since = Some(10.0);
    assert_eq!(
        stand_in_clock(30.0, since),
        30.0,
        "pulses on the epoch clock"
    );
    assert_eq!(
        stand_in_clock(1e6, None),
        1e6,
        "the opening one never settles"
    );

    let at = 10.0 + STAND_IN_PULSE_SECS;
    let step = stand_in_clock(at + 0.01, since) - at;
    assert!((step - 0.01).abs() < 1e-3, "no jump in speed: {step}");

    let held = stand_in_clock(at + 60.0, since);
    assert!(held < at + STAND_IN_SETTLE_SECS + 1e-3);
    assert_eq!(stand_in_clock(at + 600.0, since), held, "then it holds");

    assert!(!stand_in_still(at, since));
    assert!(stand_in_still(at + 60.0, since));
    assert!(!stand_in_still(1e6, None));
}

#[test]
fn reduce_motion_holds_the_stand_in_and_lands_a_bin_at_once() {
    let lanes = Arc::new(vec![vec![PeakBin {
        lo: -0.8,
        hi: 0.8,
        rms: 0.4,
    }]]);
    let layers = Layers {
        played: (palette::accent(), palette::accent()),
        unplayed: (palette::accent(), palette::accent()),
    };
    let top = |shape: &Shape, t, still| {
        sample(shape, 0, 1, 0, 1, 0.5, 1.0, t, still, 50.0, 40.0, layers).top
    };

    let waiting = Shape::Placeholder(None);
    assert_eq!(top(&waiting, 0.3, true), top(&waiting, 2.9, true));
    assert!(top(&waiting, 0.3, false) != top(&waiting, 0.5, false));

    let arrived = Shape::Building(lanes, Arc::new(vec![Some(1.0)]), None, false, 1.0);
    let full = top(&arrived, 1.0 + tokens::EASE_SECS, false);
    assert_eq!(top(&arrived, 1.0, true), full);
    assert!(top(&arrived, 1.0, false) != full);
}

#[test]
fn a_bar_eases_in_from_the_stand_in() {
    let bin = |reach: f32| PeakBin {
        lo: -reach,
        hi: reach,
        rms: reach / 2.0,
    };
    let lanes = Arc::new(vec![vec![bin(0.1), bin(0.8)]]);
    let shape = |arrived| Shape::Building(lanes.clone(), Arc::new(arrived), None, false, 1.0);
    let layers = Layers {
        played: (palette::accent(), palette::accent()),
        unplayed: (palette::accent(), palette::accent()),
    };
    let top =
        |shape: &Shape, t| sample(shape, 0, 1, 0, 1, 0.5, 1.0, t, false, 50.0, 40.0, layers).top;

    let both = shape(vec![Some(0.0), Some(0.0)]);
    let stand_in = |t| placeholder_sample(0, 0, 1, t, 50.0, 40.0).top;
    let full = top(&both, tokens::EASE_SECS);
    assert_eq!(
        top(&both, 0.0),
        stand_in(0.0),
        "the frame it lands, still the stand-in"
    );

    let mid = tokens::EASE_SECS / 2.0;
    let half = top(&both, mid);
    let (lo, hi) = (stand_in(mid).min(full), stand_in(mid).max(full));
    assert!(lo < half && half < hi, "halfway, between the two: {half}");

    let quiet = shape(vec![Some(0.0), None]);
    let late = shape(vec![Some(0.0), Some(1.0)]);
    assert_eq!(
        top(&late, 1.0),
        top(&quiet, 1.0),
        "no step the frame it lands"
    );
    assert_eq!(
        top(&late, 1.0 + tokens::EASE_SECS),
        full,
        "at the loud bin's height once it's in"
    );
}

#[test]
fn the_tap_bins_what_plays_at_the_playhead() {
    let feed = AudioFeed::new();
    feed.set_sample_rate(48_000);
    let mut building = Building::tap(&feed, 10.0);

    feed.push(&vec![0.5; 4800 * 2]);
    building.advance(&feed, 5.0, 0.0);

    let (_, arrived) = building.shown.expect("something drew");
    let lit: Vec<usize> = (0..arrived.len())
        .filter(|&i| arrived[i].is_some())
        .collect();
    let mid = PEAK_BINS / 2;
    assert!(
        lit.first().is_some_and(|&i| i > mid - 30) && lit.last().is_some_and(|&i| i <= mid),
        "the tenth of a second before the middle: {lit:?}"
    );
}

#[test]
fn a_bin_keeps_the_time_it_came_in() {
    let feed = AudioFeed::new();
    feed.set_sample_rate(48_000);
    let mut building = Building::tap(&feed, 10.0);

    feed.push(&vec![0.5; 4800 * 2]);
    building.advance(&feed, 5.0, 1.0);
    feed.push(&vec![0.5; 4800 * 2]);
    building.advance(&feed, 5.1, 2.0);

    let (_, arrived) = building.shown.expect("something drew");
    let stamps: Vec<f32> = arrived.iter().flatten().copied().collect();
    assert_eq!(
        stamps.first(),
        Some(&1.0),
        "the first batch keeps its stamp"
    );
    assert_eq!(stamps.last(), Some(&2.0), "the second batch gets its own");
}

#[test]
fn the_trace_scrolls_a_fixed_number_of_columns() {
    let per_col = frames_per_col(48_000.0, LIVE_SECS_DEFAULT, LIVE_COLS);
    let feed = feed_with(per_col, 0.5);
    let mut trace = LiveTrace::new(LIVE_SECS_DEFAULT, LIVE_COLS);

    assert_eq!(trace.shape.len(), LIVE_COLS, "a fresh trace is full width");
    assert!(
        trace.step(&feed, LIVE_SECS_DEFAULT, LIVE_COLS),
        "a full column landed"
    );
    assert_eq!(trace.shape.len(), LIVE_COLS, "and the width didn't change");

    let newest = trace.cols.back().copied().expect("the column that landed");
    assert!((newest.hi - 0.5).abs() < 0.01);
    assert!((newest.lo + 0.5).abs() < 0.01);
    assert!((newest.rms - 0.5).abs() < 0.01, "a square wave is its peak");
    assert_eq!(
        trace.cols.front().copied().map(|bin| bin.hi),
        Some(0.0),
        "the oldest end is still the silence it started as"
    );
}

#[test]
fn a_partial_column_waits() {
    let per_col = frames_per_col(48_000.0, LIVE_SECS_DEFAULT, LIVE_COLS);
    let feed = feed_with(per_col / 2, 0.5);
    let mut trace = LiveTrace::new(LIVE_SECS_DEFAULT, LIVE_COLS);

    assert!(
        !trace.step(&feed, LIVE_SECS_DEFAULT, LIVE_COLS),
        "nothing finished"
    );
    assert_eq!(trace.frames, per_col / 2, "the frames are held");
    assert!(
        trace.cols.iter().all(|bin| bin.hi == 0.0),
        "and no column moved"
    );
}

#[test]
fn a_reset_forgets_the_station_and_skips_the_ring() {
    let feed = feed_with(4096, 0.5);
    let mut trace = LiveTrace::new(LIVE_SECS_DEFAULT, LIVE_COLS);

    trace.reset(&feed);
    assert_eq!(trace.cursor, 0, "an untouched trace is left alone");

    trace.step(&feed, LIVE_SECS_DEFAULT, LIVE_COLS);
    trace.reset(&feed);
    assert_eq!(trace.cursor, feed.written(), "caught up to the tap");
    assert_eq!(trace.secs, LIVE_SECS_DEFAULT, "the window survives a reset");
    assert!(trace.cols.iter().all(|bin| bin.hi == 0.0));
}

#[test]
fn a_changed_window_starts_the_trace_over() {
    let per_col = frames_per_col(48_000.0, LIVE_SECS_DEFAULT, LIVE_COLS);
    let feed = feed_with(per_col * 2, 0.5);
    let mut trace = LiveTrace::new(LIVE_SECS_DEFAULT, LIVE_COLS);

    assert!(
        trace.step(&feed, LIVE_SECS_DEFAULT, LIVE_COLS),
        "columns landed"
    );
    assert!(
        trace.cols.iter().any(|bin| bin.hi > 0.0),
        "the trace has audio in it"
    );

    assert!(
        !trace.step(&feed, LIVE_SECS_MAX, LIVE_COLS),
        "the restart left nothing behind to finish a column with"
    );
    assert_eq!(trace.secs, LIVE_SECS_MAX, "the trace took the new window");
    assert_eq!(trace.shape.len(), LIVE_COLS, "the width never moves");
    assert!(
        trace.cols.iter().all(|bin| bin.hi == 0.0),
        "and the old columns are gone"
    );
    assert_eq!(trace.cursor, feed.written(), "caught up to the tap");
}

#[test]
fn a_changed_width_starts_the_trace_over_at_the_new_bar_count() {
    let per_col = frames_per_col(48_000.0, LIVE_SECS_DEFAULT, LIVE_COLS);
    let feed = feed_with(per_col * 4, 0.5);
    let mut trace = LiveTrace::new(LIVE_SECS_DEFAULT, LIVE_COLS);
    trace.step(&feed, LIVE_SECS_DEFAULT, LIVE_COLS);
    assert!(trace.cols.iter().any(|bin| bin.hi > 0.0));

    assert!(
        !trace.step(&feed, LIVE_SECS_DEFAULT, 120),
        "the restart left nothing behind to finish a column with"
    );
    assert_eq!(trace.width, 120);
    assert_eq!(trace.shape.len(), 120, "one column per bar");
    assert!(trace.cols.iter().all(|bin| bin.hi == 0.0));
    assert_eq!(
        frames_per_col(48_000.0, LIVE_SECS_DEFAULT, 120),
        (48_000.0 * LIVE_SECS_DEFAULT) as usize / 120,
        "and each column now covers a wider slice of the window"
    );
}

#[test]
fn a_column_covers_the_window_cut_into_columns() {
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        for secs in [LIVE_SECS_MIN, LIVE_SECS_DEFAULT, LIVE_SECS_MAX] {
            let covered = frames_per_col(rate, secs, LIVE_COLS) as f32 / rate;
            assert!(
                (covered - secs / LIVE_COLS as f32).abs() < 1e-4,
                "{secs}s at {rate} Hz gave {covered}s a column"
            );
        }
    }
}

#[test]
fn split_bars_color_each_side_of_the_playhead() {
    let bin = PeakBin {
        lo: -0.5,
        hi: 0.5,
        rms: 0.25,
    };
    let shape = Shape::Peaks(Arc::new(vec![vec![bin; 2]]), false, 0.5);
    let config = WaveformConfig {
        split_bars: true,
        played_bars: "#ff0000".into(),
        unplayed_bars: "#0000ff".into(),
        ..WaveformConfig::default()
    };
    let layers = Layers::for_config(&config);
    let bar = |i: usize| {
        sample(
            &shape,
            0,
            1,
            i,
            2,
            i as f32 + 0.5,
            2.0,
            0.0,
            false,
            50.0,
            40.0,
            layers,
        )
    };

    assert_eq!(bar(0).envelope, gpui::rgb(0xff0000), "behind the playhead");
    assert_eq!(bar(1).envelope, gpui::rgb(0x0000ff), "ahead of it");
}

#[test]
fn a_bar_color_follows_a_link_and_shrugs_off_junk() {
    let palette = palette::eased();
    assert_eq!(bar_color("accent", "text_faint"), palette.accent, "linked");
    assert_eq!(
        bar_color(" highlight ", "accent"),
        palette.highlight,
        "trimmed"
    );
    assert_eq!(
        bar_color("#ff0000", "accent"),
        gpui::rgb(0xff0000),
        "a hex holds"
    );
    assert_eq!(
        bar_color("sparkle", "text_faint"),
        palette.text_faint,
        "junk takes the default link"
    );
}

#[test]
fn config_accessors_swallow_junk() {
    for (set, want) in [
        (f32::NAN, LIVE_SECS_DEFAULT),
        (0.0, LIVE_SECS_MIN),
        (-30.0, LIVE_SECS_MIN),
        (600.0, LIVE_SECS_MAX),
        (f32::INFINITY, LIVE_SECS_MAX),
        (f32::NEG_INFINITY, LIVE_SECS_MIN),
    ] {
        let config = WaveformConfig {
            live_secs: set,
            ..WaveformConfig::default()
        };
        assert_eq!(config.live_secs(), want, "{set} landed wrong");
    }

    for set in ["", "   ", "\n\t"] {
        let config = WaveformConfig {
            live_motion: set.into(),
            ..WaveformConfig::default()
        };
        assert_eq!(
            config.live_motion(),
            LIVE_MOTION_DEFAULT,
            "{set:?} landed wrong"
        );
    }

    let config = WaveformConfig {
        live_motion: "  x * 2  ".into(),
        ..WaveformConfig::default()
    };
    assert_eq!(config.live_motion(), "x * 2", "read trimmed");
}

#[test]
fn an_unknown_mode_takes_the_default_and_leaves_the_rest_alone() {
    let config: WaveformConfig = serde_json::from_str(r#"{"live":"sparkle","bar_gap":3.0}"#)
        .expect("the rest of the config still loads");
    assert_eq!(config.live, LiveMode::Motion);
    assert_eq!(config.bar_gap, 3.0);

    for (name, want) in [
        ("off", LiveMode::Off),
        ("trace", LiveMode::Trace),
        ("motion", LiveMode::Motion),
    ] {
        let config: WaveformConfig = serde_json::from_str(&format!(r#"{{"live":"{name}"}}"#))
            .expect("a name it knows loads");
        assert_eq!(config.live, want);
        assert_eq!(
            serde_json::to_value(config.live).ok(),
            Some(serde_json::Value::String(name.into())),
            "and goes back out as it came in"
        );
    }
}

#[test]
fn a_bad_expression_falls_back_to_the_default() {
    let default = Motion::compile(LIVE_MOTION_DEFAULT);
    assert!(default.error.is_none(), "the default parses");

    let broken = Motion::compile("0.5 * sin(");
    let reason = broken.error.clone().expect("the row says what went wrong");
    assert!(reason.contains(" at "), "and where in the line: {reason}");
    for i in 0..16 {
        let x = i as f32 / 15.0;
        assert_eq!(
            broken.expr.eval(x, 0.5),
            default.expr.eval(x, 0.5),
            "the default shape is what's drawing"
        );
    }

    let mut motion = broken;
    motion.sync("x");
    assert!(motion.error.is_none());
    assert_eq!(motion.expr.eval(0.25, 0.0), 0.25);
}

#[test]
fn a_bar_off_a_wild_expression_stays_on_the_strip() {
    let wild = |src: &str| {
        let expr = Expr::parse(src).expect("parses");
        motion_bin(&expr, 0.5, 0.0)
    };

    assert_eq!(wild("1 / 0").hi, 1.0, "an infinity clamps to the edge");
    assert_eq!(wild("sqrt(0 - 1)").hi, 0.0, "a NaN draws flat");
    assert_eq!(wild("0 - 99").hi, 1.0, "and the envelope is symmetric");
    let bin = wild("0.5");
    assert_eq!((bin.lo, bin.hi, bin.rms), (-0.5, 0.5, 0.25));
}

#[test]
fn the_strip_off_over_a_station_asks_for_no_frames() {
    assert!(!wants_frames(LiveMode::Off, true, true, false));
    assert!(wants_frames(LiveMode::Trace, true, true, false));
    assert!(wants_frames(LiveMode::Motion, true, true, false));

    for mode in [LiveMode::Off, LiveMode::Trace, LiveMode::Motion] {
        assert!(
            !wants_frames(mode, false, true, false),
            "a playing file leaves the frames to the pump"
        );
        assert!(
            !wants_frames(mode, false, false, false),
            "and a settled paused strip parks"
        );

        assert!(wants_frames(mode, false, false, true));
    }
}

#[test]
fn builtin_presets_round_trip_through_the_dump() {
    let presets = builtin_presets();
    let keys: std::collections::HashSet<_> = presets.iter().map(|(key, _)| *key).collect();
    assert_eq!(keys.len(), presets.len(), "preset keys are unique");

    for (key, config) in presets {
        let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
        let back: WaveformConfig = panel::config_from_info(&info);

        assert_eq!(back.bar_width, config.bar_width, "{key}");
        assert_eq!(back.bar_gap, config.bar_gap, "{key}");
        assert_eq!(back.outline, config.outline, "{key}");
        assert_eq!(back.loudness, config.loudness, "{key}");
        assert_eq!(back.shade_played, config.shade_played, "{key}");
        assert_eq!(back.split_bars, config.split_bars, "{key}");
        assert_eq!(back.played_bars, config.played_bars, "{key}");
        assert_eq!(back.unplayed_bars, config.unplayed_bars, "{key}");
        assert!(back.gradient == config.gradient, "{key}");
        assert_eq!(back.split_channels, config.split_channels, "{key}");
        assert_eq!(back.scrobble_marker, config.scrobble_marker, "{key}");
        assert_eq!(back.bookmarks, config.bookmarks, "{key}");
        assert_eq!(back.live, config.live, "{key}");
        assert!(back.chrome.title.is_none(), "{key}");
    }
}

#[test]
fn a_strip_that_never_draws_is_asked_for_once() {
    let mut ticks = Ticks::default();

    assert!(ticks.wake(1, 0, Strip::default(), true));
    assert!(
        !ticks.wake(1, 5, Strip::default(), true),
        "off screen, moving or not"
    );
    assert!(
        ticks.wake(2, 5, Strip::default(), false),
        "a state change still asks"
    );
}

#[test]
fn a_drawn_strip_is_asked_for_when_it_moves() {
    let mut ticks = Ticks::default();
    ticks.wake(1, 0, Strip::default(), false);
    ticks.drawn = true;

    assert!(
        !ticks.wake(1, 0, Strip::default(), false),
        "the playhead hasn't moved a pixel"
    );
    assert!(ticks.wake(1, 1, Strip::default(), false));
    ticks.drawn = true;
    assert!(
        ticks.wake(1, 1, Strip::default(), true),
        "bars still arriving"
    );
}

#[test]
fn a_stream_that_changes_state_is_redrawn() {
    let live = Strip {
        stream: Some(StreamState::Live),
        ..Strip::default()
    };

    for (what, next) in [
        (
            "reconnecting",
            Strip {
                stream: Some(StreamState::Reconnecting),
                ..live
            },
        ),
        (
            "dropped",
            Strip {
                stream: Some(StreamState::Dropped),
                ..live
            },
        ),
        (
            "behind the live edge",
            Strip {
                behind: true,
                ..live
            },
        ),
    ] {
        let mut ticks = Ticks::default();
        ticks.wake(1, 0, live, false);
        ticks.drawn = true;

        assert!(ticks.wake(1, 0, next, false), "{what}");
    }
}

#[test]
fn an_opening_track_keeps_the_strip_pulsing() {
    let opening = Strip {
        opening: true,
        pulsing: true,
        ..Strip::default()
    };
    let mut ticks = Ticks::default();
    ticks.wake(1, 0, opening, false);

    for _ in 0..3 {
        ticks.drawn = true;
        assert!(
            ticks.wake(1, 0, opening, false),
            "the placeholder pulses under a still playhead"
        );
    }
}

#[test]
fn an_opening_track_holds_still_under_reduced_motion() {
    let opening = Strip {
        opening: true,
        ..Strip::default()
    };
    let mut ticks = Ticks::default();
    ticks.wake(1, 0, Strip::default(), false);
    ticks.drawn = true;

    assert!(ticks.wake(1, 0, opening, false), "the placeholder appears");
    ticks.drawn = true;
    assert!(!ticks.wake(1, 0, opening, false), "and stays put");
    assert!(ticks.wake(1, 0, Strip::default(), false), "then clears");
}

#[test]
fn only_a_waiting_station_or_an_opening_track_pulses() {
    for state in [
        StreamState::Opening,
        StreamState::Reconnecting,
        StreamState::Waiting,
    ] {
        assert!(pulses(false, Some(state), false), "{state:?}");
        assert!(!pulses(false, Some(state), true), "{state:?}, reduced");
    }

    for label in [None, Some(StreamState::Live), Some(StreamState::Dropped)] {
        assert!(!pulses(false, label, false), "{label:?}");
    }

    assert!(pulses(true, None, false));
    assert!(!pulses(true, None, true));
}
