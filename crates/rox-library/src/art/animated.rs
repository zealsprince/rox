//! Finds the moving cover beside an album's still one, and tells a moving picture from a still
//! by its headers. Nothing here decodes a frame.

use std::fs::File;
use std::io::{BufRead, BufReader, Cursor, Read, Seek};
use std::path::{Path, PathBuf};

use super::{ART_EXTENSIONS, ArtKind, GIF, extension_in, identity, rank, sniff};

const VIDEO_EXTENSIONS: &[&str] = &["mp4", "webm"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Moving {
    Webp,
    Png,
    Gif,
    Mp4,
    Webm,
}

impl Moving {
    /// Whether it takes a video decoder to play.
    pub fn is_video(self) -> bool {
        matches!(self, Moving::Mp4 | Moving::Webm)
    }
}

/// A moving cover as it was when it was found. Two are equal while the file is unchanged.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AnimatedCover {
    pub file: PathBuf,
    pub kind: Moving,
    pub mtime: i64,
    pub size: i64,
}

/// The moving cover for a track. The names and their rank are the still cover's, and at one name
/// a picture goes before a video, which needs a program rox doesn't ship. A folder of mixed
/// tracks can hold a picture for each, so a still named after the track is only outdone by a
/// moving one named the same way.
pub fn animated_cover(track: &Path) -> Option<AnimatedCover> {
    let entries = std::fs::read_dir(track.parent()?).ok()?;

    let mut found = Vec::new();
    let mut own_still = false;
    for entry in entries.flatten() {
        let file = entry.path();
        let named = extension_in(&file, ART_EXTENSIONS)
            || extension_in(&file, &[GIF])
            || extension_in(&file, VIDEO_EXTENSIONS);
        if !named {
            continue;
        }
        let Some(rank) = rank(&file, track, ArtKind::Front) else {
            continue;
        };
        if !crate::regular_file(&file) {
            continue;
        }

        match moving(&file) {
            Some(kind) => found.push((rank, kind, file)),
            None => own_still |= rank == 0 && !extension_in(&file, VIDEO_EXTENSIONS),
        }
    }

    let (rank, kind, file) = found.into_iter().min()?;
    if own_still && rank > 0 {
        return None;
    }

    let (mtime, size) = identity(&file);
    Some(AnimatedCover {
        file,
        kind,
        mtime,
        size,
    })
}

/// What a file moves as, by its content. None for a still, and for anything that isn't one of
/// the kinds rox plays, whatever its name says.
pub(super) fn moving(file: &Path) -> Option<Moving> {
    let mut source = BufReader::new(File::open(file).ok()?);
    let head = source.fill_buf().ok()?;

    match sniff(head) {
        Some("image/webp") => webp_moves(head).then_some(Moving::Webp),
        Some("image/png") => png_moves(&mut source)?.then_some(Moving::Png),
        Some("image/gif") => first_gif_image(&mut source)?.more.then_some(Moving::Gif),
        Some(_) => None,
        None if head.get(4..8) == Some(b"ftyp") => Some(Moving::Mp4),
        None if head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) => Some(Moving::Webm),
        None => None,
    }
}

fn webp_moves(head: &[u8]) -> bool {
    const ANIMATION: u8 = 0x02;

    head.get(12..16) == Some(b"VP8X") && head.get(20).is_some_and(|flags| flags & ANIMATION != 0)
}

/// An animated PNG says so in a chunk that comes before its picture.
fn png_moves(source: &mut (impl Read + Seek)) -> Option<bool> {
    let mut signature = [0u8; 8];
    source.read_exact(&mut signature).ok()?;

    loop {
        let mut head = [0u8; 8];
        source.read_exact(&mut head).ok()?;
        let length = u32::from_be_bytes(head[..4].try_into().ok()?);

        match &head[4..] {
            b"acTL" => {
                let mut frames = [0u8; 4];
                source.read_exact(&mut frames).ok()?;
                return Some(u32::from_be_bytes(frames) > 1);
            }

            b"IDAT" | b"IEND" => return Some(false),

            _ => source.seek_relative(i64::from(length) + 4).ok()?,
        }
    }
}

struct FirstImage {
    /// Where the first picture's data ends.
    end: u64,
    /// Whether another picture follows it.
    more: bool,
}

fn first_gif_image(source: &mut (impl Read + Seek)) -> Option<FirstImage> {
    let mut screen = [0u8; 13];
    source.read_exact(&mut screen).ok()?;
    skip_color_table(source, screen[10])?;

    let mut end = None;
    loop {
        let block = match (byte(source), end) {
            (Some(block), _) => block,
            (None, Some(end)) => return Some(FirstImage { end, more: false }),
            (None, None) => return None,
        };

        match (block, end) {
            (0x21, _) => {
                byte(source)?;
                skip_sub_blocks(source)?;
            }

            (0x2C, Some(end)) => return Some(FirstImage { end, more: true }),

            (0x2C, None) => {
                let mut place = [0u8; 9];
                source.read_exact(&mut place).ok()?;
                skip_color_table(source, place[8])?;

                byte(source)?;
                skip_sub_blocks(source)?;
                end = Some(source.stream_position().ok()?);
            }

            (_, Some(end)) => return Some(FirstImage { end, more: false }),

            (_, None) => return None,
        }
    }
}

fn byte(source: &mut impl Read) -> Option<u8> {
    let mut one = [0u8; 1];
    source.read_exact(&mut one).ok()?;
    Some(one[0])
}

fn skip_color_table(source: &mut impl Seek, flags: u8) -> Option<()> {
    if flags & 0x80 == 0 {
        return Some(());
    }

    source.seek_relative(3 << ((flags & 0x07) + 1)).ok()
}

/// Read rather than sought past: a seek beyond the end succeeds, and a cut-off file would pass
/// for a whole one.
fn skip_sub_blocks(source: &mut impl Read) -> Option<()> {
    let mut block = [0u8; 255];
    loop {
        match byte(source)? {
            0 => return Some(()),
            length => source.read_exact(&mut block[..usize::from(length)]).ok()?,
        }
    }
}

/// A GIF cut down to its first picture. gpui decodes a GIF into every one of its frames and
/// keeps them all, so a still that isn't cut can hold hundreds of megabytes.
pub(super) fn first_gif_frame(mut bytes: Vec<u8>) -> Vec<u8> {
    const TRAILER: u8 = 0x3B;

    let first = first_gif_image(&mut Cursor::new(&bytes));
    if let Some(FirstImage { end, more: true }) = first {
        bytes.truncate(end as usize);
        bytes.push(TRAILER);
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::{cover_art, cover_art_source};

    fn gif(frames: usize) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
        for shade in 0..frames {
            let picture =
                image::RgbaImage::from_pixel(8, 8, image::Rgba([shade as u8 * 90, 0, 0, 255]));
            encoder.encode_frame(image::Frame::new(picture)).unwrap();
        }
        drop(encoder);
        out
    }

    fn webp(moves: bool) -> Vec<u8> {
        let mut out = b"RIFF\x16\0\0\0WEBPVP8X\x0A\0\0\0".to_vec();
        out.push(if moves { 0x02 } else { 0 });
        out.extend([0; 9]);
        out
    }

    fn png(frames: Option<u32>) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |name: &[u8], data: &[u8]| {
            out.extend((data.len() as u32).to_be_bytes());
            out.extend(name);
            out.extend(data);
            out.extend([0; 4]);
        };

        chunk(b"IHDR", &[0; 13]);
        if let Some(frames) = frames {
            chunk(b"acTL", &[frames.to_be_bytes(), [0; 4]].concat());
        }
        chunk(b"IDAT", &[1, 2, 3]);
        out
    }

    fn mp4() -> Vec<u8> {
        b"\0\0\0\x18ftypisom\0\0\0\0".to_vec()
    }

    struct Album(tempfile::TempDir);

    impl Album {
        fn new() -> Album {
            Album(tempfile::tempdir().unwrap())
        }

        fn put(&self, name: &str, bytes: &[u8]) -> &Album {
            std::fs::write(self.0.path().join(name), bytes).unwrap();
            self
        }

        fn track(&self) -> PathBuf {
            self.0.path().join("01 Song.mp3")
        }

        fn animated(&self) -> Option<String> {
            let found = animated_cover(&self.track())?;
            Some(found.file.file_name()?.to_str()?.to_string())
        }

        fn still(&self) -> Option<Vec<u8>> {
            cover_art(&self.track()).map(|(bytes, _)| bytes)
        }
    }

    #[test]
    fn each_kind_is_known_by_its_content() {
        let album = Album::new();
        let file = album.0.path().join("cover");
        let kind = |bytes: &[u8]| {
            std::fs::write(&file, bytes).unwrap();
            moving(&file)
        };

        assert_eq!(kind(&gif(3)), Some(Moving::Gif));
        assert_eq!(kind(&gif(1)), None);
        assert_eq!(kind(&webp(true)), Some(Moving::Webp));
        assert_eq!(kind(&webp(false)), None);
        assert_eq!(kind(&png(Some(4))), Some(Moving::Png));
        assert_eq!(kind(&png(Some(1))), None);
        assert_eq!(kind(&png(None)), None);
        assert_eq!(kind(&mp4()), Some(Moving::Mp4));
        assert_eq!(kind(b"\x1A\x45\xDF\xA3rest"), Some(Moving::Webm));

        assert_eq!(kind(b""), None);
        assert_eq!(kind(b"#EXTM3U\nhttp://example.com/a.ts\n"), None);
        assert_eq!(kind(b"ffconcat version 1.0\nfile a.mp4\n"), None);
        assert_eq!(kind(&gif(3)[..20]), None);
    }

    #[test]
    fn the_still_and_the_moving_cover_live_side_by_side() {
        for (name, bytes) in [
            ("cover.webp", webp(true)),
            ("cover.png", png(Some(4))),
            ("cover.gif", gif(3)),
            ("cover.mp4", mp4()),
        ] {
            let album = Album::new();
            album
                .put(name, &bytes)
                .put("cover.jpg", b"\xFF\xD8\xFFstill");

            assert_eq!(album.animated().as_deref(), Some(name));
            assert_eq!(album.still().unwrap(), b"\xFF\xD8\xFFstill", "{name}");
        }
    }

    #[test]
    fn a_better_name_wins_and_a_picture_goes_before_a_video() {
        let album = Album::new();
        album.put("folder.gif", &gif(2)).put("cover.mp4", &mp4());
        assert_eq!(album.animated().as_deref(), Some("cover.mp4"));

        album.put("cover.webp", &webp(true));
        assert_eq!(album.animated().as_deref(), Some("cover.webp"));

        album.put("01 song.mp4", &mp4());
        assert_eq!(album.animated().as_deref(), Some("01 song.mp4"));
    }

    #[test]
    fn a_tracks_own_still_is_not_outdone_by_the_folders_moving_cover() {
        let album = Album::new();
        album
            .put("cover.mp4", &mp4())
            .put("01 Song.jpg", b"\xFF\xD8\xFFown");
        assert_eq!(album.animated(), None);

        album.put("01 Song.gif", &gif(2));
        assert_eq!(album.animated().as_deref(), Some("01 Song.gif"));
    }

    #[test]
    fn a_still_folder_has_no_moving_cover() {
        let album = Album::new();
        album
            .put("cover.png", &png(None))
            .put("folder.gif", &gif(1))
            .put("front.mp4", b"file 'http://example.com/a.mp4'")
            .put("clip.mp4", &mp4());

        assert_eq!(album.animated(), None);
    }

    #[test]
    fn a_gif_is_the_still_only_when_nothing_else_is() {
        let album = Album::new();
        album.put("cover.gif", &gif(3));

        let (bytes, mime) = cover_art(&album.track()).unwrap();
        assert_eq!(mime, "image/gif");
        assert!(super::super::complete(&bytes));
        let mut decoder = image::AnimationDecoder::into_frames(
            image::codecs::gif::GifDecoder::new(Cursor::new(&bytes)).unwrap(),
        );
        assert!(decoder.next().unwrap().is_ok());
        assert!(decoder.next().is_none(), "one frame is all a still holds");

        album.put("album.jpg", b"\xFF\xD8\xFFstill");
        assert_eq!(album.still().unwrap(), b"\xFF\xD8\xFFstill");
    }

    #[test]
    fn a_half_copied_gif_waits_for_the_rest_of_its_first_frame() {
        let whole = gif(3);
        let album = Album::new();

        album.put("cover.gif", &whole[..30]);
        assert!(!super::super::complete(&album.still().unwrap()));

        album.put("cover.gif", &whole[..whole.len() - 4]);
        assert!(super::super::complete(&album.still().unwrap()));
    }

    #[test]
    fn a_moving_picture_alone_is_still_the_cover() {
        let album = Album::new();
        album.put("cover.webp", &webp(true));
        assert_eq!(album.still().unwrap(), webp(true));

        album.put("folder.jpg", b"\xFF\xD8\xFFother");
        assert_eq!(
            album.still().unwrap(),
            webp(true),
            "a still under a lesser name changes no thumbnail"
        );
        assert!(cover_art_source(&album.track()).art().is_some());
    }

    #[test]
    fn a_change_to_the_file_is_a_different_cover() {
        let album = Album::new();
        album.put("cover.gif", &gif(2));
        let before = animated_cover(&album.track()).unwrap();
        assert_eq!(animated_cover(&album.track()), Some(before.clone()));

        album.put("cover.gif", &gif(3));
        assert_ne!(animated_cover(&album.track()), Some(before));
    }

    /// Opening a pipe waits for a writer that never comes.
    #[cfg(unix)]
    #[test]
    fn a_pipe_named_like_a_moving_cover_is_passed_over() {
        let album = Album::new();
        let made = std::process::Command::new("mkfifo")
            .arg(album.0.path().join("cover.mp4"))
            .status()
            .unwrap();
        assert!(made.success());

        let track = album.track();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(animated_cover(&track)));
        let found = rx.recv_timeout(std::time::Duration::from_secs(20));
        assert_eq!(found.expect("the lookup finished"), None);
    }
}
