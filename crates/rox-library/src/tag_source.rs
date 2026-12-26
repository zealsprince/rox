//! Works around ID3v2 shapes lofty (through 0.24) misreads: double de-unsync, a stray null after a
//! UTF-16 terminator, and junk past 1024 bytes before the first MPEG frame.

use std::fs::File;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use lofty::config::ParseOptions;
use lofty::file::{AudioFile, FileType, TaggedFile};
use lofty::mpeg::MpegFile;

use crate::art::{synchsafe, synchsafe_encode};
use crate::writer::CLONE_SUFFIX;

const HEADER_UNSYNC: u8 = 0x80;
const HEADER_EXTENDED: u8 = 0x40;
const HEADER_FOOTER: u8 = 0x10;
const FRAME_UNSYNC: u8 = 0x02;
/// lofty's DEFAULT_MAX_JUNK_BYTES: past this a write can't find the audio.
const GAP_FLAG: u64 = 1024;

const ADTS_HEADER: usize = 7;
/// An ADTS frame's length field is 13 bits.
const ADTS_FRAME_MAX: u64 = 1 << 13;

pub(crate) const GAP_SCAN_CAP: u64 = 1 << 24;

pub(crate) enum TagSource {
    File(File),
    Patched(Cursor<Vec<u8>>),
}

impl Read for TagSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            TagSource::File(f) => f.read(buf),
            TagSource::Patched(c) => c.read(buf),
        }
    }
}

impl Seek for TagSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            TagSource::File(f) => f.seek(pos),
            TagSource::Patched(c) => c.seek(pos),
        }
    }
}

pub(crate) fn open(path: &Path) -> io::Result<TagSource> {
    let mut file = File::open(path)?;
    let mut header = [0u8; 10];
    if file.read_exact(&mut header).is_err()
        || &header[..3] != b"ID3"
        || !matches!(header[3], 3 | 4)
    {
        file.rewind()?;
        return Ok(TagSource::File(file));
    }
    let Some(size) = synchsafe(&header[6..10]) else {
        file.rewind()?;
        return Ok(TagSource::File(file));
    };
    let mut tag = vec![0u8; size as usize];
    if file.read_exact(&mut tag).is_err() {
        file.rewind()?;
        return Ok(TagSource::File(file));
    }

    let unsync =
        header[3] == 4 && header[5] & HEADER_UNSYNC != 0 && frames_flagged(header[5], &tag);
    let trimmed = trim_odd_utf16(header[3], header[5], &mut tag);
    if !unsync && !trimmed {
        file.rewind()?;
        return Ok(TagSource::File(file));
    }
    let mut buf = Vec::with_capacity(10 + tag.len());
    buf.extend_from_slice(&header);
    if unsync {
        buf[5] &= !HEADER_UNSYNC;
    }
    buf.extend_from_slice(&tag);
    file.read_to_end(&mut buf)?;
    Ok(TagSource::Patched(Cursor::new(buf)))
}

/// Where the MP3 starts in a WAV file that holds one: an MP3 behind a short envelope. The player
/// looks for the format in the first 16 kB, and so does this.
fn mp3_in_wave(file: &mut (impl Read + Seek)) -> io::Result<Option<u64>> {
    const WAVE_FORMAT_MPEGLAYER3: [u8; 2] = [0x55, 0x00];
    const FORMAT_WITHIN: u64 = 16 * 1024;
    const CHUNKS_MAX: usize = 64;

    file.rewind()?;
    let mut head = [0u8; 12];
    file.read_exact(&mut head)?;
    if !head.starts_with(b"RIFF") || !head.ends_with(b"WAVE") {
        return Ok(None);
    }

    let mut mp3 = false;
    for _ in 0..CHUNKS_MAX {
        let mut chunk = [0u8; 8];
        file.read_exact(&mut chunk)?;
        let [id @ .., a, b, c, d] = chunk;
        let len = u64::from(u32::from_le_bytes([a, b, c, d]));
        let start = file.stream_position()?;
        if !mp3 && start + 2 > FORMAT_WITHIN {
            break;
        }

        match &id {
            b"data" => return Ok(mp3.then_some(start)),
            b"fmt " => {
                let mut format = [0u8; 2];
                file.read_exact(&mut format)?;
                mp3 = format == WAVE_FORMAT_MPEGLAYER3;
            }
            _ => {}
        }

        // Chunks start on even offsets.
        file.seek(SeekFrom::Start(start + len + len % 2))?;
    }
    Ok(None)
}

/// The MP3 in a WAV file that holds one, as if there was no envelope: with its own length, and the
/// tags behind the audio. Leaves the file at its start.
pub(crate) fn read_mp3_in_wave(
    file: &mut (impl Read + Seek),
    opts: ParseOptions,
) -> Option<TaggedFile> {
    let start = mp3_in_wave(file).ok().flatten();
    let mp3 = start.and_then(|start| {
        let mut inside = Behind { file, start };
        inside.rewind().ok()?;
        MpegFile::read_from(&mut inside, opts).ok()
    });
    file.rewind().ok()?;
    mp3.map(TaggedFile::from)
}

/// A file from an offset on.
struct Behind<'f, F> {
    file: &'f mut F,
    start: u64,
}

impl<F: Read> Read for Behind<'_, F> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.file.read(out)
    }
}

impl<F: Seek> Seek for Behind<'_, F> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = self.file.seek(match to {
            SeekFrom::Start(at) => SeekFrom::Start(self.start.saturating_add(at)),
            by => by,
        })?;
        at.checked_sub(self.start)
            .ok_or_else(|| io::ErrorKind::InvalidInput.into())
    }
}

/// The file type lofty guessed, put right for an MP3 it took for AAC and an old Musepack file it
/// took for an MP3. It decides on the first two bytes that look like a frame sync, and audio cut
/// mid-frame can hold a pair that says AAC.
pub(crate) fn settled(path: &Path, guess: FileType) -> FileType {
    if matches!(guess, FileType::Mpeg | FileType::Aac) && crate::ape::is_old_musepack(path) {
        return FileType::Mpc;
    }
    let named_mp3 = path.file_name().is_some_and(|name| {
        let name = name.to_string_lossy();
        // A write verifies its clone, which is named after the file.
        let name = name.strip_suffix(CLONE_SUFFIX).unwrap_or(&name);

        Path::new(name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mp3"))
    });
    if guess != FileType::Aac || !named_mp3 {
        return guess;
    }

    match starts_adts(path) {
        Ok(false) => FileType::Mpeg,
        Ok(true) | Err(_) => guess,
    }
}

/// Whether the first sync past the tag opens a real AAC frame: its length leads to another one,
/// or to the end of the file.
fn starts_adts(path: &Path) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let mut header = [0u8; 10];
    file.read_exact(&mut header)?;

    let tag = match &header[..3] == b"ID3" {
        true => synchsafe(&header[6..10]).map_or(0, |size| 10 + u64::from(size)),
        false => 0,
    };
    file.seek(SeekFrom::Start(tag))?;

    let mut audio = Vec::new();
    file.take(GAP_FLAG + ADTS_FRAME_MAX + 2)
        .read_to_end(&mut audio)?;

    let Some(at) = audio
        .windows(2)
        .position(|pair| pair[0] == 0xFF && pair[1] & 0xE0 == 0xE0)
    else {
        return Ok(false);
    };
    let Some(&[_, sync, _, high, mid, low]) = audio.get(at..at + 6) else {
        return Ok(false);
    };
    if !adts_sync(sync) {
        return Ok(false);
    }

    let len = usize::from(high & 3) << 11 | usize::from(mid) << 3 | usize::from(low >> 5);
    let next = at + len;
    Ok(len >= ADTS_HEADER
        && match audio.get(next..next + 2) {
            Some(pair) => pair[0] == 0xFF && adts_sync(pair[1]),
            None => next == audio.len(),
        })
}

/// The second byte of an ADTS header: the rest of its sync, and a layer that's always 0.
fn adts_sync(byte: u8) -> bool {
    byte & 0xF6 == 0xF0
}

pub fn needs_repair(path: &Path) -> bool {
    needs_repair_inner(path).unwrap_or(false)
}

fn needs_repair_inner(path: &Path) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let mut header = [0u8; 10];
    if file.read_exact(&mut header).is_err()
        || &header[..3] != b"ID3"
        || !matches!(header[3], 3 | 4)
    {
        return Ok(false);
    }
    let Some(size) = synchsafe(&header[6..10]) else {
        return Ok(false);
    };
    let mut tag = vec![0u8; size as usize];
    if file.read_exact(&mut tag).is_err() {
        return Ok(false);
    }
    if header[3] == 4 && header[5] & HEADER_UNSYNC != 0 && frames_flagged(header[5], &tag) {
        return Ok(true);
    }
    if trim_odd_utf16(header[3], header[5], &mut tag) {
        return Ok(true);
    }
    Ok(tag_gap(&mut file)?.is_some_and(|gap| gap.junk > GAP_FLAG && gap.sync))
}

pub(crate) struct TagGap {
    pub size: u32,
    pub junk: u64,
    pub sync: bool,
}

pub(crate) fn tag_gap(file: &mut File) -> io::Result<Option<TagGap>> {
    let mut header = [0u8; 10];
    file.seek(SeekFrom::Start(0))?;
    if file.read_exact(&mut header).is_err()
        || &header[..3] != b"ID3"
        || !matches!(header[3], 3 | 4)
        || header[5] & HEADER_FOOTER != 0
    {
        return Ok(None);
    }
    let Some(size) = synchsafe(&header[6..10]) else {
        return Ok(None);
    };
    file.seek(SeekFrom::Start(10 + u64::from(size)))?;
    let (junk, sync) = scan_to_sync(file, GAP_SCAN_CAP)?;
    Ok(Some(TagGap { size, junk, sync }))
}

pub(crate) fn scan_to_sync(file: &mut File, cap: u64) -> io::Result<(u64, bool)> {
    let mut skipped = 0u64;
    let mut prev = 0u8;
    let mut buf = [0u8; 8192];
    while skipped < cap {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            if prev == 0xFF && b & 0xE0 == 0xE0 {
                return Ok((skipped - 1, true));
            }
            prev = b;
            skipped += 1;
        }
    }
    Ok((skipped, false))
}

fn frames_flagged(flags: u8, tag: &[u8]) -> bool {
    frames_flagged_inner(flags, tag).unwrap_or(false)
}

fn frames_flagged_inner(flags: u8, tag: &[u8]) -> Option<bool> {
    let mut pos = 0;

    if flags & HEADER_EXTENDED != 0 {
        pos = synchsafe(tag.get(..4)?)? as usize;
    }
    while pos + 10 <= tag.len() {
        let id = &tag[pos..pos + 4];
        if !id
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            break;
        }
        let fsize = synchsafe(&tag[pos + 4..pos + 8])? as usize;
        if tag[pos + 9] & FRAME_UNSYNC != 0 {
            return Some(true);
        }
        pos += 10 + fsize;
    }
    Some(false)
}

fn trim_odd_utf16(version: u8, flags: u8, tag: &mut [u8]) -> bool {
    if flags & HEADER_EXTENDED != 0 {
        return false;
    }
    let mut changed = false;
    let mut read = 0usize;
    let mut write = 0usize;
    while read + 10 <= tag.len() {
        if !tag[read..read + 4]
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            break;
        }
        let Some(fsize) = frame_size(version, &tag[read + 4..read + 8]) else {
            break;
        };
        let fsize = fsize as usize;
        if fsize == 0 || read + 10 + fsize > tag.len() {
            break;
        }
        let content = &tag[read + 10..read + 10 + fsize];

        let stray = tag[read] == b'T'
            && tag[read + 9] == 0
            && fsize >= 2
            && matches!(content[0], 0x01 | 0x02)
            && fsize.is_multiple_of(2)
            && content[fsize - 1] == 0x00;
        let new_size = if stray { fsize - 1 } else { fsize };
        if stray {
            changed = true;
            tag.copy_within(read..read + 4, write);
            let encoded = encode_frame_size(version, new_size as u32);
            tag[write + 4..write + 8].copy_from_slice(&encoded);
            tag.copy_within(read + 8..read + 10, write + 8);
            tag.copy_within(read + 10..read + 10 + new_size, write + 10);
        } else if write != read {
            tag.copy_within(read..read + 10 + fsize, write);
        }
        read += 10 + fsize;
        write += 10 + new_size;
    }
    if changed {
        tag[write..read].fill(0);
    }
    changed
}

fn frame_size(version: u8, bytes: &[u8]) -> Option<u32> {
    match version {
        4 => synchsafe(bytes),
        _ => Some(u32::from_be_bytes(bytes.try_into().ok()?)),
    }
}

fn encode_frame_size(version: u8, size: u32) -> [u8; 4] {
    match version {
        4 => synchsafe_encode(size),
        _ => size.to_be_bytes(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::config::ParsingMode;
    use lofty::file::AudioFile;
    use lofty::mpeg::MpegFile;
    use lofty::prelude::*;

    fn stuff(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for (i, b) in data.iter().enumerate() {
            out.push(*b);
            if *b == 0xFF && data.get(i + 1).is_some_and(|n| *n == 0x00 || *n >= 0xE0) {
                out.push(0x00);
            }
        }
        out
    }

    fn synch(n: u32) -> [u8; 4] {
        [
            (n >> 21) as u8 & 0x7F,
            (n >> 14) as u8 & 0x7F,
            (n >> 7) as u8 & 0x7F,
            n as u8 & 0x7F,
        ]
    }

    fn utf16_text_frame(id: &[u8; 4], text: &str) -> Vec<u8> {
        let mut body = vec![0x01];
        body.extend([0xFF, 0xFE]);
        for ch in text.encode_utf16() {
            body.extend(ch.to_le_bytes());
        }
        let stored = stuff(&body);
        let mut frame = id.to_vec();
        frame.extend(synch(stored.len() as u32 + 4));
        frame.extend([0x00, 0x03]);
        frame.extend(synch(body.len() as u32));
        frame.extend(&stored);
        frame
    }

    fn mpeg_audio() -> Vec<u8> {
        let mut frame = vec![0xFF, 0xFB, 0x90, 0x64];
        frame.extend(std::iter::repeat_n(0u8, 413));
        frame.repeat(4)
    }

    fn vide_noir_file(title: &str) -> Vec<u8> {
        let mut frames = utf16_text_frame(b"TIT2", title);
        frames.extend(utf16_text_frame(b"TPE1", "Lord Huron"));
        let mut file = b"ID3\x04\x00\x80".to_vec();
        file.extend(synch(frames.len() as u32));
        file.extend(&frames);
        file.extend(mpeg_audio());
        file
    }

    #[test]
    fn sanitiser_recovers_the_double_unsync_shape() {
        let opts = crate::parse_opts().parsing_mode(ParsingMode::Relaxed);
        let file = vide_noir_file("Back from the Edge");

        let mut raw = Cursor::new(file.clone());
        let mangled = MpegFile::read_from(&mut raw, opts)
            .ok()
            .and_then(|f| f.id3v2().and_then(|t| t.title().map(|s| s.into_owned())));
        assert_ne!(
            mangled.as_deref(),
            Some("Back from the Edge"),
            "the raw shape should not read the title back intact"
        );

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-tag-source-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("07 Back from the Edge.mp3");
        std::fs::write(&path, &file).unwrap();
        let mut source = open(&path).unwrap();
        let parsed = MpegFile::read_from(&mut source, opts).expect("the sanitised tag parses");
        std::fs::remove_dir_all(&dir).unwrap();

        let id3 = parsed.id3v2().expect("the tag survives");
        assert_eq!(id3.title().as_deref(), Some("Back from the Edge"));
        assert_eq!(id3.artist().as_deref(), Some("Lord Huron"));
    }

    #[test]
    fn needs_repair_flags_only_the_broken_shape() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-tag-source-needs-repair");
        std::fs::create_dir_all(&dir).unwrap();

        let broken = dir.join("broken.mp3");
        std::fs::write(&broken, vide_noir_file("Ends of the Earth")).unwrap();
        assert!(needs_repair(&broken), "the broken shape flags");

        let plain = dir.join("plain.mp3");
        std::fs::write(&plain, mpeg_audio()).unwrap();
        assert!(!needs_repair(&plain), "a plain file is left alone");

        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn v23_text_frame(id: &[u8; 4], text: &str, stray: bool) -> Vec<u8> {
        let mut body = vec![0x01];
        body.extend([0xFF, 0xFE]);
        for ch in text.encode_utf16() {
            body.extend(ch.to_le_bytes());
        }
        body.extend([0x00, 0x00]);
        if stray {
            body.push(0x00);
        }
        let mut frame = id.to_vec();
        frame.extend((body.len() as u32).to_be_bytes());
        frame.extend([0x00, 0x00]);
        frame.extend(&body);
        frame
    }

    fn v23_file(title: &str, stray: bool, gap: usize) -> Vec<u8> {
        let mut frames = v23_text_frame(b"TIT2", title, stray);
        frames.extend(v23_text_frame(b"TPE1", "Paris Texas", false));
        let mut file = b"ID3\x03\x00\x00".to_vec();
        file.extend(synch(frames.len() as u32));
        file.extend(&frames);
        file.extend(std::iter::repeat_n(0u8, gap));
        file.extend(mpeg_audio());
        file
    }

    #[test]
    fn sanitiser_trims_the_stray_utf16_null() {
        let opts = crate::parse_opts();
        let title = "Everybody's Safe Until\u{2026}";
        let file = v23_file(title, true, 0);

        let mut raw = Cursor::new(file.clone());
        assert!(
            MpegFile::read_from(&mut raw, opts).is_err(),
            "the raw shape should abort the tag read"
        );

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-tag-source-stray-null");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Everybody's Safe Until.mp3");
        std::fs::write(&path, &file).unwrap();
        assert!(needs_repair(&path), "the stray null flags for repair");
        let mut source = open(&path).unwrap();
        let parsed = MpegFile::read_from(&mut source, opts).expect("the sanitised tag parses");
        std::fs::remove_dir_all(&dir).unwrap();

        let id3 = parsed.id3v2().expect("the tag survives");
        assert_eq!(id3.title().as_deref(), Some(title));
        assert_eq!(id3.artist().as_deref(), Some("Paris Texas"));
    }

    #[test]
    fn healthy_v23_file_is_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-tag-source-healthy-v23");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("plain.mp3");
        std::fs::write(&path, v23_file("Closed Caption", false, 0)).unwrap();
        assert!(!needs_repair(&path), "a healthy tag is left alone");
        assert!(
            matches!(open(&path).unwrap(), TagSource::File(_)),
            "a healthy tag reads straight off the file"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn needs_repair_flags_only_the_deep_gap() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-tag-source-gap");
        std::fs::create_dir_all(&dir).unwrap();

        let deep = dir.join("deep.mp3");
        std::fs::write(&deep, v23_file("Fading", false, 1500)).unwrap();
        assert!(needs_repair(&deep), "a gap past the probe limit flags");

        let shallow = dir.join("shallow.mp3");
        std::fs::write(&shallow, v23_file("Fading", false, 500)).unwrap();
        assert!(!needs_repair(&shallow), "a tolerable gap is left alone");

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
