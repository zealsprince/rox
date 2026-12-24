//! Writes for the shown text tags. A write replaces every key the scanner reads the tag from,
//! so the value a reader finds afterwards is the one written.

use lofty::ape::ApeTag;
use lofty::file::FileType;
use lofty::id3::v2::Id3v2Tag;
use lofty::mp4::{Atom, AtomData, Ilst};
use lofty::tag::{ItemKey, ItemValue, Tag, TagItem};

use super::mp4::ilst_ident;
use super::{Change, Field, Refusal, WriteError, list_values, put_text};
use crate::text_tags::{self, TextTag, TextTags};

/// Where a format keeps a shown text tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Home {
    /// Under this key of lofty's generic tag.
    Item(ItemKey),
    /// A role in ID3's `TIPL` list. lofty's generic tag carries the roles it maps, but its
    /// `insert_text` refuses them.
    Role(ItemKey),
    /// An ID3 `TXXX` frame. lofty reads one into the generic tag but writes the key back as a
    /// frame ID it can't save.
    UserText(&'static str),
    /// An MP4 freeform atom under the iTunes mean, which lofty maps to no key.
    Freeform(&'static str),
}

/// `None` for a tag the library doesn't show: those are read, never edited.
pub(super) fn home(tag: TextTag, kind: FileType) -> Option<Home> {
    tag.slot()?;

    Some(match (tag, kind) {
        (TextTag::Arranger, FileType::Mpeg) => Home::Role(ItemKey::Arranger),

        (TextTag::Work, FileType::Mpeg) => Home::UserText("WORK"),

        (TextTag::Arranger, FileType::Mp4) => Home::Freeform("Arranger"),

        // TIT1 on ID3: Picard's default, and the frame every tagger reads as grouping. The
        // first key read is GRP1, which only ID3 has.
        (TextTag::Grouping, _) => Home::Item(ItemKey::ContentGroup),

        (tag, _) => Home::Item(*tag.keys().first()?),
    })
}

/// A shown text tag the format has no home for can't be written so a reader finds it.
pub(super) fn refuse_homeless(kind: FileType, changes: &[Change]) -> Result<(), WriteError> {
    match texts(changes).find(|&(tag, _)| home(tag, kind).is_none()) {
        Some((tag, _)) => Err(WriteError::refused(
            Refusal::TextTag(tag),
            format!("writing {} into {kind:?} is not supported", tag.column()),
        )),

        None => Ok(()),
    }
}

fn texts(changes: &[Change]) -> impl Iterator<Item = (TextTag, Option<&str>)> {
    changes.iter().filter_map(|change| match change.field {
        Field::Text(tag) => Some((
            tag,
            change.value.as_deref().filter(|v| !v.trim().is_empty()),
        )),
        _ => None,
    })
}

/// The generic tag's share: every key the scanner reads goes, then the value lands at its home.
pub(super) fn apply_generic(generic: &mut Tag, kind: FileType, changes: &[Change]) {
    for (tag, value) in texts(changes) {
        for &key in tag.keys() {
            generic.remove_key(key);
        }

        let Some(value) = value else {
            continue;
        };
        match home(tag, kind) {
            Some(Home::Item(key)) => put_text(generic, kind, key, &Field::Text(tag), value),

            // One role pair per name in `TIPL`, the way the people list holds several.
            Some(Home::Role(key)) => {
                let names = list_values(&Field::Text(tag), value).unwrap_or_else(|| vec![value]);
                for name in names {
                    generic.push_unchecked(TagItem::new(key, ItemValue::Text(name.to_string())));
                }
            }

            Some(Home::UserText(_) | Home::Freeform(_)) | None => {}
        }
    }
}

/// The ID3 frames lofty's generic tag can't write, put straight into the merged tag.
pub(super) fn apply_id3(tag: &mut Id3v2Tag, changes: &[Change]) {
    for (text, value) in texts(changes) {
        let Some(Home::UserText(description)) = home(text, FileType::Mpeg) else {
            continue;
        };

        drop(tag.remove_user_text(description));
        if let Some(value) = value {
            drop(tag.insert_user_text(description.to_string(), value.to_string()));
        }
    }
}

/// The MP4 atoms lofty's generic tag can't reach, written straight into the `ilst`.
pub(super) fn apply_mp4(ilst: &mut Ilst, changes: &[Change]) {
    for (tag, value) in texts(changes) {
        let Some(Home::Freeform(name)) = home(tag, FileType::Mp4) else {
            continue;
        };

        let ident = ilst_ident(ilst, name);
        ilst.remove(&ident).for_each(drop);

        // A second insert under one ident adds a `data` child to the same atom.
        if let Some(value) = value {
            let names = list_values(&Field::Text(tag), value).unwrap_or_else(|| vec![value]);
            for name in names {
                ilst.insert(Atom::new(ident.clone(), AtomData::UTF8(name.to_string())));
            }
        }
    }
}

/// Whether an atom is the freeform home of a shown text tag.
pub(super) fn is_freeform_home(ident: &lofty::mp4::AtomIdent<'_>) -> bool {
    let lofty::mp4::AtomIdent::Freeform { name, .. } = ident else {
        return false;
    };

    TextTag::SHOWN.into_iter().any(|tag| {
        matches!(home(tag, FileType::Mp4), Some(Home::Freeform(home)) if home.eq_ignore_ascii_case(name))
    })
}

/// The freeform atom names a commit of `changes` rewrites, for `Touched`.
pub(super) fn freeform_keys(changes: &[Change]) -> impl Iterator<Item = &'static str> + '_ {
    texts(changes).filter_map(|(tag, _)| match home(tag, FileType::Mp4) {
        Some(Home::Freeform(name)) => Some(name),
        _ => None,
    })
}

/// Whether a commit of `changes` rewrites ID3's `TIPL` list.
pub(super) fn touches_roles(changes: &[Change]) -> bool {
    texts(changes).any(|(tag, _)| matches!(home(tag, FileType::Mpeg), Some(Home::Role(_))))
}

pub(super) fn read_id3(tag: &Id3v2Tag, generic: &Tag) -> TextTags {
    text_tags::read(Some(generic), &text_tags::raw_id3v2(tag))
}

pub(super) fn read_ilst(tag: &Ilst, generic: &Tag) -> TextTags {
    text_tags::read(Some(generic), &text_tags::raw_ilst(tag))
}

pub(super) fn read_vorbis(tag: &lofty::ogg::VorbisComments, generic: &Tag) -> TextTags {
    text_tags::read(Some(generic), &text_tags::raw_vorbis(tag))
}

pub(super) fn read_ape(tag: &ApeTag, generic: &Tag) -> TextTags {
    text_tags::read(Some(generic), &text_tags::raw_ape(tag))
}

/// What a reader finds after writing `value`: the scanner trims it, joins a list's names and
/// reads nothing as empty.
pub(super) fn expected(field: &Field, value: Option<&str>) -> Option<String> {
    let value = match value.and_then(|value| list_values(field, value)) {
        Some(names) => text_tags::join(names.into_iter()),
        None => text_tags::join(value.into_iter()),
    };
    (!value.is_empty()).then_some(value)
}
