//! Nothing else in rox should see a file before it passes here: capped at its
//! stated size, sha256 checked, then renamed into place.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::providers::USER_AGENT;
use crate::sources::addons::plain_url;

const CHUNK: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    NoConnection,
    TimedOut,
    Refused(u16),
    Redirected(u16),
    OverCap(u64),
    SizeOffered { claimed: u64, expected: u64 },
    RanPast(u64),
    Short { done: u64, expected: u64 },
    WrongChecksum { found: String, expected: String },
    BadChecksum,
    Cancelled,
    Unreadable(String),
    Other(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::NoConnection => write!(f, "no connection"),

            Failure::TimedOut => write!(f, "timed out"),

            Failure::Refused(status) => write!(f, "service returned {status}"),

            Failure::Redirected(status) => write!(
                f,
                "the server redirected ({status}), and rox follows no redirect here"
            ),

            Failure::OverCap(cap) => {
                write!(f, "the answer from Add-ons is over its {cap} byte cap")
            }

            Failure::SizeOffered { claimed, expected } => write!(
                f,
                "the server offered {claimed} bytes where {expected} were expected"
            ),

            Failure::RanPast(expected) => write!(
                f,
                "the download ran past the {expected} bytes it was meant to be"
            ),

            Failure::Short { done, expected } => {
                write!(f, "the download stopped at {done} of {expected} bytes")
            }

            Failure::WrongChecksum { found, expected } => write!(
                f,
                "the download's checksum is {found}, not the {expected} it was meant to be"
            ),

            Failure::BadChecksum => {
                write!(f, "the expected checksum isn't 64 lowercase hex characters")
            }

            Failure::Cancelled => write!(f, "cancelled"),

            Failure::Unreadable(detail) | Failure::Other(detail) => write!(f, "{detail}"),
        }
    }
}

impl Failure {
    pub(crate) fn from_ureq(e: &ureq::Error) -> Failure {
        let transport = match e {
            ureq::Error::Status(status, _) => return Failure::Refused(*status),
            ureq::Error::Transport(transport) => transport,
        };

        if let Some(io) = io_source(transport) {
            return Failure::from_io(io);
        }

        match transport.kind() {
            ureq::ErrorKind::Dns | ureq::ErrorKind::ConnectionFailed | ureq::ErrorKind::Io => {
                Failure::NoConnection
            }
            other => Failure::Other(other.to_string()),
        }
    }

    pub(crate) fn from_io(e: &std::io::Error) -> Failure {
        use std::io::ErrorKind;

        match e.kind() {
            ErrorKind::TimedOut | ErrorKind::WouldBlock => Failure::TimedOut,
            ErrorKind::ConnectionRefused
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::NotConnected
            | ErrorKind::BrokenPipe
            | ErrorKind::UnexpectedEof => Failure::NoConnection,
            _ => Failure::Other(e.to_string()),
        }
    }
}

fn io_source(transport: &ureq::Transport) -> Option<&std::io::Error> {
    let mut source = std::error::Error::source(transport);
    while let Some(e) = source {
        if let Some(io) = e.downcast_ref::<std::io::Error>() {
            return Some(io);
        }
        source = e.source();
    }

    None
}

#[derive(Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
    cancel: AtomicBool,
}

impl Progress {
    pub fn new() -> Self {
        Progress::default()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn stopping(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }

    pub fn total(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }

    pub fn fraction(&self) -> f32 {
        let total = self.total();
        if total == 0 {
            return 0.0;
        }

        (self.done() as f32 / total as f32).clamp(0.0, 1.0)
    }
}

/// Release builds take https only. Test and debug builds also reach plain
/// http on loopback.
pub(crate) const HTTPS_ONLY: bool = cfg!(not(any(test, debug_assertions)));

/// Not `providers::agent`: its ten-second total would fail a large file. The
/// agent follows no redirect, so each one passes `hop` before it's requested.
fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .user_agent(USER_AGENT)
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(30))
            .redirects(0)
            .https_only(HTTPS_ONLY)
            .build()
    })
}

/// Where a file comes from, and how many redirects it may take to get there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub url: String,
    pub redirects: u8,
}

pub fn to_file(
    source: &Source,
    dest: &Path,
    bytes: u64,
    sha256: &str,
    progress: &Progress,
) -> Result<(), Failure> {
    if !is_sha256(sha256) {
        return Err(Failure::BadChecksum);
    }

    let response = request(source, progress)?;
    save(response, dest, bytes, sha256, progress)
}

fn request(source: &Source, progress: &Progress) -> Result<ureq::Response, Failure> {
    let mut url = source.url.clone();
    let mut left = source.redirects;

    loop {
        if progress.stopping() {
            return Err(Failure::Cancelled);
        }

        let response = agent()
            .get(&url)
            .call()
            .map_err(|e| Failure::from_ureq(&e))?;

        let status = response.status();
        if left == 0 || !matches!(status, 301 | 302 | 303 | 307 | 308) {
            return Ok(response);
        }

        url = response
            .header("Location")
            .and_then(|to| hop(&url, to))
            .ok_or(Failure::Redirected(status))?;
        left -= 1;
    }
}

/// A signed address runs to about a thousand characters.
const HOP_MAX: usize = 4096;

fn hop(from: &str, to: &str) -> Option<String> {
    let next = if to.starts_with('/') && !to.starts_with("//") {
        let authority = from.find("://")? + 3;
        let end = from[authority..]
            .find(['/', '?', '#'])
            .map_or(from.len(), |at| authority + at);
        format!("{}{to}", &from[..end])
    } else {
        to.to_string()
    };

    (next.len() <= HOP_MAX && plain_url(&next)).then_some(next)
}

fn save(
    response: ureq::Response,
    dest: &Path,
    bytes: u64,
    sha256: &str,
    progress: &Progress,
) -> Result<(), Failure> {
    progress.total.store(bytes, Ordering::Relaxed);
    progress.done.store(0, Ordering::Relaxed);

    refuse_redirect(&response)?;

    if let Some(claimed) = stated_length(&response)
        && claimed != bytes
    {
        return Err(Failure::SizeOffered {
            claimed,
            expected: bytes,
        });
    }

    let part = part_path(dest);
    let outcome = stream(response.into_reader(), &part, bytes, sha256, progress)
        .and_then(|()| std::fs::rename(&part, dest).map_err(|e| local(dest, &e)));

    if outcome.is_err() {
        let _ = std::fs::remove_file(&part);
    }

    outcome
}

/// With redirects off, ureq hands a 3xx back as an answer, so this is what
/// refuses one.
pub(crate) fn refuse_redirect(response: &ureq::Response) -> Result<(), Failure> {
    let status = response.status();
    if (300..400).contains(&status) {
        return Err(Failure::Redirected(status));
    }

    if !(200..300).contains(&status) {
        return Err(Failure::Refused(status));
    }

    Ok(())
}

pub(crate) fn stated_length(response: &ureq::Response) -> Option<u64> {
    response
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
}

/// Beside `dest` with `.part` added to its whole name, so `a.roxw` and
/// `a.roxp` never share one.
fn part_path(dest: &Path) -> PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    dest.with_file_name(name)
}

fn stream(
    mut body: impl Read,
    part: &Path,
    bytes: u64,
    sha256: &str,
    progress: &Progress,
) -> Result<(), Failure> {
    let mut out =
        std::io::BufWriter::new(rox_package::fresh::file(part).map_err(|e| local(part, &e))?);
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; CHUNK];
    let mut done: u64 = 0;

    loop {
        if progress.stopping() {
            return Err(Failure::Cancelled);
        }

        let read = body.read(&mut buffer).map_err(|e| Failure::from_io(&e))?;
        if read == 0 {
            break;
        }

        // Counted before it's written, so a server that never stops can't
        // put one byte past the stated size on disk.
        done += read as u64;
        if done > bytes {
            return Err(Failure::RanPast(bytes));
        }

        hasher.update(&buffer[..read]);
        out.write_all(&buffer[..read])
            .map_err(|e| local(part, &e))?;
        progress.done.store(done, Ordering::Relaxed);
    }

    out.flush().map_err(|e| local(part, &e))?;

    if done != bytes {
        return Err(Failure::Short {
            done,
            expected: bytes,
        });
    }

    let digest = hex(&hasher.finalize());
    if digest != sha256 {
        return Err(Failure::WrongChecksum {
            found: digest,
            expected: sha256.to_string(),
        });
    }

    Ok(())
}

fn local(path: &Path, e: &std::io::Error) -> Failure {
    Failure::Other(format!("{}: {e}", path.display()))
}

pub fn is_sha256(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
pub(crate) mod canned {
    pub fn ok(body: &str) -> String {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    pub fn open_ended(body: &str) -> String {
        format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{body}")
    }

    pub fn typed(kind: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    pub fn redirect(to: &str) -> String {
        format!(
            "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
    }

    pub fn answer(text: &str) -> ureq::Response {
        text.parse().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canned::answer;

    fn sha(bytes: &[u8]) -> String {
        hex(&Sha256::digest(bytes))
    }

    fn scratch(tmp: &tempfile::TempDir, name: &str) -> PathBuf {
        let dir = tmp
            .path()
            .join(format!("rox-download-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn listed(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_good_file_lands() {
        let body = "a package's bytes";
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "good");
        let dest = dir.join("package.roxw");
        let progress = Progress::new();

        save(
            answer(&canned::ok(body)),
            &dest,
            body.len() as u64,
            &sha(body.as_bytes()),
            &progress,
        )
        .unwrap();

        assert_eq!(std::fs::read_to_string(&dest).unwrap(), body);
        assert_eq!(listed(&dir), vec!["package.roxw"]);
        assert_eq!(progress.fraction(), 1.0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_wrong_hash_leaves_nothing() {
        let body = "not the reviewed bytes";
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "hash");

        let e = save(
            answer(&canned::ok(body)),
            &dir.join("package.roxw"),
            body.len() as u64,
            &sha(b"the reviewed bytes"),
            &Progress::new(),
        )
        .unwrap_err();

        assert!(matches!(e, Failure::WrongChecksum { .. }), "{e}");
        assert!(e.to_string().contains("checksum"), "{e}");
        assert!(listed(&dir).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_body_past_its_size_stops_early() {
        let body = "7".repeat(4 * CHUNK);
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "long");
        let dest = dir.join("package.roxw");
        let progress = Progress::new();

        let e = save(
            answer(&canned::open_ended(&body)),
            &dest,
            100,
            &sha(&body.as_bytes()[..100]),
            &progress,
        )
        .unwrap_err();

        assert_eq!(e, Failure::RanPast(100));
        assert!(listed(&dir).is_empty());
        assert!(progress.done() <= 100);

        let e = save(
            answer(&canned::ok(&body)),
            &dest,
            100,
            &sha(&body.as_bytes()[..100]),
            &progress,
        )
        .unwrap_err();

        assert!(
            matches!(e, Failure::SizeOffered { expected: 100, .. }),
            "{e}"
        );
        assert!(listed(&dir).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_short_body_fails() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "short");

        let e = save(
            answer(&canned::open_ended("half")),
            &dir.join("package.roxw"),
            64,
            &sha(b"half"),
            &Progress::new(),
        )
        .unwrap_err();

        assert_eq!(
            e,
            Failure::Short {
                done: 4,
                expected: 64
            }
        );
        assert!(e.to_string().contains("stopped at 4 of 64"), "{e}");
        assert!(listed(&dir).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_redirect_to_another_host_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "redirect");

        let e = save(
            answer(&canned::redirect("http://127.0.0.1:9/f")),
            &dir.join("package.roxw"),
            4,
            &sha(b"good"),
            &Progress::new(),
        )
        .unwrap_err();

        assert!(matches!(e, Failure::Redirected(_)), "{e}");
        assert!(listed(&dir).is_empty());

        assert!(format!("{:?}", agent()).contains("redirects: 0"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Answers each request with the next of `answers`, then stops.
    fn serve(answers: Vec<String>) -> (String, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());

        let server = std::thread::spawn(move || {
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.read(&mut [0u8; 4096]).unwrap();
                stream.write_all(answer.as_bytes()).unwrap();
            }
        });

        (base, server)
    }

    #[test]
    fn a_linked_file_follows_its_redirects_up_to_the_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "follow");
        let dest = dir.join("package.roxw");
        let fetch = |base: &str, redirects| {
            let source = Source {
                url: format!("{base}/f"),
                redirects,
            };
            to_file(&source, &dest, 4, &sha(b"good"), &Progress::new())
        };

        let (base, server) = serve(vec![canned::redirect("/signed?key=1"), canned::ok("good")]);
        fetch(&base, 1).unwrap();
        server.join().unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"good");

        let (base, server) = serve(vec![canned::redirect("/a"), canned::redirect("/b")]);
        assert_eq!(fetch(&base, 1).unwrap_err(), Failure::Redirected(302));
        server.join().unwrap();

        let (base, server) = serve(vec![canned::redirect("http://elsewhere.example/f")]);
        assert_eq!(fetch(&base, 5).unwrap_err(), Failure::Redirected(302));
        server.join().unwrap();

        let (base, server) = serve(vec![canned::redirect("/swapped"), canned::ok("evil")]);
        assert!(matches!(
            fetch(&base, 5).unwrap_err(),
            Failure::WrongChecksum { .. }
        ));
        server.join().unwrap();
    }

    #[test]
    fn a_hop_stays_on_https_and_carries_no_credentials() {
        let from = "https://forge.example:8443/a/b?c";

        assert_eq!(
            hop(from, "/signed?key=1").as_deref(),
            Some("https://forge.example:8443/signed?key=1")
        );
        assert_eq!(
            hop(from, "https://cdn.example/f?sig=%2F").as_deref(),
            Some("https://cdn.example/f?sig=%2F")
        );

        for to in [
            "http://cdn.example/f",
            "//cdn.example/f",
            "f",
            "file:///etc/passwd",
            "https://user:pass@cdn.example/f",
            "https://cdn.example/a b",
        ] {
            assert_eq!(hop(from, to), None, "{to}");
        }

        let long = format!("https://cdn.example/{}", "a".repeat(HOP_MAX));
        assert_eq!(hop(from, &long), None);
    }

    #[test]
    fn a_cancelled_download_leaves_nothing() {
        let body = "1".repeat(4 * CHUNK);
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "cancel");
        let progress = Progress::new();
        progress.cancel();

        let e = save(
            answer(&canned::ok(&body)),
            &dir.join("package.roxw"),
            body.len() as u64,
            &sha(body.as_bytes()),
            &progress,
        )
        .unwrap_err();

        assert_eq!(e, Failure::Cancelled);
        assert!(listed(&dir).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_checksum_is_lowercase_hex() {
        assert!(is_sha256(&"a".repeat(64)));
        assert!(!is_sha256(&"A".repeat(64)));
        assert!(!is_sha256(&"a".repeat(63)));
        assert!(!is_sha256(&"g".repeat(64)));

        let e = to_file(
            &Source {
                url: "http://127.0.0.1:9/f".into(),
                redirects: 0,
            },
            Path::new("x"),
            1,
            "nope",
            &Progress::new(),
        );
        assert_eq!(e.unwrap_err(), Failure::BadChecksum);
    }

    #[test]
    fn a_failed_read_names_its_cause() {
        use std::io::{Error, ErrorKind};

        assert_eq!(
            Failure::from_io(&Error::new(ErrorKind::TimedOut, "slow")),
            Failure::TimedOut
        );
        assert_eq!(
            Failure::from_io(&Error::new(ErrorKind::WouldBlock, "slow")),
            Failure::TimedOut
        );
        assert_eq!(
            Failure::from_io(&Error::from(ErrorKind::ConnectionReset)),
            Failure::NoConnection
        );
        assert!(matches!(
            Failure::from_io(&Error::other("disk full")),
            Failure::Other(_)
        ));
    }
}
