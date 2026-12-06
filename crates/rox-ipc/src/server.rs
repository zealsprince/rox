use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, SyncSender};
use std::time::Duration;

use serde_json::{Value, json};

use crate::events::Events;
use crate::protocol::{PROTOCOL_VERSION, RequestFrame, ResponseFrame, RpcError};

/// Stops a peer feeding an endless line into the reader.
const MAX_FRAME_BYTES: u64 = 1024 * 1024;

const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);

const OUTBOUND_BUFFER: usize = 128;

pub struct Request {
    pub method: String,
    pub params: Value,
    responder: SyncSender<Result<Value, RpcError>>,
}

impl Request {
    pub fn respond(self, result: Result<Value, RpcError>) {
        let _ = self.responder.send(result);
    }

    pub fn into_parts(self) -> (String, Value, Responder) {
        (self.method, self.params, Responder(self.responder))
    }
}

pub struct Responder(SyncSender<Result<Value, RpcError>>);

impl Responder {
    pub fn respond(self, result: Result<Value, RpcError>) {
        let _ = self.0.send(result);
    }
}

pub struct Server {
    #[cfg(unix)]
    listener: std::os::unix::net::UnixListener,
    #[cfg(windows)]
    listener: interprocess::local_socket::Listener,
    path: PathBuf,
    inode: Option<u64>,
}

#[derive(Clone)]
pub struct Cleanup {
    path: PathBuf,
    inode: Option<u64>,
}

impl Cleanup {
    pub fn remove(&self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            let live = std::fs::metadata(&self.path).ok().map(|meta| meta.ino());
            if self.inode.is_some() && live == self.inode {
                let _ = std::fs::remove_file(&self.path);
            }
        }
        #[cfg(not(unix))]
        let _ = (&self.path, &self.inode);
    }
}

impl Server {
    /// Binds the first of `paths` that takes it, unless a rox already answers at any of them.
    pub fn bind_first(paths: &[PathBuf]) -> Result<Server, String> {
        // Checked across all of them first: a rox that fell back past the runtime folder must
        // not have a second one bind in front of it.
        #[cfg(unix)]
        if let Some(live) = paths
            .iter()
            .find(|path| std::os::unix::net::UnixStream::connect(path).is_ok())
        {
            return Err(format!(
                "another instance already serves {}",
                live.display()
            ));
        }

        let mut failed = Vec::new();
        for path in paths {
            match Server::bind(path) {
                Ok(server) => return Ok(server),
                Err(err) => failed.push(format!("{}: {err}", path.display())),
            }
        }

        Err(failed.join("; "))
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
}

#[cfg(unix)]
impl Server {
    pub fn bind(path: &std::path::Path) -> Result<Server, String> {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        use std::os::unix::net::{UnixListener, UnixStream};

        if UnixStream::connect(path).is_ok() {
            return Err("another instance already serves this socket".into());
        }
        // Bind under our own name and rename into place: two racing binds can't delete each other's
        // socket.
        crate::ensure_socket_dir(path);
        let staging = path.with_extension(format!("{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&staging);
        let listener = UnixListener::bind(&staging).map_err(|e| e.to_string())?;
        // User-only: the socket drives playback, and the data dir standing in for a runtime dir
        // isn't private.
        let _ = std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o600));
        if let Err(err) = std::fs::rename(&staging, path) {
            let _ = std::fs::remove_file(&staging);
            return Err(err.to_string());
        }
        Ok(Server {
            listener,
            path: path.to_path_buf(),
            inode: std::fs::metadata(path).ok().map(|meta| meta.ino()),
        })
    }

    pub fn spawn(self) -> (async_channel::Receiver<Request>, Events, Cleanup) {
        let (tx, requests) = async_channel::unbounded();
        let events = Events::new();
        let cleanup = Cleanup {
            path: self.path,
            inode: self.inode,
        };
        let listener = self.listener;
        let broadcast = events.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let tx = tx.clone();
                let events = broadcast.clone();
                std::thread::spawn(move || {
                    let Ok(write_half) = stream.try_clone() else {
                        return;
                    };

                    let kill: Arc<dyn Fn() + Send + Sync> = match stream.try_clone() {
                        Ok(clone) => Arc::new(move || {
                            let _ = clone.shutdown(std::net::Shutdown::Both);
                        }),
                        Err(_) => Arc::new(|| {}),
                    };
                    connection(stream, write_half, tx, events, kill);
                });
            }
        });
        (requests, events, cleanup)
    }
}

#[cfg(windows)]
impl Server {
    pub fn bind(path: &std::path::Path) -> Result<Server, String> {
        use interprocess::local_socket::ListenerOptions;

        let name = crate::pipe_name(path).map_err(|e| e.to_string())?;
        let listener = match ListenerOptions::new().name(name).create_sync() {
            Ok(listener) => listener,
            Err(err) if crate::pipe_taken(&err) => {
                return Err("another instance already serves this pipe".into());
            }
            Err(err) => return Err(err.to_string()),
        };
        Ok(Server {
            listener,
            path: path.to_path_buf(),
            inode: None,
        })
    }

    pub fn spawn(self) -> (async_channel::Receiver<Request>, Events, Cleanup) {
        use interprocess::local_socket::traits::{ListenerExt as _, Stream as _};

        let (tx, requests) = async_channel::unbounded();
        let events = Events::new();
        let cleanup = Cleanup {
            path: self.path,
            inode: self.inode,
        };
        let listener = self.listener;
        let broadcast = events.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let tx = tx.clone();
                let events = broadcast.clone();
                std::thread::spawn(move || {
                    let (read_half, write_half) = stream.split();

                    let kill: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
                    connection(read_half, write_half, tx, events, kill);
                });
            }
        });
        (requests, events, cleanup)
    }
}

#[cfg(not(any(unix, windows)))]
impl Server {
    pub fn bind(_path: &std::path::Path) -> Result<Server, String> {
        Err("no control socket backend on this platform".into())
    }

    pub fn spawn(self) -> (async_channel::Receiver<Request>, Events, Cleanup) {
        unreachable!("bind never succeeds on this platform");
    }
}

#[cfg(any(unix, windows))]
fn connection<R: std::io::Read, W: std::io::Write + Send + 'static>(
    read_half: R,
    write_half: W,
    tx: async_channel::Sender<Request>,
    events: Events,
    kill: Arc<dyn Fn() + Send + Sync>,
) {
    let (out_tx, out_rx) = std::sync::mpsc::sync_channel::<Arc<[u8]>>(OUTBOUND_BUFFER);
    std::thread::spawn(move || {
        let mut writer = std::io::BufWriter::new(write_half);
        while let Ok(bytes) = out_rx.recv() {
            if writer
                .write_all(&bytes)
                .and_then(|_| writer.flush())
                .is_err()
            {
                return;
            }
        }
    });

    let mut reader = BufReader::new(read_half);
    let mut greeted = false;
    let mut subscribed = false;

    loop {
        let mut line = Vec::new();
        // Cap the frame instead of trusting read_until's appetite.
        match reader
            .by_ref()
            .take(MAX_FRAME_BYTES + 1)
            .read_until(b'\n', &mut line)
        {
            Ok(0) => return,
            Ok(_) if line.len() as u64 > MAX_FRAME_BYTES => {
                let _ = send_frame(
                    &out_tx,
                    ResponseFrame::error(Value::Null, RpcError::invalid_request("frame too long")),
                );
                return;
            }
            Ok(_) => {}
            Err(_) => return,
        }
        if line.iter().all(|b| b.is_ascii_whitespace()) {
            continue;
        }

        let frame: RequestFrame = match serde_json::from_slice(&line) {
            Ok(frame) => frame,
            Err(err) => {
                if send_frame(
                    &out_tx,
                    ResponseFrame::error(Value::Null, RpcError::parse_error(err)),
                )
                .is_err()
                {
                    return;
                }
                continue;
            }
        };

        let id = frame.id.clone();
        let response = if frame.method == "hello" {
            match hello(&frame.params) {
                Ok(result) => {
                    greeted = true;
                    ResponseFrame::result(id, result)
                }
                Err(err) => ResponseFrame::error(id, err),
            }
        } else if !greeted {
            ResponseFrame::error(id, RpcError::handshake_required())
        } else if frame.method == "subscribe" {
            if !subscribed {
                events.register(out_tx.clone(), kill.clone());
                subscribed = true;
            }
            ResponseFrame::result(id, json!({ "subscribed": true }))
        } else {
            match forward(&tx, frame) {
                Ok(result) => ResponseFrame::result(id, result),
                Err(err) => ResponseFrame::error(id, err),
            }
        };
        if send_frame(&out_tx, response).is_err() {
            return;
        }
    }
}

/// Anything but this build's exact protocol version is refused.
#[cfg(any(unix, windows))]
fn hello(params: &Value) -> Result<Value, RpcError> {
    let asked = params.get("protocol");
    match asked.and_then(Value::as_u64) {
        Some(v) if v == PROTOCOL_VERSION as u64 => Ok(json!({
            "name": "rox",
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": PROTOCOL_VERSION,
        })),
        Some(_) => Err(RpcError::unsupported_protocol(
            asked.cloned().unwrap_or(Value::Null),
        )),
        None => Err(RpcError::invalid_params(
            "hello takes {\"protocol\": <number>}",
        )),
    }
}

#[cfg(any(unix, windows))]
fn forward(tx: &async_channel::Sender<Request>, frame: RequestFrame) -> Result<Value, RpcError> {
    let (responder, answer) = std::sync::mpsc::sync_channel(1);
    tx.send_blocking(Request {
        method: frame.method,
        params: frame.params,
        responder,
    })
    .map_err(|_| RpcError::app("rox is shutting down"))?;
    match answer.recv_timeout(RESPONSE_TIMEOUT) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => Err(RpcError::timeout()),
        Err(RecvTimeoutError::Disconnected) => Err(RpcError::app("request dropped unanswered")),
    }
}

#[cfg(any(unix, windows))]
fn send_frame(out: &SyncSender<Arc<[u8]>>, frame: ResponseFrame) -> Result<(), ()> {
    let Ok(mut bytes) = serde_json::to_vec(&frame) else {
        return Err(());
    };
    bytes.push(b'\n');
    out.send(bytes.into()).map_err(|_| ())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::BufReader;
    use std::os::unix::net::UnixStream;

    /// Removes the socket on drop, so a panicking test doesn't leave it in the runtime folder.
    /// The path stays where `socket_in` puts it, inside the socket path length limit.
    struct ScratchSocket(PathBuf);

    impl AsRef<std::path::Path> for ScratchSocket {
        fn as_ref(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for ScratchSocket {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn scratch_socket(name: &str) -> ScratchSocket {
        let path = crate::socket_in(
            &std::env::temp_dir(),
            &format!("rox-ipc-test-{name}-{}.sock", std::process::id()),
        );
        crate::ensure_socket_dir(&path);
        let _ = std::fs::remove_file(&path);

        ScratchSocket(path)
    }

    fn serve(name: &str) -> (ScratchSocket, Events) {
        let path = scratch_socket(name);
        let server = Server::bind(path.as_ref()).expect("bind scratch socket");
        let (requests, events, _cleanup) = server.spawn();
        std::thread::spawn(move || {
            while let Ok(request) = requests.recv_blocking() {
                let answer = match request.method.as_str() {
                    "echo" => Ok(request.params.clone()),
                    other => Err(RpcError::method_not_found(other)),
                };
                request.respond(answer);
            }
        });
        (path, events)
    }

    fn call(stream: &mut UnixStream, line: &str) -> Value {
        stream.write_all(line.as_bytes()).unwrap();
        stream.write_all(b"\n").unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut response = String::new();
        reader.read_line(&mut response).unwrap();
        serde_json::from_str(&response).unwrap()
    }

    #[test]
    fn handshake_gates_methods_and_frames_round_trip() {
        let (path, _events) = serve("frames");
        let mut stream = UnixStream::connect(&path).unwrap();

        let refused = call(&mut stream, r#"{"id":1,"method":"echo","params":{}}"#);
        assert_eq!(refused["error"]["code"], -32001);

        let garbled = call(&mut stream, "{not json");
        assert_eq!(garbled["error"]["code"], -32700);

        let wrong = call(
            &mut stream,
            r#"{"id":2,"method":"hello","params":{"protocol":99}}"#,
        );
        assert_eq!(wrong["error"]["code"], -32002);

        let hello = call(
            &mut stream,
            r#"{"id":3,"method":"hello","params":{"protocol":1}}"#,
        );
        assert_eq!(hello["result"]["name"], "rox");

        let echoed = call(
            &mut stream,
            r#"{"id":4,"method":"echo","params":{"track":"a.flac"}}"#,
        );
        assert_eq!(echoed["result"]["track"], "a.flac");
        assert_eq!(echoed["id"], 4);

        let unknown = call(&mut stream, r#"{"id":5,"method":"nope","params":{}}"#);
        assert_eq!(unknown["error"]["code"], -32601);
    }

    #[test]
    fn events_reach_subscribers_only() {
        let (path, events) = serve("events");

        let mut subscriber = UnixStream::connect(&path).unwrap();
        call(
            &mut subscriber,
            r#"{"id":1,"method":"hello","params":{"protocol":1}}"#,
        );
        let subscribed = call(
            &mut subscriber,
            r#"{"id":2,"method":"subscribe","params":{}}"#,
        );
        assert_eq!(subscribed["result"]["subscribed"], true);

        let mut bystander = UnixStream::connect(&path).unwrap();
        call(
            &mut bystander,
            r#"{"id":1,"method":"hello","params":{"protocol":1}}"#,
        );

        events.emit("event.test", serde_json::json!({ "n": 1 }));

        let mut reader = BufReader::new(subscriber.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let frame: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(frame["method"], "event.test");
        assert_eq!(frame["params"]["n"], 1);
        assert!(frame.get("id").is_none());

        let echoed = call(
            &mut bystander,
            r#"{"id":9,"method":"echo","params":{"x":1}}"#,
        );
        assert_eq!(echoed["id"], 9);
        assert_eq!(echoed["result"]["x"], 1);
    }

    #[test]
    fn slow_subscriber_is_cut_not_waited_on() {
        let (path, events) = serve("slow");
        let mut subscriber = UnixStream::connect(&path).unwrap();
        // Before the flood: macOS refuses SO_RCVTIMEO with EINVAL once the server has closed its
        // end.
        subscriber
            .set_read_timeout(Some(std::time::Duration::from_secs(10)))
            .unwrap();
        call(
            &mut subscriber,
            r#"{"id":1,"method":"hello","params":{"protocol":1}}"#,
        );
        call(
            &mut subscriber,
            r#"{"id":2,"method":"subscribe","params":{}}"#,
        );

        let pad = "x".repeat(2048);
        for n in 0..10_000 {
            events.emit("event.flood", serde_json::json!({ "n": n, "pad": pad }));
        }

        let mut reader = BufReader::new(subscriber);
        let mut drained = 0usize;
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => drained += 1,
                Err(err) => panic!("subscriber socket neither drained nor closed: {err}"),
            }
            assert!(drained < 10_000, "the whole flood arrived; nobody was cut");
        }
    }

    #[test]
    fn socket_is_user_only() {
        use std::os::unix::fs::PermissionsExt as _;
        let path = scratch_socket("perm");
        let server = Server::bind(path.as_ref()).expect("bind scratch socket");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        drop(server);
    }

    #[test]
    fn a_place_that_wont_bind_falls_through_to_the_next() {
        // A path under a regular file can never be bound.
        let blocker = scratch_socket("blocker");
        std::fs::write(&blocker.0, b"").unwrap();
        let unusable = blocker.0.join("rox-ipc.sock");
        let fallback = scratch_socket("fallback");

        let server = Server::bind_first(&[unusable, fallback.0.clone()]).expect("falls back");

        assert_eq!(server.path(), fallback.0.as_path());
        let _ = std::fs::remove_file(&blocker.0);
    }

    #[test]
    fn a_rox_in_the_fallback_keeps_the_first_place_free() {
        let (live, _events) = serve("live-fallback");
        let first = scratch_socket("first-free");

        let refused = Server::bind_first(&[first.0.clone(), live.0.clone()]);

        assert!(refused.is_err());
        assert!(!first.0.exists());
    }

    #[test]
    fn a_client_finds_the_rox_in_the_fallback() {
        let (live, _events) = serve("client-fallback");
        let nobody = scratch_socket("nobody");

        let client = crate::client::Client::connect_first(&[nobody.0.clone(), live.0.clone()]);

        assert!(client.is_ok());
    }
}
