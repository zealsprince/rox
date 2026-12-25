//! The start of a tunnel: the names a TLS ClientHello asks for, read from the part every
//! handshake sends in the clear. Host names inside the encrypted stream, and the inner name of an
//! Encrypted ClientHello, can't be seen here.

use std::io::{self, Read};

/// Past any real hello, post-quantum keys and session tickets included.
const HELLO_MAX: usize = 64 * 1024;

const HANDSHAKE: u8 = 22;
const CLIENT_HELLO: u8 = 1;
const SERVER_NAME: u16 = 0;
const HOST_NAME: u8 = 0;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Opening {
    /// Everything read, to pass on as it came.
    pub bytes: Vec<u8>,
    /// Empty for a stream that isn't TLS and for a hello that names no host.
    pub names: Vec<String>,
}

/// Reads until the stream is known not to be TLS, or to the end of the record that completes its
/// ClientHello. What looks like TLS and can't be read is an error, never let through.
pub(super) fn read(from: &mut impl Read) -> io::Result<Opening> {
    let mut bytes = Vec::new();
    let plain = |bytes| {
        Ok(Opening {
            bytes,
            names: Vec::new(),
        })
    };

    // A server can skip an alert or a heartbeat ahead of the hello, so any TLS record type counts.
    if !extend(from, &mut bytes, 1)? || !(20..=24).contains(&bytes[0]) {
        return plain(bytes);
    }
    if !extend(from, &mut bytes, 1)? || bytes[1] != 3 {
        return plain(bytes);
    }

    let mut hello = Vec::new();
    let mut start = 0;
    loop {
        need(from, &mut bytes, start + 5)?;
        if bytes[start] != HANDSHAKE || bytes[start + 1] != 3 {
            return Err(bad("a TLS record that isn't part of a ClientHello"));
        }

        let end = start + 5 + usize::from(u16::from_be_bytes([bytes[start + 3], bytes[start + 4]]));
        if end > HELLO_MAX {
            return Err(bad("a ClientHello past 64 KiB"));
        }
        need(from, &mut bytes, end)?;
        hello.extend_from_slice(&bytes[start + 5..end]);
        start = end;

        if hello.first().is_some_and(|kind| *kind != CLIENT_HELLO) {
            return Err(bad("a TLS handshake that doesn't start with a ClientHello"));
        }

        let mut fields = Fields(&hello);
        fields.take(1);
        if let Some(body) = fields.sized(3) {
            let names = names(body).ok_or_else(|| bad("a ClientHello that can't be read"))?;
            return Ok(Opening { bytes, names });
        }
    }
}

fn need(from: &mut impl Read, bytes: &mut Vec<u8>, len: usize) -> io::Result<()> {
    let more = len.saturating_sub(bytes.len());

    match extend(from, bytes, more)? {
        true => Ok(()),
        false => Err(io::ErrorKind::UnexpectedEof.into()),
    }
}

/// False when the stream ended first. Never reads past `more`.
fn extend(from: &mut impl Read, bytes: &mut Vec<u8>, more: usize) -> io::Result<bool> {
    let got = from.take(more as u64).read_to_end(bytes)?;

    Ok(got == more)
}

fn bad(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

fn names(body: &[u8]) -> Option<Vec<String>> {
    let mut hello = Fields(body);

    // The version and the random, the session id, the cipher suites, the compression methods.
    hello.take(2 + 32)?;
    hello.sized(1)?;
    hello.sized(2)?;
    hello.sized(1)?;

    let mut names = Vec::new();
    if hello.0.is_empty() {
        return Some(names);
    }

    let mut extensions = Fields(hello.sized(2)?);
    if !hello.0.is_empty() {
        return None;
    }

    // Every name is kept, repeats too: which one a server would pick isn't known here.
    while !extensions.0.is_empty() {
        let kind = extensions.number(2)?;
        let data = extensions.sized(2)?;
        if kind != usize::from(SERVER_NAME) {
            continue;
        }

        let mut outer = Fields(data);
        let mut list = Fields(outer.sized(2)?);
        if !outer.0.is_empty() || list.0.is_empty() {
            return None;
        }

        while !list.0.is_empty() {
            if list.number(1)? != usize::from(HOST_NAME) {
                return None;
            }
            let name = std::str::from_utf8(list.sized(2)?).ok()?;
            names.push(name.to_string());
        }
    }

    Some(names)
}

struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;

        Some(head)
    }

    fn number(&mut self, width: usize) -> Option<usize> {
        let bytes = self.take(width)?;

        Some(bytes.iter().fold(0, |n, byte| n << 8 | usize::from(*byte)))
    }

    fn sized(&mut self, width: usize) -> Option<&'a [u8]> {
        let len = self.number(width)?;
        self.take(len)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn sized(width: usize, data: &[u8]) -> Vec<u8> {
        let mut out = data.len().to_be_bytes()[8 - width..].to_vec();
        out.extend_from_slice(data);
        out
    }

    fn extension(kind: u16, data: &[u8]) -> Vec<u8> {
        [kind.to_be_bytes().to_vec(), sized(2, data)].concat()
    }

    fn server_name(names: &[&str]) -> Vec<u8> {
        let list: Vec<u8> = names
            .iter()
            .flat_map(|name| [vec![HOST_NAME], sized(2, name.as_bytes())].concat())
            .collect();
        extension(SERVER_NAME, &sized(2, &list))
    }

    fn message(extensions: Option<&[u8]>) -> Vec<u8> {
        let mut body = vec![3, 3];
        body.extend([7; 32]);
        body.extend(sized(1, &[9; 32]));
        body.extend(sized(2, &[0x13, 0x01]));
        body.extend(sized(1, &[0]));
        if let Some(extensions) = extensions {
            body.extend(sized(2, extensions));
        }

        [vec![CLIENT_HELLO], sized(3, &body)].concat()
    }

    fn record(data: &[u8]) -> Vec<u8> {
        [vec![HANDSHAKE, 3, 1], sized(2, data)].concat()
    }

    /// A ClientHello in one record, with supported_groups ahead of its server_name.
    pub(in super::super) fn hello(names: &[&str]) -> Vec<u8> {
        let mut extensions = extension(10, &[0, 2, 0, 29]);
        if !names.is_empty() {
            extensions.extend(server_name(names));
        }

        record(&message(Some(&extensions)))
    }

    /// Hands out one byte a read.
    struct Drip<'a>(&'a [u8]);

    impl Read for Drip<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let len = self.0.len().min(buf.len()).min(1);
            buf[..len].copy_from_slice(&self.0[..len]);
            self.0 = &self.0[len..];

            Ok(len)
        }
    }

    fn names_of(bytes: &[u8]) -> Vec<String> {
        let opening = read(&mut Drip(bytes)).unwrap();
        assert!(bytes.starts_with(&opening.bytes), "bytes pass on as sent");

        opening.names
    }

    #[test]
    fn a_hello_gives_its_name_however_its_split() {
        let whole = hello(&["api.example.org"]);
        assert_eq!(names_of(&whole), ["api.example.org"]);

        let opening = read(&mut whole.as_slice()).unwrap();
        assert_eq!(opening.bytes, whole);

        let message = message(Some(&server_name(&["api.example.org"])));
        let split: Vec<u8> = message.chunks(3).flat_map(record).collect();
        assert_eq!(names_of(&split), ["api.example.org"]);
    }

    #[test]
    fn nothing_past_the_hello_is_read() {
        let mut stream = hello(&["api.example.org"]);
        let len = stream.len();
        stream.extend(b"early data");

        let mut from = stream.as_slice();
        assert_eq!(read(&mut from).unwrap().bytes.len(), len);
        assert_eq!(from, b"early data");
    }

    #[test]
    fn a_hello_with_no_name_has_none() {
        assert!(names_of(&hello(&[])).is_empty());
        assert!(names_of(&record(&message(None))).is_empty());
    }

    #[test]
    fn every_name_is_given() {
        assert_eq!(names_of(&hello(&["a.org", "b.org"])), ["a.org", "b.org"]);

        let twice = [server_name(&["a.org"]), server_name(&["b.org"])].concat();
        let twice = record(&message(Some(&twice)));
        assert_eq!(names_of(&twice), ["a.org", "b.org"]);
    }

    #[test]
    fn what_isnt_tls_passes_as_read() {
        for bytes in [
            &b""[..],
            b"GET / HTTP/1.1\r\n\r\n",
            b"\x16",
            b"\x16\x04x",
            b"x",
        ] {
            assert!(names_of(bytes).is_empty(), "{bytes:?}");
        }
    }

    #[test]
    fn what_looks_like_tls_and_cant_be_read_is_an_error() {
        let whole = hello(&["api.example.org"]);

        for len in 2..whole.len() {
            assert!(read(&mut &whole[..len]).is_err(), "cut at {len}");
        }

        // Each length field in the message, set past its data.
        for at in 0..whole.len() {
            let mut torn = whole.clone();
            torn[at] = 0xff;
            let _ = read(&mut torn.as_slice());
        }

        let alert_first = [&[21, 3, 1, 0, 2, 1, 112][..], &whole].concat();
        assert!(read(&mut alert_first.as_slice()).is_err());

        let other_handshake = record(&[2, 0, 0, 0]);
        assert!(read(&mut other_handshake.as_slice()).is_err());

        let empty_list = record(&message(Some(&extension(SERVER_NAME, &[0, 0]))));
        assert!(read(&mut empty_list.as_slice()).is_err());
    }

    #[test]
    fn a_hello_that_never_ends_is_cut_off() {
        let mut endless = [vec![CLIENT_HELLO], vec![0xff; 3], vec![0; 200_000]].concat();
        endless = endless.chunks(16_000).flat_map(record).collect();

        let mut from = endless.as_slice();
        let err = read(&mut from).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(endless.len() - from.len() <= HELLO_MAX + 5);

        // Empty records add nothing to the hello and still count.
        let empty: Vec<u8> = (0..HELLO_MAX).flat_map(|_| record(&[])).collect();
        let err = read(&mut empty.as_slice()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }
}
