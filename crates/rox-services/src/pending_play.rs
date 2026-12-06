//! A play waiting on its output, or parked after the open failed or never answered.
//!
//! It holds what the session will start with, so status and persistence still see the queue
//! while there's no session. Transport presses during the wait edit it instead of a session.

use std::cell::Cell;

use gpui::Task;
use rox_library::cue::TrackKey;

use crate::queue_undo::Op;

/// What the caller wanted done once the session exists.
pub(crate) enum Then {
    Nothing,
    /// `play_at`'s follow-up: the entries that were queued before the play, and its undo step.
    Splice {
        at: usize,
        queued: Vec<TrackKey>,
        replaced: Option<Op>,
    },
}

pub(crate) struct PendingPlay {
    pub(crate) id: u64,
    pub(crate) queue: Vec<TrackKey>,
    pub(crate) start: usize,
    pub(crate) explicit: Vec<bool>,
    pub(crate) preserve_order: bool,
    /// Where a paused start sits. None starts playing from the top of `start`.
    paused_at: Cell<Option<f64>>,
    /// A paused start that should play once it lands.
    resume: Cell<bool>,
    pub(crate) then: Then,
    /// Tracks added while the open was in flight. The session's queue size is fixed at the open,
    /// so these are queued once it lands, or folded into the queue when it opens again.
    pub(crate) added: Vec<TrackKey>,
    /// Failed or gave up: no open is running for it, and the error says why.
    pub(crate) parked: bool,
    /// Fires the stuck error at the limit. Dropping the request cancels it.
    pub(crate) limit: Option<Task<()>>,
}

impl PendingPlay {
    pub(crate) fn new(
        id: u64,
        queue: Vec<TrackKey>,
        start: usize,
        explicit: Vec<bool>,
        preserve_order: bool,
        paused_at: Option<f64>,
    ) -> Self {
        PendingPlay {
            id,
            queue,
            start,
            explicit,
            preserve_order,
            paused_at: Cell::new(paused_at),
            resume: Cell::new(false),
            then: Then::Nothing,
            added: Vec::new(),
            parked: false,
            limit: None,
        }
    }

    pub(crate) fn paused_at(&self) -> Option<f64> {
        self.paused_at.get()
    }

    pub(crate) fn resumes(&self) -> bool {
        self.paused_at.get().is_some() && self.resume.get()
    }

    /// Whether the session will be playing once it lands.
    pub(crate) fn will_play(&self) -> bool {
        self.paused_at.get().is_none() || self.resume.get()
    }

    pub(crate) fn set_resume(&self, on: bool) {
        self.resume.set(on);
    }

    /// A play turns into a paused start at the top. A paused start flips whether it plays.
    pub(crate) fn toggle(&self) {
        match self.paused_at.get() {
            None => {
                self.paused_at.set(Some(0.0));
                self.resume.set(false);
            }

            Some(_) => self.resume.set(!self.resume.get()),
        }
    }

    /// Lands at `secs`, playing if it was going to play.
    pub(crate) fn seek(&self, secs: f64) {
        let playing = self.will_play();
        self.paused_at.set(Some(secs.max(0.0)));
        self.resume.set(playing);
    }

    /// Moves the start by one. False at either end, where nothing changes.
    pub(crate) fn step(&mut self, forward: bool) -> bool {
        let last = self.queue.len().saturating_sub(1);
        if forward && self.start < last {
            self.start += 1;
        } else if !forward && self.start > 0 {
            self.start -= 1;
        } else {
            return false;
        }

        // A new track starts from its top, paused or not.
        if self.paused_at.get().is_some() {
            self.paused_at.set(Some(0.0));
        }
        true
    }

    /// Adds go after the queue, flagged as picked by hand the way an enqueue is.
    pub(crate) fn fold_added(&mut self) {
        let added = std::mem::take(&mut self.added);
        self.explicit.resize(self.queue.len(), false);
        self.explicit.extend(std::iter::repeat_n(true, added.len()));
        self.queue.extend(added);
    }

    /// What persistence saves for it: the queue with the adds, its cursor and position.
    pub(crate) fn persisted(&self) -> (Vec<(TrackKey, bool)>, usize, f64) {
        let queued = self
            .queue
            .iter()
            .enumerate()
            .map(|(i, key)| (key.clone(), self.explicit.get(i).copied().unwrap_or(false)));
        let added = self.added.iter().map(|key| (key.clone(), true));
        let entries = queued.chain(added).collect();

        (entries, self.start, self.paused_at.get().unwrap_or(0.0))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn key(name: &str) -> TrackKey {
        TrackKey::from(PathBuf::from(format!("/music/{name}.flac")))
    }

    fn play(paused_at: Option<f64>) -> PendingPlay {
        PendingPlay::new(
            1,
            vec![key("a"), key("b"), key("c")],
            1,
            Vec::new(),
            false,
            paused_at,
        )
    }

    #[test]
    fn a_play_toggled_waits_paused_and_toggled_again_plays() {
        let pending = play(None);
        assert!(pending.will_play());

        pending.toggle();
        assert!(!pending.will_play());
        assert_eq!(pending.paused_at(), Some(0.0));

        pending.toggle();
        assert!(pending.will_play());
        assert!(pending.resumes());
    }

    #[test]
    fn a_paused_restore_stays_paused_until_toggled() {
        let pending = play(Some(42.0));
        assert!(!pending.will_play());
        assert!(!pending.resumes());

        pending.toggle();
        assert!(pending.resumes());
        assert_eq!(pending.paused_at(), Some(42.0));
    }

    #[test]
    fn a_seek_keeps_whether_it_plays() {
        let playing = play(None);
        playing.seek(30.0);
        assert_eq!(playing.paused_at(), Some(30.0));
        assert!(playing.resumes());

        let paused = play(Some(5.0));
        paused.seek(-3.0);
        assert_eq!(paused.paused_at(), Some(0.0));
        assert!(!paused.will_play());
    }

    #[test]
    fn steps_stop_at_the_ends_and_restart_the_track() {
        let mut pending = play(Some(12.0));
        assert!(pending.step(true));
        assert_eq!(pending.start, 2);
        assert_eq!(pending.paused_at(), Some(0.0));
        assert!(!pending.step(true), "already last");

        assert!(pending.step(false));
        assert!(pending.step(false));
        assert_eq!(pending.start, 0);
        assert!(!pending.step(false), "already first");
    }

    #[test]
    fn adds_show_in_what_persists_and_fold_in_as_picked() {
        let mut pending = play(None);
        pending.added.push(key("d"));

        let (entries, cursor, at) = pending.persisted();
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[3], (key("d"), true));
        assert_eq!((cursor, at), (1, 0.0));

        pending.fold_added();
        assert!(pending.added.is_empty());
        assert_eq!(pending.queue.len(), 4);
        assert_eq!(pending.explicit, vec![false, false, false, true]);
        assert_eq!(pending.persisted().0, entries);
    }
}
