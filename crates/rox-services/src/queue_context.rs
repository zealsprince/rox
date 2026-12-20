//! What each queue entry was queued from, kept by the Player beside the engine's pool. An
//! entry's id is its pool index and the pool only grows, so a list by pool index stays in step
//! with the engine without the engine knowing of it. Only the entries a play opened with take
//! its context: a splice, an add or a continuation pick comes in untagged.

use rox_library::listen_time::Context as ListenContext;

#[derive(Default)]
pub(crate) struct QueueContext {
    pool: Vec<ListenContext>,
    /// How many pool entries the session opened with.
    head: usize,
}

impl QueueContext {
    /// A session opened on `opened` entries, tagged as far as `contexts` reaches.
    pub(crate) fn open(&mut self, opened: usize, contexts: Vec<ListenContext>) {
        self.pool = contexts;
        self.pool.resize(opened, ListenContext::None);
        self.head = opened;
    }

    /// Entries appended to the pool after the open, untagged.
    pub(crate) fn grow(&mut self, len: usize) {
        if len > self.pool.len() {
            self.pool.resize(len, ListenContext::None);
        }
    }

    pub(crate) fn head(&self) -> usize {
        self.head
    }

    /// Tags the entries the session opened with, one context each by pool index.
    pub(crate) fn tag_head(&mut self, contexts: Vec<ListenContext>) {
        for (slot, context) in self.pool.iter_mut().take(self.head).zip(contexts) {
            *slot = context;
        }
    }

    pub(crate) fn of(&self, idx: usize) -> ListenContext {
        self.pool.get(idx).cloned().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mix() -> ListenContext {
        ListenContext::Playlist {
            id: 7,
            name: "Mix".into(),
        }
    }

    #[test]
    fn an_entry_a_playlist_opened_with_files_under_it_and_a_later_one_doesnt() {
        let mut contexts = QueueContext::default();
        contexts.open(3, Vec::new());
        contexts.tag_head(vec![mix(); contexts.head()]);

        // A splice of what was queued before, then a continuation pick.
        contexts.grow(5);
        contexts.grow(6);

        assert_eq!(contexts.of(0), mix());
        assert_eq!(contexts.of(2), mix());
        assert_eq!(contexts.of(3), ListenContext::None, "spliced in");
        assert_eq!(contexts.of(5), ListenContext::None, "continued");
        assert_eq!(contexts.of(99), ListenContext::None);
    }

    #[test]
    fn a_new_session_clears_the_tags() {
        let mut contexts = QueueContext::default();
        contexts.open(2, vec![mix(), mix()]);

        contexts = QueueContext::default();
        contexts.open(2, Vec::new());

        assert_eq!(contexts.of(0), ListenContext::None);
        assert_eq!(contexts.of(1), ListenContext::None);
    }

    #[test]
    fn tags_carried_over_a_rebuild_land_on_the_same_entries() {
        let mut contexts = QueueContext::default();
        contexts.open(3, Vec::new());
        contexts.tag_head(vec![ListenContext::None, mix(), ListenContext::None]);

        assert_eq!(contexts.of(0), ListenContext::None);
        assert_eq!(contexts.of(1), mix());
    }
}
