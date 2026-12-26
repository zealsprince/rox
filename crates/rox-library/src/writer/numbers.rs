use std::borrow::Cow;
use std::path::Path;

use lofty::file::FileType;
use lofty::id3::v2::{Frame, FrameId, Id3v2Tag};
use lofty::tag::{ItemKey, Tag};

use super::mp4::{mapped_key, split_ilst};
use super::vorbis::vorbis_raw;
use super::{Change, Field, file_type, parse_ape, parse_mp4, parse_mpeg};

/// TRCK and TPOS hold the total beside the number, so a total left alone would write `0/12`,
/// which reads back as track 0.
pub(super) fn drop_cleared_totals(generic: &mut Tag, changes: &[Change]) {
    for change in changes {
        if change.value.is_some() {
            continue;
        }

        match change.field {
            Field::TrackNo => generic.remove_key(ItemKey::TrackTotal),
            Field::DiscNo => generic.remove_key(ItemKey::DiscTotal),
            _ => {}
        }
    }
}

/// lofty writes TRCK and TPOS back from parsed integers, so `03/12` comes out `3/12`. Each part
/// that still holds the same number takes back its text: the typed value where the commit set
/// it, the stored one where it didn't.
pub(super) fn keep_number_text(tag: &mut Id3v2Tag, stored: &Id3v2Tag, changes: &[Change]) {
    let pairs = [
        ("TRCK", Field::TrackNo, ItemKey::TrackTotal),
        ("TPOS", Field::DiscNo, ItemKey::DiscTotal),
    ];
    for (id, number_field, total_key) in pairs {
        let id = FrameId::Valid(Cow::Borrowed(id));
        let Some(Frame::Text(mut frame)) = tag.get(&id).cloned() else {
            continue;
        };

        let typed_number = changes
            .iter()
            .find(|c| c.field == number_field)
            .map(|c| c.value.clone());
        let typed_total = changes
            .iter()
            .find(|c| match &c.field {
                Field::Unknown(key) => {
                    total_row(lofty::tag::TagType::Id3v2, key) == Some(total_key)
                }
                _ => false,
            })
            .map(|c| c.value.clone());

        let old = stored.get_text(&id).unwrap_or_default();
        let (old_number, old_total) = split_pair(old);
        let number = typed_number.unwrap_or(old_number);
        let total = typed_total.unwrap_or(old_total);

        // A part only takes the text back when it reads as the number lofty wrote.
        let (written_number, written_total) = split_pair(&frame.value);
        let part = |text: Option<String>, written: Option<String>| match (text, written) {
            (Some(text), Some(written)) if number_form(text.trim()) == written => Some(text),
            (_, written) => written,
        };
        let value = match (part(number, written_number), part(total, written_total)) {
            (Some(n), Some(t)) => format!("{n}/{t}"),
            (Some(n), None) => n,
            _ => continue,
        };

        if value != frame.value {
            frame.value = Cow::Owned(value);
            tag.insert(Frame::Text(frame));
        }
    }
}

fn split_pair(text: &str) -> (Option<String>, Option<String>) {
    let part = |s: &str| Some(s.to_string()).filter(|s| !s.is_empty());
    match text.split_once('/') {
        Some((n, t)) => (part(n), part(t)),
        None => (part(text), None),
    }
}

/// A total row's key maps to the total, but in ID3 and MP4 it names the frame or atom that also
/// holds the number. These rows edit through the generic tag instead, which keeps the number.
pub(super) fn total_row(tag_type: lofty::tag::TagType, key: &str) -> Option<ItemKey> {
    mapped_key(tag_type, key)
        .filter(|item| matches!(item, ItemKey::TrackTotal | ItemKey::DiscTotal))
}

/// The track and disc numbers and totals as the file stores their text, so `03` and `3` differ.
pub(super) fn numbers(path: &Path) -> Result<Vec<(ItemKey, Option<String>)>, String> {
    let kind = file_type(path)?;
    let pairs: [(Option<String>, Option<String>); 2] = match kind {
        FileType::Mpeg => {
            let tag = parse_mpeg(path)?.id3v2().cloned().unwrap_or_default();
            ["TRCK", "TPOS"].map(|id| {
                tag.get_text(&FrameId::Valid(Cow::Borrowed(id)))
                    .map_or((None, None), split_pair)
            })
        }

        FileType::Flac | FileType::Opus => {
            let tag = vorbis_raw(path, kind)?;
            [
                ("TRACKNUMBER", ItemKey::TrackTotal),
                ("DISCNUMBER", ItemKey::DiscTotal),
            ]
            .map(|(number, total)| {
                let (n, joined) = tag.get(number).map_or((None, None), split_pair);

                // A total comment stands in when the number carries none of its own.
                let comment = tag
                    .items()
                    .find(|(k, _)| total_row(lofty::tag::TagType::VorbisComments, k) == Some(total))
                    .map(|(_, v)| v.to_string());
                (n, joined.or(comment))
            })
        }

        FileType::Mp4 => {
            let generic = split_ilst(parse_mp4(path)?.ilst().cloned().unwrap_or_default()).1;
            let text = |key| generic.get_string(key).map(str::to_string);
            [
                (text(ItemKey::TrackNumber), text(ItemKey::TrackTotal)),
                (text(ItemKey::DiscNumber), text(ItemKey::DiscTotal)),
            ]
        }

        FileType::WavPack | FileType::Ape | FileType::Mpc => {
            let tag = parse_ape(path, kind)?;
            ["Track", "Disc"].map(|key| {
                let text = tag.get(key).and_then(|item| item.value().text());
                text.map_or((None, None), split_pair)
            })
        }

        _ => unreachable!("file_type only passes writable formats"),
    };

    let [(track, tracks), (disc, discs)] = pairs;
    Ok(vec![
        (ItemKey::TrackNumber, track),
        (ItemKey::TrackTotal, tracks),
        (ItemKey::DiscNumber, disc),
        (ItemKey::DiscTotal, discs),
    ])
}

/// A number or total the commit didn't set must read back as the same text. A total row shares
/// its frame or atom with the number, so this is what catches an edit that drops one or
/// rewrites the other's digits.
pub(super) fn verify_numbers(
    before: &[(ItemKey, Option<String>)],
    tmp: &Path,
    changes: &[Change],
) -> Result<(), String> {
    let kind = file_type(tmp)?;
    let tag_type = match kind {
        FileType::Mpeg => lofty::tag::TagType::Id3v2,
        FileType::Mp4 => lofty::tag::TagType::Mp4Ilst,
        FileType::WavPack | FileType::Ape | FileType::Mpc => lofty::tag::TagType::Ape,
        _ => lofty::tag::TagType::VorbisComments,
    };

    // Clearing a number takes the total in the same frame or atom with it.
    let set = |key: &ItemKey| {
        changes.iter().any(|c| match (&c.field, key) {
            (Field::TrackNo, ItemKey::TrackNumber) | (Field::DiscNo, ItemKey::DiscNumber) => true,
            (Field::TrackNo, ItemKey::TrackTotal) | (Field::DiscNo, ItemKey::DiscTotal) => {
                c.value.is_none()
            }
            (Field::Unknown(row), total) => total_row(tag_type, row).as_ref() == Some(total),
            _ => false,
        })
    };

    let after = numbers(tmp)?;
    for ((key, old), (_, new)) in before.iter().zip(&after) {
        if old != new && !set(key) {
            return Err(format!(
                "verify: {key:?} changed across the write: {old:?} to {new:?}"
            ));
        }
    }

    Ok(())
}

pub(super) fn number_form(value: &str) -> String {
    value
        .parse::<u32>()
        .map_or_else(|_| value.to_string(), |n| n.to_string())
}
