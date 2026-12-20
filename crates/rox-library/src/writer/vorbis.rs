use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use lofty::file::FileType;
use lofty::flac::FlacFile;
use lofty::ogg::VorbisComments;
use lofty::prelude::*;
use lofty::tag::ItemKey;

use super::layout::leading_id3_len;
use super::numbers::total_row;
use super::opus::{parse_opus, parse_opus_with};
use super::{Change, Field, Touched, apply_named, apply_rating, parse_flac, parse_opts};
use crate::ogg;

pub(super) fn write_vorbis(tag: &mut VorbisComments, changes: &[Change]) {
    apply_raw_vorbis(tag, changes);
    let changes = &set_joined_numbers(tag, changes);

    // lofty's generic tag renames keys and eats ENCODER, so only named fields go through it. A
    // total stays out too: a number edit leaves it alone, and lofty would rename TOTALDISCS.
    let touched = Touched::new(changes);
    let mut named = VorbisComments::default();
    let mut places: Vec<Place> = Vec::new();
    let items: Vec<(String, String)> = tag.take_items().collect();
    for (key, value) in items {
        if touched.owns_named(&key)
            && total_row(lofty::tag::TagType::VorbisComments, &key).is_none()
        {
            if !places
                .iter()
                .any(|place| place.key.eq_ignore_ascii_case(&key))
            {
                let at = tag.items().count();
                places.push(Place {
                    at,
                    key: key.clone(),
                });
            }
            named.push(key, value);
        } else {
            tag.push(key, value);
        }
    }
    split_joined(&mut named, tag, "TRACKNUMBER", ItemKey::TrackTotal);
    split_joined(&mut named, tag, "DISCNUMBER", ItemKey::DiscTotal);

    let (remainder, mut generic) = named.split_tag();
    apply_named(&mut generic, lofty::file::FileType::Flac, changes);

    // Every Vorbis home is a plain comment, the same in FLAC and Opus.
    super::text::apply_generic(&mut generic, lofty::file::FileType::Flac, changes);
    apply_rating(&mut generic, changes);
    let written: Vec<(String, String)> = remainder
        .merge_tag(generic)
        .items()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();

    put_back(tag, &places, written);
}

/// lofty's generic tag hands every edited comment back under an uppercase key, so this puts each
/// one where the file had its first comment of that name, spelled the way the file spelled it.
/// A name the file didn't have goes at the end.
fn put_back(tag: &mut VorbisComments, places: &[Place], written: Vec<(String, String)>) {
    let mut written: Vec<Option<(String, String)>> = written.into_iter().map(Some).collect();
    let items: Vec<(String, String)> = tag.take_items().collect();
    let mut items = items.into_iter();

    let mut kept = 0;
    for place in places {
        for item in items.by_ref().take(place.at - kept) {
            tag.push(item.0, item.1);
        }
        kept = place.at;

        for slot in written.iter_mut() {
            if let Some((_, value)) = slot.take_if(|(key, _)| key.eq_ignore_ascii_case(&place.key))
            {
                tag.push(place.key.clone(), value);
            }
        }
    }

    for item in items {
        tag.push(item.0, item.1);
    }
    for (key, value) in written.into_iter().flatten() {
        tag.push(key, value);
    }
}

/// An edited name's first comment: how many kept comments came before it, and its key as stored.
struct Place {
    at: usize,
    key: String,
}

/// lofty's reader capitalises TRACKNUMBER and DISCNUMBER whatever case the file had. Each one
/// takes back the key the file stored, matched in order against the raw comment packet.
pub(super) fn restore_number_keys(tag: &mut VorbisComments, raw: &[u8]) {
    let Some(comments) = ogg::comments(raw) else {
        return;
    };

    let is_number =
        |k: &[u8]| k.eq_ignore_ascii_case(b"TRACKNUMBER") || k.eq_ignore_ascii_case(b"DISCNUMBER");
    let mut stored = comments
        .items
        .iter()
        .filter_map(|item| ogg::split_comment(item).map(|(key, _)| key))
        .filter(|key| is_number(key))
        .filter_map(|key| std::str::from_utf8(key).ok())
        .peekable();

    let items: Vec<(String, String)> = tag.take_items().collect();
    for (mut key, value) in items {
        // Matched by name too, in case lofty skipped a comment the packet still has.
        if is_number(key.as_bytes())
            && let Some(original) = stored.next_if(|k| k.eq_ignore_ascii_case(&key))
        {
            key = original.to_string();
        }

        tag.push(key, value);
    }
}

/// A number set on a lone joined comment like `03/12` rewrites the number part in place, so the
/// total keeps its text and its place. Returns the changes still left for the generic tag.
fn set_joined_numbers(tag: &mut VorbisComments, changes: &[Change]) -> Vec<Change> {
    let mut rest = Vec::with_capacity(changes.len());
    for change in changes {
        let number = match change.field {
            Field::TrackNo => "TRACKNUMBER",
            Field::DiscNo => "DISCNUMBER",
            _ => {
                rest.push(change.clone());
                continue;
            }
        };

        let Some(new) = change.value.as_deref() else {
            rest.push(change.clone());
            continue;
        };

        let mut items: Vec<(String, String)> = tag.take_items().collect();
        let mut comments = items
            .iter_mut()
            .filter(|(k, _)| k.eq_ignore_ascii_case(number));
        let lone = match (comments.next(), comments.next()) {
            (Some((_, v)), None) => Some(v),
            _ => None,
        };
        let total = lone
            .as_ref()
            .and_then(|v| v.split_once('/'))
            .map(|(_, total)| total.to_string());
        match (lone, total) {
            (Some(v), Some(total)) => *v = format!("{new}/{total}"),
            _ => rest.push(change.clone()),
        }

        for (k, v) in items {
            tag.push(k, v);
        }
    }

    rest
}

/// Parsed unconverted, a `3/12` reaches the generic tag whole and a number edit would drop the 12.
/// The 12 becomes a TRACKTOTAL only when `kept` has no total comment of its own.
fn split_joined(
    named: &mut VorbisComments,
    kept: &VorbisComments,
    number: &str,
    total_key: ItemKey,
) {
    let Some((n, total)) = named
        .get(number)
        .and_then(|v| v.split_once('/'))
        .map(|(n, total)| (n.to_string(), total.to_string()))
    else {
        return;
    };

    named.insert(number.to_string(), n);
    let has_total = kept
        .items()
        .any(|(key, _)| total_row(lofty::tag::TagType::VorbisComments, key) == Some(total_key));
    if !total.is_empty() && !has_total {
        let key = match total_key {
            ItemKey::DiscTotal => "DISCTOTAL",
            _ => "TRACKTOTAL",
        };
        named.push(key.to_string(), total);
    }
}

fn apply_raw_vorbis(tag: &mut VorbisComments, changes: &[Change]) {
    for change in changes {
        match &change.field {
            Field::Unknown(key)
                if total_row(lofty::tag::TagType::VorbisComments, key).is_some() =>
            {
                apply_vorbis_total(tag, key, change.value.as_deref());
            }

            Field::Custom(key) | Field::Unknown(key) => {
                // Not tag.remove: it swaps the matches to the front and reorders every other comment.
                let items: Vec<(String, String)> = tag
                    .take_items()
                    .filter(|(k, _)| !k.eq_ignore_ascii_case(key))
                    .collect();
                for (k, v) in items {
                    tag.push(k, v);
                }
                if let Some(v) = &change.value {
                    tag.push(key.clone(), v.clone());
                }
            }
            _ => {}
        }
    }
}

/// Edits the total where the file keeps it, under the key it used: a TOTALDISCS stays TOTALDISCS
/// and a joined `3/12` stays joined.
fn apply_vorbis_total(tag: &mut VorbisComments, key: &str, value: Option<&str>) {
    let total = total_row(lofty::tag::TagType::VorbisComments, key);
    let number = match total {
        Some(ItemKey::DiscTotal) => "DISCNUMBER",
        _ => "TRACKNUMBER",
    };
    let is_total = |k: &str| ItemKey::from_key(lofty::tag::TagType::VorbisComments, k) == total;

    // Every total comment takes the value in its own key and place, so equal totals read as one.
    let mut items: Vec<(String, String)> = tag.take_items().collect();
    let mut found = items.iter().any(|(k, _)| is_total(k));
    match value {
        Some(new) => items
            .iter_mut()
            .filter(|(k, _)| is_total(k))
            .for_each(|(_, v)| *v = new.to_string()),
        None => items.retain(|(k, _)| !is_total(k)),
    }

    let joined = items
        .iter_mut()
        .find(|(k, v)| k.eq_ignore_ascii_case(number) && v.contains('/'));
    if let Some((_, v)) = joined {
        let n = v.split_once('/').map_or("", |(n, _)| n).to_string();
        *v = match value {
            Some(new) => format!("{n}/{new}"),
            None => n,
        };
        found = true;
    }

    if !found && let Some(new) = value {
        items.push((key.to_string(), new.to_string()));
    }

    for (k, v) in items {
        tag.push(k, v);
    }
}

pub(super) fn is_picture_key(key: &[u8]) -> bool {
    key.eq_ignore_ascii_case(b"METADATA_BLOCK_PICTURE") || key.eq_ignore_ascii_case(b"COVERART")
}

/// `before` and `after` are comment packets in the `OpusTags` shape.
pub(super) fn verify_comments(
    before: &[u8],
    after: &[u8],
    changes: &[Change],
) -> Result<(), String> {
    let (Some(old), Some(new)) = (ogg::comments(before), ogg::comments(after)) else {
        return Err("verify: the rewritten comment header doesn't parse".into());
    };
    if old.vendor != new.vendor {
        return Err("verify: the vendor string changed across the write".into());
    }

    // Pictures are left to verify_pictures: lofty re-encodes every one.
    let touched = Touched::new(changes);
    let kept = |items: &[&[u8]]| -> Vec<Vec<u8>> {
        items
            .iter()
            .filter(|item| {
                let key = ogg::split_comment(item).map_or(&item[..], |(key, _)| key);
                // lofty never writes a comment with an empty value.
                let empty = ogg::split_comment(item).is_some_and(|(_, value)| value.is_empty());
                !empty
                    && !is_picture_key(key)
                    && !std::str::from_utf8(key).is_ok_and(|k| touched.owns(k))
            })
            .map(|item| item.to_vec())
            .collect()
    };
    let (old_kept, new_kept) = (kept(&old.items), kept(&new.items));
    if old_kept != new_kept {
        let at = old_kept
            .iter()
            .zip(&new_kept)
            .take_while(|(a, b)| a == b)
            .count();
        let item = old_kept
            .get(at)
            .or(new_kept.get(at))
            .cloned()
            .unwrap_or_default();
        let key = ogg::split_comment(&item).map_or(&item[..], |(key, _)| key);
        return Err(format!(
            "verify: a comment the commit didn't touch changed across the write: {}",
            String::from_utf8_lossy(key)
        ));
    }
    Ok(())
}

/// The comments as stored: lofty's reader otherwise splits `3/12` and drops number padding.
pub(super) fn vorbis_raw(path: &Path, kind: FileType) -> Result<VorbisComments, String> {
    let opts = parse_opts().implicit_conversions(false);
    Ok(match kind {
        FileType::Opus => parse_opus_with(path, opts)?.vorbis_comments().clone(),
        _ => {
            let mut source = crate::tag_source::open(path).map_err(|e| format!("open: {e}"))?;
            FlacFile::read_from(&mut source, opts)
                .map_err(|e| format!("parse: {e}"))?
                .vorbis_comments()
                .cloned()
                .unwrap_or_default()
        }
    })
}

pub(super) fn vorbis_comments(path: &Path, kind: FileType) -> Result<VorbisComments, String> {
    Ok(match kind {
        FileType::Opus => parse_opus(path)?.vorbis_comments().clone(),
        _ => parse_flac(path)?
            .vorbis_comments()
            .cloned()
            .unwrap_or_default(),
    })
}

/// The ID3 tag some rippers put in front of a FLAC stream, as stored.
pub(super) fn flac_id3_prefix(path: &Path) -> Result<Vec<u8>, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("open: {e}"))?;
    let len = leading_id3_len(&mut file)?;

    let mut out = Vec::new();
    file.seek(SeekFrom::Start(0))
        .and_then(|_| file.take(len).read_to_end(&mut out))
        .map_err(|e| format!("read: {e}"))?;
    Ok(out)
}

/// The VORBIS_COMMENT block's body behind an `OpusTags` magic, so `ogg::comments` reads it too.
pub(super) fn flac_comments(path: &Path) -> Result<Vec<u8>, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("open: {e}"))?;
    let start = leading_id3_len(&mut file)?;
    file.seek(SeekFrom::Start(start))
        .map_err(|e| format!("seek: {e}"))?;

    let mut magic = [0u8; 4];
    file.read_exact(&mut magic)
        .map_err(|e| format!("read: {e}"))?;
    if &magic != b"fLaC" {
        return Err("not a flac stream".into());
    }

    loop {
        let mut header = [0u8; 4];
        file.read_exact(&mut header)
            .map_err(|e| format!("read: {e}"))?;
        let size = u32::from_be_bytes([0, header[1], header[2], header[3]]);
        if header[0] & 0x7f == 4 {
            let mut out = b"OpusTags".to_vec();
            file.take(u64::from(size))
                .read_to_end(&mut out)
                .map_err(|e| format!("read: {e}"))?;
            return Ok(out);
        }
        if header[0] & 0x80 != 0 {
            break;
        }
        file.seek(SeekFrom::Current(i64::from(size)))
            .map_err(|e| format!("seek: {e}"))?;
    }

    // No comment block reads as an empty vendor and no comments.
    Ok([&b"OpusTags"[..], &[0u8; 8]].concat())
}
