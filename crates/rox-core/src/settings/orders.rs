use std::sync::{PoisonError, RwLock};

use gpui::App;
use rox_library::order::{Kind, Order, offers};
use serde::{Deserialize, Serialize};

use super::Settings;

/// An order built by hand and given a name. A panel that takes one keeps a copy of its
/// sorts and nothing of the name, so renaming, changing or deleting a saved order changes
/// no panel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedOrder {
    pub name: String,
    pub kind: Kind,
    pub sorts: Order,
}

impl SavedOrder {
    /// Whether a list of `kind` sorted by `order` runs these sorts.
    pub fn is(&self, kind: Kind, order: &Order) -> bool {
        self.kind == kind && self.sorts.spelled(kind) == order.spelled(kind)
    }
}

/// The sorts of `sorts` a list of `kind` can run, each key once. The first use of a key is
/// the one kept.
pub fn fitted(kind: Kind, sorts: &Order) -> Order {
    let mut seen = Vec::new();

    sorts
        .sorts()
        .iter()
        .copied()
        .filter(|sort| {
            let fresh = offers(kind, sort.key) && !seen.contains(&sort.key);
            seen.push(sort.key);
            fresh
        })
        .collect()
}

/// Saved orders as they are kept: names trimmed, sorts fitted to their kind, and no entry
/// with a blank name, with no sorts, or with the name of an earlier entry of its kind.
pub fn tidy(orders: Vec<SavedOrder>) -> Vec<SavedOrder> {
    let mut kept: Vec<SavedOrder> = Vec::new();

    for order in orders {
        let name = order.name.trim().to_string();
        let sorts = fitted(order.kind, &order.sorts);
        let taken = kept
            .iter()
            .any(|held| held.kind == order.kind && held.name == name);

        if name.is_empty() || sorts.is_base() || taken {
            continue;
        }

        kept.push(SavedOrder {
            name,
            kind: order.kind,
            sorts,
        });
    }

    kept
}

/// The name of the first of `saved` a list of `kind` sorted by `order` runs.
pub fn named<'a>(saved: &'a [SavedOrder], kind: Kind, order: &Order) -> Option<&'a str> {
    let spelled = order.spelled(kind);

    saved
        .iter()
        .find(|held| held.kind == kind && held.sorts.spelled(kind) == spelled)
        .map(|held| held.name.as_str())
}

/// Every sort button reads the saved orders on each frame it draws, which a load of the
/// whole settings is too much for.
static SAVED: RwLock<Vec<SavedOrder>> = RwLock::new(Vec::new());

pub fn saved() -> Vec<SavedOrder> {
    SAVED.read().unwrap_or_else(PoisonError::into_inner).clone()
}

pub fn saved_of(kind: Kind) -> Vec<SavedOrder> {
    SAVED
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|held| held.kind == kind)
        .cloned()
        .collect()
}

/// The name of the saved order a list of `kind` sorted by `order` runs.
pub fn name_of(kind: Kind, order: &Order) -> Option<String> {
    let saved = SAVED.read().unwrap_or_else(PoisonError::into_inner);

    named(&saved, kind, order).map(str::to_string)
}

/// Takes the saved orders a settings file holds, before any window draws.
pub fn prime(orders: &[SavedOrder]) {
    *SAVED.write().unwrap_or_else(PoisonError::into_inner) = tidy(orders.to_vec());
}

/// Takes the saved orders of a settings file edited by hand. False when they are the ones
/// running.
pub fn reseed(orders: &[SavedOrder], cx: &mut App) -> bool {
    let orders = tidy(orders.to_vec());
    {
        let mut saved = SAVED.write().unwrap_or_else(PoisonError::into_inner);
        if *saved == orders {
            return false;
        }
        *saved = orders;
    }

    cx.refresh_windows();
    true
}

/// Keeps `orders` as the saved orders, in the settings file too.
pub fn save(orders: Vec<SavedOrder>, cx: &mut App) {
    let orders = tidy(orders);
    *SAVED.write().unwrap_or_else(PoisonError::into_inner) = orders.clone();

    Settings::update(move |s| s.saved_orders = orders);
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use rox_library::order::Sort;
    use rox_library::projection::SortKey;

    use super::*;

    fn sort(key: SortKey, descending: bool) -> Sort {
        Sort { key, descending }
    }

    fn saved_order(name: &str, kind: Kind, sorts: &[Sort]) -> SavedOrder {
        SavedOrder {
            name: name.into(),
            kind,
            sorts: sorts.iter().copied().collect(),
        }
    }

    #[test]
    fn sorts_are_fitted_to_what_the_kind_offers() {
        let sorts: Order = [
            sort(SortKey::Added, true),
            sort(SortKey::Bpm, false),
            sort(SortKey::AlbumArtist, false),
            sort(SortKey::Added, false),
        ]
        .into_iter()
        .collect();

        assert_eq!(
            fitted(Kind::Album, &sorts).sorts(),
            [
                sort(SortKey::Added, true),
                sort(SortKey::AlbumArtist, false)
            ],
            "no tempo for an album, and the date added once"
        );
        assert!(
            fitted(Kind::Genre, &Order::by(SortKey::Rating, true)).is_base(),
            "a genre has no rating"
        );
    }

    #[test]
    fn tidying_drops_what_cannot_be_offered() {
        let newest = [sort(SortKey::Added, true)];
        let tidied = tidy(vec![
            saved_order("  Newest  ", Kind::Album, &newest),
            saved_order("Newest", Kind::Album, &[sort(SortKey::Plays, true)]),
            saved_order("Newest", Kind::Artist, &newest),
            saved_order("   ", Kind::Album, &newest),
            saved_order("Empty", Kind::Album, &[]),
            saved_order("Unfit", Kind::Genre, &[sort(SortKey::Rating, true)]),
        ]);

        assert_eq!(
            tidied,
            [
                saved_order("Newest", Kind::Album, &newest),
                saved_order("Newest", Kind::Artist, &newest),
            ],
            "a name is taken within its kind only, and the first to take it keeps it"
        );
    }

    #[test]
    fn an_order_is_named_by_its_sorts() {
        let saved = [
            saved_order(
                "Newest",
                Kind::Album,
                &[
                    sort(SortKey::Added, true),
                    sort(SortKey::AlbumArtist, false),
                ],
            ),
            saved_order("Plain", Kind::Album, &[sort(SortKey::AlbumArtist, false)]),
        ];
        let newest: Order = saved[0].sorts.clone();

        assert_eq!(named(&saved, Kind::Album, &newest), Some("Newest"));
        assert_eq!(
            named(&saved, Kind::Artist, &newest),
            None,
            "another kind's list"
        );
        assert_eq!(
            named(&saved, Kind::Album, &Order::by(SortKey::Added, true)),
            None,
            "one sort short"
        );
        assert_eq!(
            named(&saved, Kind::Album, &Order::default()),
            Some("Plain"),
            "base order is its first choice's keys ascending"
        );
        assert!(saved[1].is(Kind::Album, &Order::default()));
        assert!(!saved[1].is(Kind::Artist, &Order::default()));
    }

    #[test]
    fn a_settings_file_keeps_the_saved_orders_it_can_read() {
        let text = r#"{
            "saved_orders": [
                { "name": "Newest", "kind": "album", "sorts": [
                    { "key": "Added", "descending": true },
                    { "key": "a key from another build" },
                    { "key": "AlbumArtist" }
                ] },
                { "name": "Odd", "kind": "a kind from another build", "sorts": [] },
                { "name": "By plays", "kind": "artist", "sorts": [
                    { "key": "Plays", "descending": true }
                ] }
            ]
        }"#;
        let settings: Settings = serde_json::from_str(text).unwrap();

        assert_eq!(
            settings.saved_orders,
            [
                saved_order(
                    "Newest",
                    Kind::Album,
                    &[
                        sort(SortKey::Added, true),
                        sort(SortKey::AlbumArtist, false)
                    ]
                ),
                saved_order("By plays", Kind::Artist, &[sort(SortKey::Plays, true)]),
            ]
        );

        let written = serde_json::to_value(&settings).unwrap();
        let read: Settings = serde_json::from_value(written).unwrap();
        assert_eq!(read.saved_orders, settings.saved_orders);

        let none = serde_json::to_value(Settings::default()).unwrap();
        assert!(
            none.get("saved_orders").is_none(),
            "no key in a file with none saved"
        );
    }
}
