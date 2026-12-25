//! What each queue entry was queued from, kept by the Player beside the engine's pool. An
//! entry's id is its pool index and the pool only grows, so a list by pool index stays in step
//! with the engine without the engine knowing of it. Only the entries a play opened with take
//! its context: a splice, an add or a continuation pick comes in untagged, unless it puts back an
//! entry that had one.

use gpui::SharedString;
use rox_library::listen_time::Context as ListenContext;

/// What one entry was queued from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntryFrom {
    /// Where its listening time is filed.
    pub heard: ListenContext,
    /// What was played, by the name the Queue panel shows it under. Only for display, so a folder
    /// or an album has one and its listening time still files under the track alone.
    pub name: Option<SharedString>,
    /// Added by Keep Playing.
    pub refill: bool,
}

/// What the Queue panel's heading says an entry comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    Named(SharedString),
    Refill,
}

impl EntryFrom {
    /// A playlist's own name stands in when the play gave none.
    pub fn shown(&self) -> Option<Shown> {
        if self.refill {
            return Some(Shown::Refill);
        }

        let name = self.name.clone().or_else(|| match &self.heard {
            ListenContext::None => None,

            ListenContext::Playlist { name, .. } | ListenContext::SourcePlaylist { name, .. } => {
                (!name.is_empty()).then(|| name.clone().into())
            }
        });
        name.map(Shown::Named)
    }
}

impl From<ListenContext> for EntryFrom {
    fn from(heard: ListenContext) -> Self {
        EntryFrom {
            heard,
            ..EntryFrom::default()
        }
    }
}

#[derive(Default)]
pub(crate) struct QueueContext {
    pool: Vec<EntryFrom>,
    /// How many pool entries the session opened with.
    head: usize,
}

impl QueueContext {
    /// A session opened on `opened` entries, tagged as far as `contexts` reaches.
    pub(crate) fn open(&mut self, opened: usize, contexts: Vec<EntryFrom>) {
        self.pool = contexts;
        self.pool.resize(opened, EntryFrom::default());
        self.head = opened;
    }

    /// Entries appended to the pool after the open, untagged.
    pub(crate) fn grow(&mut self, len: usize) {
        if len > self.pool.len() {
            self.pool.resize(len, EntryFrom::default());
        }
    }

    /// The entries the session opened with, by pool index.
    pub(crate) fn head_mut(&mut self) -> &mut [EntryFrom] {
        let head = self.head.min(self.pool.len());
        &mut self.pool[..head]
    }

    /// Tags an entry spliced in for one that had a tag.
    pub(crate) fn tag(&mut self, idx: usize, from: EntryFrom) {
        if let Some(slot) = self.pool.get_mut(idx) {
            *slot = from;
        }
    }

    pub(crate) fn of(&self, idx: usize) -> EntryFrom {
        self.pool.get(idx).cloned().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mix() -> EntryFrom {
        ListenContext::Playlist {
            id: 7,
            name: "Mix".into(),
        }
        .into()
    }

    #[test]
    fn a_name_given_with_the_play_shows_over_the_playlists_own() {
        assert_eq!(EntryFrom::default().shown(), None);
        assert_eq!(mix().shown(), Some(Shown::Named("Mix".into())));

        let folder = EntryFrom {
            name: Some("Weekend".into()),
            ..mix()
        };
        assert_eq!(folder.shown(), Some(Shown::Named("Weekend".into())));

        let refill = EntryFrom {
            refill: true,
            ..EntryFrom::default()
        };
        assert_eq!(refill.shown(), Some(Shown::Refill));
    }

    #[test]
    fn an_entry_a_playlist_opened_with_files_under_it_and_a_later_one_doesnt() {
        let mut contexts = QueueContext::default();
        contexts.open(3, Vec::new());
        contexts.head_mut().fill(mix());

        // A splice of what was queued before, then a continuation pick.
        contexts.grow(5);
        contexts.grow(6);

        assert_eq!(contexts.of(0), mix());
        assert_eq!(contexts.of(2), mix());
        assert_eq!(contexts.of(3), EntryFrom::default(), "spliced in");
        assert_eq!(contexts.of(5), EntryFrom::default(), "continued");
        assert_eq!(contexts.of(99), EntryFrom::default());

        contexts.tag(4, mix());
        assert_eq!(contexts.of(4), mix(), "put back");
    }

    #[test]
    fn a_new_session_clears_the_tags() {
        let mut contexts = QueueContext::default();
        contexts.open(2, vec![mix(), mix()]);

        contexts = QueueContext::default();
        contexts.open(2, Vec::new());

        assert_eq!(contexts.of(0), EntryFrom::default());
        assert_eq!(contexts.of(1), EntryFrom::default());
    }

    #[test]
    fn tags_carried_over_a_rebuild_land_on_the_same_entries() {
        let mut contexts = QueueContext::default();
        contexts.open(3, vec![EntryFrom::default(), mix()]);

        assert_eq!(contexts.of(0), EntryFrom::default());
        assert_eq!(contexts.of(1), mix());
    }
}
