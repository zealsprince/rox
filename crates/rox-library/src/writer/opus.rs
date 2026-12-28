use std::fs;
use std::path::Path;

use lofty::config::ParseOptions;
use lofty::ogg::{OggPictureStorage, OpusFile};
use lofty::picture::{MimeType, Picture, PictureInformation};
use lofty::prelude::*;

use super::commit::{Refusal, WriteError};
use super::pictures::front_rank;
use super::vorbis::{is_picture_key, verify_comments};
use super::{Change, PicChange, parse_opts};
use crate::ogg;

/// Where the front cover goes among a file's pictures.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum FrontAt {
    Start,
    /// Android ignores the types in a FLAC file and shows the last picture as its cover.
    End,
}

pub(super) fn apply_pictures_ogg(
    store: &mut impl OggPictureStorage,
    pictures: &[PicChange],
    front: FrontAt,
) {
    for change in pictures {
        for &pic_type in change.kind.owned_types() {
            store.remove_picture_type(pic_type);
        }
        if let Some((data, mime)) = &change.data {
            let picture = Picture::unchecked(data.clone())
                .pic_type(change.kind.primary_type())
                .mime_type(MimeType::from_str(mime))
                .build();

            let info = PictureInformation::from_picture(&picture).unwrap_or_default();
            let _ = store.insert_picture(picture, Some(info));
        }
    }

    if !pictures.is_empty() {
        let mut held = store.pictures().to_vec();
        held.sort_by_key(|(picture, _)| {
            let rank = front_rank(picture.pic_type());
            match front {
                FrontAt::Start => rank,
                FrontAt::End => u8::MAX - rank,
            }
        });

        for (ix, (picture, info)) in held.into_iter().enumerate() {
            store.set_picture(ix, picture, info);
        }
    }
}

/// Refuses, before anything is copied, every shape lofty would rewrite lossily.
pub(super) fn opus_stream(path: &Path) -> Result<ogg::Stream, WriteError> {
    let stream = ogg::Stream::read(path)?;
    let refuse = |refusal: Refusal, what: &str| {
        Err(WriteError::refused(
            refusal,
            format!(
                "writing tags into an Opus file with {what} is not supported: {}",
                path.display()
            ),
        ))
    };

    if let Some(problem) = stream.problem() {
        return refuse(Refusal::OpusStream, problem);
    }
    let Some(comments) = ogg::comments(&stream.tags) else {
        return refuse(Refusal::OpusHeader, "a malformed comment header");
    };
    if std::str::from_utf8(comments.vendor).is_err() {
        return refuse(Refusal::OpusHeader, "a vendor string that isn't UTF-8");
    }
    // RFC 7845 keeps trailing data whose first bit is set, and lofty drops it.
    if comments.trailing.first().is_some_and(|b| b & 1 == 1) {
        return refuse(Refusal::OpusHeader, "binary data after the comments");
    }

    let mut covers = 0;
    for item in &comments.items {
        let Some((key, value)) = ogg::split_comment(item) else {
            return refuse(Refusal::OpusComment, "a comment that has no key");
        };
        if key.is_empty() || !key.iter().all(|b| (0x20..=0x7d).contains(b)) {
            return refuse(
                Refusal::OpusComment,
                "a comment key outside the Vorbis character set",
            );
        }
        if value.is_empty() {
            return refuse(Refusal::OpusComment, "an empty comment");
        }
        if std::str::from_utf8(value).is_err() {
            return refuse(Refusal::OpusComment, "a comment that isn't UTF-8");
        }
        covers += usize::from(is_picture_key(key));
    }
    if parse_opus(path)?.vorbis_comments().pictures().len() != covers {
        return refuse(Refusal::OpusCover, "a cover that can't be decoded");
    }
    Ok(stream)
}

pub(super) fn verify_opus(
    before: &ogg::Stream,
    tmp: &Path,
    changes: &[Change],
) -> Result<(), String> {
    let after = ogg::Stream::read(tmp)?;
    if let Some(problem) = after.problem() {
        return Err(format!("verify: the rewritten stream has {problem}"));
    }
    before.same_audio(&after)?;
    verify_comments(&before.tags, &after.tags, changes)
}

pub(super) fn parse_opus(path: &Path) -> Result<OpusFile, String> {
    parse_opus_with(path, parse_opts())
}

pub(super) fn parse_opus_with(path: &Path, opts: ParseOptions) -> Result<OpusFile, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("open: {e}"))?;
    OpusFile::read_from(&mut file, opts).map_err(|e| format!("parse: {e}"))
}
