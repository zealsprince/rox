//! What each place a plugin listed said it can sort by, so a sort only goes to a place that
//! declared it.

use std::collections::VecDeque;
use std::sync::{LazyLock, Mutex};

use rox_plugins::wire::{self, MAX_SORT, SortBy, SortLevel, SortName};

/// Places remembered across every plugin. A place listed again moves to the front.
const REMEMBERED: usize = 64;

/// A place in a plugin's catalog: a node's listing, or a search, in one view.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Browse {
        node: Option<String>,
        view: Option<String>,
    },
    Search {
        typed: String,
        view: Option<String>,
    },
}

/// What a place's first page said it can be sorted by.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sortable {
    pub keys: Vec<SortName>,
    pub fields: Vec<String>,
}

impl Sortable {
    /// Reads a first page's `sorts` and its fields that sort. A name this host doesn't
    /// know drops out, and so does a name given twice.
    pub fn of(page: &wire::Page) -> Sortable {
        let mut keys = Vec::new();
        for name in &page.sorts {
            match SortName::named(name) {
                Some(key) if !keys.contains(&key) => keys.push(key),

                Some(_) => {}

                None => log::debug!("a page offers sorting by {name:?}, which rox doesn't know"),
            }
        }

        let fields = page
            .fields
            .iter()
            .filter(|field| field.sorts)
            .map(|field| field.id.clone())
            .collect();

        Sortable { keys, fields }
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty() && self.fields.is_empty()
    }

    fn takes(&self, level: &SortLevel) -> bool {
        match &level.by {
            SortBy::Key(key) => self.keys.contains(key),

            SortBy::Field(id) => self.fields.contains(id),
        }
    }

    /// The levels of `asked` to send: the run from its start the place can sort by, up to
    /// `MAX_SORT`. A level after one the place can't take stays with rox, since sending it
    /// alone would sort by it first.
    pub fn sendable(&self, asked: &[SortLevel]) -> Vec<SortLevel> {
        asked
            .iter()
            .take(MAX_SORT)
            .take_while(|level| self.takes(level))
            .cloned()
            .collect()
    }
}

static DECLARED: LazyLock<Mutex<VecDeque<(String, Place, Sortable)>>> =
    LazyLock::new(Default::default);

/// What `place` of `source` said on the first page rox last read of it. `None` for a place
/// not listed since the plugin started.
pub fn declared(source: &str, place: &Place) -> Option<Sortable> {
    let table = DECLARED.lock().ok()?;

    table
        .iter()
        .find(|(of, at, _)| of == source && at == place)
        .map(|(_, _, sortable)| sortable.clone())
}

pub fn declare(source: &str, place: Place, sortable: Sortable) {
    let Ok(mut table) = DECLARED.lock() else {
        return;
    };

    table.retain(|(of, at, _)| !(of == source && *at == place));
    table.push_front((source.to_string(), place, sortable));
    table.truncate(REMEMBERED);
}

/// Drops what `source`'s places said, for a plugin that stopped or restarted.
pub fn forget(source: &str) {
    if let Ok(mut table) = DECLARED.lock() {
        table.retain(|(of, _, _)| of != source);
    }
}
