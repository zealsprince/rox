use std::borrow::Cow;
use std::fs;
use std::path::Path;

use lofty::config::WriteOptions;
use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst, Mp4File};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::*;
use lofty::tag::{ItemKey, ItemValue, Tag, TagItem};

use super::commit::{Refusal, WriteError};
use super::numbers::total_row;
use super::read::UnknownValue;
use super::{PicChange, Touched, parse_opts};
use crate::rating;

pub(super) const ITUNES_MEAN: &str = "com.apple.iTunes";

pub(super) fn ilst_key(ident: &AtomIdent<'_>) -> String {
    match ident {
        AtomIdent::Fourcc(fourcc) => fourcc.iter().copied().map(char::from).collect(),
        AtomIdent::Freeform { mean, name } if mean == ITUNES_MEAN => name.to_string(),
        AtomIdent::Freeform { mean, name } => format!("{mean}:{name}"),
    }
}

/// Matching the whole key leaks foreign-mean atoms into the custom rows and writes a
/// `com.apple.iTunes` twin on the next rating edit.
pub(super) fn is_fmps_atom(ident: &AtomIdent<'_>) -> bool {
    matches!(
        ident,
        AtomIdent::Freeform { name, .. } if name.eq_ignore_ascii_case(rating::FMPS_KEY)
    )
}

pub(super) fn ilst_addresses(ident: &AtomIdent<'_>, key: &str) -> bool {
    ilst_key(ident) == key || (key.eq_ignore_ascii_case(rating::FMPS_KEY) && is_fmps_atom(ident))
}

pub(super) fn ilst_ident(tag: &Ilst, key: &str) -> AtomIdent<'static> {
    if let Some(existing) = tag
        .into_iter()
        .find(|atom| ilst_addresses(atom.ident(), key))
    {
        return existing.ident().clone().into_owned();
    }
    if let Some((mean, name)) = key.split_once(':') {
        return AtomIdent::Freeform {
            mean: Cow::Owned(mean.to_string()),
            name: Cow::Owned(name.to_string()),
        };
    }
    if let Some(fourcc) = fourcc_key(key) {
        return AtomIdent::Fourcc(fourcc);
    }
    AtomIdent::Freeform {
        mean: Cow::Borrowed(ITUNES_MEAN),
        name: Cow::Owned(key.to_string()),
    }
}

fn fourcc_key(key: &str) -> Option<[u8; 4]> {
    if !key.contains('©') {
        return None;
    }
    let mut out = [0u8; 4];
    let mut chars = key.chars();
    for slot in &mut out {
        *slot = u8::try_from(u32::from(chars.next()?)).ok()?;
    }
    chars.next().is_none().then_some(out)
}

pub(super) fn mapped_key(tag_type: lofty::tag::TagType, key: &str) -> Option<ItemKey> {
    if tag_type != lofty::tag::TagType::Mp4Ilst {
        return ItemKey::from_key(tag_type, key);
    }
    ItemKey::from_key(tag_type, key)
        .or_else(|| ItemKey::from_key(tag_type, &format!("----:{ITUNES_MEAN}:{key}")))
        .or_else(|| ItemKey::from_key(tag_type, &format!("----:{key}")))
}

pub(super) fn ilst_label(mapped: &str) -> String {
    let Some(freeform) = mapped.strip_prefix("----:") else {
        return mapped.to_string();
    };
    freeform
        .strip_prefix(ITUNES_MEAN)
        .and_then(|rest| rest.strip_prefix(':'))
        .unwrap_or(freeform)
        .to_string()
}

pub(super) fn atom_text(data: &AtomData) -> Option<String> {
    match data {
        AtomData::UTF8(text) | AtomData::UTF16(text) => Some(text.clone()),
        _ => None,
    }
}

/// Each list atom holding more than one value, under its key: the genres and the fields
/// `list_field` writes a value per name. lofty's split keeps only an atom's first value.
pub(crate) fn mp4_lists(ilst: &Ilst) -> Vec<(ItemKey, Vec<String>)> {
    let mut out = Vec::new();
    for atom in ilst {
        let values: Vec<String> = atom.data().filter_map(atom_text).collect();
        if values.len() < 2 {
            continue;
        }

        let raw = match atom.ident() {
            AtomIdent::Fourcc(fourcc) => fourcc.iter().copied().map(char::from).collect(),
            AtomIdent::Freeform { mean, name } => format!("----:{mean}:{name}"),
        };
        let Some(key) = ItemKey::from_key(lofty::tag::TagType::Mp4Ilst, &raw) else {
            continue;
        };

        if key == ItemKey::Genre || super::list_key(key) {
            out.push((key, values));
        }
    }
    out
}

/// Puts back every value of each list `mp4_lists` found.
pub(crate) fn restore_lists(generic: &mut Tag, lists: &[(ItemKey, Vec<String>)]) {
    for (key, values) in lists {
        generic.remove_key(*key);
        for value in values {
            generic.push(TagItem::new(*key, ItemValue::Text(value.clone())));
        }
    }
}

/// lofty's split keeps only the first value of an atom, so a second genre, composer or cover
/// would read as gone, and a write that owns them would drop it.
pub(super) fn split_ilst(ilst: Ilst) -> (<Ilst as lofty::tag::SplitTag>::Remainder, Tag) {
    let lists = mp4_lists(&ilst);
    let covers: Vec<Picture> = ilst
        .pictures()
        .map(|pictures| pictures.cloned().collect())
        .unwrap_or_default();

    let (remainder, mut generic) = ilst.split_tag();

    restore_lists(&mut generic, &lists);

    if covers.len() > 1 {
        while !generic.pictures().is_empty() {
            generic.remove_picture(0);
        }
        for cover in covers {
            generic.push_picture(cover);
        }
    }

    (remainder, generic)
}

/// MP4 covers carry no kind. The first is the front and the rest stay as they are, where the
/// slot logic for typed covers would have dropped every one of them with the front.
pub(super) fn apply_mp4_covers(generic: &mut Tag, pictures: &[PicChange]) {
    let mut covers = generic.pictures().to_vec();

    for change in pictures {
        match &change.data {
            Some((data, mime)) => {
                let picture = Picture::unchecked(data.clone())
                    .pic_type(PictureType::Other)
                    .mime_type(MimeType::from_str(mime))
                    .build();
                match covers.first_mut() {
                    Some(front) => *front = picture,
                    None => covers.push(picture),
                }
            }
            None if !covers.is_empty() => drop(covers.remove(0)),
            None => {}
        }
    }

    while !generic.pictures().is_empty() {
        generic.remove_picture(0);
    }
    for cover in covers {
        generic.push_picture(cover);
    }
}

pub(super) fn atom_unknown(data: &AtomData) -> Option<UnknownValue> {
    Some(match data {
        AtomData::UTF8(text) | AtomData::UTF16(text) => UnknownValue::Text(text.clone()),
        AtomData::SignedInteger(n) => UnknownValue::Text(n.to_string()),
        AtomData::UnsignedInteger(n) => UnknownValue::Text(n.to_string()),
        AtomData::Bool(flag) => UnknownValue::Text(u8::from(*flag).to_string()),
        AtomData::Unknown { data, .. } => UnknownValue::Binary(data.len()),
        _ => return None,
    })
}

pub(super) fn apply_unknown_mp4(tag: &mut Ilst, key: &str, value: &Option<String>) {
    if total_row(lofty::tag::TagType::Mp4Ilst, key).is_some() {
        return;
    }

    let ident = ilst_ident(tag, key);
    tag.retain(|atom| !ilst_addresses(atom.ident(), key));
    if let Some(v) = value
        && mapped_key(lofty::tag::TagType::Mp4Ilst, key).is_none()
    {
        tag.insert(Atom::new(ident, AtomData::UTF8(v.clone())));
    }
}

/// The ident an ilst child is filed under, read off its stored bytes.
fn atom_ident(raw: &[u8]) -> Option<AtomIdent<'static>> {
    let fourcc: [u8; 4] = raw.get(4..8)?.try_into().ok()?;
    if &fourcc != b"----" {
        return Some(AtomIdent::Fourcc(fourcc));
    }

    let children = atom_children(raw.get(8..)?)?;
    let text = |kind: &[u8; 4], child: Option<&(&[u8; 4], &[u8])>| -> Option<String> {
        let (found, body) = child?;
        (*found == kind)
            .then(|| String::from_utf8(body.get(4..)?.to_vec()).ok())
            .flatten()
    };
    Some(AtomIdent::Freeform {
        mean: Cow::Owned(text(b"mean", children.first())?),
        name: Cow::Owned(text(b"name", children.get(1))?),
    })
}

pub(super) fn atom_children(mut bytes: &[u8]) -> Option<Vec<(&[u8; 4], &[u8])>> {
    let mut out = Vec::new();
    while !bytes.is_empty() {
        let size = u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
        if size < 8 || size > bytes.len() {
            return None;
        }
        out.push((bytes[4..8].try_into().ok()?, &bytes[8..size]));
        bytes = &bytes[size..];
    }
    Some(out)
}

/// The child as lofty will write it back, or None when that wouldn't reproduce its bytes: lofty
/// zeroes the locale and version fields and drops any child that isn't `data`.
fn carried_atom(raw: &[u8]) -> Option<Atom<'static>> {
    if u32::from_be_bytes(raw.get(..4)?.try_into().ok()?) as usize != raw.len() {
        return None;
    }
    let ident = atom_ident(raw)?;
    let mut children = atom_children(&raw[8..])?;
    if matches!(ident, AtomIdent::Freeform { .. }) {
        let header = children
            .drain(..2)
            .all(|(_, body)| body.get(..4) == Some(&[0; 4]));
        if !header {
            return None;
        }
    }

    let mut data = Vec::with_capacity(children.len());
    for (kind, body) in children {
        if kind != b"data" || body.len() < 8 || body[0] != 0 || body[4..8] != [0; 4] {
            return None;
        }
        let code = u32::from_be_bytes([0, body[1], body[2], body[3]]);
        data.push(AtomData::Unknown {
            code: lofty::mp4::DataType::from(code),
            data: body[8..].to_vec(),
        });
    }
    Atom::from_collection(ident, data)
}

fn is_ilst_padding(raw: &[u8]) -> bool {
    matches!(raw.get(4..8), Some(b"free" | b"skip"))
}

/// The MP4 counterpart of `keep_unowned_frames`.
pub(super) fn keep_unowned_atoms(
    merged: Ilst,
    before: &[Vec<u8>],
    tmp: &Path,
    touched: &Touched,
    pictures: bool,
) -> Result<Ilst, WriteError> {
    let mut kept = Vec::new();

    for raw in before.iter().filter(|raw| !is_ilst_padding(raw)) {
        let Some(ident) = atom_ident(raw) else {
            return Err(WriteError::refused(
                Refusal::Mp4Entry,
                "writing tags into an MP4 file with an ilst entry that doesn't parse is not \
                 supported"
                    .into(),
            ));
        };
        if touched.owns_atom(&ident, pictures) {
            continue;
        }
        let Some(atom) = carried_atom(raw) else {
            let key = ilst_key(&ident);
            let detail = format!(
                "writing tags into an MP4 file with a {key} atom that can't be written back \
                 unchanged is not supported"
            );
            return Err(WriteError::refused(Refusal::Mp4Atom(key), detail));
        };
        kept.push((raw.as_slice(), atom));
    }

    // lofty's insert folds a second atom of one ident into the first, but the tag lofty parsed
    // keeps them apart. The repeats come from there when lofty writes them back byte for byte:
    // in place if everything up to the last repeat survives that, or else ahead of the rest.
    // Failing both they fold. verify_mp4 accepts exactly these three shapes.
    let idents: Vec<&AtomIdent<'_>> = kept.iter().map(|(_, atom)| atom.ident()).collect();
    let repeated = repeated_idents(&idents);

    let mut held = vec![false; kept.len()];
    let mut out = Ilst::default();
    if let Some(last) = repeated.iter().rposition(|r| *r) {
        let in_place: Vec<bool> = (0..kept.len()).map(|ix| ix <= last).collect();
        for candidate in [in_place, repeated] {
            if let Some(ilst) = parsed_atoms(tmp, &kept, &candidate) {
                (out, held) = (ilst, candidate);
                break;
            }
        }
    }

    for ((_, atom), held) in kept.into_iter().zip(held) {
        if !held {
            out.insert(atom);
        }
    }

    for atom in merged {
        if touched.owns_atom(atom.ident(), pictures) {
            out.insert(atom);
        }
    }
    Ok(out)
}

fn repeated_idents(idents: &[&AtomIdent<'_>]) -> Vec<bool> {
    idents
        .iter()
        .map(|ident| idents.iter().filter(|other| other == &ident).count() > 1)
        .collect()
}

/// The kept atoms marked in `take`, as lofty parsed them, or None when lofty wouldn't write them
/// back as they're stored.
fn parsed_atoms(tmp: &Path, kept: &[(&[u8], Atom<'static>)], take: &[bool]) -> Option<Ilst> {
    let wanted: Vec<&(&[u8], Atom<'static>)> = kept
        .iter()
        .zip(take)
        .filter_map(|(atom, take)| take.then_some(atom))
        .collect();

    let mut file = fs::File::open(tmp).ok()?;
    let mp4 = Mp4File::read_from(&mut file, parse_opts().implicit_conversions(false)).ok()?;
    let mut ilst = mp4.ilst()?.clone();

    // Both lists are in file order, so one pass pairs them. An atom lofty skipped leaves the
    // pass short, and the byte comparison below then fails.
    let mut next = 0;
    ilst.retain(|atom| {
        let matched = wanted
            .get(next)
            .is_some_and(|(_, kept)| kept.ident() == atom.ident());
        next += usize::from(matched);
        matched
    });

    let mut dumped = Vec::new();
    ilst.dump_to(&mut dumped, WriteOptions::default()).ok()?;
    let stored: Vec<u8> = wanted
        .iter()
        .flat_map(|(raw, _)| raw.iter().copied())
        .collect();
    (dumped.get(8..) == Some(stored.as_slice())).then_some(ilst)
}

/// The atoms with every repeated ident moved ahead of the rest, each group keeping its order.
fn repeats_first(atoms: &[Vec<u8>]) -> Option<Vec<Vec<u8>>> {
    let idents = atoms
        .iter()
        .map(|raw| atom_ident(raw))
        .collect::<Option<Vec<_>>>()?;
    let repeated = repeated_idents(&idents.iter().collect::<Vec<_>>());

    let (mut first, mut rest) = (Vec::new(), Vec::new());
    for (raw, repeated) in atoms.iter().zip(repeated) {
        if repeated {
            first.push(raw.clone());
        } else {
            rest.push(raw.clone());
        }
    }

    first.extend(rest);
    Some(first)
}

/// The atoms as lofty's insert leaves them: each repeat's data children appended to the first
/// atom of its ident.
fn fold_repeats(atoms: &[Vec<u8>]) -> Option<Vec<Vec<u8>>> {
    let mut out: Vec<(AtomIdent<'static>, Vec<u8>)> = Vec::new();

    for raw in atoms {
        let ident = atom_ident(raw)?;
        let Some((_, first)) = out.iter_mut().find(|(seen, _)| *seen == ident) else {
            out.push((ident, raw.clone()));
            continue;
        };

        // A freeform atom's mean and name come before its data.
        let mut start = 8;
        if matches!(ident, AtomIdent::Freeform { .. }) {
            for _ in 0..2 {
                start += u32::from_be_bytes(raw.get(start..start + 4)?.try_into().ok()?) as usize;
            }
        }
        first.extend_from_slice(raw.get(start..)?);
        let size = u32::try_from(first.len()).ok()?;
        first[..4].copy_from_slice(&size.to_be_bytes());
    }

    Some(out.into_iter().map(|(_, raw)| raw).collect())
}

pub(super) fn verify_mp4(
    before: &[Vec<u8>],
    tmp: &Path,
    touched: &Touched,
    pictures: bool,
) -> Result<(), String> {
    let after = crate::mp4::ilst_children(tmp).ok_or("verify: the rewritten ilst doesn't parse")?;
    let kept = |atoms: &[Vec<u8>]| -> Vec<Vec<u8>> {
        atoms
            .iter()
            .filter(|raw| {
                !is_ilst_padding(raw)
                    && !atom_ident(raw).is_some_and(|ident| touched.owns_atom(&ident, pictures))
            })
            .cloned()
            .collect()
    };

    let (old, new) = (kept(before), kept(&after));
    let shaped = |shape: Option<Vec<Vec<u8>>>| shape.as_ref() == Some(&new);
    if old != new && !shaped(repeats_first(&old)) && !shaped(fold_repeats(&old)) {
        let at = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let key = old
            .get(at)
            .or(new.get(at))
            .and_then(|raw| atom_ident(raw))
            .map_or_else(String::new, |ident| ilst_key(&ident));
        return Err(format!(
            "verify: an atom the commit didn't touch changed across the write: {key}"
        ));
    }
    Ok(())
}
