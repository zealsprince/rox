//! A play waiting on its output, or parked after the open failed or never answered.
//!
//! It holds what the session will start with, so status and persistence still see the queue
//! while there's no session. Transport presses during the wait edit it instead of a session.

use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui::Task;
use rox_library::cue::TrackKey;

use crate::player::Prefetched;
use crate::queue_context::EntryFrom;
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
    /// Everything else plays after `start`, for a shuffled play that began anywhere.
    pub(crate) leads: bool,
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
    /// When this attempt was asked for. Opening it again counts as a new ask.
    pub(crate) asked: Instant,
    /// What a restore read ahead for the queue, so the open doesn't read it on the UI thread.
    pub(crate) prefetched: Option<Prefetched>,
    /// What each entry of `queue` was queued from. Shorter than the queue leaves the rest
    /// untagged, `added` included.
    pub(crate) contexts: Vec<EntryFrom>,
}

/// How long after its ask a parked play may still start when its open finally answers. Past it,
/// music starting would surprise someone who has likely walked away. Late opens landed at 14 and
/// 21 s on a bus answering every 1 and 3 s.
pub(crate) const LATE_START: Duration = Duration::from_secs(60);

/// What becomes of an open left behind at its limit once it comes back.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LateOpen {
    /// The play it was for is still parked on it, so it plays after all.
    Land,
    /// A newer play, a stop, a reopen after device loss, or a play asked for too long ago: nobody
    /// wants the stream.
    Close,
}

/// A parked play keeps its id and takes a new one when it opens again, so a parked play with the
/// open's id has had no other open since.
pub(crate) fn late_open(pending: Option<&PendingPlay>, id: u64, now: Instant) -> LateOpen {
    match pending {
        Some(play)
            if play.parked && play.id == id && now.duration_since(play.asked) <= LATE_START =>
        {
            LateOpen::Land
        }
        _ => LateOpen::Close,
    }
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
            leads: false,
            explicit,
            preserve_order,
            paused_at: Cell::new(paused_at),
            resume: Cell::new(false),
            then: Then::Nothing,
            added: Vec::new(),
            parked: false,
            limit: None,
            asked: Instant::now(),
            prefetched: None,
            contexts: Vec::new(),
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

    /// The tracks queued by hand that would still have been ahead, in the order they'd have
    /// played: what `play_at` moved behind its start, what the queue already held, then the adds.
    pub(crate) fn queued(&self) -> Vec<TrackKey> {
        let moved: &[TrackKey] = match &self.then {
            Then::Nothing => &[],
            Then::Splice { queued, .. } => queued,
        };

        // A paused start at the top hasn't been heard, so it's still ahead.
        let unheard = self.start == 0 && !self.will_play() && self.paused_at.get() == Some(0.0);
        let ahead = self.start + usize::from(!unheard);
        let held = self
            .queue
            .iter()
            .zip(&self.explicit)
            .skip(ahead)
            .filter(|(_, explicit)| **explicit)
            .map(|(key, _)| key);

        moved
            .iter()
            .chain(held)
            .chain(&self.added)
            .cloned()
            .collect()
    }

    /// The undo step the play was going to record, for the play that takes its place.
    pub(crate) fn take_replaced(&mut self) -> Option<Op> {
        match &mut self.then {
            Then::Nothing => None,
            Then::Splice { replaced, .. } => replaced.take(),
        }
    }

    /// What persistence saves for it: the queue with the adds, its cursor and position.
    pub(crate) fn persisted(&self) -> crate::player::QueueStatePersist {
        let queued = self.queue.iter().enumerate().map(|(i, key)| {
            (
                key.clone(),
                self.explicit.get(i).copied().unwrap_or(false),
                self.contexts.get(i).cloned().unwrap_or_default(),
                None,
            )
        });
        let added = self
            .added
            .iter()
            .map(|key| (key.clone(), true, EntryFrom::default(), None));
        let entries = queued.chain(added).collect();

        (entries, self.start, self.paused_at.get().unwrap_or(0.0))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use rox_library::listen_time::Context as ListenContext;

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

    fn parked(id: u64) -> PendingPlay {
        let mut pending = play(None);
        pending.id = id;
        pending.parked = true;
        pending
    }

    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(20)
    }

    #[test]
    fn a_late_open_past_the_late_start_is_closed() {
        let play = parked(4);
        assert_eq!(
            late_open(Some(&play), 4, play.asked + LATE_START),
            LateOpen::Land
        );

        let late = play.asked + LATE_START + Duration::from_millis(1);
        assert_eq!(late_open(Some(&play), 4, late), LateOpen::Close);
    }

    #[test]
    fn a_late_open_lands_only_for_the_play_still_parked_on_it() {
        assert_eq!(late_open(Some(&parked(4)), 4, soon()), LateOpen::Land);
    }

    #[test]
    fn a_late_open_is_closed_once_a_newer_play_waits() {
        let mut waiting = play(None);
        waiting.id = 5;
        assert_eq!(late_open(Some(&waiting), 4, soon()), LateOpen::Close);
        assert_eq!(late_open(Some(&parked(5)), 4, soon()), LateOpen::Close);
    }

    #[test]
    fn a_late_open_is_closed_after_a_stop_or_for_a_swap() {
        // Stopped, or a session running: no pending play. A swap's reopen always meets this.
        assert_eq!(late_open(None, 4, soon()), LateOpen::Close);
    }

    #[test]
    fn a_play_opening_again_disowns_its_late_open() {
        let mut opening = parked(4);
        opening.parked = false;
        assert_eq!(late_open(Some(&opening), 4, soon()), LateOpen::Close);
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
        assert_eq!(entries[3], (key("d"), true, EntryFrom::default(), None));
        assert_eq!((cursor, at), (1, 0.0));

        pending.fold_added();
        assert!(pending.added.is_empty());
        assert_eq!(pending.queue.len(), 4);
        assert_eq!(pending.explicit, vec![false, false, false, true]);
        assert_eq!(pending.persisted().0, entries);
    }

    #[test]
    fn a_pending_play_tags_only_the_queue_it_opened_with() {
        let mix: EntryFrom = ListenContext::Playlist {
            id: 7,
            name: "Mix".into(),
        }
        .into();
        let mut pending = play(None);
        pending.contexts = vec![mix.clone(); pending.queue.len()];
        pending.added.push(key("d"));

        let tags = |pending: &PendingPlay| -> Vec<EntryFrom> {
            pending
                .persisted()
                .0
                .into_iter()
                .map(|(_, _, context, _)| context)
                .collect()
        };
        let opened_with = [mix.clone(), mix.clone(), mix.clone(), EntryFrom::default()];
        assert_eq!(tags(&pending), opened_with);

        pending.fold_added();
        assert_eq!(tags(&pending), opened_with, "a fold keeps the add untagged");
    }

    #[test]
    fn what_was_queued_by_hand_is_read_back_in_the_order_it_would_have_played() {
        let mut pending = play(None);
        assert!(pending.queued().is_empty());

        pending.then = Then::Splice {
            at: 1,
            queued: vec![key("x"), key("y")],
            replaced: None,
        };
        pending.added.push(key("z"));
        assert_eq!(pending.queued(), [key("x"), key("y"), key("z")]);
    }

    #[test]
    fn a_restored_queue_keeps_what_was_picked_and_drops_what_was_heard() {
        let held = |start, paused_at| {
            let mut pending = play(Some(paused_at));
            pending.start = start;
            pending.explicit = vec![true, true, true];
            pending.queued()
        };

        assert_eq!(held(0, 0.0), [key("a"), key("b"), key("c")], "none heard");
        assert_eq!(held(0, 12.0), [key("b"), key("c")], "partway in");
        assert_eq!(held(1, 0.0), [key("c")]);
    }
}
