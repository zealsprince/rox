//! The one way out of a plugin's network namespace. TLS is never terminated or read.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
#[cfg(unix)]
use std::os::fd::OwnedFd;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::hosts::{self, Class, Name, Refusal, Refusals, Target, Why};

pub const PORT: u16 = 3128;

pub fn url() -> String {
    format!("http://127.0.0.1:{PORT}")
}

pub(crate) const MAX_CONNECTIONS: usize = 32;

const HEAD_TIMEOUT: Duration = Duration::from_secs(10);
const HEAD_MAX: usize = 16 * 1024;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

const IDLE: Duration = Duration::from_secs(120);

const TICK: Duration = Duration::from_secs(2);

pub trait Net: Send + Sync {
    fn resolve(&self, host: &str, port: u16) -> io::Result<Vec<IpAddr>>;
    fn connect(&self, to: SocketAddr, timeout: Duration) -> io::Result<TcpStream>;
}

pub struct System;

impl Net for System {
    fn resolve(&self, host: &str, port: u16) -> io::Result<Vec<IpAddr>> {
        Ok((host, port)
            .to_socket_addrs()?
            .map(|addr| addr.ip())
            .collect())
    }

    fn connect(&self, to: SocketAddr, timeout: Duration) -> io::Result<TcpStream> {
        TcpStream::connect_timeout(&to, timeout)
    }
}

pub struct Proxy {
    shared: Arc<Shared>,
}

#[cfg(unix)]
pub type Listener = OwnedFd;
/// On Windows rox listens itself, on a port of the loopback's choosing, and the plugin's
/// container reaches it only through the pipe rox serves.
#[cfg(windows)]
pub type Listener = TcpListener;

struct Shared {
    tag: String,
    targets: Vec<Target>,
    net: Arc<dyn Net>,
    refusals: Arc<Refusals>,
    stopped: AtomicBool,
    listener: TcpListener,
    open: Mutex<Vec<(u64, TcpStream, Option<TcpStream>)>>,
    next: AtomicU64,
}

impl Proxy {
    pub fn serve(
        tag: &str,
        listener: Listener,
        targets: Vec<Target>,
        net: Arc<dyn Net>,
        refusals: Arc<Refusals>,
    ) -> io::Result<Proxy> {
        // The listener is an fd on unix and already a TcpListener on Windows.
        #[cfg_attr(windows, allow(clippy::useless_conversion))]
        let shared = Arc::new(Shared {
            tag: tag.to_string(),
            targets,
            net,
            refusals,
            stopped: AtomicBool::new(false),
            listener: TcpListener::from(listener),
            open: Mutex::new(Vec::new()),
            next: AtomicU64::new(0),
        });

        let accepting = Arc::clone(&shared);
        std::thread::Builder::new()
            .name(format!("{tag}-proxy"))
            .spawn(move || accept(accepting))?;

        log::info!(
            "{tag}: proxy up for {}",
            shared
                .targets
                .iter()
                .map(|t| t.written.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );

        Ok(Proxy { shared })
    }

    pub fn stop(&self) {
        if self.shared.stopped.swap(true, Ordering::AcqRel) {
            return;
        }

        // shutdown(2) on a listening socket wakes the accept blocked on it.
        // SAFETY: shutdown on an fd the listener holds open.
        #[cfg(unix)]
        unsafe {
            use std::os::fd::AsRawFd;
            libc::shutdown(self.shared.listener.as_raw_fd(), libc::SHUT_RDWR);
        }

        // Winsock's accept doesn't wake on a shutdown, so it's woken by a connection.
        #[cfg(windows)]
        if let Ok(at) = self.shared.listener.local_addr() {
            let _ = TcpStream::connect_timeout(&at, Duration::from_secs(1));
        }

        if let Ok(open) = self.shared.open.lock() {
            for (_, client, upstream) in open.iter() {
                let _ = client.shutdown(Shutdown::Both);
                if let Some(upstream) = upstream {
                    let _ = upstream.shutdown(Shutdown::Both);
                }
            }
        }

        log::info!("{}: proxy stopped", self.shared.tag);
    }

    pub fn address(&self) -> SocketAddr {
        self.shared
            .listener
            .local_addr()
            .unwrap_or_else(|_| SocketAddr::from(([127, 0, 0, 1], 0)))
    }

    pub fn open(&self) -> usize {
        self.shared.open.lock().map(|open| open.len()).unwrap_or(0)
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.stop();
    }
}

fn accept(shared: Arc<Shared>) {
    loop {
        let client = match shared.listener.accept() {
            Ok((client, _)) => client,
            Err(_) if shared.stopped.load(Ordering::Acquire) => return,
            Err(e) => {
                log::warn!("{}: proxy accept: {e}", shared.tag);
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
        };
        if shared.stopped.load(Ordering::Acquire) {
            return;
        }

        let busy = shared.open.lock().map(|open| open.len()).unwrap_or(0) >= MAX_CONNECTIONS;
        if busy {
            log::warn!(
                "{}: proxy refused a connection: {MAX_CONNECTIONS} open",
                shared.tag
            );
            answer(
                &client,
                503,
                "Service Unavailable",
                "rox: too many connections open\n",
            );
            continue;
        }

        let id = shared.next.fetch_add(1, Ordering::Relaxed);
        if let (Ok(copy), Ok(mut open)) = (client.try_clone(), shared.open.lock()) {
            open.push((id, copy, None));
        }

        let serving = Arc::clone(&shared);
        let spawned = std::thread::Builder::new()
            .name(format!("{}-tunnel", shared.tag))
            .spawn(move || {
                serve(&serving, id, client);
                if let Ok(mut open) = serving.open.lock() {
                    open.retain(|(at, _, _)| *at != id);
                }
            });
        if let Err(e) = spawned {
            log::warn!("{}: proxy couldn't start a tunnel: {e}", shared.tag);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Ask {
    Connect {
        host: String,
        port: u16,
    },
    Forward {
        host: String,
        port: u16,
        head: Vec<u8>,
    },
}

fn serve(shared: &Shared, id: u64, mut client: TcpStream) {
    let _ = client.set_read_timeout(Some(HEAD_TIMEOUT));

    let (head, rest) = match read_head(&mut client) {
        Ok(read) => read,
        Err(e) => {
            log::debug!("{}: proxy dropped a client: {e}", shared.tag);
            return;
        }
    };

    let ask = match parse(&head) {
        Ok(ask) => ask,
        Err(e) => {
            log::warn!("{}: proxy refused a request: {e}", shared.tag);
            answer(&client, 400, "Bad Request", &format!("rox: {e}\n"));
            return;
        }
    };

    let (host, port, plain) = match &ask {
        Ask::Connect { host, port } => (host.as_str(), *port, false),
        Ask::Forward { host, port, .. } => (host.as_str(), *port, true),
    };
    let target = format!("{}:{port}", display_host(host));

    let upstream = match reach(shared, host, port, plain) {
        Ok(upstream) => upstream,
        Err(Reach::Refused(why)) => {
            log::warn!("{}: proxy refused {target}: {why}", shared.tag);
            let body = format!("rox refused {target}: {why}\n");

            // Noted before the answer goes out, so the refusal is on record by the time the caller hears of it.
            shared.refusals.note(Refusal { target, why });
            answer(&client, 403, "Forbidden", &body);
            return;
        }
        Err(Reach::Failed(e)) => {
            log::info!("{}: proxy couldn't reach {target}: {e}", shared.tag);
            answer(
                &client,
                502,
                "Bad Gateway",
                &format!("rox couldn't reach {target}: {e}\n"),
            );
            return;
        }
    };

    if let (Ok(copy), Ok(mut open)) = (upstream.try_clone(), shared.open.lock())
        && let Some(entry) = open.iter_mut().find(|(at, _, _)| *at == id)
    {
        entry.2 = Some(copy);
    }

    if shared.stopped.load(Ordering::Acquire) {
        let _ = upstream.shutdown(Shutdown::Both);
        return;
    }

    let mut upstream = upstream;
    let began = match ask {
        Ask::Connect { .. } => client
            .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
            .and_then(|()| upstream.write_all(&rest)),
        Ask::Forward { head, .. } => upstream
            .write_all(&head)
            .and_then(|()| upstream.write_all(&rest)),
    };
    if began.is_err() {
        return;
    }

    log::debug!("{}: proxy opened {target}", shared.tag);
    splice(shared, client, upstream);
}

enum Reach {
    Refused(Why),
    Failed(io::Error),
}

fn reach(shared: &Shared, host: &str, port: u16, plain: bool) -> Result<TcpStream, Reach> {
    let target = shared
        .targets
        .iter()
        .find(|target| target.matches(host, port))
        .ok_or(Reach::Refused(Why::Undeclared))?;
    if plain && !target.plain {
        return Err(Reach::Refused(Why::NotPlain));
    }

    let addresses: Vec<IpAddr> = match &target.name {
        Name::Ip(ip) => vec![*ip],
        Name::Exact(_) | Name::Wildcard(_) => {
            let found = shared
                .net
                .resolve(host, port)
                .map_err(|e| Reach::Refused(Why::Unresolved(e.to_string())))?;
            let public: Vec<IpAddr> = found
                .iter()
                .copied()
                .filter(|ip| hosts::class(*ip) == Class::Public)
                .collect();

            if public.is_empty() {
                let worst = match found.iter().any(|ip| hosts::class(*ip) == Class::Private) {
                    true => Class::Private,
                    false => Class::Special,
                };
                return Err(match found.is_empty() {
                    true => Reach::Refused(Why::Unresolved("no address".into())),
                    false => Reach::Refused(Why::Resolves(worst)),
                });
            }
            public
        }
    };

    // The address checked is the one dialled: nothing is looked up twice.
    let mut last = io::Error::new(io::ErrorKind::NotFound, "no address");
    for ip in addresses {
        match shared
            .net
            .connect(SocketAddr::new(ip, port), CONNECT_TIMEOUT)
        {
            Ok(stream) => return Ok(stream),
            Err(e) => last = e,
        }
    }

    Err(Reach::Failed(last))
}

fn splice(shared: &Shared, client: TcpStream, upstream: TcpStream) {
    let clock = Clock {
        began: Instant::now(),
        last: Arc::new(AtomicU64::new(0)),
    };

    let (Ok(client_out), Ok(upstream_in)) = (client.try_clone(), upstream.try_clone()) else {
        return;
    };

    let back = {
        let clock = clock.clone();
        std::thread::Builder::new()
            .name(format!("{}-tunnel-back", shared.tag))
            .spawn(move || pump(upstream_in, client_out, &clock))
    };

    pump(client, upstream, &clock);
    if let Ok(back) = back {
        let _ = back.join();
    }
}

#[derive(Clone)]
struct Clock {
    began: Instant,
    last: Arc<AtomicU64>,
}

impl Clock {
    fn now(&self) -> u64 {
        self.began.elapsed().as_millis() as u64
    }
}

fn pump(mut from: TcpStream, mut to: TcpStream, clock: &Clock) {
    let _ = from.set_read_timeout(Some(TICK));
    let mut buf = vec![0u8; 32 * 1024];

    loop {
        match from.read(&mut buf) {
            Ok(0) => {
                let _ = to.shutdown(Shutdown::Write);
                return;
            }

            Ok(n) => {
                if to.write_all(&buf[..n]).is_err() {
                    let _ = from.shutdown(Shutdown::Both);
                    return;
                }
                clock.last.store(clock.now(), Ordering::Relaxed);
            }

            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                let quiet = clock
                    .now()
                    .saturating_sub(clock.last.load(Ordering::Relaxed));
                if quiet >= IDLE.as_millis() as u64 {
                    let _ = from.shutdown(Shutdown::Both);
                    let _ = to.shutdown(Shutdown::Both);
                    return;
                }
            }

            Err(_) => {
                let _ = to.shutdown(Shutdown::Both);
                return;
            }
        }
    }
}

fn read_head(client: &mut TcpStream) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    let deadline = Instant::now() + HEAD_TIMEOUT;

    loop {
        if let Some(at) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = got.split_off(at + 4);
            return Ok((got, rest));
        }
        if got.len() > HEAD_MAX {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "head too long"));
        }
        if Instant::now() > deadline {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "head too slow"));
        }

        match client.read(&mut buf)? {
            0 => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "closed")),
            n => got.extend_from_slice(&buf[..n]),
        }
    }
}

fn parse(head: &[u8]) -> Result<Ask, String> {
    let text = std::str::from_utf8(head).map_err(|_| "the request isn't text")?;
    let mut lines = text.split("\r\n");
    let line = lines.next().unwrap_or_default();

    let mut words = line.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (words.next(), words.next(), words.next(), words.next())
    else {
        return Err("the request line isn't a method, a target and a version".into());
    };
    if !version.starts_with("HTTP/1.") {
        return Err(format!("{version} isn't HTTP/1"));
    }

    if method == "CONNECT" {
        let (host, port) = authority(target, None)?;
        return Ok(Ask::Connect { host, port });
    }

    let Some(after) = target.strip_prefix("http://") else {
        return Err(match target.starts_with("https://") {
            true => "an https:// request goes through CONNECT".into(),
            false => format!("{target} isn't an absolute http:// URL"),
        });
    };
    let (authority_text, path) = match after.find(['/', '?']) {
        Some(at) => (&after[..at], &after[at..]),
        None => (after, "/"),
    };
    let path = match path.starts_with('?') {
        true => format!("/{path}"),
        false => path.to_string(),
    };
    let (host, port) = authority(authority_text, Some(80))?;

    // One request per connection, so every request's host is checked.
    let mut out = format!("{method} {path} {version}\r\n");
    for header in lines.filter(|line| !line.is_empty()) {
        let name = header
            .split(':')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if name.starts_with("proxy-") || name == "connection" || name == "keep-alive" {
            continue;
        }
        out.push_str(header);
        out.push_str("\r\n");
    }
    out.push_str("Connection: close\r\n\r\n");

    Ok(Ask::Forward {
        host,
        port,
        head: out.into_bytes(),
    })
}

fn authority(text: &str, default: Option<u16>) -> Result<(String, u16), String> {
    if text.contains('@') {
        return Err("a target with credentials in it".into());
    }

    let (host, port) = match text.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, Some(port)),
        _ => (text, None),
    };
    let port = match (port, default) {
        (Some(port), _) => port
            .parse::<u16>()
            .map_err(|_| format!("{text} has a bad port"))?,
        (None, Some(default)) => default,
        (None, None) => return Err(format!("{text} has no port")),
    };
    if host.is_empty() || port == 0 {
        return Err(format!("{text} isn't a host and a port"));
    }

    Ok((host.to_ascii_lowercase(), port))
}

/// Cut and without control characters, since the plugin chose it.
fn display_host(host: &str) -> String {
    crate::shown::plain(host, 253, false)
}

fn answer(mut client: &TcpStream, code: u16, reason: &str, body: &str) {
    let reply = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = client.write_all(reply.as_bytes());
    let _ = client.shutdown(Shutdown::Both);
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::os::fd::OwnedFd;

    struct Stand {
        names: HashMap<String, Vec<IpAddr>>,
        servers: HashMap<IpAddr, SocketAddr>,
        dialled: Mutex<Vec<SocketAddr>>,
    }

    impl Net for Stand {
        fn resolve(&self, host: &str, _port: u16) -> io::Result<Vec<IpAddr>> {
            self.names
                .get(host)
                .cloned()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "unknown name"))
        }

        fn connect(&self, to: SocketAddr, timeout: Duration) -> io::Result<TcpStream> {
            self.dialled.lock().unwrap().push(to);
            let server = self
                .servers
                .get(&to.ip())
                .ok_or_else(|| io::Error::new(io::ErrorKind::ConnectionRefused, "nothing there"))?;
            TcpStream::connect_timeout(server, timeout)
        }
    }

    fn echo() -> SocketAddr {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = server.local_addr().unwrap();
        std::thread::spawn(move || {
            for mut stream in server.incoming().flatten() {
                let mut buf = [0u8; 1024];
                let n = stream.read(&mut buf).unwrap_or(0);
                let _ = stream.write_all(b"echo ");
                let _ = stream.write_all(&buf[..n]);
            }
        });
        addr
    }

    struct Run {
        proxy: Proxy,
        at: SocketAddr,
        net: Arc<Stand>,
        refusals: Arc<Refusals>,
    }

    fn run(list: &[&str], names: &[(&str, &str)]) -> Run {
        let server = echo();
        let mut stand = Stand {
            names: HashMap::new(),
            servers: HashMap::new(),
            dialled: Mutex::new(Vec::new()),
        };
        for (name, ip) in names {
            let ip: IpAddr = ip.parse().unwrap();
            stand.names.entry(name.to_string()).or_default().push(ip);
            stand.servers.insert(ip, server);
        }
        stand
            .servers
            .insert("192.168.1.20".parse().unwrap(), server);
        let net = Arc::new(stand);

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let targets =
            hosts::parse_all(&list.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
        let refusals = Arc::new(Refusals::default());
        let proxy = Proxy::serve(
            "plugin test",
            OwnedFd::from(listener),
            targets,
            net.clone(),
            refusals.clone(),
        )
        .unwrap();

        Run {
            proxy,
            at,
            net,
            refusals,
        }
    }

    fn ask(at: SocketAddr, request: &str, then: &[u8]) -> String {
        let mut stream = TcpStream::connect(at).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        stream.write_all(then).unwrap();

        let mut got = Vec::new();
        let _ = stream.read_to_end(&mut got);
        String::from_utf8_lossy(&got).into_owned()
    }

    fn connect(host: &str) -> String {
        format!("CONNECT {host} HTTP/1.1\r\nHost: {host}\r\n\r\n")
    }

    #[test]
    fn a_listed_host_is_tunnelled_and_an_unlisted_one_refused() {
        let run = run(
            &["api.example.org", "*.cdn.example.org"],
            &[
                ("api.example.org", "93.184.0.10"),
                ("n1.cdn.example.org", "93.184.0.11"),
                ("other.example.org", "93.184.0.12"),
            ],
        );

        let got = ask(run.at, &connect("api.example.org:443"), b"hello");
        assert!(got.starts_with("HTTP/1.1 200"), "{got}");
        assert!(got.ends_with("echo hello"), "{got}");

        let got = ask(run.at, &connect("n1.cdn.example.org:443"), b"hi");
        assert!(got.ends_with("echo hi"), "{got}");

        let got = ask(run.at, &connect("other.example.org:443"), b"x");
        assert!(got.starts_with("HTTP/1.1 403"), "{got}");
        assert!(got.contains("doesn't list it"), "{got}");
        assert!(!got.contains("echo"));

        let got = ask(run.at, &connect("api.example.org:8443"), b"x");
        assert!(got.starts_with("HTTP/1.1 403"), "another port: {got}");

        let refused: Vec<String> = run.refusals.list().into_iter().map(|r| r.target).collect();
        assert_eq!(refused, ["other.example.org:443", "api.example.org:8443"]);

        let dialled = run.net.dialled.lock().unwrap().clone();
        assert_eq!(dialled.len(), 2, "{dialled:?}");
    }

    #[test]
    fn a_public_name_that_resolves_privately_is_refused_and_never_dialled() {
        let run = run(
            &["api.example.org", "sneaky.example.org", "meta.example.org"],
            &[
                ("api.example.org", "93.184.0.10"),
                ("sneaky.example.org", "192.168.1.20"),
                ("meta.example.org", "169.254.169.254"),
            ],
        );

        let got = ask(run.at, &connect("sneaky.example.org:443"), b"x");
        assert!(got.starts_with("HTTP/1.1 403"), "{got}");
        assert!(got.contains("your own network"), "{got}");

        let got = ask(run.at, &connect("meta.example.org:443"), b"x");
        assert!(got.contains("reserved address"), "{got}");

        assert!(
            run.net.dialled.lock().unwrap().is_empty(),
            "no private address dialled"
        );
        assert_eq!(run.refusals.list().len(), 2);
    }

    #[test]
    fn a_name_with_a_public_and_a_private_address_dials_only_the_public_one() {
        let run = run(
            &["api.example.org"],
            &[
                ("api.example.org", "192.168.1.20"),
                ("api.example.org", "93.184.0.10"),
            ],
        );

        let got = ask(run.at, &connect("api.example.org:443"), b"x");
        assert!(got.ends_with("echo x"), "{got}");
        assert_eq!(
            *run.net.dialled.lock().unwrap(),
            ["93.184.0.10:443".parse::<SocketAddr>().unwrap()]
        );
    }

    #[test]
    fn a_private_literal_the_manifest_names_is_reached() {
        let run = run(&["192.168.1.20:8000"], &[]);

        let got = ask(run.at, &connect("192.168.1.20:8000"), b"x");
        assert!(got.ends_with("echo x"), "{got}");
    }

    #[test]
    fn plain_http_goes_only_to_an_entry_written_with_http() {
        let run = run(
            &["http://radio.example.net:8000", "api.example.org"],
            &[
                ("radio.example.net", "93.184.0.20"),
                ("api.example.org", "93.184.0.10"),
            ],
        );

        let get = "GET http://radio.example.net:8000/live?x=1 HTTP/1.1\r\nHost: radio.example.net:8000\r\nProxy-Connection: keep-alive\r\nUser-Agent: t\r\n\r\n";
        let got = ask(run.at, get, b"");
        assert!(got.starts_with("echo GET /live?x=1 HTTP/1.1\r\n"), "{got}");
        assert!(got.contains("User-Agent: t\r\n"), "{got}");
        assert!(got.contains("Connection: close\r\n"), "{got}");
        assert!(
            !got.to_ascii_lowercase().contains("proxy-connection"),
            "{got}"
        );

        let get = "GET http://api.example.org:443/ HTTP/1.1\r\nHost: api.example.org\r\n\r\n";
        let got = ask(run.at, get, b"");
        assert!(got.starts_with("HTTP/1.1 403"), "{got}");
        assert!(got.contains("not plain HTTP"), "{got}");

        let got = ask(run.at, "GET https://api.example.org/ HTTP/1.1\r\n\r\n", b"");
        assert!(got.starts_with("HTTP/1.1 400"), "{got}");
    }

    #[test]
    fn junk_and_credentials_are_bad_requests() {
        let run = run(&["api.example.org"], &[("api.example.org", "93.184.0.10")]);

        for request in [
            "HELLO\r\n\r\n",
            "CONNECT api.example.org HTTP/1.1\r\n\r\n",
            "CONNECT user@api.example.org:443 HTTP/1.1\r\n\r\n",
            "CONNECT api.example.org:443 SPDY/3\r\n\r\n",
        ] {
            let got = ask(run.at, request, b"");
            assert!(got.starts_with("HTTP/1.1 400"), "{request:?}: {got}");
        }
        assert!(
            run.refusals.list().is_empty(),
            "a bad request isn't a refusal"
        );
    }

    #[test]
    fn a_stopped_proxy_closes_its_tunnels_and_listens_no_more() {
        let run = run(&["api.example.org"], &[("api.example.org", "93.184.0.10")]);

        let mut held = TcpStream::connect(run.at).unwrap();
        held.write_all(connect("api.example.org:443").as_bytes())
            .unwrap();
        let mut status = [0u8; 12];
        held.read_exact(&mut status).unwrap();
        assert_eq!(&status, b"HTTP/1.1 200");

        let deadline = Instant::now() + Duration::from_secs(5);
        while run.proxy.open() == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(run.proxy.open(), 1);

        run.proxy.stop();

        held.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut rest = Vec::new();
        let _ = held.read_to_end(&mut rest);
        let deadline = Instant::now() + Duration::from_secs(5);
        while run.proxy.open() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(run.proxy.open(), 0, "every tunnel closed");

        let late = TcpStream::connect(run.at).and_then(|mut s| {
            s.set_read_timeout(Some(Duration::from_secs(2)))?;
            s.write_all(connect("api.example.org:443").as_bytes())?;
            let mut buf = [0u8; 1];
            s.read(&mut buf)
        });
        assert!(!matches!(late, Ok(n) if n > 0), "{late:?}");
    }

    #[test]
    fn a_refusal_names_the_target_once_and_keeps_the_newest() {
        let refusals = Refusals::default();
        for n in 0..12 {
            refusals.note(Refusal {
                target: format!("h{n}.example.org:443"),
                why: Why::Undeclared,
            });
        }
        refusals.note(Refusal {
            target: "h11.example.org:443".into(),
            why: Why::Undeclared,
        });

        let list = refusals.list();
        assert_eq!(list.len(), hosts::REFUSALS_KEPT);
        assert_eq!(list.last().unwrap().target, "h11.example.org:443");
        assert_eq!(list.first().unwrap().target, "h4.example.org:443");
    }
}
