use std::cmp::Ordering;

use rox_library::order::Order;
use rox_library::order::Sort;
use rox_library::projection::SortKey;
use rox_panel_api::order::{Offer, OwnField};
use rox_services::catalog::Heard;
use rox_services::plugins::{SortBy, SortLevel, SortName, Sortable};
use serde::{Deserialize, Deserializer, Serialize};

use super::*;

/// How many places a panel remembers an order for. A place sorted after that many others
/// were sorted loses its order.
pub(super) const REMEMBERED_PLACES: usize = 24;

/// One level of a place's order: one the plugin wire spells, or a key rox sorts by and
/// never sends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Level {
    Wire(SortLevel),
    Own(OwnLevel),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OwnLevel {
    own: OwnKey,
    #[serde(default)]
    descending: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum OwnKey {
    /// Disc, then track.
    TrackNumber,
}

impl Level {
    pub(super) fn field(id: String, descending: bool) -> Level {
        Level::Wire(SortLevel {
            by: SortBy::Field(id),
            descending,
        })
    }

    fn descending(&self) -> bool {
        match self {
            Level::Wire(level) => level.descending,

            Level::Own(level) => level.descending,
        }
    }

    /// The key this level sorts by, if it sorts by a key.
    fn key(&self) -> Option<SortKey> {
        match self {
            Level::Wire(SortLevel {
                by: SortBy::Key(name),
                ..
            }) => Some(key_of(*name)),

            Level::Wire(_) => None,

            Level::Own(OwnLevel {
                own: OwnKey::TrackNumber,
                ..
            }) => Some(SortKey::TrackNo),
        }
    }

    /// The field this level sorts by, if it sorts by one.
    pub(super) fn field_id(&self) -> Option<&str> {
        match self {
            Level::Wire(SortLevel {
                by: SortBy::Field(id),
                ..
            }) => Some(id),

            _ => None,
        }
    }
}

/// The levels of `order` a service could be asked for: the run from its start the wire
/// spells. The rest is rox's to sort.
pub(super) fn wire(order: &[Level]) -> Vec<SortLevel> {
    order
        .iter()
        .map_while(|level| match level {
            Level::Wire(level) => Some(level.clone()),

            Level::Own(_) => None,
        })
        .collect()
}

/// The levels a service applied, as levels of an order.
pub(super) fn levels(applied: &[SortLevel]) -> Vec<Level> {
    applied.iter().cloned().map(Level::Wire).collect()
}

/// The order a place was last sorted by in one panel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceOrder {
    source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    node: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    search: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    view: Option<String>,
    order: Vec<Level>,
}

impl PlaceOrder {
    fn is(&self, source: &str, place: &Place) -> bool {
        self.source == source
            && self.node.as_deref() == place.node().map(|node| node.id.as_str())
            && self.search == place.query
            && self.view == place.view
    }
}

/// Reads the remembered orders one at a time, so one this build can't read doesn't cost
/// the panel the rest of its config.
pub(super) fn lenient<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<PlaceOrder>, D::Error> {
    let orders = Vec::<serde_json::Value>::deserialize(deserializer)?;

    Ok(orders
        .into_iter()
        .filter_map(|order| serde_json::from_value(order).ok())
        .collect())
}

/// The order `place` of `source` was last sorted by, empty for one never sorted.
pub(super) fn recall(orders: &[PlaceOrder], source: &str, place: &Place) -> Vec<Level> {
    orders
        .iter()
        .find(|kept| kept.is(source, place))
        .map(|kept| kept.order.clone())
        .unwrap_or_default()
}

/// Keeps `order` for `place`, the newest last. As listed forgets the place.
pub(super) fn remember(
    orders: &mut Vec<PlaceOrder>,
    source: &str,
    place: &Place,
    order: Vec<Level>,
) {
    orders.retain(|kept| !kept.is(source, place));
    if order.is_empty() {
        return;
    }

    orders.push(PlaceOrder {
        source: source.to_string(),
        node: place.node().map(|node| node.id.clone()),
        search: place.query.clone(),
        view: place.view.clone(),
        order,
    });

    let over = orders.len().saturating_sub(REMEMBERED_PLACES);
    orders.drain(..over);
}

fn key_of(name: SortName) -> SortKey {
    match name {
        SortName::AlbumArtist => SortKey::AlbumArtist,
        SortName::Artist => SortKey::Artist,
        SortName::Title => SortKey::Title,
        SortName::Album => SortKey::Album,
        SortName::Year => SortKey::Year,
        SortName::Added => SortKey::Added,
        SortName::LastPlayed => SortKey::LastPlayed,
        SortName::Plays => SortKey::Plays,
        SortName::Rating => SortKey::Rating,
        SortName::Duration => SortKey::Duration,
    }
}

fn name_of(key: SortKey) -> Option<SortName> {
    SortName::ALL
        .iter()
        .copied()
        .find(|name| key_of(*name) == key)
}

/// The levels the order control's pick stands for. A key no place can be sorted by drops
/// out.
pub(super) fn levels_of(order: &Order) -> Vec<Level> {
    order
        .sorts()
        .iter()
        .filter_map(|sort| match sort.key {
            SortKey::TrackNo => Some(Level::Own(OwnLevel {
                own: OwnKey::TrackNumber,
                descending: sort.descending,
            })),

            key => Some(Level::Wire(SortLevel {
                by: SortBy::Key(name_of(key)?),
                descending: sort.descending,
            })),
        })
        .collect()
}

/// What the order control shows for `levels`: the keys as an order, or the field it's on.
pub(super) fn shown(levels: &[Level]) -> (Order, Option<(String, bool)>) {
    if let Some(level) = levels.first()
        && let Some(id) = level.field_id()
    {
        return (Order::default(), Some((id.to_string(), level.descending())));
    }

    let sorts = levels.iter().map_while(|level| {
        Some(Sort {
            key: level.key()?,
            descending: level.descending(),
        })
    });

    (sorts.collect(), None)
}

/// Whether a field reads best with its largest value first.
pub(super) fn descends(kind: FieldKind) -> bool {
    matches!(
        kind,
        FieldKind::Count | FieldKind::Percent | FieldKind::Date
    )
}

/// What a row holds under one level.
#[derive(Clone, Debug, PartialEq)]
enum Cell {
    Number(f64),
    Text(String),
}

impl Cell {
    fn text(text: &str) -> Option<Cell> {
        (!text.is_empty()).then(|| Cell::Text(text.to_lowercase()))
    }

    fn number(n: impl Into<f64>) -> Option<Cell> {
        let n = n.into();

        (n > 0.).then_some(Cell::Number(n))
    }

    fn cmp(&self, other: &Cell) -> Ordering {
        match (self, other) {
            (Cell::Number(a), Cell::Number(b)) => a.total_cmp(b),

            (Cell::Text(a), Cell::Text(b)) => a.cmp(b),

            (Cell::Number(_), Cell::Text(_)) => Ordering::Less,

            (Cell::Text(_), Cell::Number(_)) => Ordering::Greater,
        }
    }
}

/// What rox holds for a row under a key. A track rox has no row for has its tags and the
/// rating its source gave, and no listens.
fn key_cell(name: SortName, entry: &Entry, heard: Option<&Heard>) -> Option<Cell> {
    let track = match entry {
        Entry::Track(track) => track,

        Entry::Node { title, .. } if name == SortName::Title => return Cell::text(title),

        Entry::Node { .. } | Entry::Section { .. } => return None,
    };

    match name {
        SortName::AlbumArtist if track.album_artist.is_empty() => Cell::text(&track.artist),

        SortName::AlbumArtist => Cell::text(&track.album_artist),

        SortName::Artist => Cell::text(&track.artist),

        SortName::Title => Cell::text(&track.title),

        SortName::Album => Cell::text(&track.album),

        SortName::Year => Cell::number(track.year),

        SortName::Duration => Cell::number(track.duration_ms),

        SortName::Rating => match heard {
            Some(heard) if heard.rating > 0 => Cell::number(heard.rating),

            _ => Cell::number(track.rating.unwrap_or(0)),
        },

        SortName::Plays => Cell::number(heard?.plays),

        SortName::LastPlayed => Cell::number(heard?.last_played),

        SortName::Added => Cell::number(heard?.added as f64),
    }
}

fn field_cell(value: Option<&FieldValue>) -> Option<Cell> {
    match value? {
        FieldValue::Number(n) => Some(Cell::Number(*n)),

        FieldValue::Text(text) => Cell::text(text),
    }
}

/// A row as the local sort reads it.
pub(super) struct Row<'a> {
    pub(super) entry: &'a Entry,
    pub(super) values: &'a Values,
    pub(super) heard: Option<&'a Heard>,
}

impl Row<'_> {
    fn cell(&self, level: &Level) -> Option<Cell> {
        match level {
            Level::Wire(SortLevel {
                by: SortBy::Key(name),
                ..
            }) => key_cell(*name, self.entry, self.heard),

            Level::Wire(SortLevel {
                by: SortBy::Field(id),
                ..
            }) => field_cell(value_of(self.values, id)),

            Level::Own(OwnLevel {
                own: OwnKey::TrackNumber,
                ..
            }) => track_number_cell(self.entry),
        }
    }
}

fn track_number_cell(entry: &Entry) -> Option<Cell> {
    match entry {
        Entry::Track(track) if track.track_no > 0 => {
            Cell::number(f64::from(track.disc_no) * 65536. + f64::from(track.track_no))
        }

        _ => None,
    }
}

/// How two rows compare under `levels`. A row with nothing under a level goes after one
/// with something, whichever way the level runs.
fn compare(levels: &[Level], a: &Row, b: &Row) -> Ordering {
    for level in levels {
        let by = match (a.cell(level), b.cell(level)) {
            (None, None) => Ordering::Equal,

            (None, Some(_)) => Ordering::Greater,

            (Some(_), None) => Ordering::Less,

            (Some(a), Some(b)) if level.descending() => b.cmp(&a),

            (Some(a), Some(b)) => a.cmp(&b),
        };

        if by != Ordering::Equal {
            return by;
        }
    }

    Ordering::Equal
}

/// The order `rows` take under `rest` when only runs that tie under `applied` may move:
/// each section's rows, split where a row differs from the one before it under `applied`,
/// each run sorted on its own. With nothing applied a run is the whole section.
///
/// A run cut off by the end of what's loaded is sorted again as more of it lands, and
/// rows the service put apart are never brought together.
pub(super) fn finished(rows: &[Row], applied: &[SortLevel], rest: &[Level]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..rows.len()).collect();
    if rest.is_empty() {
        return order;
    }
    let applied = levels(applied);

    let mut start = 0;
    while start < rows.len() {
        if matches!(rows[start].entry, Entry::Section { .. }) {
            start += 1;
            continue;
        }

        let mut end = start + 1;
        while end < rows.len()
            && !matches!(rows[end].entry, Entry::Section { .. })
            && compare(&applied, &rows[end - 1], &rows[end]) == Ordering::Equal
        {
            end += 1;
        }

        order[start..end].sort_by(|a, b| compare(rest, &rows[*a], &rows[*b]));
        start = end;
    }

    order
}

/// The keys rox can sort `rows` by itself: those it holds a value for on at least one.
pub(super) fn answerable(rows: &[Row]) -> Vec<SortKey> {
    let named = SortName::ALL.iter().map(|name| {
        Level::Wire(SortLevel {
            by: SortBy::Key(*name),
            descending: false,
        })
    });
    let own = Level::Own(OwnLevel {
        own: OwnKey::TrackNumber,
        descending: false,
    });

    named
        .chain([own])
        .filter(|level| rows.iter().any(|row| row.cell(level).is_some()))
        .filter_map(|level| level.key())
        .collect()
}

/// What the order control offers on a place: as listed first, the keys the place takes
/// and the ones rox can answer, and every field the place shows.
pub(super) fn offer(sortable: &Sortable, local: &[SortKey], fields: &[Field]) -> Offer {
    let mut runs: Vec<SortKey> = sortable.keys.iter().copied().map(key_of).collect();
    for &key in local {
        if !runs.contains(&key) {
            runs.push(key);
        }
    }

    Offer {
        listed: true,
        runs: Some(runs),
        fields: fields
            .iter()
            .map(|field| OwnField {
                id: field.id.clone(),
                label: field.label.clone().into(),
                descends: descends(field.kind),
            })
            .collect(),
    }
}
