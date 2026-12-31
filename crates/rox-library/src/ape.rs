//! The APEv2 tag at the end of a WavPack, a Monkey's Audio or a Musepack file. lofty reads one, but
//! its generic tag drops the covers and a few keys taggers use, and its writer holds the whole file
//! in memory to save it.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use encoding_rs::{Encoding, UTF_8};
use lofty::ape::{APE_PICTURE_TYPES, ApeFile, ApeItem, ApeTag};
use lofty::config::ParseOptions;
use lofty::file::{AudioFile, FileType, TaggedFile, TaggedFileExt};
use lofty::id3::v2::{Frame, Id3v2Tag};
use lofty::musepack::MpcFile;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::{ItemKey, ItemValue, Tag, TagItem, TagType};
use lofty::wavpack::WavPackFile;

use crate::replaygain::ReplayGain;
use crate::{alphabet, art, rating};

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
const LOCATOR: u32 = 0b100;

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

/// A file that keeps its tags in an APE one, with the tag from `generic` in place of all that lofty
/// found, and the tag as stored. In a file that has none, that's what its other tags say.
pub(crate) fn read_file<R: Read + Seek>(
    reader: &mut R,
    kind: FileType,
    mut opts: ParseOptions,
) -> lofty::error::Result<(TaggedFile, Option<ApeTag>)> {
    let tail = Tail::read_from(reader).ok();
    let mut tag = tail.as_ref().filter(|tail| tail.found).map(Tail::tag);

    let mut read = |opts, without| -> lofty::error::Result<_> {
        let mut view = View::new(reader, without)?;
        Ok(match kind {
            FileType::Ape => {
                let file = ApeFile::read_from(&mut view, opts)?;
                let custom = file.id3v2().map(custom).unwrap_or_default();
                (file.ape().cloned(), custom, TaggedFile::from(file))
            }
            FileType::Mpc => {
                let file = MpcFile::read_from(&mut view, opts)?;
                let custom = file.id3v2().map(custom).unwrap_or_default();
                (file.ape().cloned(), custom, TaggedFile::from(file))
            }
            _ => {
                let file = WavPackFile::read_from(&mut view, opts)?;
                (file.ape().cloned(), Vec::new(), TaggedFile::from(file))
            }
        })
    };
    let (theirs, custom, mut file) = match read(opts, 0) {
        // lofty gives the whole file up over one text that isn't UTF-8.
        Err(_) if tag.is_some() => read(opts.read_tags(false), 0)?,
        // Or over a damaged tag, which nobody would look for without its footer.
        Err(_) if tail.is_none() => read(opts.read_tags(false), FRAME_LEN as u64 + ID3V1_LEN)?,
        read => read?,
    };
    tag = tag.or(theirs);
    if let Some(tag) = &tag {
        // The cover or the gain of another tag would show where this one has none.
        file.clear();
        file.insert_tag(generic(tag.clone()));
    } else {
        // An ID3v2 tag in front says more than the ID3v1 behind.
        if file.contains_tag_type(TagType::Id3v2) {
            file.remove(TagType::Id3v1);
        }
        tag = file.first_tag().map(|tag| converted(tag, custom));
    }
    Ok((file, tag))
}

/// The fields of an ID3v2 tag that lofty's generic one leaves out, or that an APE tag has no key
/// for: those a listener named.
fn custom(tag: &Id3v2Tag) -> Vec<ApeItem> {
    let fields = tag.into_iter().filter_map(|frame| match frame {
        Frame::UserText(field) => Some((&*field.description, &*field.content)),
        _ => None,
    });
    let unnamed = |key: &str| {
        let known = ItemKey::from_key(TagType::Id3v2, key);
        known.and_then(key_for).is_none() && valid_key(key)
    };
    fields
        .filter(|(key, _)| unnamed(key))
        .filter_map(|(key, value)| {
            ApeItem::new(key.to_string(), ItemValue::Text(value.to_string())).ok()
        })
        .collect()
}

/// What a tag of another kind says, as an APE one.
fn converted(other: &Tag, custom: Vec<ApeItem>) -> ApeTag {
    let mut other = other.clone();
    // iTunes keeps numbers of its own in comments, and tells them apart by a description.
    other.retain(|item| item.key() != ItemKey::Comment || item.description().is_empty());
    let mut tag = ApeTag::from(other.clone());
    for item in other.items() {
        let extra = EXTRA_KEYS.iter().find(|(_, key)| *key == item.key());
        let (Some((key, _)), ItemValue::Text(text)) = (extra, item.value()) else {
            continue;
        };
        let value = match item.key() {
            // An ID3v2 one also names the program and counts the plays.
            ItemKey::Popularimeter => match rating::parse_popm_text(text).map(rating::stars) {
                Some(stars @ 1..) => stars.to_string(),
                _ => continue,
            },
            _ => text.clone(),
        };
        if let Ok(item) = ApeItem::new(key.to_string(), ItemValue::Text(value)) {
            tag.push(item);
        }
    }
    for item in custom {
        if tag.get(item.key()).is_none() {
            tag.insert(item);
        }
    }
    tag
}

/// Whether it's a Monkey's Audio or a Musepack file. lofty takes one behind two ID3v2 tags for an
/// MP3.
pub(crate) fn kind_of(path: &Path) -> Option<FileType> {
    let mut file = File::open(path).ok()?;
    let (.., magic) = front(&mut file).ok()?;
    match &magic[..] {
        b"MAC " | b"MACF" => Some(FileType::Ape),
        b"MPCK" | [b'M', b'P', b'+', _] => Some(FileType::Mpc),
        _ => None,
    }
}

/// Whether it's a Musepack file from before version 7. Those have no magic, only their version in
/// the first bits, and lofty can take one for an MP3.
pub(crate) fn is_old_musepack(path: &Path) -> bool {
    // Asked of every MP3 in a scan, and an open is a round trip on a share.
    if FileType::from_path(path) != Some(FileType::Mpc) {
        return false;
    }

    let head = File::open(path).ok();
    let head = head.and_then(|mut file| front(&mut file).ok());
    head.is_some_and(|(.., head)| {
        let head = head.try_into().map(u32::from_le_bytes);
        head.is_ok_and(|head| (4..=6).contains(&(head >> 11 & 0x3ff)))
    })
}

/// The gain in the header of a Musepack file, where its own tools put it.
pub(crate) fn musepack_gain(reader: &mut (impl Read + Seek)) -> Option<ReplayGain> {
    let (_, at, magic) = front(reader).ok()?;
    let gain = if magic.starts_with(b"MP+") {
        let mut head = [0; 20];
        reader.seek(SeekFrom::Start(at)).ok()?;
        reader.read_exact(&mut head).ok()?;
        let word = |at| u16::from_le_bytes([head[at], head[at + 1]]);
        // lofty takes the hundredths of a dB for a number without a sign.
        let gain = |at| (word(at) != 0).then(|| f32::from(word(at) as i16) / 100.0);
        let peak = |at| (word(at) != 0).then(|| f32::from(word(at)) / 32_768.0);
        ReplayGain {
            track_db: gain(14),
            track_peak: peak(12),
            album_db: gain(18),
            album_peak: peak(16),
        }
    } else if magic == b"MPCK" {
        reader.seek(SeekFrom::Start(at + 4)).ok()?;
        let [title, title_peak, album, album_peak] = loudness(reader).ok()??;
        // How loud it is, against the level version 7 has its gain from.
        let db = |value: u16| (value != 0).then(|| f32::from(value) / 256.0);
        let gain = |value| db(value).map(|loud| 64.82 - loud);
        let peak = |value| db(value).map(|peak| 10f32.powf(peak / 20.0) / 32_768.0);
        ReplayGain {
            track_db: gain(title),
            track_peak: peak(title_peak),
            album_db: gain(album),
            album_peak: peak(album_peak),
        }
    } else {
        return None;
    };
    gain.any().then_some(gain)
}

/// How loud a version 8 file says its title is and its peak, then the same of its album. It says so
/// ahead of the audio, so this reads no further.
fn loudness(reader: &mut impl Read) -> io::Result<Option<[u16; 4]>> {
    const PACKETS_MAX: usize = 64;
    const PACKET_MAX: u64 = 1 << 20;

    for _ in 0..PACKETS_MAX {
        let mut key = [0; 2];
        reader.read_exact(&mut key)?;
        // The length counts the key and itself.
        let (mut len, mut own) = (0, 2);
        loop {
            let mut byte = [0];
            reader.read_exact(&mut byte)?;
            len = len << 7 | u64::from(byte[0] & 0x7f);
            own += 1;
            if byte[0] & 0x80 == 0 || own > 11 {
                break;
            }
        }
        let left = len.checked_sub(own).filter(|left| *left <= PACKET_MAX);
        let Some(left) = left.filter(|_| &key != b"AP" && &key != b"SE") else {
            break;
        };

        let mut body = Vec::new();
        reader.take(left).read_to_end(&mut body)?;
        if &key == b"RG" {
            let words = body.strip_prefix(&[1]).map(|body| body.as_chunks::<2>().0);
            let words = words.and_then(|words| words.first_chunk::<4>());
            return Ok(words.map(|words| words.map(u16::from_be_bytes)));
        }
    }
    Ok(None)
}

/// Where the last of the ID3v2 tags in front of a file starts, where the file itself does, and its
/// first four bytes.
fn front(file: &mut (impl Read + Seek)) -> io::Result<(u64, u64, Vec<u8>)> {
    let (mut tag, mut at) = (0, 0);
    let mut head = Vec::new();
    for _ in 0..8 {
        head.clear();
        file.seek(SeekFrom::Start(at))?;
        file.by_ref().take(10).read_to_end(&mut head)?;
        let [b'I', b'D', b'3', _, _, flags, size @ ..] = &head[..] else {
            break;
        };
        let size = (size.iter()).fold(0, |size, byte| size << 7 | u64::from(byte & 0x7f));
        tag = at;
        at += size + if flags & 0x10 != 0 { 20 } else { 10 };
    }
    head.truncate(4);
    Ok((tag, at, head))
}

/// A file as lofty 0.24 can take it: with one ID3v2 tag in front at most, the last. One of floats
/// starts with `MACF`, which lofty refuses though nothing else about it differs, so it reads
/// `MAC ` there.
struct View<'r, R> {
    inner: &'r mut R,
    start: u64,
    end: u64,
    /// Where the `F` is.
    float: Option<u64>,
}

impl<'r, R: Read + Seek> View<'r, R> {
    /// Leaves out that many bytes of the end.
    fn new(inner: &'r mut R, without: u64) -> io::Result<Self> {
        let (start, file, magic) = front(inner)?;
        let end = inner.seek(SeekFrom::End(0))?.saturating_sub(without);
        inner.seek(SeekFrom::Start(start))?;
        Ok(View {
            inner,
            start,
            end,
            float: (magic == b"MACF").then_some(file + 3),
        })
    }
}

impl<R: Read + Seek> Read for View<'_, R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let at = self.inner.stream_position()?;
        let left = self.end.saturating_sub(at);
        let read = self.inner.take(left).read(out)?;
        let float = self.float.and_then(|float| float.checked_sub(at));
        if let Some(byte) = float.and_then(|float| out[..read].get_mut(float as usize)) {
            *byte = b' ';
        }
        Ok(read)
    }
}

impl<R: Seek> Seek for View<'_, R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = self.inner.seek(match to {
            SeekFrom::Start(at) => SeekFrom::Start(self.start.saturating_add(at)),
            SeekFrom::End(by) => SeekFrom::Start(self.end.saturating_add_signed(by)),
            by => by,
        })?;
        Ok(at.saturating_sub(self.start))
    }
}

/// One item as stored.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub key: String,
    pub value: Vec<u8>,
    flags: u32,
    /// What its text is in, if it isn't UTF-8.
    encoding: &'static Encoding,
}

/// Whether they're stored the same, whatever the encoding was taken for.
impl PartialEq for Item {
    fn eq(&self, other: &Item) -> bool {
        (&self.key, &self.value, self.flags) == (&other.key, &other.value, other.flags)
    }
}

impl Item {
    pub fn text(key: &str, value: &str) -> Item {
        Item {
            key: key.to_string(),
            value: value.as_bytes().to_vec(),
            flags: 0,
            encoding: UTF_8,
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
            encoding: UTF_8,
        }
    }

    /// An item as lofty holds it.
    pub fn of(item: &ApeItem) -> Item {
        let (value, flags) = match item.value() {
            ItemValue::Text(text) => (text.as_bytes(), 0),
            ItemValue::Locator(text) => (text.as_bytes(), LOCATOR),
            ItemValue::Binary(value) => (&value[..], BINARY),
        };
        Item {
            key: item.key().to_string(),
            value: value.to_vec(),
            flags,
            encoding: UTF_8,
        }
    }

    pub fn as_text(&self) -> Option<String> {
        (self.flags & ITEM_TYPE == 0).then(|| self.decoded())
    }

    /// The value as text. Version 1 of the tag never asked for UTF-8 and ended each text with a
    /// NUL, and taggers got version 2 wrong.
    fn decoded(&self) -> String {
        let (text, _) = match self.unicode() {
            Some((encoding, at)) => encoding.decode_without_bom_handling(&self.value[at..]),
            None => self.encoding.decode_without_bom_handling(&self.value),
        };
        text.trim_end_matches('\0').to_string()
    }

    /// The encoding of a text that is Unicode, and where it starts, behind a byte order mark.
    fn unicode(&self) -> Option<(&'static Encoding, usize)> {
        let plain = std::str::from_utf8(&self.value).is_ok();
        Encoding::for_bom(&self.value).or(plain.then_some((UTF_8, 0)))
    }
}

/// Everything behind the audio.
#[derive(Debug, Default)]
pub(crate) struct Tail {
    /// Where the audio ends.
    pub start: u64,
    /// Whether there is an APE tag. One without items still hides those of other kinds, whose
    /// fields would come back if it went.
    pub found: bool,
    /// As stored, except that version 1 of the tag ended each text with a NUL and had no other type,
    /// not even for a cover. A write makes the tag version 2.
    pub items: Vec<Item>,
    /// An ID3v1 tag that follows the APE one, as stored.
    pub id3v1: Vec<u8>,
}

impl Tail {
    pub fn read(path: &Path) -> Result<Tail, String> {
        let mut file = File::open(path).map_err(|e| format!("open: {e}"))?;
        Self::read_from(&mut file).map_err(|e| format!("read the APE tag: {e}"))
    }

    fn read_from(file: &mut (impl Read + Seek)) -> io::Result<Tail> {
        let mut tail = Tail {
            start: file.seek(SeekFrom::End(0))?,
            ..Tail::default()
        };

        if let Some(at) = tail.start.checked_sub(ID3V1_LEN) {
            let id3v1 = read_at(file, at, ID3V1_LEN as usize)?;
            // `APETAGEX` holds these letters too, and so can an item.
            let ends_in_ape = id3v1[id3v1.len() - FRAME_LEN..].starts_with(PREAMBLE);
            if id3v1.starts_with(b"TAG") && !ends_in_ape {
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
        tail.found = true;
        tail.items = parse_items(&body, word(&footer, 16))?;
        if word(&footer, 8) < VERSION {
            for item in &mut tail.items {
                if cover_type(&item.key).is_some() {
                    item.flags = BINARY;
                } else {
                    // Its text had the encoding of the system, which nothing names, so what isn't
                    // UTF-8 is only guessed to show it, never to save it.
                    item.flags = 0;
                    let text = item.value.trim_suffix(&[0]).len();
                    item.value.truncate(text);
                }
            }
        }

        let texts = tail.items.iter_mut();
        let texts = texts.filter(|item| item.flags & BINARY == 0 && !item.value.is_ascii());
        let (known, mut foreign): (Vec<_>, Vec<_>) =
            texts.partition(|item| item.unicode().is_some());
        let known: Vec<String> = known.iter().map(|item| item.decoded()).collect();
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        let texts: Vec<&[u8]> = foreign.iter().map(|item| &item.value[..]).collect();
        let encodings = alphabet::guess(&texts, &known);
        for (item, encoding) in foreign.iter_mut().zip(encodings) {
            item.encoding = encoding;
        }

        tail.start = match first.checked_sub(FRAME_LEN as u64) {
            Some(at) if read_at(file, at, FRAME_LEN)?.starts_with(PREAMBLE) => at,
            _ => first,
        };
        Ok(tail)
    }

    /// What lofty would make of the items.
    fn tag(&self) -> ApeTag {
        let mut tag = ApeTag::default();
        for item in self.items.iter().filter(|item| !item.value.is_empty()) {
            let value = match item.flags & ITEM_TYPE {
                0 => ItemValue::Text(item.decoded()),
                BINARY => ItemValue::Binary(item.value.clone()),
                LOCATOR => ItemValue::Locator(item.decoded()),
                _ => continue,
            };
            if let Ok(item) = ApeItem::new(item.key.clone(), value) {
                tag.insert(item);
            }
        }
        tag
    }

    /// Replaces everything behind the audio with this.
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
            body.extend((item.value.len() as u32).to_le_bytes());
            body.extend(item.flags.to_le_bytes());
            body.extend(item.key.as_bytes());
            body.push(0);
            body.extend(&item.value);
        }

        let mut out = Vec::new();
        if self.found {
            let size = body.len() + FRAME_LEN;
            if size > MAX_LEN {
                return Err("the APE tag would be larger than players read".into());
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
            encoding: UTF_8,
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
/// would read as another tag's magic. Files hold others all the same.
pub(crate) fn valid_key(key: &str) -> bool {
    (2..=255).contains(&key.len())
        && key.bytes().all(|byte| (0x20..0x7f).contains(&byte))
        && !["ID3", "TAG", "OggS", "MP+"]
            .iter()
            .any(|taken| taken.eq_ignore_ascii_case(key))
}

fn read_at(file: &mut (impl Read + Seek), at: u64, len: usize) -> io::Result<Vec<u8>> {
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
