//! The APEv2 tag at the end of a WavPack file. lofty reads one, but its generic tag drops the
//! covers and a few keys taggers use, and its writer holds the whole file in memory to save it.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use lofty::ape::{APE_PICTURE_TYPES, ApeTag};
use lofty::config::ParseOptions;
use lofty::file::{AudioFile, TaggedFile, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::{ItemKey, ItemValue, Tag, TagItem, TagType};
use lofty::wavpack::WavPackFile;

use crate::art;

const PREAMBLE: &[u8] = b"APETAGEX";
/// The header and the footer are one layout.
const FRAME_LEN: usize = 32;
const ID3V1_LEN: u64 = 128;
const VERSION: u32 = 2000;
const HAS_HEADER: u32 = 1 << 31;
const IS_HEADER: u32 = 1 << 29;
/// An item's type, where zero is UTF-8 text.
const ITEM_TYPE: u32 = 0b110;
const BINARY: u32 = 0b010;

/// WavPack's own tools ignore a longer tag, so writing one would hide every field from them.
const MAX_LEN: usize = 16 << 20;

/// Keys taggers write that lofty 0.24 maps to nothing.
const EXTRA_KEYS: [(&str, ItemKey); 6] = [
    ("BPM", ItemKey::IntegerBpm),
    ("Composersort", ItemKey::ComposerSortOrder),
    ("ORIGINALDATE", ItemKey::OriginalReleaseDate),
    ("Publisher", ItemKey::Publisher),
    ("Rating", ItemKey::Popularimeter),
    ("Work", ItemKey::Work),
];

/// What a key means. `Track` and `Disc` hold the total beside the number, and answer with the total.
pub(crate) fn mapped(key: &str) -> Option<ItemKey> {
    ItemKey::from_key(TagType::Ape, key).or_else(|| {
        EXTRA_KEYS
            .into_iter()
            .find(|(extra, _)| extra.eq_ignore_ascii_case(key))
            .map(|(_, item)| item)
    })
}

/// The key a value goes under in a file that has none for it yet.
pub(crate) fn key_for(item: ItemKey) -> Option<&'static str> {
    EXTRA_KEYS
        .into_iter()
        .find(|(_, extra)| *extra == item)
        .map(|(key, _)| key)
        .or_else(|| item.map_key(TagType::Ape))
}

pub(crate) fn cover_type(key: &str) -> Option<PictureType> {
    APE_PICTURE_TYPES
        .into_iter()
        .find(|known| known.eq_ignore_ascii_case(key))
        .map(PictureType::from_ape_key)
}

/// A cover is a file name, a NUL and the image. Some writers leave the name and the NUL out.
fn cover_image(value: &[u8]) -> &[u8] {
    if art::sniff(value).is_some() {
        return value;
    }
    value
        .iter()
        .position(|byte| *byte == 0)
        .map_or(value, |nul| &value[nul + 1..])
}

/// lofty's generic tag, with the covers and the keys it leaves behind.
pub(crate) fn generic(tag: ApeTag) -> Tag {
    let mut extra = Vec::new();
    let mut covers = Vec::new();
    for item in &tag {
        match item.value() {
            ItemValue::Binary(value) => {
                let Some(pic_type) = cover_type(item.key()) else {
                    continue;
                };
                let image = cover_image(value).to_vec();
                let mime = art::sniff(&image).map(MimeType::from_str);
                let mut cover = Picture::unchecked(image).pic_type(pic_type);
                if let Some(mime) = mime {
                    cover = cover.mime_type(mime);
                }
                covers.push(cover.build());
            }

            ItemValue::Text(text) => {
                if ItemKey::from_key(TagType::Ape, item.key()).is_some() {
                    continue;
                }
                if let Some(key) = mapped(item.key()) {
                    let values = text.split('\0').map(str::to_string);
                    extra.extend(values.map(|value| TagItem::new(key, ItemValue::Text(value))));
                }
            }

            ItemValue::Locator(_) => {}
        }
    }

    let mut generic = Tag::from(tag);
    for item in extra {
        generic.push_unchecked(item);
    }
    for cover in covers {
        generic.push_picture(cover);
    }
    generic
}

/// A WavPack file with the tag from `generic` in place of lofty's own, and the tag as stored.
pub(crate) fn read_wavpack<R: Read + Seek>(
    reader: &mut R,
    opts: ParseOptions,
) -> lofty::error::Result<(TaggedFile, Option<ApeTag>)> {
    let file = WavPackFile::read_from(reader, opts)?;
    let tag = file.ape().cloned();
    let mut file = TaggedFile::from(file);
    if let Some(tag) = &tag {
        file.insert_tag(generic(tag.clone()));
    }
    Ok((file, tag))
}

/// One item as stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Item {
    pub key: String,
    pub value: Vec<u8>,
    flags: u32,
}

impl Item {
    pub fn text(key: &str, value: &str) -> Item {
        Item {
            key: key.to_string(),
            value: value.as_bytes().to_vec(),
            flags: 0,
        }
    }

    pub fn cover(key: &str, image: &[u8]) -> Item {
        let extension = match art::sniff(image) {
            Some("image/png") => "png",
            Some("image/gif") => "gif",
            Some("image/webp") => "webp",
            _ => "jpg",
        };
        let mut value = format!("{key}.{extension}\0").into_bytes();
        value.extend_from_slice(image);
        Item {
            key: key.to_string(),
            value,
            flags: BINARY,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        (self.flags & ITEM_TYPE == 0)
            .then(|| std::str::from_utf8(&self.value).ok())
            .flatten()
    }
}

/// Everything behind the audio.
#[derive(Debug, Default)]
pub(crate) struct Tail {
    /// Where the audio ends.
    pub start: u64,
    pub items: Vec<Item>,
    /// An ID3v1 tag that follows the APE one, as stored.
    pub id3v1: Vec<u8>,
}

impl Tail {
    pub fn read(path: &Path) -> Result<Tail, String> {
        let mut file = File::open(path).map_err(|e| format!("open: {e}"))?;
        Self::read_from(&mut file).map_err(|e| format!("read the APE tag: {e}"))
    }

    fn read_from(file: &mut File) -> io::Result<Tail> {
        let mut tail = Tail {
            start: file.seek(SeekFrom::End(0))?,
            ..Tail::default()
        };

        if let Some(at) = tail.start.checked_sub(ID3V1_LEN) {
            let id3v1 = read_at(file, at, ID3V1_LEN as usize)?;
            if id3v1.starts_with(b"TAG") {
                tail.start = at;
                tail.id3v1 = id3v1;
            }
        }

        let Some(footer_at) = tail.start.checked_sub(FRAME_LEN as u64) else {
            return Ok(tail);
        };
        let footer = read_at(file, footer_at, FRAME_LEN)?;
        if !footer.starts_with(PREAMBLE) {
            return Ok(tail);
        }

        // The size counts the items and the footer, never the header.
        let size = word(&footer, 12) as usize;
        let first = (tail.start)
            .checked_sub(size as u64)
            .filter(|_| (FRAME_LEN..=MAX_LEN).contains(&size))
            .ok_or_else(|| malformed("size"))?;
        let body = read_at(file, first, size - FRAME_LEN)?;
        tail.items = parse_items(&body, word(&footer, 16))?;

        tail.start = match first.checked_sub(FRAME_LEN as u64) {
            Some(at) if read_at(file, at, FRAME_LEN)?.starts_with(PREAMBLE) => at,
            _ => first,
        };
        Ok(tail)
    }

    /// Replaces everything behind the audio with this. A tag without items isn't written at all.
    pub fn write(&self, file: &mut File) -> Result<(), String> {
        let bytes = self.encode()?;
        file.set_len(self.start)
            .and_then(|()| file.seek(SeekFrom::Start(self.start)))
            .and_then(|_| file.write_all(&bytes))
            .map_err(|e| format!("write: {e}"))
    }

    fn encode(&self) -> Result<Vec<u8>, String> {
        let mut body = Vec::new();
        for item in &self.items {
            if !valid_key(&item.key) {
                return Err(format!("an APE tag can't hold a key like {:?}", item.key));
            }
            body.extend((item.value.len() as u32).to_le_bytes());
            body.extend(item.flags.to_le_bytes());
            body.extend(item.key.as_bytes());
            body.push(0);
            body.extend(&item.value);
        }

        let mut out = Vec::new();
        if !self.items.is_empty() {
            let size = body.len() + FRAME_LEN;
            if size > MAX_LEN {
                return Err("the APE tag would be larger than WavPack reads".into());
            }

            let frame = |flags: u32| {
                let mut frame = PREAMBLE.to_vec();
                for word in [VERSION, size as u32, self.items.len() as u32, flags] {
                    frame.extend(word.to_le_bytes());
                }
                frame.resize(FRAME_LEN, 0);
                frame
            };
            out.extend(frame(HAS_HEADER | IS_HEADER));
            out.append(&mut body);
            out.extend(frame(HAS_HEADER));
        }
        out.extend(&self.id3v1);
        Ok(out)
    }
}

fn parse_items(body: &[u8], count: u32) -> io::Result<Vec<Item>> {
    let mut items = Vec::new();
    let mut rest = body;
    for _ in 0..count {
        let (head, after) = (rest.split_at_checked(8)).ok_or_else(|| malformed("item"))?;
        let nul = after.iter().position(|byte| *byte == 0);
        let nul = nul.ok_or_else(|| malformed("key"))?;
        let key = std::str::from_utf8(&after[..nul]).map_err(|_| malformed("key"))?;
        let (value, next) = after[nul + 1..]
            .split_at_checked(word(head, 0) as usize)
            .ok_or_else(|| malformed("value"))?;

        items.push(Item {
            key: key.to_string(),
            value: value.to_vec(),
            flags: word(head, 4),
        });
        rest = next;
    }

    // A count that's too low would drop the items past it on the next save.
    if !rest.is_empty() {
        return Err(malformed("item count"));
    }
    Ok(items)
}

/// The keys the format allows: 2 to 255 printable ASCII characters, and none of four names that
/// would read as another tag's magic.
fn valid_key(key: &str) -> bool {
    (2..=255).contains(&key.len())
        && key.bytes().all(|byte| (0x20..0x7f).contains(&byte))
        && !["ID3", "TAG", "OggS", "MP+"]
            .iter()
            .any(|taken| taken.eq_ignore_ascii_case(key))
}

fn read_at(file: &mut File, at: u64, len: usize) -> io::Result<Vec<u8>> {
    let mut out = vec![0; len];
    file.seek(SeekFrom::Start(at))?;
    file.read_exact(&mut out)?;
    Ok(out)
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn malformed(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("malformed {what}"))
}
