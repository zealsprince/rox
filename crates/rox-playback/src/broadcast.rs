//! Fed on the decode thread after the chain. The feed never blocks: chunks cross a bounded
//! channel and are dropped when the sink can't keep up.

use std::io::{BufRead as _, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::Duration;

use base64::Engine as _;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};

#[derive(Clone, PartialEq)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub tls: bool,
    pub mount: String,
    pub user: String,
    pub password: String,
    pub name: String,
    pub bitrate: u32,
}

const FEED_BUFFER: usize = 64;

const RETRY: Duration = Duration::from_secs(5);

const IO_TIMEOUT: Duration = Duration::from_secs(10);

static ACTIVE: AtomicBool = AtomicBool::new(false);

static ENABLED: AtomicBool = AtomicBool::new(false);

static FEED: RwLock<Option<SyncSender<Chunk>>> = RwLock::new(None);

static STOP: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

static SONG: Mutex<Option<String>> = Mutex::new(None);
static SONG_DIRTY: AtomicBool = AtomicBool::new(false);

struct Chunk {
    rate: u32,
    samples: Vec<f32>,
}

pub fn feed(samples: &[f32], rate: u32) {
    if !ACTIVE.load(Ordering::Relaxed) || samples.is_empty() {
        return;
    }
    let Ok(feed) = FEED.read() else { return };
    let Some(tx) = feed.as_ref() else { return };
    match tx.try_send(Chunk {
        rate,
        samples: samples.to_vec(),
    }) {
        Ok(()) | Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {}
    }
}

pub fn set_song(song: String) {
    *SONG.lock().unwrap() = Some(song);
    SONG_DIRTY.store(true, Ordering::Release);
}

pub fn configure(config: Option<Config>) {
    ENABLED.store(config.is_some(), Ordering::Relaxed);
    ACTIVE.store(false, Ordering::Relaxed);
    if let Some(stop) = STOP.lock().unwrap().take() {
        stop.store(true, Ordering::Relaxed);
    }
    *FEED.write().unwrap() = None;

    let Some(config) = config else { return };
    if config.host.trim().is_empty() {
        log::warn!("broadcast: configured without a host, staying off");
        return;
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(FEED_BUFFER);
    let stop = Arc::new(AtomicBool::new(false));
    *STOP.lock().unwrap() = Some(stop.clone());
    *FEED.write().unwrap() = Some(tx);
    ACTIVE.store(true, Ordering::Relaxed);
    SONG_DIRTY.store(true, Ordering::Release);
    std::thread::spawn(move || sink(config, rx, stop));
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

fn sink(config: Config, rx: Receiver<Chunk>, stop: Arc<AtomicBool>) {
    let mount = normalized_mount(&config.mount);
    loop {
        if stop.load(Ordering::Relaxed) {
            return;
        }

        match serve_connection(&config, &mount, &rx, &stop) {
            Served::Stopped => return,
            Served::Failed(err) => {
                log::warn!("broadcast: {err}; retrying in {}s", RETRY.as_secs());
            }
        }

        while rx.try_recv().is_ok() {}
        let waited = std::time::Instant::now();
        while waited.elapsed() < RETRY {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

enum Served {
    Stopped,
    Failed(String),
}

fn serve_connection(
    config: &Config,
    mount: &str,
    rx: &Receiver<Chunk>,
    stop: &Arc<AtomicBool>,
) -> Served {
    let first = loop {
        if stop.load(Ordering::Relaxed) {
            return Served::Stopped;
        }
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(chunk) => break chunk,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Served::Stopped,
        }
    };

    let mut encoder = match Encoder::new(first.rate, config.bitrate) {
        Ok(encoder) => encoder,
        Err(err) => return Served::Failed(format!("encoder: {err}")),
    };
    let mut stream = match dial(config).and_then(|stream| connect(stream, config, mount)) {
        Ok(stream) => stream,
        Err(err) => return Served::Failed(err),
    };
    log::info!(
        "broadcast: streaming to {}:{}{} at {} kbps",
        config.host,
        config.port,
        mount,
        encoder.bitrate
    );

    let mut chunk = Some(first);
    loop {
        if stop.load(Ordering::Relaxed) {
            return Served::Stopped;
        }
        if SONG_DIRTY.swap(false, Ordering::AcqRel)
            && let Some(song) = SONG.lock().unwrap().clone()
            && let Err(err) =
                dial(config).and_then(|stream| push_metadata(stream, config, mount, &song))
        {
            log::debug!("broadcast: metadata update failed: {err}");
        }
        let Some(current) = chunk.take() else {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(next) => chunk = Some(next),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Served::Stopped,
            }
            continue;
        };
        if current.rate != encoder.rate {
            return Served::Failed(format!(
                "device rate moved {} -> {}, reopening the stream",
                encoder.rate, current.rate
            ));
        }
        let bytes = match encoder.encode(&current.samples) {
            Ok(bytes) => bytes,
            Err(err) => return Served::Failed(format!("encoder: {err}")),
        };
        if let Err(err) = stream.write_all(bytes) {
            return Served::Failed(format!("connection lost: {err}"));
        }
    }
}

fn normalized_mount(mount: &str) -> String {
    let trimmed = mount.trim().trim_start_matches('/');
    if trimmed.is_empty() {
        "/rox".to_string()
    } else {
        format!("/{trimmed}")
    }
}

trait Wire: Read + Write {}

impl<T: Read + Write> Wire for T {}

/// The public authorities, the same set the HTTP client trusts.
static TRUSTED: LazyLock<Arc<ClientConfig>> = LazyLock::new(|| {
    trusting(RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    })
});

fn trusting(roots: RootCertStore) -> Arc<ClientConfig> {
    // Named, since rustls panics on a default provider when a build turns on two.
    let config =
        ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .expect("ring has suites for every default version")
            .with_root_certificates(roots)
            .with_no_client_auth();

    Arc::new(config)
}

fn dial(config: &Config) -> Result<Box<dyn Wire>, String> {
    let addr = (config.host.as_str(), config.port);
    let socket = TcpStream::connect(addr).map_err(|e| format!("{}: {e}", config.host))?;
    socket.set_write_timeout(Some(IO_TIMEOUT)).ok();
    socket.set_read_timeout(Some(IO_TIMEOUT)).ok();
    socket.set_nodelay(true).ok();

    secured(socket, config, &TRUSTED)
}

/// With TLS on, the certificate is checked before this returns, and a failure never falls back to
/// the plain socket: what follows on the stream is the login.
fn secured(
    mut socket: impl Wire + 'static,
    config: &Config,
    tls: &Arc<ClientConfig>,
) -> Result<Box<dyn Wire>, String> {
    if !config.tls {
        return Ok(Box::new(socket));
    }

    let fail = |e: &dyn std::fmt::Display| format!("{}: TLS: {e}", config.host);
    let name = ServerName::try_from(config.host.clone()).map_err(|e| fail(&e))?;
    let mut session = ClientConnection::new(tls.clone(), name).map_err(|e| fail(&e))?;
    while session.is_handshaking() {
        session.complete_io(&mut socket).map_err(|e| fail(&e))?;
    }

    Ok(Box::new(StreamOwned::new(session, socket)))
}

fn connect(
    mut stream: Box<dyn Wire>,
    config: &Config,
    mount: &str,
) -> Result<Box<dyn Wire>, String> {
    let auth = base64::engine::general_purpose::STANDARD
        .encode(format!("{}:{}", config.user, config.password));
    let mut request = format!(
        "PUT {mount} HTTP/1.1\r\n\
         Host: {}:{}\r\n\
         Authorization: Basic {auth}\r\n\
         User-Agent: rox/{}\r\n\
         Accept: */*\r\n\
         Content-Type: audio/mpeg\r\n\
         Ice-Public: 0\r\n\
         Ice-Audio-Info: bitrate={}\r\n\
         Expect: 100-continue\r\n",
        config.host,
        config.port,
        env!("CARGO_PKG_VERSION"),
        config.bitrate,
    );
    if !config.name.trim().is_empty() {
        request.push_str(&format!("Ice-Name: {}\r\n", config.name.trim()));
    }
    request.push_str("\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("handshake: {e}"))?;

    let mut reader = BufReader::new(&mut stream);
    for _ in 0..2 {
        let status = read_response(&mut reader)?;
        if status.contains(" 100 ") {
            continue;
        }
        if status.contains(" 200 ") {
            return Ok(stream);
        }
        return Err(format!("server refused the source: {}", status.trim()));
    }
    Err("server never accepted the source".into())
}

fn read_response(reader: &mut BufReader<&mut Box<dyn Wire>>) -> Result<String, String> {
    let mut status = String::new();
    reader
        .read_line(&mut status)
        .map_err(|e| format!("handshake: {e}"))?;
    if status.is_empty() {
        return Err("server closed the connection mid-handshake".into());
    }
    loop {
        let mut line = String::new();
        let read = reader
            .read_line(&mut line)
            .map_err(|e| format!("handshake: {e}"))?;
        if read == 0 || line == "\r\n" || line == "\n" {
            return Ok(status);
        }
    }
}

fn push_metadata(
    mut stream: Box<dyn Wire>,
    config: &Config,
    mount: &str,
    song: &str,
) -> Result<(), String> {
    let auth = base64::engine::general_purpose::STANDARD
        .encode(format!("{}:{}", config.user, config.password));
    let request = format!(
        "GET /admin/metadata?mode=updinfo&mount={}&song={} HTTP/1.0\r\n\
         Host: {}:{}\r\n\
         Authorization: Basic {auth}\r\n\
         User-Agent: rox/{}\r\n\r\n",
        percent_encode(mount),
        percent_encode(song),
        config.host,
        config.port,
        env!("CARGO_PKG_VERSION"),
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| e.to_string())?;

    let mut sink = Vec::new();
    let _ = stream.read_to_end(&mut sink);
    Ok(())
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

struct Encoder {
    encoder: mp3lame_encoder::Encoder,
    rate: u32,
    bitrate: u32,
    pcm: Vec<i16>,
    out: Vec<u8>,
}

impl Encoder {
    fn new(rate: u32, bitrate: u32) -> Result<Encoder, String> {
        let mut builder = mp3lame_encoder::Builder::new().ok_or("out of memory")?;
        builder.set_num_channels(2).map_err(|e| e.to_string())?;
        builder.set_sample_rate(rate).map_err(|e| e.to_string())?;
        let bitrate = nearest_bitrate(bitrate);
        builder.set_brate(bitrate.0).map_err(|e| e.to_string())?;
        builder
            .set_quality(mp3lame_encoder::Quality::Good)
            .map_err(|e| e.to_string())?;
        Ok(Encoder {
            encoder: builder.build().map_err(|e| e.to_string())?,
            rate,
            bitrate: bitrate.1,
            pcm: Vec::new(),
            out: Vec::new(),
        })
    }

    fn encode(&mut self, samples: &[f32]) -> Result<&[u8], String> {
        self.pcm.clear();
        self.pcm.extend(
            samples
                .iter()
                .map(|&s| (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16),
        );
        self.out.clear();
        let need = mp3lame_encoder::max_required_buffer_size(self.pcm.len() / 2);
        self.out.reserve(need);
        let input = mp3lame_encoder::InterleavedPcm(self.pcm.as_slice());
        let written = self
            .encoder
            .encode(input, self.out.spare_capacity_mut())
            .map_err(|e| e.to_string())?;
        // encode wrote `written` bytes into the reserved spare capacity.
        unsafe { self.out.set_len(written) };
        Ok(&self.out)
    }
}

fn nearest_bitrate(kbps: u32) -> (mp3lame_encoder::Bitrate, u32) {
    use mp3lame_encoder::Bitrate;
    let steps: [(Bitrate, u32); 8] = [
        (Bitrate::Kbps96, 96),
        (Bitrate::Kbps112, 112),
        (Bitrate::Kbps128, 128),
        (Bitrate::Kbps160, 160),
        (Bitrate::Kbps192, 192),
        (Bitrate::Kbps224, 224),
        (Bitrate::Kbps256, 256),
        (Bitrate::Kbps320, 320),
    ];
    let want = if kbps == 0 { 192 } else { kbps };
    steps
        .into_iter()
        .min_by_key(|&(_, step)| step.abs_diff(want))
        .expect("the step table is not empty")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_never_blocks_however_dead_the_sink() {
        configure(Some(Config {
            host: "127.0.0.1".into(),
            port: 1,
            tls: false,
            mount: "/test".into(),
            user: "source".into(),
            password: "hackme".into(),
            name: String::new(),
            bitrate: 192,
        }));
        let chunk = vec![0.0f32; 4096];

        for _ in 0..FEED_BUFFER * 4 {
            feed(&chunk, 48_000);
        }
        configure(None);
        assert!(!ACTIVE.load(Ordering::Relaxed));
        feed(&chunk, 48_000);
    }

    // Self-signed for `localhost`, so a client trusts it only when it's handed over as a root.
    const CERT: &[u8] = include_bytes!("../tests/fixtures/broadcast-localhost.cert.der");
    const KEY: &[u8] = include_bytes!("../tests/fixtures/broadcast-localhost.key.der");

    fn config_for(host: &str, tls: bool) -> Config {
        Config {
            host: host.into(),
            port: 8000,
            tls,
            mount: "/test".into(),
            user: "source".into(),
            password: "hackme".into(),
            name: String::new(),
            bitrate: 192,
        }
    }

    /// A connection held in memory, so no firewall has a say in the tests.
    struct Pipe {
        from: std::io::PipeReader,
        to: std::io::PipeWriter,
    }

    impl Read for Pipe {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            self.from.read(buffer)
        }
    }

    impl Write for Pipe {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.to.write(bytes)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            self.to.flush()
        }
    }

    fn pipes() -> (Pipe, Pipe) {
        let (client_from, server_to) = std::io::pipe().unwrap();
        let (server_from, client_to) = std::io::pipe().unwrap();

        (
            Pipe {
                from: client_from,
                to: client_to,
            },
            Pipe {
                from: server_from,
                to: server_to,
            },
        )
    }

    fn trusting_the_fixture() -> Arc<ClientConfig> {
        let mut roots = RootCertStore::empty();
        roots.add(CERT.into()).unwrap();
        trusting(roots)
    }

    /// Answers a request with `200 OK` and gives back what it could read.
    fn server(tls: bool) -> (Pipe, std::thread::JoinHandle<Vec<u8>>) {
        let (client, socket) = pipes();

        let thread = std::thread::spawn(move || {
            let mut stream: Box<dyn Wire> = match tls {
                true => {
                    let provider = Arc::new(rustls::crypto::ring::default_provider());
                    let key = rustls::pki_types::PrivatePkcs8KeyDer::from(KEY);
                    let config = rustls::ServerConfig::builder_with_provider(provider)
                        .with_safe_default_protocol_versions()
                        .unwrap()
                        .with_no_client_auth()
                        .with_single_cert(vec![CERT.into()], key.into())
                        .unwrap();
                    let session = rustls::ServerConnection::new(Arc::new(config)).unwrap();
                    Box::new(StreamOwned::new(session, socket))
                }
                false => Box::new(socket),
            };

            let mut heard = Vec::new();
            let mut buffer = [0; 4096];
            while let Ok(read @ 1..) = stream.read(&mut buffer) {
                heard.extend_from_slice(&buffer[..read]);
                if heard.ends_with(b"\r\n\r\n") {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n");
                    break;
                }
                // A handshake a plain server can't answer.
                if heard[0] == 0x16 {
                    let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n");
                    break;
                }
            }

            heard
        });

        (client, thread)
    }

    fn has_login(heard: &[u8]) -> bool {
        let login = b"Authorization: Basic c291cmNlOmhhY2ttZQ==";
        heard.windows(login.len()).any(|at| at == login)
    }

    #[test]
    fn the_source_and_its_titles_log_in_with_and_without_tls() {
        let trusted = trusting_the_fixture();

        for tls in [false, true] {
            let (socket, server_thread) = server(tls);
            let config = config_for("localhost", tls);
            let stream = secured(socket, &config, &trusted).unwrap();
            drop(connect(stream, &config, "/test").unwrap());
            let heard = server_thread.join().unwrap();
            assert!(heard.starts_with(b"PUT /test "), "tls: {tls}");
            assert!(has_login(&heard), "tls: {tls}");

            let (socket, server_thread) = server(tls);
            let config = config_for("localhost", tls);
            let stream = secured(socket, &config, &trusted).unwrap();
            push_metadata(stream, &config, "/test", "A - B").unwrap();
            let heard = server_thread.join().unwrap();
            assert!(heard.starts_with(b"GET /admin/metadata?"), "tls: {tls}");
            assert!(has_login(&heard), "tls: {tls}");
        }
    }

    #[test]
    fn a_certificate_that_fails_its_check_ends_the_connection() {
        let (socket, server_thread) = server(true);
        let err = secured(socket, &config_for("localhost", true), &TRUSTED)
            .err()
            .expect("nobody public signed it");
        assert!(err.contains("certificate"), "{err}");
        assert!(server_thread.join().unwrap().is_empty());

        let (socket, server_thread) = server(true);
        let err = secured(
            socket,
            &config_for("127.0.0.1", true),
            &trusting_the_fixture(),
        )
        .err()
        .expect("it names another host");
        assert!(err.contains("certificate"), "{err}");
        assert!(server_thread.join().unwrap().is_empty());
    }

    #[test]
    fn a_plain_server_never_hears_the_login_with_tls_on() {
        let (socket, server_thread) = server(false);
        let config = config_for("localhost", true);
        assert!(secured(socket, &config, &TRUSTED).is_err());

        let heard = server_thread.join().unwrap();
        assert_eq!(heard.first(), Some(&0x16), "a TLS handshake");
        assert!(!has_login(&heard));
    }

    #[test]
    fn mounts_normalize_and_queries_escape() {
        assert_eq!(normalized_mount("live"), "/live");
        assert_eq!(normalized_mount("/live"), "/live");
        assert_eq!(normalized_mount("  "), "/rox");
        assert_eq!(percent_encode("a b&c"), "a%20b%26c");
        assert_eq!(percent_encode("/live"), "/live");
    }

    #[test]
    fn bitrates_snap_to_lame_steps() {
        assert_eq!(nearest_bitrate(0).1, 192);
        assert_eq!(nearest_bitrate(190).1, 192);
        assert_eq!(nearest_bitrate(64).1, 96);
        assert_eq!(nearest_bitrate(999).1, 320);
    }
}
