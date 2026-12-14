//! A Navigation's back and forward list. It lives in memory only and starts empty with each
//! window.

/// The most steps kept. The oldest goes first.
pub const CAP: usize = 100;

/// One step: the view that showed. A struct so the subject a page is about can sit beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub view: String,
}

impl Entry {
    pub fn view(name: impl Into<String>) -> Self {
        Entry { view: name.into() }
    }
}

#[derive(Clone, Debug, Default)]
pub struct History {
    entries: Vec<Entry>,
    /// The entry showing. Meaningless while `entries` is empty.
    at: usize,
}

impl History {
    pub fn current(&self) -> Option<&Entry> {
        self.entries.get(self.at)
    }

    pub fn can_back(&self) -> bool {
        !self.entries.is_empty() && self.at > 0
    }

    pub fn can_forward(&self) -> bool {
        self.at + 1 < self.entries.len()
    }

    /// Notes a change of view. A change to the entry already showing is a step through the
    /// history landing, so it adds nothing. Anything ahead of the current entry is dropped, the
    /// way a browser drops its forward list on a new page.
    pub fn record(&mut self, from: Option<&str>, to: &str) {
        if self.current().is_some_and(|entry| entry.view == to) {
            return;
        }

        // A switch that slipped past the history, such as Undo bringing a view back, still
        // leaves the view it came from to step back to.
        if let Some(from) = from
            && self.current().is_none_or(|entry| entry.view != from)
        {
            self.push(Entry::view(from));
        }
        self.push(Entry::view(to));
    }

    fn push(&mut self, entry: Entry) {
        if !self.entries.is_empty() {
            self.entries.truncate(self.at + 1);
        }
        self.entries.push(entry);

        if self.entries.len() > CAP {
            self.entries.remove(0);
        }
        self.at = self.entries.len() - 1;
    }

    /// Moves one step back or forward to an entry whose view `exists` still holds, dropping the
    /// entries on the way whose view has gone. Dropping those can leave the view showing next to
    /// itself, and that one is dropped too, so a step always changes the view. Returns the entry
    /// landed on.
    pub fn step(&mut self, back: bool, exists: impl Fn(&str) -> bool) -> Option<Entry> {
        let here = self.current()?.view.clone();
        loop {
            let target = if back {
                self.at.checked_sub(1)?
            } else {
                Some(self.at + 1).filter(|ix| *ix < self.entries.len())?
            };

            let view = &self.entries[target].view;
            if *view != here && exists(view) {
                self.at = target;
                return self.current().cloned();
            }

            self.entries.remove(target);
            if back {
                self.at -= 1;
            }
        }
    }

    /// Follows a view's new name into every entry that holds the old one.
    pub fn rename(&mut self, old: &str, new: &str) {
        for entry in self.entries.iter_mut().filter(|entry| entry.view == old) {
            entry.view = new.to_string();
        }
    }

    #[cfg(test)]
    pub fn views(&self) -> Vec<&str> {
        self.entries
            .iter()
            .map(|entry| entry.view.as_str())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walked(names: &[&str]) -> History {
        let mut history = History::default();
        let mut from: Option<&str> = None;
        for name in names {
            history.record(from, name);
            from = Some(name);
        }
        history
    }

    fn any(_: &str) -> bool {
        true
    }

    #[test]
    fn back_and_forward_retrace_the_views_in_order() {
        let mut history = walked(&["Home", "Songs", "Albums"]);
        assert_eq!(history.views(), ["Home", "Songs", "Albums"]);
        assert!(history.can_back() && !history.can_forward());

        assert_eq!(history.step(true, any), Some(Entry::view("Songs")));
        assert_eq!(history.step(true, any), Some(Entry::view("Home")));
        assert_eq!(history.step(true, any), None, "nothing before the first");
        assert!(!history.can_back() && history.can_forward());

        assert_eq!(history.step(false, any), Some(Entry::view("Songs")));
        assert_eq!(history.step(false, any), Some(Entry::view("Albums")));
        assert_eq!(history.step(false, any), None, "nothing past the last");
    }

    #[test]
    fn the_first_change_keeps_the_view_it_left() {
        let mut history = History::default();
        assert!(!history.can_back());

        history.record(Some("Home"), "Songs");
        assert_eq!(history.views(), ["Home", "Songs"]);
        assert!(history.can_back());
    }

    #[test]
    fn a_step_lands_without_adding_an_entry() {
        let mut history = walked(&["Home", "Songs", "Albums"]);
        let landed = history.step(true, any).expect("a step back");

        // The view change the step causes comes back as a record.
        history.record(Some("Albums"), &landed.view);
        assert_eq!(history.views(), ["Home", "Songs", "Albums"]);
        assert!(history.can_forward(), "the step kept what's ahead");
    }

    #[test]
    fn a_new_view_after_a_back_drops_whats_ahead() {
        let mut history = walked(&["Home", "Songs", "Albums"]);
        history.step(true, any);
        history.step(true, any);

        history.record(Some("Home"), "Artists");
        assert_eq!(history.views(), ["Home", "Artists"]);
        assert!(!history.can_forward());
        assert_eq!(history.step(true, any), Some(Entry::view("Home")));
    }

    #[test]
    fn a_switch_the_history_missed_still_leaves_its_view() {
        let mut history = walked(&["Home", "Songs"]);

        // Something showed Albums without a record, and then the user went to Artists.
        history.record(Some("Albums"), "Artists");
        assert_eq!(history.views(), ["Home", "Songs", "Albums", "Artists"]);
    }

    #[test]
    fn a_step_skips_and_drops_a_view_thats_gone() {
        let mut history = walked(&["Home", "Lyrics", "Songs", "Lyrics", "Albums"]);
        let alive = |name: &str| name != "Lyrics";

        assert_eq!(history.step(true, alive), Some(Entry::view("Songs")));
        assert_eq!(history.step(true, alive), Some(Entry::view("Home")));
        assert_eq!(history.views(), ["Home", "Songs", "Albums"]);
        assert_eq!(history.step(false, alive), Some(Entry::view("Songs")));
        assert_eq!(history.step(false, alive), Some(Entry::view("Albums")));
    }

    #[test]
    fn a_step_never_lands_on_the_view_showing() {
        let mut history = walked(&["Songs", "Lyrics", "Songs", "Albums"]);
        history.step(true, any);
        let alive = |name: &str| name != "Lyrics";

        assert_eq!(
            history.step(true, alive),
            None,
            "Songs again would change nothing"
        );
        assert_eq!(history.views(), ["Songs", "Albums"]);
        assert_eq!(history.step(false, alive), Some(Entry::view("Albums")));
    }

    #[test]
    fn an_empty_history_steps_nowhere() {
        let mut history = History::default();
        assert_eq!(history.step(true, any), None);
        assert_eq!(history.step(false, any), None);
        assert!(!history.can_back() && !history.can_forward());
    }

    #[test]
    fn the_oldest_steps_fall_off_past_the_cap() {
        let names: Vec<String> = (0..CAP + 20).map(|n| format!("View {n}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut history = walked(&names);

        assert_eq!(history.views().len(), CAP);
        assert_eq!(history.views()[0], "View 20");
        assert_eq!(
            history.current(),
            Some(&Entry::view(format!("View {}", CAP + 19)))
        );

        let mut steps = 0;
        while history.step(true, any).is_some() {
            steps += 1;
        }
        assert_eq!(steps, CAP - 1);
    }

    #[test]
    fn a_rename_follows_into_the_entries() {
        let mut history = walked(&["Home", "Songs", "Home"]);
        history.rename("Home", "Start");
        assert_eq!(history.views(), ["Start", "Songs", "Start"]);
    }
}
