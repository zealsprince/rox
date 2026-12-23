//! The playback values the player writes to settings.json a moment after they change.

use rox_core::settings::Settings;

struct Kept {
    same: fn(&Settings, &Settings) -> bool,
    copy: fn(&mut Settings, &Settings),
}

macro_rules! kept {
    ($($field:ident).+) => {
        Kept {
            same: |a, b| a.$($field).+ == b.$($field).+,
            copy: |to, from| to.$($field).+ = from.$($field).+,
        }
    };
}

const KEPT: [Kept; 10] = [
    kept!(crossfade_secs),
    kept!(crossfade_restore_secs),
    kept!(speed),
    kept!(speed_restore),
    kept!(step_ms),
    kept!(step_preview_ms),
    kept!(replay_gain.preamp_db),
    kept!(replay_gain.fallback_db),
    kept!(live_buffer_secs),
    kept!(read_ahead),
];

/// Those values as the file held them when the player last read or wrote it.
pub(crate) struct OnFile(Settings);

impl OnFile {
    pub fn new(settings: &Settings) -> OnFile {
        let mut on_file = OnFile(Settings::default());
        on_file.took(settings);
        on_file
    }

    /// Only what the player changed goes in, so a save leaves a hand edit to a neighbour alone. A
    /// value edited in the file since stays too, for the watch to bring here.
    pub fn put(&self, file: &mut Settings, player: &Settings) {
        for kept in &KEPT {
            if !(kept.same)(player, &self.0) && (kept.same)(file, &self.0) {
                (kept.copy)(file, player);
            }
        }
    }

    /// After a save, from the file as it reads: a write that failed is tried again by the next.
    pub fn saved(&mut self, file: &Settings, player: &Settings) {
        for kept in &KEPT {
            if (kept.same)(file, player) {
                (kept.copy)(&mut self.0, player);
            }
        }
    }

    pub fn took(&mut self, file: &Settings) {
        for kept in &KEPT {
            (kept.copy)(&mut self.0, file);
        }
    }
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
        let mut on_file = OnFile::new(&at(1.0, 0.0));
        let mut file = at(1.0, 7.0);

        for speed in [1.25, 1.5] {
            save(&mut on_file, &mut file, &at(speed, 0.0));
            assert_eq!((file.speed, file.crossfade_secs), (speed, 7.0));
        }
    }

    #[test]
    fn an_edit_to_the_value_being_saved_stays_until_the_player_takes_it() {
        let mut on_file = OnFile::new(&at(1.0, 0.0));
        let mut file = at(0.75, 0.0);
        save(&mut on_file, &mut file, &at(1.5, 0.0));
        assert_eq!(file.speed, 0.75);

        on_file.took(&file);
        save(&mut on_file, &mut file, &at(1.25, 0.0));
        assert_eq!(file.speed, 1.25, "the next change here is written");
    }

    #[test]
    fn a_failed_save_is_tried_again() {
        let mut on_file = OnFile::new(&at(1.0, 0.0));
        let mut file = at(1.0, 0.0);
        on_file.put(&mut at(1.0, 0.0), &at(1.5, 0.0));
        on_file.saved(&file, &at(1.5, 0.0));

        save(&mut on_file, &mut file, &at(1.5, 4.0));
        assert_eq!((file.speed, file.crossfade_secs), (1.5, 4.0));
    }
}
