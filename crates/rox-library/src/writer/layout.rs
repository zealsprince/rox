use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use lofty::file::FileType;

use crate::art;

/// lofty re-detects the format mid-save and gives up after 1024 junk bytes, breaking every write.
pub(super) fn fold_tag_gap(file: &mut fs::File) -> Result<(), String> {
    let Some(gap) = crate::tag_source::tag_gap(file).map_err(|e| format!("gap scan: {e}"))? else {
        return Ok(());
    };
    if gap.junk == 0 || !gap.sync {
        return Ok(());
    }
    let grown = u64::from(gap.size) + gap.junk;
    if grown >= 1 << 28 {
        return Ok(());
    }
    file.seek(SeekFrom::Start(6))
        .and_then(|_| file.write_all(&art::synchsafe_encode(grown as u32)))
        .map_err(|e| format!("fold junk: {e}"))
}

pub(super) fn audio_span(path: &Path, kind: FileType) -> Result<Vec<(u64, u64)>, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("open: {e}"))?;
    let len = file.metadata().map_err(|e| format!("stat: {e}"))?.len();
    match kind {
        FileType::Mpeg => {
            let mut start = leading_id3_len(&mut file)?;
            file.seek(SeekFrom::Start(start.min(len)))
                .map_err(|e| format!("seek: {e}"))?;
            let (junk, sync) =
                crate::tag_source::scan_to_sync(&mut file, crate::tag_source::GAP_SCAN_CAP)
                    .map_err(|e| format!("read: {e}"))?;
            if sync {
                start += junk;
            }
            let mut end = len;
            if end >= start + 128 {
                let mut magic = [0u8; 3];
                file.seek(SeekFrom::Start(end - 128))
                    .and_then(|_| file.read_exact(&mut magic))
                    .map_err(|e| format!("read: {e}"))?;
                if &magic == b"TAG" {
                    end -= 128;
                }
            }
            if end >= start + 32 {
                let mut footer = [0u8; 32];
                file.seek(SeekFrom::Start(end - 32))
                    .and_then(|_| file.read_exact(&mut footer))
                    .map_err(|e| format!("read: {e}"))?;
                if &footer[..8] == b"APETAGEX" {
                    let size = u32::from_le_bytes(footer[12..16].try_into().unwrap()) as u64;
                    let flags = u32::from_le_bytes(footer[20..24].try_into().unwrap());
                    let header = if flags & (1 << 31) != 0 { 32 } else { 0 };
                    end = end.saturating_sub(size + header);
                }
            }
            Ok(vec![(start.min(len), end.max(start.min(len)))])
        }
        FileType::Flac => {
            let start = leading_id3_len(&mut file)?;
            let mut magic = [0u8; 4];
            file.seek(SeekFrom::Start(start))
                .and_then(|_| file.read_exact(&mut magic))
                .map_err(|e| format!("read: {e}"))?;
            if &magic != b"fLaC" {
                return Err("not a flac stream".into());
            }
            let mut pos = start + 4;
            loop {
                let mut block = [0u8; 4];
                file.seek(SeekFrom::Start(pos))
                    .and_then(|_| file.read_exact(&mut block))
                    .map_err(|e| format!("read: {e}"))?;
                let size = u32::from_be_bytes([0, block[1], block[2], block[3]]) as u64;
                pos += 4 + size;
                if block[0] & 0x80 != 0 {
                    break;
                }
            }
            Ok(vec![(pos.min(len), len)])
        }
        FileType::Mp4 => {
            let spans = crate::mp4::stream_spans(path)
                .ok_or_else(|| format!("no mp4 audio to hash: {}", path.display()))?;
            Ok(spans
                .into_iter()
                .map(|span| (span.start.min(len), span.end.min(len)))
                .collect())
        }
        FileType::WavPack | FileType::Ape | FileType::Mpc => {
            Ok(vec![(0, crate::ape::Tail::read(path)?.start)])
        }
        _ => unreachable!("file_type only passes writable formats"),
    }
}

/// How many bytes an ID3v2 tag at the start of the file takes, footer included, or 0.
pub(super) fn leading_id3_len(file: &mut fs::File) -> Result<u64, String> {
    let mut header = [0u8; 10];
    file.seek(SeekFrom::Start(0))
        .map_err(|e| format!("seek: {e}"))?;
    if file.read_exact(&mut header).is_err() || &header[..3] != b"ID3" {
        return Ok(0);
    }

    let size = art::synchsafe(&header[6..10]).ok_or("malformed ID3v2 size")? as u64;
    let footer = if header[5] & 0x10 != 0 { 10 } else { 0 };
    Ok(10 + size + footer)
}

/// Reads `spans` of a file as one run of bytes.
struct Spans {
    file: fs::File,
    spans: std::vec::IntoIter<(u64, u64)>,
    left: u64,
}

impl Spans {
    fn open(path: &Path, spans: Vec<(u64, u64)>) -> Result<Self, String> {
        Ok(Spans {
            file: fs::File::open(path).map_err(|e| format!("open: {e}"))?,
            spans: spans.into_iter(),
            left: 0,
        })
    }

    /// Fills `buf`, short only at the end of the last span or of the file.
    fn fill(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        let mut filled = 0;
        while filled < buf.len() {
            if self.left == 0 {
                let Some((start, end)) = self.spans.next() else {
                    break;
                };
                self.file
                    .seek(SeekFrom::Start(start))
                    .map_err(|e| format!("seek: {e}"))?;
                self.left = end.saturating_sub(start);
                continue;
            }

            let want = self.left.min((buf.len() - filled) as u64) as usize;
            let got = match self.file.read(&mut buf[filled..filled + want]) {
                Ok(got) => got,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(format!("read: {e}")),
            };
            if got == 0 {
                self.left = 0;
                continue;
            }

            filled += got;
            self.left -= got as u64;
        }

        Ok(filled)
    }
}

/// Whether two files have the same bytes in their spans, however those are split up.
pub(super) fn same_audio(
    (a, a_spans): (&Path, Vec<(u64, u64)>),
    (b, b_spans): (&Path, Vec<(u64, u64)>),
) -> Result<bool, String> {
    const CHUNK: usize = 256 * 1024;

    let (mut a, mut b) = (Spans::open(a, a_spans)?, Spans::open(b, b_spans)?);
    let (mut a_buf, mut b_buf) = (vec![0u8; CHUNK], vec![0u8; CHUNK]);
    loop {
        let (a_len, b_len) = (a.fill(&mut a_buf)?, b.fill(&mut b_buf)?);
        if a_buf[..a_len] != b_buf[..b_len] {
            return Ok(false);
        }
        if a_len == 0 {
            return Ok(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_is_the_same_whatever_its_place_and_not_with_a_byte_changed() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            fs::write(&path, bytes).unwrap();
            path
        };
        let audio: Vec<u8> = (0..600_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let len = audio.len() as u64;

        let whole = file("whole", &audio);
        let moved = file("moved", &[b"header".as_slice(), &audio].concat());
        let split = file(
            "split",
            &[&audio[..1000], b"gap".as_slice(), &audio[1000..]].concat(),
        );
        let same = |path: &Path, spans| same_audio((&whole, vec![(0, len)]), (path, spans));

        assert!(same(&moved, vec![(6, len + 6)]).unwrap());
        assert!(same(&split, vec![(0, 1000), (1003, len + 3)]).unwrap());
        assert!(!same(&moved, vec![(6, len + 5)]).unwrap(), "a byte short");
        assert!(!same(&whole, vec![]).unwrap());

        let mut changed = audio.clone();
        changed[599_999] ^= 0x80;
        let changed = file("changed", &changed);
        assert!(!same(&changed, vec![(0, len)]).unwrap());
    }
}
