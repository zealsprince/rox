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

pub(super) fn hash_span(path: &Path, spans: Vec<(u64, u64)>) -> Result<u64, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("open: {e}"))?;
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut buf = [0u8; 64 * 1024];
    for (start, end) in spans {
        file.seek(SeekFrom::Start(start))
            .map_err(|e| format!("seek: {e}"))?;
        let mut remaining = end.saturating_sub(start);
        while remaining > 0 {
            let want = remaining.min(buf.len() as u64) as usize;
            let got = file
                .read(&mut buf[..want])
                .map_err(|e| format!("read: {e}"))?;
            if got == 0 {
                break;
            }
            for &b in &buf[..got] {
                hash = (hash ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
            }
            remaining -= got as u64;
        }
    }
    Ok(hash)
}
