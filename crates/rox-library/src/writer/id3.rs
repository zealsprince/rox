use std::borrow::Cow;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use lofty::file::FileType;
use lofty::id3::v2::{Frame, Id3v2Tag};

use super::Touched;
use super::commit::{Refusal, WriteError};
use super::layout::audio_span;
use super::mp4::mapped_key;
use super::numbers::total_row;
use crate::art;

fn mpeg_unknown_key(frame: &Frame<'_>) -> String {
    match frame {
        Frame::UserText(f) => f.description.to_string(),
        Frame::UserUrl(f) => f.description.to_string(),
        Frame::Private(f) => format!("PRIV:{}", f.owner),
        Frame::UniqueFileIdentifier(f) => format!("UFID:{}", f.owner),
        _ => frame.id_str().to_string(),
    }
}

pub(super) fn apply_unknown_mpeg(tag: &mut Id3v2Tag, key: &str, value: &Option<String>) {
    if total_row(lofty::tag::TagType::Id3v2, key).is_some() {
        return;
    }

    tag.retain(|frame| mpeg_unknown_key(frame) != key);
    if let Some(v) = value
        && mapped_key(lofty::tag::TagType::Id3v2, key).is_none()
    {
        drop(tag.insert_user_text(key.to_string(), v.clone()));
    }
}

/// One ID3v2 frame as stored, after any tag-wide unsynchronisation is undone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RawFrame {
    id: [u8; 4],
    flags: [u8; 2],
    body: Vec<u8>,
}

/// The ID3v2 version and frames at the head of the file, read through `tag_source` so its repairs
/// count as the starting point. No tag reads as none.
pub(super) fn id3_frames(path: &Path) -> Result<Option<(u8, Vec<RawFrame>)>, String> {
    let mut source = crate::tag_source::open(path).map_err(|e| format!("open: {e}"))?;
    let mut header = [0u8; 10];
    if source.read_exact(&mut header).is_err() || &header[..3] != b"ID3" {
        return Ok(None);
    }

    let version = header[3];
    if !matches!(version, 3 | 4) {
        return Ok(None);
    }
    let size = art::synchsafe(&header[6..10]).ok_or("malformed ID3v2 size")?;
    let mut tag = vec![0u8; size as usize];
    source
        .read_exact(&mut tag)
        .map_err(|e| format!("read: {e}"))?;
    if version == 3 && header[5] & 0x80 != 0 {
        tag = undo_unsync(&tag);
    }

    let mut pos = 0;
    if header[5] & 0x40 != 0 {
        let stated = tag.get(..4).ok_or("truncated extended header")?;
        pos = match version {
            3 => 4 + u32::from_be_bytes(stated.try_into().unwrap()) as usize,
            _ => art::synchsafe(stated).ok_or("malformed extended header")? as usize,
        };
    }

    let mut frames = Vec::new();
    while let Some(head) = tag.get(pos..pos + 10) {
        if !head[..4]
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            // Padding is zeros. Anything else means the walk lost its place, and a short frame
            // list would drop every frame after this one from the rewrite.
            if tag[pos..].iter().any(|&b| b != 0) {
                return Err(
                    "the ID3v2 tag has bytes after its last frame that aren't padding".into(),
                );
            }

            break;
        }
        let stated = &head[4..8];
        let len = match version {
            4 => art::synchsafe(stated).ok_or("malformed frame size")?,
            _ => u32::from_be_bytes(stated.try_into().unwrap()),
        } as usize;
        let body = tag
            .get(pos + 10..pos + 10 + len)
            .ok_or("a frame runs past the end of the tag")?;
        frames.push(RawFrame {
            id: head[..4].try_into().unwrap(),
            flags: head[8..10].try_into().unwrap(),
            body: body.to_vec(),
        });
        pos += 10 + len;
    }
    Ok(Some((version, frames)))
}

/// v2.3 frames lofty folds into v2.4 ones on read, and what it folds them into. The rewrite as
/// v2.4 needs them converted, so they're the one exception to keeping a frame as stored.
const ID3V23_UPGRADED: [&str; 5] = ["TYER", "TDAT", "TIME", "TORY", "IPLS"];

const ID3V24_UPGRADES: [&str; 5] = ["TDRC", "TDOR", "TIPL", "TDAT", "TIME"];

/// A frame as a reader sees it: per-frame unsynchronisation and length prefix undone, and the
/// status flags in a form both versions share.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct PlainFrame {
    id: [u8; 4],
    status: [bool; 3],
    pub(super) body: Vec<u8>,
}

impl PlainFrame {
    pub(super) fn id(&self) -> &str {
        std::str::from_utf8(&self.id).unwrap_or_default()
    }

    /// The frame's `mpeg_unknown_key`, read off the stored bytes.
    pub(super) fn key(&self) -> String {
        let body = &self.body;
        match &self.id {
            b"TXXX" | b"WXXX" => id3_text(
                body.first().copied().unwrap_or(0),
                &body[1.min(body.len())..],
            ),
            b"PRIV" | b"UFID" => format!("{}:{}", self.id(), id3_text(0, body)),
            _ => self.id().to_string(),
        }
    }

    fn carried(&self) -> Frame<'static> {
        let mut frame = lofty::id3::v2::BinaryFrame::new(
            lofty::id3::v2::FrameId::Valid(Cow::Owned(self.id().to_string())),
            self.body.clone(),
        );
        frame.set_flags(lofty::id3::v2::FrameFlags {
            tag_alter_preservation: self.status[0],
            file_alter_preservation: self.status[1],
            read_only: self.status[2],
            ..Default::default()
        });
        Frame::Binary(frame)
    }
}

/// None for a frame lofty can't write back unchanged: compressed, encrypted, grouped, or with a
/// flag it doesn't know.
pub(super) fn plain_frame(version: u8, frame: &RawFrame) -> Option<PlainFrame> {
    let [a, b] = frame.flags;
    let (status, unsync, length) = match version {
        4 => {
            if a & 0x8F != 0 || b & !0x03 != 0 {
                return None;
            }
            (
                [a & 0x40 != 0, a & 0x20 != 0, a & 0x10 != 0],
                b & 0x02 != 0,
                b & 0x01 != 0,
            )
        }
        _ => {
            if a & 0x1F != 0 || b != 0 {
                return None;
            }
            ([a & 0x80 != 0, a & 0x40 != 0, a & 0x20 != 0], false, false)
        }
    };

    let body = if length {
        frame.body.get(4..)?
    } else {
        &frame.body[..]
    };
    let body = if unsync {
        undo_unsync(body)
    } else {
        body.to_vec()
    };
    Some(PlainFrame {
        id: frame.id,
        status,
        body,
    })
}

/// The first string in an ID3v2 text field, up to its terminator.
fn id3_text(encoding: u8, bytes: &[u8]) -> String {
    match encoding {
        1 | 2 => {
            let mut units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&pair| match encoding {
                    2 => u16::from_be_bytes(pair),
                    _ => u16::from_le_bytes(pair),
                })
                .take_while(|&unit| unit != 0)
                .collect();
            match units.first() {
                Some(0xFFFE) => {
                    units.remove(0);
                    units.iter_mut().for_each(|unit| *unit = unit.swap_bytes());
                }
                Some(0xFEFF) => drop(units.remove(0)),
                _ => {}
            }
            String::from_utf16_lossy(&units)
        }

        3 => String::from_utf8_lossy(bytes.split(|&b| b == 0).next().unwrap_or_default())
            .into_owned(),

        _ => bytes
            .iter()
            .take_while(|&&b| b != 0)
            .map(|&b| char::from(b))
            .collect(),
    }
}

/// Adds `frame` unless `frames` has an exact copy. Taggers leave such copies behind, and lofty
/// can't hold two equal frames: its insert drops the first and moves the frame to the end.
fn push_once(frames: &mut Vec<PlainFrame>, frame: PlainFrame) {
    if !frames.contains(&frame) {
        frames.push(frame);
    }
}

/// `merged` is the tag the edit produced through lofty's generic tag. Every frame the edit
/// doesn't own goes back as the file stored it instead.
pub(super) fn keep_unowned_frames(
    merged: Id3v2Tag,
    before: &(u8, Vec<RawFrame>),
    touched: &Touched,
    pictures: bool,
) -> Result<Id3v2Tag, WriteError> {
    let (version, frames) = before;
    let mut kept = Vec::new();

    for frame in frames {
        let id = String::from_utf8_lossy(&frame.id).into_owned();
        if *version == 3 && ID3V23_UPGRADED.contains(&id.as_str()) {
            continue;
        }
        let plain = plain_frame(*version, frame);
        let key = plain.as_ref().map_or_else(|| id.clone(), PlainFrame::key);
        if touched.owns_frame(&id, &key, pictures) {
            continue;
        }
        let Some(plain) = plain else {
            let detail = format!(
                "writing tags into an MP3 file with a compressed, encrypted or grouped {id} frame \
                 is not supported"
            );
            return Err(WriteError::refused(Refusal::Mp3Frame(id), detail));
        };
        push_once(&mut kept, plain);
    }

    let mut out = Id3v2Tag::default();
    out.set_flags(*merged.flags());
    for frame in &kept {
        let _ = out.insert(frame.carried());
    }

    for frame in merged {
        let id = frame.id_str().to_string();
        let upgrade = *version == 3 && ID3V24_UPGRADES.contains(&id.as_str());
        if upgrade || touched.owns_frame(&id, &mpeg_unknown_key(&frame), pictures) {
            let _ = out.insert(frame);
        }
    }
    Ok(out)
}

pub(super) fn verify_id3(
    before: &(u8, Vec<RawFrame>),
    tmp: &Path,
    touched: &Touched,
    pictures: bool,
) -> Result<(), String> {
    // lofty strips a tag left with no frames.
    let (version, after) = id3_frames(tmp)?.unwrap_or((4, Vec::new()));
    let kept = |version: u8, frames: &[RawFrame], skip: &[&str]| -> Vec<PlainFrame> {
        frames
            .iter()
            .filter_map(|frame| plain_frame(version, frame))
            .filter(|frame| {
                !(before.0 == 3 && skip.contains(&frame.id()))
                    && !touched.owns_frame(frame.id(), &frame.key(), pictures)
            })
            .collect()
    };

    let mut old = Vec::new();
    for frame in kept(before.0, &before.1, &ID3V23_UPGRADED) {
        push_once(&mut old, frame);
    }

    let new = kept(version, &after, &ID3V24_UPGRADES);
    if old != new {
        let at = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let id = old.get(at).or(new.get(at)).map_or("", PlainFrame::id);
        return Err(format!(
            "verify: a frame the commit didn't touch changed across the write: {id}"
        ));
    }
    Ok(())
}

/// What follows the audio of an MP3: an ID3v1 or APE tag, which a commit never rewrites.
pub(super) fn mpeg_tail(path: &Path) -> Result<Vec<u8>, String> {
    let end = audio_span(path, FileType::Mpeg)?
        .last()
        .map_or(0, |&(_, end)| end);
    let mut file = fs::File::open(path).map_err(|e| format!("open: {e}"))?;
    file.seek(SeekFrom::Start(end))
        .map_err(|e| format!("seek: {e}"))?;

    let mut tail = Vec::new();
    file.read_to_end(&mut tail)
        .map_err(|e| format!("read: {e}"))?;
    Ok(tail)
}

fn undo_unsync(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (i, &b) in bytes.iter().enumerate() {
        if b == 0 && i > 0 && bytes[i - 1] == 0xFF {
            continue;
        }
        out.push(b);
    }
    out
}
