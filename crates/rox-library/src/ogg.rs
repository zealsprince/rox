//! An Ogg page walk for the Opus tag writer, which can't trust raw bytes: lofty renumbers every page.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

const CONTINUED: u8 = 0x01;
const BOS: u8 = 0x02;
const EOS: u8 = 0x04;

const CRC_TABLE: [u32; 256] = crc_table();

const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut r = (i as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            r = if r & 0x8000_0000 != 0 {
                (r << 1) ^ 0x04c1_1db7
            } else {
                r << 1
            };
            bit += 1;
        }
        table[i] = r;
        i += 1;
    }
    table
}

/// Ogg's CRC: polynomial 0x04c11db7, no reflection, zero start, no final xor.
pub(crate) fn crc(bytes: &[u8]) -> u32 {
    crc_update(0, bytes)
}

fn crc_update(crc: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(crc, |crc, &b| {
        (crc << 8) ^ CRC_TABLE[usize::from((crc >> 24) as u8 ^ b)]
    })
}

struct Page {
    flags: u8,
    granule: u64,
    serial: u32,
    sequence: u32,
    checksum_ok: bool,
    segments: Vec<u8>,
    body: Vec<u8>,
}

fn fill(reader: &mut impl Read, buf: &mut [u8]) -> Result<usize, String> {
    let mut got = 0;
    while got < buf.len() {
        match reader.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(format!("a read error ({e})")),
        }
    }
    Ok(got)
}

fn read_page(reader: &mut impl Read) -> Result<Option<Page>, String> {
    let mut header = [0u8; 27];
    match fill(reader, &mut header)? {
        0 => return Ok(None),
        27 => {}
        _ => return Err("a page cut off at the end of the file".into()),
    }
    if &header[..4] != b"OggS" {
        return Err("bytes that aren't an Ogg page".into());
    }
    if header[4] != 0 {
        return Err("an unknown Ogg page version".into());
    }

    let mut segments = vec![0u8; usize::from(header[26])];
    let mut body = Vec::new();
    if fill(reader, &mut segments)? == segments.len() {
        body.resize(segments.iter().map(|&s| usize::from(s)).sum(), 0);
    } else {
        return Err("a page cut off at the end of the file".into());
    }
    if fill(reader, &mut body)? != body.len() {
        return Err("a page cut off at the end of the file".into());
    }

    let stored = u32::from_le_bytes(header[22..26].try_into().unwrap());
    header[22..26].fill(0);
    let computed = crc_update(crc_update(crc(&header), &segments), &body);

    Ok(Some(Page {
        flags: header[5],
        granule: u64::from_le_bytes(header[6..14].try_into().unwrap()),
        serial: u32::from_le_bytes(header[14..18].try_into().unwrap()),
        sequence: u32::from_le_bytes(header[18..22].try_into().unwrap()),
        checksum_ok: computed == stored,
        segments,
        body,
    }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Audio {
    packets: u64,
    packet_hash: Fnv,
    pages: u64,
    granule_hash: Fnv,
    ended: bool,
}

pub(crate) struct Stream {
    pub head: Vec<u8>,
    pub tags: Vec<u8>,
    audio: Audio,
    problem: Option<String>,
}

impl Stream {
    pub fn read(path: &Path) -> Result<Stream, String> {
        let file = File::open(path).map_err(|e| format!("open: {e}"))?;
        let mut reader = BufReader::with_capacity(64 * 1024, file);
        let mut stream = Stream {
            head: Vec::new(),
            tags: Vec::new(),
            audio: Audio::default(),
            problem: None,
        };
        stream.problem = stream.walk(&mut reader).err();
        Ok(stream)
    }

    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    pub fn same_audio(&self, after: &Stream) -> Result<(), String> {
        if self.head != after.head {
            return Err("OpusHead changed across the write".into());
        }

        let (a, b) = (&self.audio, &after.audio);
        if (a.packets, a.packet_hash) != (b.packets, b.packet_hash) {
            return Err(format!(
                "audio packets changed across the write: {} in, {} out",
                a.packets, b.packets
            ));
        }
        if (a.pages, a.granule_hash) != (b.pages, b.granule_hash) {
            return Err("granule positions changed across the write".into());
        }
        if a.ended != b.ended {
            return Err("the end-of-stream flag changed across the write".into());
        }
        Ok(())
    }

    fn walk(&mut self, reader: &mut impl Read) -> Result<(), String> {
        let mut serial = None;
        let mut expected_sequence = None;
        let mut packet: Vec<u8> = Vec::new();
        let mut done = 0u64;

        while let Some(page) = read_page(reader)? {
            let first = serial.is_none();
            if *serial.get_or_insert(page.serial) != page.serial
                || (!first && page.flags & BOS != 0)
            {
                return Err("more than one logical stream".into());
            }
            if first && page.flags & BOS == 0 {
                return Err("a first page that doesn't open a stream".into());
            }
            if self.audio.ended {
                return Err("pages after the end of the stream".into());
            }
            if expected_sequence.is_some_and(|n| n != page.sequence) {
                return Err("a gap in the page sequence".into());
            }
            expected_sequence = Some(page.sequence.wrapping_add(1));
            if !page.checksum_ok {
                return Err("a page that fails its checksum".into());
            }
            if (page.flags & CONTINUED != 0) != !packet.is_empty() {
                return Err("a page that breaks a packet across pages wrongly".into());
            }

            let audio_page = done >= 2;
            let mut offset = 0;
            for (i, &lace) in page.segments.iter().enumerate() {
                let end = offset + usize::from(lace);
                packet.extend_from_slice(&page.body[offset..end]);
                offset = end;
                if lace == 255 {
                    continue;
                }

                self.finish(done, std::mem::take(&mut packet));
                done += 1;
                // RFC 7845: audio starts on a fresh page, and lofty drops whatever follows the tags.
                if done == 2 && i + 1 != page.segments.len() {
                    return Err("audio on the last page of the tags".into());
                }
            }

            if audio_page {
                let audio = &mut self.audio;
                audio.pages += 1;
                audio.granule_hash.feed(&page.granule.to_le_bytes());
                audio.granule_hash.feed(&[page.flags & EOS]);
                audio.granule_hash.feed(&done.to_le_bytes());
            }
            self.audio.ended |= page.flags & EOS != 0;
        }

        if !packet.is_empty() {
            self.audio.packet_hash.feed(&packet);
        }
        if done < 2 || !self.head.starts_with(b"OpusHead") || !self.tags.starts_with(b"OpusTags") {
            return Err("no Opus header packets".into());
        }
        Ok(())
    }

    fn finish(&mut self, index: u64, packet: Vec<u8>) {
        match index {
            0 => self.head = packet,
            1 => self.tags = packet,
            _ => {
                let audio = &mut self.audio;
                audio.packets += 1;
                audio.packet_hash.feed(&(packet.len() as u64).to_le_bytes());
                audio.packet_hash.feed(&packet);
            }
        }
    }
}

pub(crate) struct Comments<'a> {
    pub vendor: &'a [u8],
    pub items: Vec<&'a [u8]>,
    pub trailing: &'a [u8],
}

pub(crate) fn comments(tags: &[u8]) -> Option<Comments<'_>> {
    fn length(rest: &mut &[u8]) -> Option<usize> {
        let (head, tail) = rest.split_first_chunk::<4>()?;
        *rest = tail;
        usize::try_from(u32::from_le_bytes(*head)).ok()
    }

    fn take<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
        let len = length(rest)?;
        if len > rest.len() {
            return None;
        }
        let (head, tail) = rest.split_at(len);
        *rest = tail;
        Some(head)
    }

    let mut rest = tags.strip_prefix(b"OpusTags")?;
    let vendor = take(&mut rest)?;
    let count = length(&mut rest)?;

    let mut items = Vec::new();
    for _ in 0..count {
        items.push(take(&mut rest)?);
    }
    Some(Comments {
        vendor,
        items,
        trailing: rest,
    })
}

pub(crate) fn split_comment(item: &[u8]) -> Option<(&[u8], &[u8])> {
    let at = item.iter().position(|&b| b == b'=')?;
    Some((&item[..at], &item[at + 1..]))
}
