use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use lofty::file::FileType;
use lofty::id3::v2::Frame;
use lofty::ogg::OggPictureStorage;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::*;
use lofty::tag::{ItemKey, ItemValue, Tag};

use super::mp4::{atom_text, atom_unknown, ilst_key, ilst_label, is_fmps_atom, split_ilst};
use super::opus::parse_opus;
use super::vorbis::vorbis_comments;
use super::{Field, PicKind, field_of, file_type, parse_ape, parse_flac, parse_mp4, parse_mpeg};
use crate::{art, embed_tag, genre, rating};

pub fn read(path: &Path) -> Result<Vec<(Field, String)>, String> {
    catch_unwind(AssertUnwindSafe(|| read_inner(path)))
        .unwrap_or_else(|_| Err(format!("tag parser panicked on {}", path.display())))
}

/// A track's fields as the library shows them. For a cue track that's its sheet's lines where
/// the sheet has a value and the image's own tags for the rest, the baseline `commit_key` takes.
pub fn read_key(path: &Path, sub: u16) -> Result<Vec<(Field, String)>, String> {
    if super::writes_to_file(sub) {
        return read(path);
    }

    let mut fields = match supported(path) {
        true => read(path).unwrap_or_default(),
        false => Vec::new(),
    };
    let composed = fields
        .iter()
        .any(|(field, value)| *field == Field::Composer && !value.is_empty());
    let mut put = |field: Field, value: String| {
        fields.retain(|(f, _)| *f != field);
        fields.push((field, value));
    };
    put(Field::TrackNo, sub.to_string());

    let Some(cue) = super::cue_fields(path, sub) else {
        return Ok(fields);
    };

    // A one-track sheet shows the image's own tags. The scanner still takes the sheet's
    // SONGWRITER for an image with no composer, and this row shows what the library shows.
    if cue.single {
        if !composed && !cue.composer.is_empty() {
            put(Field::Composer, cue.composer);
        }
        return Ok(fields);
    }

    let year = match cue.year {
        0 => String::new(),
        year => year.to_string(),
    };
    let sheet = [
        (Field::Title, cue.title),
        (Field::Artist, cue.artist),
        (Field::Album, cue.album),
        (Field::AlbumArtist, cue.album_artist),
        (Field::Genre, cue.genre),
        (Field::Year, year),
        (Field::Composer, cue.composer),
    ];
    for (field, value) in sheet.into_iter().filter(|(_, value)| !value.is_empty()) {
        put(field, value);
    }

    Ok(fields)
}

fn read_inner(path: &Path) -> Result<Vec<(Field, String)>, String> {
    let kind = file_type(path)?;
    let mut out = Vec::new();
    match kind {
        FileType::Mpeg => {
            let tag = parse_mpeg(path)?.id3v2().cloned().unwrap_or_default();
            let generic = tag.clone().split_tag().1;
            text_fields(super::text::read_id3(&tag, &generic), &mut out);
            named_fields(generic, &mut out);
            for frame in &tag {
                if let Frame::UserText(f) = frame {
                    if f.description.eq_ignore_ascii_case(rating::FMPS_KEY) {
                        continue;
                    }

                    // A text tag's TXXX is on its own row already.
                    let mapped = ItemKey::from_key(lofty::tag::TagType::Id3v2, &f.description);
                    if matches!(mapped.and_then(field_of), Some(Field::Text(_))) {
                        continue;
                    }

                    if embed_tag::is_key(&f.description) {
                        continue;
                    }
                    out.push((
                        Field::Custom(f.description.to_string()),
                        f.content.to_string(),
                    ));
                }
            }
        }
        FileType::Flac | FileType::Opus => {
            let tag = vorbis_comments(path, kind)?;
            let generic = tag.clone().split_tag().1;
            text_fields(super::text::read_vorbis(&tag, &generic), &mut out);
            named_fields(generic, &mut out);
            for (key, value) in tag.items() {
                if key.eq_ignore_ascii_case(rating::FMPS_KEY)
                    || key
                        .get(..7)
                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("RATING:"))
                {
                    continue;
                }
                if embed_tag::is_key(key) {
                    continue;
                }
                if ItemKey::from_key(lofty::tag::TagType::VorbisComments, key).is_none() {
                    out.push((Field::Custom(key.to_string()), value.to_string()));
                }
            }
        }
        FileType::Mp4 => {
            let ilst = parse_mp4(path)?.ilst().cloned().unwrap_or_default();
            let raw_texts = crate::text_tags::raw_ilst(&ilst);
            let (remainder, generic) = split_ilst(ilst);
            text_fields(crate::text_tags::read(Some(&generic), &raw_texts), &mut out);
            named_fields(generic, &mut out);
            for atom in &*remainder {
                let key = ilst_key(atom.ident());

                if is_fmps_atom(atom.ident()) || embed_tag::is_key(&key) {
                    continue;
                }

                // A text tag's freeform atom is on its own row already.
                if super::text::is_freeform_home(atom.ident()) {
                    continue;
                }
                for text in atom.data().filter_map(atom_text) {
                    out.push((Field::Custom(key.clone()), text));
                }
            }
        }
        FileType::WavPack | FileType::Ape | FileType::Mpc => {
            let tag = parse_ape(path, kind)?;
            let generic = crate::ape::generic(tag.clone());
            text_fields(super::text::read_ape(&tag, &generic), &mut out);
            named_fields(generic, &mut out);
            for item in &tag {
                let key = item.key();
                if crate::ape::mapped(key).is_some()
                    || key.eq_ignore_ascii_case(rating::FMPS_KEY)
                    || embed_tag::is_key(key)
                {
                    continue;
                }
                if let Some(text) = item.value().text() {
                    for value in text.split('\0') {
                        out.push((Field::Custom(key.to_string()), value.to_string()));
                    }
                }
            }
        }
        _ => unreachable!("file_type only passes writable formats"),
    }
    if let Some(value) = rating::read(path, kind).filter(|v| *v > 0) {
        out.push((Field::Rating, rating::display(value)));
    }
    Ok(out)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnknownValue {
    Text(String),
    Binary(usize),
}

impl UnknownValue {
    pub fn display(&self) -> String {
        match self {
            UnknownValue::Text(text) => text.clone(),
            UnknownValue::Binary(bytes) => format!("{} binary", human_bytes(*bytes)),
        }
    }
}

fn human_bytes(bytes: usize) -> String {
    let mut value = bytes as f64;
    let mut unit = "B";
    for next in ["KB", "MB", "GB"] {
        if value < 1000. {
            break;
        }
        value /= 1000.;
        unit = next;
    }
    match unit {
        "B" => format!("{bytes} B"),
        _ => format!("{value:.1} {unit}"),
    }
}

pub(super) fn unknown_excluded(key: &str) -> bool {
    let name = key.rsplit(':').next().unwrap_or(key);
    if name.eq_ignore_ascii_case(rating::FMPS_KEY) || embed_tag::is_key(key) {
        return true;
    }
    ["RATING:", "REPLAYGAIN_"].iter().any(|prefix| {
        key.get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
    })
}

pub(super) fn unknown_item_excluded(key: ItemKey) -> bool {
    matches!(
        key,
        ItemKey::Popularimeter
            | ItemKey::ReplayGainTrackGain
            | ItemKey::ReplayGainTrackPeak
            | ItemKey::ReplayGainAlbumGain
            | ItemKey::ReplayGainAlbumPeak
    )
}

pub fn read_unknown(path: &Path) -> Result<Vec<(String, UnknownValue)>, String> {
    catch_unwind(AssertUnwindSafe(|| read_unknown_inner(path)))
        .unwrap_or_else(|_| Err(format!("tag parser panicked on {}", path.display())))
}

pub(super) fn read_unknown_inner(path: &Path) -> Result<Vec<(String, UnknownValue)>, String> {
    let kind = file_type(path)?;
    let mut out = Vec::new();
    match kind {
        FileType::Mpeg => {
            let (remainder, generic) = parse_mpeg(path)?
                .id3v2()
                .cloned()
                .unwrap_or_default()
                .split_tag();
            mapped_unknowns(&generic, lofty::tag::TagType::Id3v2, None, &mut out);
            for frame in &*remainder {
                let (key, value) = match frame {
                    Frame::UserText(f) => (
                        f.description.to_string(),
                        UnknownValue::Text(f.content.to_string()),
                    ),
                    Frame::UserUrl(f) => (
                        f.description.to_string(),
                        UnknownValue::Text(f.content.to_string()),
                    ),
                    Frame::Text(f) => (
                        frame.id_str().to_string(),
                        UnknownValue::Text(f.value.to_string()),
                    ),
                    Frame::Url(f) => (
                        frame.id_str().to_string(),
                        UnknownValue::Text(f.url().to_string()),
                    ),
                    Frame::Timestamp(f) => (
                        frame.id_str().to_string(),
                        UnknownValue::Text(f.timestamp.to_string()),
                    ),
                    Frame::Private(f) => (
                        format!("PRIV:{}", f.owner),
                        UnknownValue::Binary(f.private_data.len()),
                    ),
                    Frame::UniqueFileIdentifier(f) => (
                        format!("UFID:{}", f.owner),
                        UnknownValue::Binary(f.identifier.len()),
                    ),
                    Frame::Binary(f) => (
                        frame.id_str().to_string(),
                        UnknownValue::Binary(f.data.len()),
                    ),
                    _ => continue,
                };
                push_unknown(&mut out, key, value);
            }
        }
        FileType::Flac | FileType::Opus => {
            let tag = vorbis_comments(path, kind)?;
            let vendor = tag.vendor().to_string();
            let (remainder, generic) = tag.split_tag();
            mapped_unknowns(
                &generic,
                lofty::tag::TagType::VorbisComments,
                Some(&vendor),
                &mut out,
            );
            for (key, value) in remainder.items() {
                push_unknown(
                    &mut out,
                    key.to_string(),
                    UnknownValue::Text(value.to_string()),
                );
            }
        }
        FileType::Mp4 => {
            let (remainder, generic) =
                split_ilst(parse_mp4(path)?.ilst().cloned().unwrap_or_default());
            mapped_unknowns(&generic, lofty::tag::TagType::Mp4Ilst, None, &mut out);
            for atom in &*remainder {
                let key = ilst_key(atom.ident());
                for value in atom.data().filter_map(atom_unknown) {
                    push_unknown(&mut out, key.clone(), value);
                }
            }
        }
        FileType::WavPack | FileType::Ape | FileType::Mpc => {
            for item in &parse_ape(path, kind)? {
                let key = item.key();
                let mapped = crate::ape::mapped(key);
                let named = mapped
                    .is_some_and(|item| field_of(item).is_some() || unknown_item_excluded(item));
                if named || crate::ape::cover_type(key).is_some() {
                    continue;
                }

                match item.value() {
                    ItemValue::Binary(bytes) => {
                        let value = UnknownValue::Binary(bytes.len());
                        push_unknown(&mut out, key.to_string(), value);
                    }

                    // The number is a named field, so only the total is left for this row.
                    ItemValue::Text(text)
                        if matches!(mapped, Some(ItemKey::TrackTotal | ItemKey::DiscTotal)) =>
                    {
                        if let Some((_, total)) = text.split_once('/').filter(|t| !t.1.is_empty()) {
                            let value = UnknownValue::Text(total.to_string());
                            push_unknown(&mut out, key.to_string(), value);
                        }
                    }

                    ItemValue::Text(text) | ItemValue::Locator(text) => {
                        for value in text.split('\0') {
                            let value = UnknownValue::Text(value.to_string());
                            push_unknown(&mut out, key.to_string(), value);
                        }
                    }
                }
            }
        }
        _ => unreachable!("file_type only passes writable formats"),
    }
    out.retain(|(key, _)| !unknown_excluded(key));
    Ok(out)
}

/// The row a key the format maps is listed under: the format's own spelling of it.
pub(super) fn mapped_label(key: ItemKey, tag_type: lofty::tag::TagType) -> Option<String> {
    let mapped = key.map_key(tag_type)?;

    Some(match tag_type {
        lofty::tag::TagType::Mp4Ilst => ilst_label(mapped),
        _ => mapped.to_string(),
    })
}

fn mapped_unknowns(
    generic: &Tag,
    tag_type: lofty::tag::TagType,
    vendor: Option<&str>,
    out: &mut Vec<(String, UnknownValue)>,
) {
    for item in generic.items() {
        let key = item.key();
        if field_of(key).is_some() || unknown_item_excluded(key) {
            continue;
        }
        let value = match item.value() {
            ItemValue::Text(text) | ItemValue::Locator(text) => {
                if key == ItemKey::EncoderSoftware && vendor == Some(text.as_str()) {
                    continue;
                }
                UnknownValue::Text(text.clone())
            }
            ItemValue::Binary(bytes) => UnknownValue::Binary(bytes.len()),
        };

        let label = mapped_label(key, tag_type).unwrap_or_else(|| format!("{key:?}"));

        // TRACKTOTAL and TOTALTRACKS both land on one row. Two that agree are one total.
        let total = matches!(key, ItemKey::TrackTotal | ItemKey::DiscTotal);
        if total && let UnknownValue::Text(text) = &value {
            let repeat = out.iter().any(|(k, v)| {
                k == &label
                    && matches!(v, UnknownValue::Text(prior) if prior.split("; ").any(|p| p == text))
            });
            if repeat {
                continue;
            }
        }

        push_unknown(out, label, value);
    }
}

fn push_unknown(out: &mut Vec<(String, UnknownValue)>, key: String, value: UnknownValue) {
    if let UnknownValue::Text(text) = &value {
        let prior = out
            .iter_mut()
            .find(|(k, v)| k == &key && matches!(v, UnknownValue::Text(_)));

        if let Some((_, UnknownValue::Text(existing))) = prior {
            existing.push_str("; ");
            existing.push_str(text);
            return;
        }
    }

    out.push((key, value));
}

pub fn supported(path: &Path) -> bool {
    file_type(path).is_ok()
}

fn named_fields(generic: Tag, out: &mut Vec<(Field, String)>) {
    let genres = genre::join(generic.get_strings(ItemKey::Genre));
    let mut genre_taken = false;

    // The keys of the name lists already on their row.
    let mut listed: Vec<ItemKey> = Vec::new();

    // Vorbis ORIGINALDATE and ORIGINALYEAR land on one key. The row shows the one the scanner
    // reads, and a save writes only ORIGINALDATE.
    let original = crate::year::original_text(&generic).map(str::to_string);
    let mut original_taken = false;

    for item in generic.items() {
        let ItemValue::Text(text) = item.value() else {
            continue;
        };
        match field_of(item.key()) {
            Some(Field::Genre) if genre_taken => {}
            Some(Field::Genre) => {
                genre_taken = true;
                out.push((Field::Genre, genres.clone()));
            }
            // Several names read as one row, joined the way the scanner joins them.
            Some(field) if super::list_field(&field) && !matches!(field, Field::Text(_)) => {
                if listed.contains(&item.key()) {
                    continue;
                }
                listed.push(item.key());

                let values = generic.get_strings(item.key());
                let value = match field {
                    Field::Composer => crate::text_tags::join(values),
                    Field::Artist | Field::AlbumArtist => super::artist_text(&generic, item.key()),
                    _ => crate::text_tags::whole_or_joined(values),
                };
                out.push((field, value));
            }
            Some(Field::OriginalDate) if original_taken => {}
            Some(Field::OriginalDate) => {
                original_taken = true;
                out.push((
                    Field::OriginalDate,
                    original.clone().unwrap_or(text.clone()),
                ));
            }
            // Read whole by `text_fields`, which joins a list and takes the scanner's key.
            Some(Field::Text(_)) => {}
            Some(field) => out.push((field, text.clone())),
            None => {}
        }
    }
}

/// The shown text tags as the library reads them, one row each.
fn text_fields(texts: crate::text_tags::TextTags, out: &mut Vec<(Field, String)>) {
    for tag in crate::text_tags::TextTag::SHOWN {
        let value = texts.get(tag);
        if !value.is_empty() {
            out.push((Field::Text(tag), value.to_string()));
        }
    }
}

pub(super) fn embedded_pictures(
    path: &Path,
    kind: FileType,
) -> Result<Vec<(PictureType, Vec<u8>, String)>, String> {
    Ok(match kind {
        FileType::Mpeg => parse_mpeg(path)?
            .id3v2()
            .cloned()
            .unwrap_or_default()
            .split_tag()
            .1
            .pictures()
            .iter()
            .map(pic_tuple)
            .collect(),
        FileType::Flac => parse_flac(path)?
            .pictures()
            .iter()
            .map(|(picture, _)| pic_tuple(picture))
            .collect(),
        FileType::Opus => parse_opus(path)?
            .vorbis_comments()
            .pictures()
            .iter()
            .map(|(picture, _)| pic_tuple(picture))
            .collect(),
        // MP4 has no picture type: every `covr` reads back as `Other`, which the front slot owns.
        FileType::Mp4 => split_ilst(parse_mp4(path)?.ilst().cloned().unwrap_or_default())
            .1
            .pictures()
            .iter()
            .map(pic_tuple)
            .collect(),
        FileType::WavPack | FileType::Ape | FileType::Mpc => {
            crate::ape::generic(parse_ape(path, kind)?)
                .pictures()
                .iter()
                .map(pic_tuple)
                .collect()
        }
        _ => unreachable!("file_type only passes writable formats"),
    })
}

fn pic_tuple(picture: &Picture) -> (PictureType, Vec<u8>, String) {
    let mime = match (art::sniff(picture.data()), picture.mime_type()) {
        (Some(sniffed), _) => sniffed.to_string(),
        (None, Some(MimeType::Unknown(_)) | None) => String::new(),
        (None, Some(mime)) => mime.as_str().to_string(),
    };
    (picture.pic_type(), picture.data().to_vec(), mime)
}

pub fn read_pictures(path: &Path) -> Result<Vec<(PicKind, Vec<u8>, String)>, String> {
    catch_unwind(AssertUnwindSafe(|| read_pictures_inner(path)))
        .unwrap_or_else(|_| Err(format!("tag parser panicked on {}", path.display())))
}

fn read_pictures_inner(path: &Path) -> Result<Vec<(PicKind, Vec<u8>, String)>, String> {
    let kind = file_type(path)?;
    let mut out: Vec<(PicKind, Vec<u8>, String)> = embedded_pictures(path, kind)?
        .into_iter()
        .filter_map(|(pic_type, data, mime)| {
            PicKind::from_type(pic_type).map(|slot| (slot, data, mime))
        })
        .collect();

    if kind == FileType::Mpeg
        && let Some(front) = out.iter_mut().find(|(k, _, _)| *k == PicKind::Front)
        && let Some((data, mime)) = art::unsync_apic(path, art::ArtKind::Front)
    {
        front.1 = data;
        front.2 = match art::drawable(&mime) {
            true => mime,
            false => String::new(),
        };
    }
    Ok(out)
}
