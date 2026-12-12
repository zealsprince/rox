//! The trust boundary: every length and offset comes from rox's [`Spec`], nothing read from the
//! mapping is used as one, no lock is shared with the renderer, and nothing is mapped executable.

pub mod cover;
mod layout;
mod map;
mod read;
pub mod spectrum;
#[cfg(any(test, feature = "writer"))]
mod write;

use std::fmt;
use std::io;

pub use layout::{HEADER_BYTES, HEIGHT, MAGIC, PAGE, PIXEL, SLOTS, Spec, VERSION, WIDTH};
pub use layout::{header, slot};
#[cfg(windows)]
pub use map::CHILD_ACCESS;
pub use map::{Handle, Mapping};
pub use read::{Read, Refusal};
#[cfg(any(test, feature = "writer"))]
pub use write::Writer;

pub const ANNOUNCE_MAX: usize = 64;

#[derive(Debug)]
pub enum Error {
    Overflow,
    Os {
        call: &'static str,
        error: io::Error,
    },
    Mismatch,
}

impl Error {
    pub(crate) fn os(call: &'static str) -> Error {
        Error::Os {
            call,
            error: io::Error::last_os_error(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Overflow => f.write_str("frame mapping size overflows"),
            Error::Os { call, error } => write!(f, "{call}: {error}"),
            Error::Mismatch => f.write_str("frame mapping isn't the size it was said to be"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Os { error, .. } => Some(error),
            _ => None,
        }
    }
}

/// A renderer's line without its ending: `\n`, or the `\r\n` a text-mode stdout writes on Windows.
fn body(line: &[u8]) -> Option<&[u8]> {
    if line.len() > ANNOUNCE_MAX {
        return None;
    }

    let line = line.strip_suffix(b"\n").unwrap_or(line);
    Some(line.strip_suffix(b"\r").unwrap_or(line))
}

pub fn parse_announce(line: &[u8]) -> Option<(u64, u32)> {
    let line = body(line)?;
    let rest = line.strip_prefix(b"f ")?;
    let space = rest.iter().position(|&b| b == b' ')?;
    let (frame, slot) = (&rest[..space], &rest[space + 1..]);
    let frame = frame_number(frame)?;

    let slot = match slot {
        b"0" => 0,
        b"1" => 1,
        _ => return None,
    };

    Some((frame, slot))
}

/// rox reads nothing from it but the word: the frame number is the renderer's.
pub fn parse_texture_announce(line: &[u8]) -> Option<u64> {
    let line = body(line)?;
    frame_number(line.strip_prefix(b"t ")?)
}

pub fn parse_sized_texture_announce(line: &[u8]) -> Option<(u64, u32, u32)> {
    let line = body(line)?;
    let mut words = line.strip_prefix(b"t ")?.split(|&b| b == b' ');
    let frame = frame_number(words.next()?)?;
    let width = u32::try_from(frame_number(words.next()?)?).ok()?;
    let height = u32::try_from(frame_number(words.next()?)?).ok()?;
    if words.next().is_some() {
        return None;
    }

    Some((frame, width, height))
}

fn frame_number(digits: &[u8]) -> Option<u64> {
    // `u64::from_str` takes a leading `+`, which isn't part of the line.
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }

    std::str::from_utf8(digits).ok()?.parse::<u64>().ok()
}

pub fn announce(n: u64, slot: u32) -> String {
    format!("f {n} {slot}\n")
}

pub fn texture_announce(n: u64) -> String {
    format!("t {n}\n")
}

pub fn sized_texture_announce(n: u64, width: u32, height: u32) -> String {
    format!("t {n} {width} {height}\n")
}

/// `CLOCK_MONOTONIC` on Unix, the system clock since the Unix epoch on Windows.
pub fn clock_ns() -> u64 {
    #[cfg(unix)]
    {
        let mut now = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: clock_gettime writes one timespec we own.
        if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) } != 0 {
            return 0;
        }

        let secs = u64::try_from(now.tv_sec).unwrap_or(0);
        let nanos = u64::try_from(now.tv_nsec).unwrap_or(0);
        secs.saturating_mul(1_000_000_000).saturating_add(nanos)
    }

    #[cfg(windows)]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_announce_line_parses_and_a_long_one_doesnt() {
        assert_eq!(parse_announce(b"f 12 0\n"), Some((12, 0)));
        assert_eq!(parse_announce(b"f 13 1"), Some((13, 1)));
        assert_eq!(
            parse_announce(announce(u64::MAX, 1).as_bytes()),
            Some((u64::MAX, 1))
        );

        let long = format!("f {}1 0\n", "0".repeat(ANNOUNCE_MAX));
        assert_eq!(parse_announce(long.as_bytes()), None);

        for bad in [
            &b"f 12 2\n"[..],
            b"f 12 01",
            b"f +12 0",
            b"f -1 0",
            b"f 12  0",
            b"f  12 0",
            b"f 18446744073709551616 0",
            b"g 12 0",
            b"f 12",
            b"",
        ] {
            assert_eq!(
                parse_announce(bad),
                None,
                "{:?}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    #[test]
    fn a_texture_announce_parses_as_strictly_and_never_as_a_slot() {
        assert_eq!(parse_texture_announce(b"t 12\n"), Some(12));
        assert_eq!(parse_texture_announce(b"t 0"), Some(0));
        assert_eq!(
            parse_texture_announce(texture_announce(u64::MAX).as_bytes()),
            Some(u64::MAX)
        );

        let longest = format!("t {}\n", "0".repeat(ANNOUNCE_MAX - 3));
        assert_eq!(longest.len(), ANNOUNCE_MAX);
        assert_eq!(parse_texture_announce(longest.as_bytes()), Some(0));
        let long = format!("t {}\n", "0".repeat(ANNOUNCE_MAX - 2));
        assert_eq!(parse_texture_announce(long.as_bytes()), None);

        for bad in [
            &b"t 12 0\n"[..],
            b"t +12",
            b"t -1",
            b"t  12",
            b"t 12 ",
            b"t 1x",
            b"t 18446744073709551616",
            b"T 12",
            b"t",
            b"t ",
            b"",
        ] {
            assert_eq!(
                parse_texture_announce(bad),
                None,
                "{:?}",
                String::from_utf8_lossy(bad)
            );
        }

        for line in [&b"t 12\n"[..], b"t 12 0\n"] {
            assert_eq!(parse_announce(line), None);
        }
        assert_eq!(parse_texture_announce(b"f 12 0\n"), None);
    }

    #[test]
    fn a_sized_texture_announce_names_its_size_and_nothing_else() {
        assert_eq!(
            parse_sized_texture_announce(b"t 12 1600 896\n"),
            Some((12, 1600, 896))
        );
        assert_eq!(
            parse_sized_texture_announce(sized_texture_announce(u64::MAX, 3840, 2160).as_bytes()),
            Some((u64::MAX, 3840, 2160))
        );

        for bad in [
            &b"t 12\n"[..],
            b"t 12 1600\n",
            b"t 12 1600 896 1\n",
            b"t 12 1600  896",
            b"t 12 +1600 896",
            b"t 12 4294967296 896",
            b"f 12 1600 896",
            b"t 12 1600 896 ",
        ] {
            assert_eq!(
                parse_sized_texture_announce(bad),
                None,
                "{:?}",
                String::from_utf8_lossy(bad)
            );
        }

        let sized = b"t 12 1600 896\n";
        assert_eq!(parse_texture_announce(sized), None);
        assert_eq!(parse_announce(sized), None);
    }

    #[test]
    fn a_line_may_end_with_a_carriage_return_before_its_newline() {
        assert_eq!(parse_announce(b"f 12 1\r\n"), Some((12, 1)));
        assert_eq!(parse_texture_announce(b"t 7\r\n"), Some(7));
        assert_eq!(
            parse_sized_texture_announce(b"t 7 640 360\r\n"),
            Some((7, 640, 360))
        );

        for inside in [
            &b"f\r12 1\n"[..],
            b"f 12\r 1\n",
            b"f 12 1\r\r\n",
            b"f 12 1\n\r",
        ] {
            assert_eq!(parse_announce(inside), None, "{inside:?}");
        }
    }
}
