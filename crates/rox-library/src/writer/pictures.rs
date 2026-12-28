use std::path::Path;

use lofty::file::FileType;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::Tag;

use super::read::embedded_pictures;
use super::{PicChange, PicKind, file_type};

/// The cover kinds a format takes. MP4 stores covers without a kind, so only the front has a
/// place to go there.
pub(super) fn kinds_for(kind: FileType) -> &'static [PicKind] {
    match kind {
        FileType::Mp4 => &[PicKind::Front],
        _ => &PicKind::ALL,
    }
}

/// The cover kinds rox can write into this file. A file the writer refuses takes none.
pub fn picture_kinds(path: &Path) -> &'static [PicKind] {
    file_type(path).map_or(&[], kinds_for)
}

/// Whether a player that ignores the picture types would show something other than the front cover.
/// `kinds` are the file's pictures in their stored order.
pub fn front_misplaced(path: &Path, kinds: &[PicKind]) -> bool {
    if !kinds.contains(&PicKind::Front) {
        return false;
    }

    let shown = match file_type(path) {
        Ok(FileType::Mpeg | FileType::Opus) => kinds.first(),
        Ok(FileType::Flac) => kinds.last(),
        _ => return false,
    };
    shown != Some(&PicKind::Front)
}

pub(super) fn set_front_picture(generic: &mut Tag, data: Vec<u8>, mime: &str) {
    let ix = generic
        .pictures()
        .iter()
        .position(|p| p.pic_type() == PictureType::CoverFront)
        .unwrap_or(0);
    let pic_type = generic
        .pictures()
        .get(ix)
        .map_or(PictureType::CoverFront, Picture::pic_type);
    let picture = Picture::unchecked(data)
        .pic_type(pic_type)
        .mime_type(MimeType::from_str(mime))
        .build();
    if generic.pictures().is_empty() {
        generic.push_picture(picture);
    } else {
        generic.set_picture(ix, picture);
    }
}

pub(super) fn apply_pictures(generic: &mut Tag, pictures: &[PicChange]) {
    for change in pictures {
        for &pic_type in change.kind.owned_types() {
            generic.remove_picture_type(pic_type);
        }
        if let Some((data, mime)) = &change.data {
            let picture = Picture::unchecked(data.clone())
                .pic_type(change.kind.primary_type())
                .mime_type(MimeType::from_str(mime))
                .build();
            generic.push_picture(picture);
        }
    }

    if !pictures.is_empty() {
        let mut held = generic.pictures().to_vec();
        held.sort_by_key(|picture| front_rank(picture.pic_type()));

        for (ix, picture) in held.into_iter().enumerate() {
            generic.set_picture(ix, picture);
        }
    }
}

/// Sorts the front cover ahead of the other pictures. Android ignores the types and shows the first
/// picture of an MP3 as its cover.
pub(super) fn front_rank(kind: PictureType) -> u8 {
    match kind {
        PictureType::CoverFront => 0,
        PictureType::Other => 1,
        _ => 2,
    }
}

pub(super) fn expected_pictures(
    path: &Path,
    kind: FileType,
    rescue: Option<&(Vec<u8>, String)>,
    pictures: &[PicChange],
) -> Result<Vec<Vec<u8>>, String> {
    let mut items: Vec<(PictureType, Vec<u8>)> = embedded_pictures(path, kind)?
        .into_iter()
        .map(|(pic_type, data, _)| (pic_type, data))
        .collect();
    if let Some((data, _)) = rescue {
        let ix = items
            .iter()
            .position(|(t, _)| *t == PictureType::CoverFront)
            .unwrap_or(0);
        match items.get_mut(ix) {
            Some(slot) => slot.1 = data.clone(),
            None => items.push((PictureType::CoverFront, data.clone())),
        }
    }
    for change in pictures {
        if kind == FileType::Mp4 {
            match &change.data {
                Some((data, _)) if !items.is_empty() => items[0].1 = data.clone(),
                Some((data, _)) => items.push((PictureType::Other, data.clone())),
                None if !items.is_empty() => drop(items.remove(0)),
                None => {}
            }
            continue;
        }

        for &pic_type in change.kind.owned_types() {
            items.retain(|(t, _)| *t != pic_type);
        }
        if let Some((data, _)) = &change.data {
            items.push((change.kind.primary_type(), data.clone()));
        }
    }
    Ok(items.into_iter().map(|(_, data)| data).collect())
}

pub(super) fn verify_pictures(
    tmp: &Path,
    kind: FileType,
    expected: &[Vec<u8>],
) -> Result<(), String> {
    let mut got: Vec<Vec<u8>> = embedded_pictures(tmp, kind)?
        .into_iter()
        .map(|(_, data, _)| data)
        .collect();
    let mut want = expected.to_vec();
    got.sort();
    want.sort();
    if got != want {
        return Err(format!(
            "pictures changed across the write: {} in, {} out",
            want.len(),
            got.len()
        ));
    }
    Ok(())
}
