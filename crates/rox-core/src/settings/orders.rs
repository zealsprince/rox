use std::sync::{PoisonError, RwLock};

use gpui::{App, Global};
use rox_library::fold::fold;
use rox_library::order::{Kind, Order, offers};
use serde::{Deserialize, Serialize};

use super::Settings;

/// An order given a name. It is either sorts or, with `by_hand`, a list of names put in
/// order by hand.
///
/// A panel that takes sorts keeps a copy of them and nothing of the name, so renaming,
/// changing or deleting that saved order changes no panel. A panel that takes an order by
/// hand keeps its name and reads the names here, so every panel on it shows the same
/// order and a layout written to a file holds none of the names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedOrder {
    pub name: String,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Order::is_base")]
    pub sorts: Order,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_hand: Option<Vec<String>>,
}

impl SavedOrder {
    pub fn sorted(name: impl Into<String>, kind: Kind, sorts: Order) -> Self {
        Self {
            name: name.into(),
            kind,
            sorts,
            by_hand: None,
        }
    }

    /// An order by hand over `names`, first to last.
    pub fn by_hand(name: impl Into<String>, kind: Kind, names: Vec<String>) -> Self {
        Self {
            name: name.into(),
            kind,
            sorts: Order::default(),
            by_hand: Some(names),
        }
    }

    /// Whether a list of `kind` sorted by `order` runs these sorts. An order by hand has
    /// none to run.
    pub fn is(&self, kind: Kind, order: &Order) -> bool {
        self.by_hand.is_none()
            && self.kind == kind
            && self.sorts.spelled(kind) == order.spelled(kind)
    }
}

/// Whether a list of `kind` can be put in order by hand. A name is what places a thing,
/// and an artist is the one kind a name alone tells apart.
pub fn hand_ordered(kind: Kind) -> bool {
    kind == Kind::Artist
}

/// Whether two names are one thing's in an order by hand. Case and accents don't count,
/// as in a search.
pub fn same_name(a: &str, b: &str) -> bool {
    fold(a) == fold(b)
}

/// The names of an order by hand as they are kept: trimmed, none blank, and none that an
/// earlier one already is.
pub fn tidy_names(names: &[String]) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();

    names
        .iter()
        .map(|name| name.trim())
        .filter(|name| {
            let folded = fold(name);
            let fresh = !folded.is_empty() && !seen.contains(&folded);
            seen.push(folded);
            fresh
        })
        .map(str::to_string)
        .collect()
}

/// `names` with `name` put in front of `before`. With no `before`, or one `names` doesn't
/// have, it goes to the end. It leaves the place it had.
pub fn placed(names: &[String], name: &str, before: Option<&str>) -> Vec<String> {
    let mut placed = without(names, name);
    let at = before
        .filter(|before| !same_name(before, name))
        .and_then(|before| placed.iter().position(|held| same_name(held, before)))
        .unwrap_or(placed.len());
    placed.insert(at, name.to_string());

    placed
}

/// `names` with `name` taken out.
pub fn without(names: &[String], name: &str) -> Vec<String> {
    names
        .iter()
        .filter(|held| !same_name(held, name))
        .cloned()
        .collect()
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
/// with a blank name, with no sorts, or with the name of an earlier entry of its kind. An
/// order by hand is kept with no names too, for a kind that takes one, and has no sorts.
pub fn tidy(orders: Vec<SavedOrder>) -> Vec<SavedOrder> {
    let mut kept: Vec<SavedOrder> = Vec::new();

    for order in orders {
        let name = order.name.trim().to_string();
        let taken = kept
            .iter()
            .any(|held| held.kind == order.kind && held.name == name);
        if name.is_empty() || taken {
            continue;
        }

        let tidied = match &order.by_hand {
            Some(names) if hand_ordered(order.kind) => {
                SavedOrder::by_hand(name, order.kind, tidy_names(names))
            }

            Some(_) => continue,

            None => SavedOrder::sorted(name, order.kind, fitted(order.kind, &order.sorts)),
        };
        if tidied.by_hand.is_none() && tidied.sorts.is_base() {
            continue;
        }

        kept.push(tidied);
    }

    kept
}

/// The name of the first of `saved` a list of `kind` sorted by `order` runs.
pub fn named<'a>(saved: &'a [SavedOrder], kind: Kind, order: &Order) -> Option<&'a str> {
    let spelled = order.spelled(kind);

    saved
        .iter()
        .find(|held| {
            held.by_hand.is_none() && held.kind == kind && held.sorts.spelled(kind) == spelled
        })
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

/// The names of the order by hand saved as `name` for lists of `kind`, first to last.
pub fn by_hand(kind: Kind, name: &str) -> Option<Vec<String>> {
    SAVED
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|held| held.kind == kind && held.name == name)
        .and_then(|held| held.by_hand.clone())
}

/// Set whenever the saved orders change, for a panel on an order by hand to observe. It
/// reads the names again then.
#[derive(Default)]
pub struct SavedChanged;

impl Global for SavedChanged {}

fn changed(cx: &mut App) {
    let _ = cx.default_global::<SavedChanged>();
    cx.refresh_windows();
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

    changed(cx);
    true
}

/// Keeps `orders` as the saved orders, in the settings file too.
pub fn save(orders: Vec<SavedOrder>, cx: &mut App) {
    let orders = tidy(orders);
    *SAVED.write().unwrap_or_else(PoisonError::into_inner) = orders.clone();

    Settings::update(move |s| s.saved_orders = orders);
    changed(cx);
}

/// `name`, or `name` with the first number after it that makes a name no saved order of
/// `kind` has.
pub fn free_name(saved: &[SavedOrder], kind: Kind, name: &str) -> String {
    let taken = |name: &str| {
        saved
            .iter()
            .any(|held| held.kind == kind && held.name == name)
    };
    if !taken(name) {
        return name.to_string();
    }

    (2..)
        .map(|n| format!("{name} {n}"))
        .find(|numbered| !taken(numbered))
        .unwrap_or_default()
}

/// Saves an order by hand for lists of `kind` with no names in it, called `name` or the
/// nearest name that is free. Returns what it is called.
pub fn save_by_hand(kind: Kind, name: &str, cx: &mut App) -> String {
    let mut orders = saved();
    let name = free_name(&orders, kind, name);
    orders.push(SavedOrder::by_hand(name.clone(), kind, Vec::new()));

    save(orders, cx);
    name
}

/// Has the order by hand saved as `name` for lists of `kind` hold what `edit` makes of
/// its names. Nothing happens when no such order is saved.
pub fn edit_by_hand(
    kind: Kind,
    name: &str,
    edit: impl FnOnce(&[String]) -> Vec<String>,
    cx: &mut App,
) {
    let mut orders = saved();
    let Some(names) = orders
        .iter_mut()
        .find(|held| held.kind == kind && held.name == name)
        .and_then(|held| held.by_hand.as_mut())
    else {
        return;
    };

    let edited = edit(names);
    if *names == edited {
        return;
    }
    *names = edited;

    save(orders, cx);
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
        SavedOrder::sorted(name, kind, sorts.iter().copied().collect())
    }

    fn hand_order(name: &str, kind: Kind, names: &[&str]) -> SavedOrder {
        SavedOrder::by_hand(name, kind, strings(names))
    }

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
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
    fn an_order_by_hand_is_kept_for_artists_with_its_names_tidied() {
        let tidied = tidy(vec![
            hand_order(
                "Mine",
                Kind::Artist,
                &[" Beta ", "", "Alpha", "BETA", "Zoé"],
            ),
            hand_order("Empty", Kind::Artist, &[]),
            hand_order("Albums", Kind::Album, &["One"]),
            saved_order("Mine", Kind::Artist, &[sort(SortKey::Plays, true)]),
            SavedOrder {
                sorts: Order::by(SortKey::Plays, true),
                ..hand_order("Both", Kind::Artist, &["Alpha"])
            },
        ]);

        assert_eq!(
            tidied,
            [
                hand_order("Mine", Kind::Artist, &["Beta", "Alpha", "Zoé"]),
                hand_order("Empty", Kind::Artist, &[]),
                hand_order("Both", Kind::Artist, &["Alpha"]),
            ],
            "one with no names is kept, an album has no order by hand, a name is one \
             order's whichever way it orders, and names leave no sorts beside them"
        );
    }

    #[test]
    fn a_free_name_is_the_name_or_the_name_with_a_number() {
        let saved = [
            hand_order("By Hand", Kind::Artist, &[]),
            saved_order("By Hand 2", Kind::Artist, &[sort(SortKey::Plays, true)]),
            saved_order("Newest", Kind::Album, &[sort(SortKey::Added, true)]),
        ];

        assert_eq!(free_name(&saved, Kind::Artist, "By Hand"), "By Hand 3");
        assert_eq!(free_name(&saved, Kind::Artist, "Newest"), "Newest");
        assert_eq!(free_name(&[], Kind::Artist, "By Hand"), "By Hand");
    }

    #[test]
    fn a_name_is_placed_in_front_of_another_or_at_the_end() {
        let names = strings(&["Alpha", "Beta", "Gamma"]);

        assert_eq!(
            placed(&names, "Gamma", Some("Alpha")),
            ["Gamma", "Alpha", "Beta"]
        );
        assert_eq!(
            placed(&names, "Alpha", Some("Gamma")),
            ["Beta", "Alpha", "Gamma"]
        );
        assert_eq!(
            placed(&names, "Delta", Some("beta")),
            ["Alpha", "Delta", "Beta", "Gamma"],
            "a new name, in front of one found folded"
        );
        assert_eq!(
            placed(&names, "Alpha", None),
            ["Beta", "Gamma", "Alpha"],
            "with nothing to go in front of it goes last"
        );
        assert_eq!(
            placed(&names, "Delta", Some("Gone")),
            ["Alpha", "Beta", "Gamma", "Delta"]
        );
        assert_eq!(
            placed(&names, "beta", Some("Beta")),
            ["Alpha", "Gamma", "beta"],
            "in front of itself is nowhere, so it goes last"
        );
        assert_eq!(without(&names, "BETA"), ["Alpha", "Gamma"]);
        assert_eq!(without(&names, "Delta"), names);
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

        let by_hand = [hand_order("Mine", Kind::Artist, &["Alpha"])];
        assert_eq!(
            named(&by_hand, Kind::Artist, &Order::default()),
            None,
            "an order by hand is no order's sorts"
        );
        assert!(!by_hand[0].is(Kind::Artist, &Order::default()));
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
                ] },
                { "name": "Mine", "kind": "artist", "by_hand": ["Beta", "Alpha"] },
                { "name": "Neither", "kind": "artist" }
            ]
        }"#;
        let mut settings: Settings = serde_json::from_str(text).unwrap();
        assert_eq!(settings.saved_orders.len(), 4, "the odd kind is not read");

        settings.normalize();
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
                hand_order("Mine", Kind::Artist, &["Beta", "Alpha"]),
            ]
        );

        let written = serde_json::to_value(&settings).unwrap();
        assert_eq!(
            written["saved_orders"][2],
            serde_json::json!({ "name": "Mine", "kind": "artist", "by_hand": ["Beta", "Alpha"] }),
            "an order by hand is written with its names and no sorts"
        );
        assert!(written["saved_orders"][1].get("by_hand").is_none());

        let read: Settings = serde_json::from_value(written).unwrap();
        assert_eq!(read.saved_orders, settings.saved_orders);

        let none = serde_json::to_value(Settings::default()).unwrap();
        assert!(
            none.get("saved_orders").is_none(),
            "no key in a file with none saved"
        );
    }
}
