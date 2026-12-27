//! The values settings.json gets a moment after they change here: playback, the equalizer, the
//! convolver and the scrobble settings.

use std::sync::Arc;

use rox_core::settings::{ConvolverSettings, EqSettings, Settings};
use rox_playback::convolver::{ConvolverParams, SURROUND_POINTS};
use rox_playback::eq::{BANDS, EqParams};

pub(crate) struct Kept {
    same: fn(&Settings, &Settings) -> bool,
    copy: fn(&mut Settings, &Settings),
}

macro_rules! kept {
    ($($field:ident).+) => {
        Kept {
            same: |a, b| a.$($field).+ == b.$($field).+,
            copy: |to, from| Clone::clone_from(&mut to.$($field).+, &from.$($field).+),
        }
    };
}

pub(crate) const PLAYBACK: &[Kept] = &[
    kept!(crossfade_secs),
    kept!(crossfade_restore_secs),
    kept!(speed),
    kept!(speed_restore),
    kept!(pitch),
    kept!(step_ms),
    kept!(step_preview_ms),
    kept!(replay_gain.preamp_db),
    kept!(replay_gain.fallback_db),
    kept!(live_buffer_secs),
    kept!(read_ahead),
];

pub(crate) const EQ: &[Kept] = &[kept!(eq.gains), kept!(eq.freqs), kept!(eq.qs)];

pub(crate) const CONVOLVER: &[Kept] = &[
    kept!(eq.convolver.wet),
    kept!(eq.convolver.gain_db),
    kept!(eq.convolver.stereo_width),
    kept!(eq.convolver.crossfeed),
    kept!(eq.convolver.channel_gains_db),
];

pub(crate) const SCROBBLING: &[Kept] = &[kept!(scrobbling), kept!(scrobble_threshold)];

/// Those values as the file held them when their owner last read or wrote it.
pub(crate) struct OnFile {
    kept: &'static [Kept],
    held: Settings,
}

impl OnFile {
    pub fn new(kept: &'static [Kept], settings: &Settings) -> OnFile {
        let mut on_file = OnFile {
            kept,
            held: Settings::default(),
        };
        on_file.took(settings);
        on_file
    }

    pub fn save(&mut self, running: &Settings) {
        Settings::update(|file| self.put(file, running));
        self.saved(&Settings::load(), running);
    }

    /// Only what changed here goes in, so a save leaves a hand edit to a neighbour alone. A
    /// value edited in the file since stays too, for the watch to bring here.
    pub fn put(&self, file: &mut Settings, running: &Settings) {
        for kept in self.kept {
            if !(kept.same)(running, &self.held) && (kept.same)(file, &self.held) {
                (kept.copy)(file, running);
            }
        }
    }

    /// After a save, from the file as it reads: a write that failed is tried again by the next.
    pub fn saved(&mut self, file: &Settings, running: &Settings) {
        for kept in self.kept {
            if (kept.same)(file, running) {
                (kept.copy)(&mut self.held, running);
            }
        }
    }

    pub fn took(&mut self, file: &Settings) {
        for kept in self.kept {
            (kept.copy)(&mut self.held, file);
        }
    }
}

pub(crate) fn running_eq(params: &EqParams) -> Settings {
    let mut running = Settings::default();
    running.eq.gains = params.gains();
    running.eq.freqs = params.freqs();
    running.eq.qs = params.qs();
    running
}

pub(crate) fn running_convolver(params: &ConvolverParams) -> Settings {
    let mut running = Settings::default();
    let convolver = &mut running.eq.convolver;
    convolver.wet = params.wet();
    convolver.gain_db = params.gain_db();
    convolver.stereo_width = params.stereo_width();
    convolver.crossfeed = params.crossfeed();
    convolver.channel_gains_db = (0..SURROUND_POINTS)
        .map(|ch| params.channel_gain_db(ch))
        .collect();
    running
}

/// Only what the edit changed is applied, so a slider that hasn't saved yet keeps its place.
pub(crate) fn apply_eq(
    before: &EqSettings,
    edited: &EqSettings,
    params: &EqParams,
) -> Vec<&'static str> {
    // Fills a short list in and brings each value into range, as a launch does.
    let read = EqParams::new(edited.enabled, &edited.gains, &edited.freqs, &edited.qs);
    let mut applied = Vec::new();

    if before.enabled != edited.enabled {
        params.set_enabled(read.enabled());
        applied.push("eq.enabled");
    }

    if before.gains != edited.gains {
        (0..BANDS).for_each(|band| params.set_gain(band, read.gain(band)));
        applied.push("eq.gains");
    }

    if before.freqs != edited.freqs {
        (0..BANDS).for_each(|band| params.set_freq(band, read.freq(band)));
        applied.push("eq.freqs");
    }

    if before.qs != edited.qs {
        (0..BANDS).for_each(|band| params.set_q(band, read.q(band)));
        applied.push("eq.qs");
    }

    applied
}

pub(crate) fn apply_convolver(
    before: &ConvolverSettings,
    edited: &ConvolverSettings,
    params: &Arc<ConvolverParams>,
) -> Vec<&'static str> {
    let mut applied = Vec::new();

    if before.enabled != edited.enabled {
        params.set_enabled(edited.enabled);
        applied.push("eq.convolver.enabled");
    }

    if before.mode != edited.mode {
        params.set_mode(edited.mode);
        applied.push("eq.convolver.mode");
    }

    if before.wet != edited.wet {
        params.set_wet(edited.wet);
        applied.push("eq.convolver.wet");
    }

    if before.gain_db != edited.gain_db {
        params.set_gain_db(edited.gain_db);
        applied.push("eq.convolver.gain_db");
    }

    if before.stereo_width != edited.stereo_width {
        params.set_stereo_width(edited.stereo_width);
        applied.push("eq.convolver.stereo_width");
    }

    if before.crossfeed != edited.crossfeed {
        params.set_crossfeed(edited.crossfeed);
        applied.push("eq.convolver.crossfeed");
    }

    if before.channel_gains_db != edited.channel_gains_db {
        for ch in 0..SURROUND_POINTS {
            let db = edited.channel_gains_db.get(ch).copied().unwrap_or(0.0);
            params.set_channel_gain_db(ch, db);
        }
        applied.push("eq.convolver.channel_gains_db");
    }

    applied
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(speed: f32, crossfade_secs: f32) -> Settings {
        let mut settings = Settings::default();
        settings.speed = speed;
        settings.crossfade_secs = crossfade_secs;
        settings
    }

    fn save(on_file: &mut OnFile, file: &mut Settings, player: &Settings) {
        on_file.put(file, player);
        on_file.saved(file, player);
    }

    #[test]
    fn a_save_leaves_a_hand_edit_to_another_value_alone() {
        let mut on_file = OnFile::new(PLAYBACK, &at(1.0, 0.0));
        let mut file = at(1.0, 7.0);

        for speed in [1.25, 1.5] {
            save(&mut on_file, &mut file, &at(speed, 0.0));
            assert_eq!((file.speed, file.crossfade_secs), (speed, 7.0));
        }
    }

    #[test]
    fn an_edit_to_the_value_being_saved_stays_until_the_player_takes_it() {
        let mut on_file = OnFile::new(PLAYBACK, &at(1.0, 0.0));
        let mut file = at(0.75, 0.0);
        save(&mut on_file, &mut file, &at(1.5, 0.0));
        assert_eq!(file.speed, 0.75);

        on_file.took(&file);
        save(&mut on_file, &mut file, &at(1.25, 0.0));
        assert_eq!(file.speed, 1.25, "the next change here is written");
    }

    #[test]
    fn a_failed_save_is_tried_again() {
        let mut on_file = OnFile::new(PLAYBACK, &at(1.0, 0.0));
        let mut file = at(1.0, 0.0);
        on_file.put(&mut at(1.0, 0.0), &at(1.5, 0.0));
        on_file.saved(&file, &at(1.5, 0.0));

        save(&mut on_file, &mut file, &at(1.5, 4.0));
        assert_eq!((file.speed, file.crossfade_secs), (1.5, 4.0));
    }

    fn eq(gain: f32, q: f32) -> Settings {
        let mut settings = Settings::default();
        settings.eq.gains[0] = gain;
        settings.eq.qs[0] = q;
        settings
    }

    fn eq_params(settings: &Settings) -> EqParams {
        let eq = &settings.eq;
        EqParams::new(eq.enabled, &eq.gains, &eq.freqs, &eq.qs)
    }

    #[test]
    fn a_gain_save_leaves_a_hand_edited_width_alone() {
        let start = eq(0.0, 1.0);
        let params = eq_params(&start);
        let mut on_file = OnFile::new(EQ, &start);
        let mut file = eq(0.0, 5.0);

        for gain in [3.0, 6.0] {
            params.set_gain(0, gain);
            save(&mut on_file, &mut file, &running_eq(&params));
            assert_eq!((file.eq.gains[0], file.eq.qs[0]), (gain, 5.0));
        }
    }

    #[test]
    fn an_eq_edit_applies_forth_and_back_and_during_a_save() {
        let (start, edited) = (eq(0.0, 1.0), eq(0.0, 5.0));
        let params = eq_params(&start);
        let mut on_file = OnFile::new(EQ, &start);

        // A gain still on its way to the file keeps its place.
        params.set_gain(0, 3.0);
        assert_eq!(apply_eq(&start.eq, &edited.eq, &params), ["eq.qs"]);
        assert_eq!((params.gain(0), params.q(0)), (3.0, 5.0));

        on_file.took(&edited);
        let mut file = edited.clone();
        save(&mut on_file, &mut file, &running_eq(&params));
        assert_eq!((file.eq.gains[0], file.eq.qs[0]), (3.0, 5.0));

        let back = eq(3.0, 1.0);
        assert_eq!(apply_eq(&file.eq, &back.eq, &params), ["eq.qs"]);
        assert_eq!((params.gain(0), params.q(0)), (3.0, 1.0));
    }

    #[test]
    fn a_short_or_wild_eq_list_applies_as_a_launch_reads_it() {
        let start = eq(3.0, 1.0);
        let params = eq_params(&start);
        let mut edited = start.clone();
        edited.eq.gains = vec![90.0];
        edited.eq.enabled = true;

        let applied = apply_eq(&start.eq, &edited.eq, &params);
        assert_eq!(applied, ["eq.enabled", "eq.gains"]);
        assert_eq!(params.gains(), eq_params(&edited).gains());
        assert!(params.enabled());
    }

    fn convolver(wet: f32, crossfeed: f32) -> Settings {
        let mut settings = Settings::default();
        settings.eq.convolver.wet = wet;
        settings.eq.convolver.crossfeed = crossfeed;
        settings
    }

    fn convolver_params(settings: &Settings) -> Arc<ConvolverParams> {
        let saved = &settings.eq.convolver;
        Arc::new(ConvolverParams::new(
            saved.enabled,
            saved.wet,
            saved.gain_db,
            saved.mode,
            saved.stereo_width,
            saved.crossfeed,
            Some(&saved.channel_gains_db),
            None,
        ))
    }

    #[test]
    fn a_wet_save_leaves_the_other_convolver_values_alone() {
        let start = convolver(1.0, 0.0);
        let params = convolver_params(&start);
        let mut on_file = OnFile::new(CONVOLVER, &start);

        let mut file = convolver(1.0, 0.5);
        file.eq.convolver.gain_db = -3.0;
        file.eq.convolver.stereo_width = 0.4;
        file.eq.convolver.channel_gains_db[2] = 2.0;
        let mut expected = file.eq.convolver.clone();

        params.set_wet(0.25);
        save(&mut on_file, &mut file, &running_convolver(&params));
        expected.wet = 0.25;
        assert_eq!(file.eq.convolver, expected);
    }

    #[test]
    fn a_convolver_edit_applies_forth_and_back_and_during_a_save() {
        let (start, edited) = (convolver(1.0, 0.0), convolver(1.0, 0.5));
        let params = convolver_params(&start);

        // A wet mix still on its way to the file keeps its place.
        params.set_wet(0.25);
        for (before, after) in [(&start, &edited), (&edited, &start)] {
            let applied = apply_convolver(&before.eq.convolver, &after.eq.convolver, &params);
            assert_eq!(applied, ["eq.convolver.crossfeed"]);
            assert_eq!(params.crossfeed(), after.eq.convolver.crossfeed);
            assert_eq!(params.wet(), 0.25);
        }
    }

    #[test]
    fn a_threshold_save_leaves_a_hand_edited_switch_alone() {
        let mut start = Settings::default();
        start.scrobbling = true;
        let mut on_file = OnFile::new(SCROBBLING, &start);
        let (mut file, mut running) = (start.clone(), start);
        file.scrobbling = false;
        running.scrobble_threshold = 0.8;

        save(&mut on_file, &mut file, &running);
        assert_eq!((file.scrobbling, file.scrobble_threshold), (false, 0.8));
    }
}
