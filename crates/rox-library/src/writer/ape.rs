//! Writes for the APE tag of a WavPack, a Monkey's Audio or a Musepack file. Items are edited where they stand,
//! so every item a commit doesn't own keeps its bytes and its place.

use std::fs;
use std::io::{Read, Seek};
use std::path::Path;

use lofty::ape::ApeTag;
use lofty::file::FileType;
use lofty::tag::{ItemKey, TagType};

use super::numbers::total_row;
use super::text::{self, Home};
use super::{Change, Field, PicChange, Touched, item_key, list_values, parse_opts};
use crate::ape::{Item, Tail, cover_type, key_for, mapped, valid_key};
use crate::{genre, rating};

/// The tag as lofty reads it, which is what checks this module's own writes.
pub(super) fn parse_ape(path: &Path, kind: FileType) -> Result<ApeTag, String> {
    let mut source = crate::tag_source::open(path).map_err(|e| format!("open: {e}"))?;
    crate::ape::read_file(&mut source, kind, parse_opts())
        .map(|(_, tag)| tag.unwrap_or_default())
        .map_err(|e| format!("parse: {e}"))
}

/// What an edit starts from. An APE tag hides the other kinds, so a file's first one takes over
/// what they say.
pub(super) fn stored(path: &Path, kind: FileType) -> Result<Tail, String> {
    let mut tail = Tail::read(path)?;
    if !tail.found {
        tail.items = (&parse_ape(path, kind)?)
            .into_iter()
            .map(Item::of)
            .collect();
    }
    Ok(tail)
}

pub(super) fn write_ape(
    tmp: &Path,
    kind: FileType,
    file: &mut fs::File,
    changes: &[Change],
    pictures: &[PicChange],
) -> Result<(), String> {
    let mut tail = stored(tmp, kind)?;
    for change in changes {
        apply(&mut tail.items, change)?;
    }
    for change in pictures {
        apply_cover(&mut tail.items, change);
    }
    // An empty tag still hides the others.
    let mut front = [0; 3];
    file.rewind()
        .and_then(|()| file.read_exact(&mut front))
        .map_err(|e| format!("read: {e}"))?;
    tail.found = !tail.items.is_empty() || !tail.id3v1.is_empty() || &front == b"ID3";
    tail.write(file)
}

fn apply(items: &mut Vec<Item>, change: &Change) -> Result<(), String> {
    let value = change.value.as_deref();
    match &change.field {
        Field::Unknown(key) if total_row(TagType::Ape, key).is_some() => {
            set_total(items, key, value);
        }

        Field::Custom(key) | Field::Unknown(key) => {
            if value.is_some() && !valid_key(key) {
                return Err(format!("an APE tag can't hold a key like {key:?}"));
            }
            put(
                items,
                |item| item.key.eq_ignore_ascii_case(key),
                value.map(|value| Item::text(key, value)),
            );
        }

        field => {
            let touched = Touched::new(std::slice::from_ref(change));
            let owned = |item: &Item| owns(&touched, &item.key);

            // The file's own spelling of the key stays.
            let key = items.iter().find(|item| owned(item));
            let key = key.map(|item| item.key.clone());
            let Some(key) = key.or_else(|| home(field).map(str::to_string)) else {
                return Ok(());
            };
            let value = value
                .map(|value| text_for(field, value, text_of(items, &key).as_deref()))
                .filter(|value| !value.is_empty());
            put(items, owned, value.map(|value| Item::text(&key, &value)));
        }
    }
    Ok(())
}

fn home(field: &Field) -> Option<&'static str> {
    match field {
        Field::Rating => key_for(ItemKey::Popularimeter),
        Field::Lyrics => key_for(ItemKey::Lyrics),
        // Either type, since both keep the same tag.
        Field::Text(tag) => match text::home(*tag, FileType::WavPack)? {
            Home::Item(item) => key_for(item),
            _ => None,
        },
        field => key_for(item_key(field)?),
    }
}

/// The text readers show: of the items with one key, the last that isn't empty.
fn text_of(items: &[Item], key: &str) -> Option<String> {
    let named = |item: &&Item| item.key.eq_ignore_ascii_case(key) && !item.value.is_empty();
    items.iter().rfind(named).and_then(Item::as_text)
}

/// How a field's value is stored. Several values share one item, split on NUL.
fn text_for(field: &Field, value: &str, stored: Option<&str>) -> String {
    match field {
        Field::Genre => genre::split(value).collect::<Vec<_>>().join("\0"),

        // Players that write this key count stars.
        Field::Rating => rating::parse_display(value)
            .map(rating::stars)
            .filter(|stars| *stars > 0)
            .map(|stars| stars.to_string())
            .unwrap_or_default(),

        Field::TrackNo | Field::DiscNo => match stored.and_then(|text| text.split_once('/')) {
            Some((_, total)) => format!("{value}/{total}"),
            None => value.to_string(),
        },

        field => match list_values(field, value) {
            Some(names) => names.join("\0"),
            None => value.to_string(),
        },
    }
}

/// `Track` and `Disc` hold `3/12`, so a total goes beside the number that's there.
fn set_total(items: &mut Vec<Item>, key: &str, total: Option<&str>) {
    let same = |item: &Item| item.key.eq_ignore_ascii_case(key);
    let text = text_of(items, key).unwrap_or_default();
    let number = text.split('/').next().unwrap_or_default();
    let value = match total {
        Some(total) => format!("{number}/{total}"),
        None => number.to_string(),
    };
    let item = (!value.is_empty()).then(|| Item::text(key, &value));
    put(items, same, item);
}

fn apply_cover(items: &mut Vec<Item>, change: &PicChange) {
    let types = change.kind.owned_types();
    let owned = |item: &Item| cover_type(&item.key).is_some_and(|kind| types.contains(&kind));
    let kind = change.kind.primary_type();
    let key = kind.as_ape_key().unwrap_or_default();
    let cover = change.data.as_ref();
    put(
        items,
        owned,
        cover.map(|(image, _)| Item::cover(key, image)),
    );
}

/// Puts `new` where the first owned item stands, or at the end, and drops the other owned ones.
fn put(items: &mut Vec<Item>, owned: impl Fn(&Item) -> bool, new: Option<Item>) {
    let at = items.iter().position(&owned).unwrap_or(items.len());
    items.retain(|item| !owned(item));
    if let Some(new) = new {
        items.insert(at, new);
    }
}

fn owns(touched: &Touched, key: &str) -> bool {
    touched.keys.iter().any(|k| k.eq_ignore_ascii_case(key))
        || mapped(key).is_some_and(|item| touched.items.contains(&item))
}

/// Every item the commit didn't own must come out as it went in, in the same order.
pub(super) fn verify_ape(
    before: &Tail,
    tmp: &Path,
    changes: &[Change],
    pictures: &[PicChange],
) -> Result<(), String> {
    let after = Tail::read(tmp)?;
    if before.id3v1 != after.id3v1 {
        return Err("verify: the ID3v1 tag changed across the write".into());
    }

    let touched = Touched::new(changes);
    let covers = |key: &str| {
        cover_type(key).is_some_and(|kind| {
            (pictures.iter()).any(|change| change.kind.owned_types().contains(&kind))
        })
    };
    let kept = |tail: &Tail| -> Vec<Item> {
        let kept = |item: &&Item| !owns(&touched, &item.key) && !covers(&item.key);
        tail.items.iter().filter(kept).cloned().collect()
    };
    let (old, new) = (kept(before), kept(&after));
    if old != new {
        let pairs = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let key = old.get(pairs).or(new.get(pairs)).map(|item| &item.key);
        return Err(format!(
            "verify: an item the commit didn't touch changed across the write: {key:?}"
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "ape_tests.rs"]
mod tests;
