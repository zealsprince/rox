//! What a file says before its frames, and where each frame is.

use std::io::{Read, Seek, SeekFrom};

use crate::Error;

/// Earlier versions code and predict in ways of their own.
const MIN_VERSION: u16 = 3930;
/// The first with a descriptor in front of the header.
const DESCRIBED: u16 = 3980;
const MAX_VERSION: u16 = 3990;
/// On a few files of unknown origin, which are 3.99 in all but this. The SDK takes them too.
const ODD_VERSION: u16 = 4110;

/// How far the file may start behind an ID3v2 tag, or behind anything else.
const MAX_JUNK: usize = 1 << 20;
const DESCRIPTOR_LEN: usize = 52;
const HEADER_LEN: usize = 24;
const OLD_HEADER_LEN: usize = 32;
/// Of the original file's header, which sits in front of the frames.
const MAX_STORED_HEADER: u32 = 8 << 20;
const MAX_CHANNELS: u16 = 32;

const FLAG_8_BIT: u16 = 1 << 0;
const FLAG_PEAK_LEVEL: u16 = 1 << 2;
const FLAG_24_BIT: u16 = 1 << 3;
const FLAG_SEEK_ELEMENTS: u16 = 1 << 4;
const FLAG_NO_STORED_HEADER: u16 = 1 << 5;
const FLAG_FLOAT: u16 = 1 << 12;

/// How far behind the end of a frame decoding it can read. The range decoder is up to four bytes
/// ahead, one more in files of version 3.94, and the bytes come in words of four.
const READ_AHEAD: u64 = 8;

/// All that decoding a frame depends on besides its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub sample_rate: u32,
    pub channels: u16,
    /// 8, 16, 24 or 32.
    pub bits: u16,
    /// 32-bit floats, not integers.
    pub float: bool,
    pub level: Level,
    /// Times a thousand, so 3990 for 3.99.
    pub version: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Fast,
    Normal,
    High,
    ExtraHigh,
    Insane,
}

impl Level {
    const ALL: [Level; 5] = [
        Level::Fast,
        Level::Normal,
        Level::High,
        Level::ExtraHigh,
        Level::Insane,
    ];

    /// From the number files store, 1000 to 5000.
    pub fn new(number: u16) -> Result<Level, Error> {
        let mut levels = Self::ALL.into_iter();
        levels
            .find(|level| level.number() == number)
            .ok_or(Error::Unsupported("unknown compression level"))
    }

    pub fn number(self) -> u16 {
        (self as u16 + 1) * 1000
    }

    fn max_blocks(self) -> u32 {
        match self {
            Level::Insane => 10_000_000,
            _ => 1_000_000,
        }
    }
}

/// A block is one sample of each channel.
#[derive(Clone, Debug)]
pub struct Info {
    pub format: Format,
    /// Every frame holds as many but the last.
    pub blocks_per_frame: u32,
    last_blocks: u32,
    /// Where each frame starts, strictly increasing. Some can be past the end of a file cut short.
    offsets: Vec<u64>,
    /// Where the last frame ends in the file as it is, and where it would in a whole one.
    end: u64,
    whole_end: Option<u64>,
    file_len: u64,
}

/// Where a frame is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub offset: u64,
    /// Zero when the file ends before the frame.
    pub len: u64,
    /// How many of the first bytes belong to the frame before.
    pub skip: u8,
    pub blocks: u32,
    /// The file ends inside it, or may do: the old layout doesn't say how long the last frame is.
    pub cut: bool,
}

impl Info {
    /// Reads from the start of the file, wherever `reader` is.
    pub fn read(reader: &mut (impl Read + Seek)) -> Result<Info, Error> {
        let file_len = reader.seek(SeekFrom::End(0))?;
        let start = find(reader, file_len)?;

        let mut head = [0; 6];
        reader.seek(SeekFrom::Start(start))?;
        reader.read_exact(&mut head)?;
        let version = u16_at(&head, 4);
        let head = match version {
            DESCRIBED..=MAX_VERSION | ODD_VERSION => Head::described(reader, start)?,
            MIN_VERSION..DESCRIBED => Head::old(reader, start, version)?,
            _ => return Err(Error::Version(version)),
        };
        head.check()?;

        let frames_at = head.frames_at;
        if frames_at > file_len {
            return Err(Error::Truncated);
        }
        // The old layout doesn't say how long a whole file is.
        let whole_end = head
            .frame_bytes
            .map(|bytes| frames_at.saturating_add(bytes));

        reader.seek(SeekFrom::Start(head.table_at))?;
        let bounds = frames_at..whole_end.map_or(u64::MAX, |whole| whole.max(file_len));
        let offsets = read_table(reader, head.frames, start, bounds)?;

        let last = offsets.last().copied().unwrap_or(frames_at);
        let end = match whole_end {
            Some(whole) if whole > last => whole.min(file_len),
            // Not stated, or damaged. Tags do no harm at the end of the last frame's data.
            _ => file_len,
        };
        // Only the last frame can be as long, since the others end within 32 bits of their start.
        if end.saturating_sub(last) > i32::MAX as u64 {
            return Err(Error::Header("the last frame is too long"));
        }

        Ok(Info {
            format: head.format,
            blocks_per_frame: head.blocks_per_frame,
            last_blocks: head.last_blocks,
            offsets,
            end,
            whole_end,
            file_len,
        })
    }

    pub fn total_blocks(&self) -> u64 {
        match self.offsets.len() as u64 {
            0 => 0,
            frames => (frames - 1) * u64::from(self.blocks_per_frame) + u64::from(self.last_blocks),
        }
    }

    pub fn frame(&self, index: u32) -> Option<Span> {
        let at = index as usize;
        let start = *self.offsets.get(at)?;
        let next = self.offsets.get(at + 1).copied();

        let (whole, end) = match next {
            Some(next) => (Some(next), next.min(self.file_len)),
            None => (self.whole_end, self.end),
        };
        // Frames are read as 32-bit words counted from the first one.
        let skip = (start - self.offsets[0]) % 4;
        let offset = start - skip;
        Some(Span {
            offset,
            len: match start < end {
                true => (end + READ_AHEAD).min(self.file_len) - offset,
                false => 0,
            },
            skip: skip as u8,
            blocks: match next {
                Some(_) => self.blocks_per_frame,
                None => self.last_blocks,
            },
            // The last word of a frame can end behind the start of the next one.
            cut: whole.is_none_or(|whole| end < whole)
                || next.is_some_and(|next| self.file_len < next + READ_AHEAD),
        })
    }
}

/// The fields both layouts of the header share.
struct Head {
    format: Format,
    blocks_per_frame: u32,
    last_blocks: u32,
    frames: u32,
    table_at: u64,
    frames_at: u64,
    /// Not in the old layout.
    frame_bytes: Option<u64>,
}

impl Head {
    fn described(reader: &mut (impl Read + Seek), start: u64) -> Result<Head, Error> {
        let mut raw = [0; DESCRIPTOR_LEN];
        reader.seek(SeekFrom::Start(start))?;
        reader.read_exact(&mut raw)?;
        let version = u16_at(&raw, 4);
        let [descriptor_len, header_len, table_len, stored_len] =
            [8, 12, 16, 20].map(|at| u32_at(&raw, at));
        let frame_bytes = u64::from(u32_at(&raw, 24)) | u64::from(u32_at(&raw, 28)) << 32;

        // Longer than known is a later addition. Shorter isn't an error for the SDK either.
        let header_at = start + u64::from(descriptor_len.max(DESCRIPTOR_LEN as u32));
        let table_at = header_at + u64::from(header_len.max(HEADER_LEN as u32));
        let mut raw = [0; HEADER_LEN];
        reader.seek(SeekFrom::Start(header_at))?;
        reader.read_exact(&mut raw)?;

        let flags = u16_at(&raw, 2);
        let stored = match flags & FLAG_NO_STORED_HEADER {
            0 if stored_len > MAX_STORED_HEADER => {
                return Err(Error::Header("the original header is too long"));
            }
            0 => stored_len,
            _ => 0,
        };
        let frames = u32_at(&raw, 12);
        if frames > table_len / 4 {
            return Err(Error::Header("the seek table is too short"));
        }

        Ok(Head {
            format: Format {
                sample_rate: u32_at(&raw, 20),
                channels: u16_at(&raw, 18),
                bits: u16_at(&raw, 16),
                float: flags & FLAG_FLOAT != 0,
                level: Level::new(u16_at(&raw, 0))?,
                version,
            },
            blocks_per_frame: u32_at(&raw, 4),
            last_blocks: u32_at(&raw, 8),
            frames,
            table_at,
            frames_at: table_at + u64::from(table_len / 4) * 4 + u64::from(stored),
            frame_bytes: Some(frame_bytes),
        })
    }

    fn old(reader: &mut (impl Read + Seek), start: u64, version: u16) -> Result<Head, Error> {
        let mut raw = [0; OLD_HEADER_LEN];
        reader.seek(SeekFrom::Start(start))?;
        reader.read_exact(&mut raw)?;
        let flags = u16_at(&raw, 8);
        let [stored_len, frames, last_blocks] = [16, 24, 28].map(|at| u32_at(&raw, at));

        let mut word = || -> Result<u32, Error> {
            let mut raw = [0; 4];
            reader.read_exact(&mut raw)?;
            Ok(u32::from_le_bytes(raw))
        };
        let mut at = start + OLD_HEADER_LEN as u64;
        if flags & FLAG_PEAK_LEVEL != 0 {
            word()?;
            at += 4;
        }
        let mut entries = frames;
        if flags & FLAG_SEEK_ELEMENTS != 0 {
            entries = word()?;
            at += 4;
        }
        if flags & FLAG_NO_STORED_HEADER == 0 {
            at += u64::from(stored_len);
        }
        if frames > entries {
            return Err(Error::Header("the seek table is too short"));
        }

        Ok(Head {
            format: Format {
                sample_rate: u32_at(&raw, 12),
                channels: u16_at(&raw, 10),
                bits: match flags {
                    _ if flags & FLAG_8_BIT != 0 => 8,
                    _ if flags & FLAG_24_BIT != 0 => 24,
                    _ => 16,
                },
                float: false,
                level: Level::new(u16_at(&raw, 6))?,
                version,
            },
            blocks_per_frame: if version >= 3950 { 294_912 } else { 73_728 },
            last_blocks,
            frames,
            table_at: at,
            frames_at: at + u64::from(entries) * 4,
            frame_bytes: None,
        })
    }

    fn check(&self) -> Result<(), Error> {
        let Format {
            sample_rate,
            channels,
            bits,
            float,
            level,
            version,
        } = self.format;
        if !(1..=MAX_CHANNELS).contains(&channels) {
            return Err(Error::Unsupported("channel count"));
        }
        if !matches!(bits, 8 | 16 | 24 | 32) || (float && bits != 32) {
            return Err(Error::Unsupported("bit depth"));
        }
        if sample_rate == 0 {
            return Err(Error::Header("no sample rate"));
        }
        if version < 3950 && level == Level::Insane {
            return Err(Error::Unsupported("unknown compression level"));
        }

        let sized = (1..=level.max_blocks()).contains(&self.blocks_per_frame)
            && self.last_blocks <= self.blocks_per_frame
            && (self.frames == 0 || self.last_blocks > 0);
        match sized {
            true => Ok(()),
            false => Err(Error::Header("the frame lengths make no sense")),
        }
    }
}

/// Finds where the file starts behind a few ID3v2 tags or other bytes.
fn find(reader: &mut (impl Read + Seek), file_len: u64) -> Result<u64, Error> {
    let mut window = Vec::new();
    let mut start = 0;
    for _ in 0..8 {
        window.clear();
        reader.seek(SeekFrom::Start(start))?;
        reader.by_ref().take(10).read_to_end(&mut window)?;
        if window.len() < 10 || !window.starts_with(b"ID3") {
            break;
        }
        let size = window[6..]
            .iter()
            .fold(0, |size, byte| size << 7 | u64::from(byte & 0x7f));
        let footer = window[5] & 0x10 != 0;
        start += size + if footer { 20 } else { 10 };
    }
    if start >= file_len {
        return Err(Error::NotApe);
    }

    window.clear();
    reader.seek(SeekFrom::Start(start))?;
    loop {
        let searched = window.len().saturating_sub(5);
        let left = MAX_JUNK + 6 - window.len();
        let read = reader
            .by_ref()
            .take(left.min(4096) as u64)
            .read_to_end(&mut window)?;
        if read == 0 {
            return Err(Error::NotApe);
        }
        // Text can hold the magic too, but not a version behind it.
        let found = window[searched..].windows(6).position(|head| {
            (head.starts_with(b"MAC ") || head.starts_with(b"MACF"))
                && (3000..=4999).contains(&u16_at(head, 4))
        });
        if let Some(at) = found {
            return Ok(start + (searched + at) as u64);
        }
    }
}

/// Where the frames start, all inside `bounds`.
fn read_table(
    reader: &mut impl Read,
    frames: u32,
    start: u64,
    bounds: std::ops::Range<u64>,
) -> Result<Vec<u64>, Error> {
    let mut offsets: Vec<u64> = Vec::new();
    let mut chunk = [0; 8192];
    let mut left = u64::from(frames) * 4;
    let (mut high, mut previous) = (0, 0);
    while left > 0 {
        let raw = &mut chunk[..left.min(8192) as usize];
        reader.read_exact(raw)?;
        left -= raw.len() as u64;
        for entry in raw.as_chunks().0 {
            // Entries are the low half of offsets that only go up.
            let low = u32::from_le_bytes(*entry);
            if low < previous {
                high += 1 << 32;
            }
            previous = low;

            let offset = start + high + u64::from(low);
            if !bounds.contains(&offset) || offsets.last() == Some(&offset) {
                return Err(Error::Header("the seek table makes no sense"));
            }
            offsets.push(offset);
        }
    }
    Ok(offsets)
}

fn u16_at(raw: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([raw[at], raw[at + 1]])
}

fn u32_at(raw: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]])
}
