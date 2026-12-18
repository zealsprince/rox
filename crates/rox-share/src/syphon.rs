//! Syphon, spoken on its wire: a global IOSurface, distributed notifications that announce a
//! server, and a message port each way. The Syphon framework isn't linked.
//!
//! A server's surface holds BGRA with the bottom row first, and its receivers read the colour
//! as straight alpha. Both are settled here, so everything rox hands in or takes out is rows
//! top first.
//!
//! Every message and description comes from another program. A string is held to a length, an
//! archive to a size and one class, and a surface to one plane of BGRA no larger than
//! [`crate::MAX_SIDE`] before a byte of it is read.

mod archive;
mod cf;
mod receive;
mod send;

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex as StdMutex, OnceLock};
use std::time::Duration;

use crate::{Error, SenderId};

pub(crate) use receive::Receiver;
pub(crate) use send::Sender;

pub(crate) const AVAILABLE: bool = true;

pub(crate) fn own_app() -> String {
    cf::app_name()
}

pub(crate) const LISTS_OWN: bool = false;

/// A sender's picture as rox's window draws it: a global BGRA IOSurface, bottom row first.
pub struct Surface(pub(crate) cf::Surface);

impl Surface {
    /// Takes a reference of its own to `surface`, an `IOSurfaceRef`.
    ///
    /// # Safety
    /// `surface` is a live IOSurface, or null.
    pub unsafe fn retain(surface: *mut c_void) -> Option<Surface> {
        cf::Surface::kept(surface).map(Surface)
    }
}

const IDENTIFIER: &str = "info.v002.Syphon";
const ANNOUNCE: &str = "info.v002.Syphon.ServerAnnounce";
const UPDATE: &str = "info.v002.Syphon.ServerUpdate";
const RETIRE: &str = "info.v002.Syphon.ServerRetire";
const REQUEST: &str = "info.v002.Syphon.ServerAnnounceRequest";

const KEY_VERSION: &str = "SyphonServerDescriptionDictionaryVersionKey";
const KEY_NAME: &str = "SyphonServerDescriptionNameKey";
const KEY_UUID: &str = "SyphonServerDescriptionUUIDKey";
const KEY_APP: &str = "SyphonServerDescriptionAppNameKey";
const KEY_SURFACES: &str = "SyphonServerDescriptionSurfacesKey";
const SURFACE_TYPE: &str = "SyphonSurfaceType";
const SURFACE_IOSURFACE: &str = "SyphonSurfaceTypeIOSurface";

// What a client sends a server, each with the client's UUID.
const ADD_FOR_INFO: i32 = 0;
const ADD_FOR_FRAMES: i32 = 1;
const REMOVE_FOR_INFO: i32 = 2;
const REMOVE_FOR_FRAMES: i32 = 3;

// What a server sends a client.
const NEW_FRAME: i32 = 1;
const SURFACE_ID: i32 = 2;
const RETIRED: i32 = 3;

/// How long a message waits to be queued. A program that stopped reading its port is dropped
/// after this rather than waited on.
const SEND_TIMEOUT: f64 = 0.05;

const MAX_UUID: usize = 128;
const MAX_NAME: usize = 256;

/// More servers than this at once is someone flooding the notification centre.
const MAX_SERVERS: usize = 256;

fn new_uuid() -> String {
    format!("{IDENTIFIER}.{}", cf::uuid())
}

pub(crate) fn platform(what: &str, why: impl std::fmt::Display) -> Error {
    Error::Platform(format!("{what}: {why}"))
}

/// One server as its announcement described it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Server {
    app: String,
    name: String,
    uuid: String,
}

/// Every server announced and still answering, kept by one thread for the whole process.
struct Registry {
    servers: StdMutex<Vec<Server>>,
    generation: AtomicU64,
    /// Goes up when some client asks every server to announce itself.
    requests: AtomicU64,
}

static REGISTRY: OnceLock<&'static Registry> = OnceLock::new();

fn registry() -> &'static Registry {
    REGISTRY.get_or_init(|| {
        let registry: &'static Registry = Box::leak(Box::new(Registry {
            servers: StdMutex::new(Vec::new()),
            generation: AtomicU64::new(0),
            requests: AtomicU64::new(0),
        }));

        let started = std::thread::Builder::new()
            .name("rox-share directory".into())
            .spawn(move || watch(registry));
        if let Err(err) = started {
            log::warn!("Syphon directory thread: {err}");
        }

        registry
    })
}

impl Registry {
    fn servers(&self) -> Vec<Server> {
        self.servers.lock().unwrap().clone()
    }

    /// Other processes' servers. This process's own are told apart by UUID, so a second copy
    /// of the same app sending under the same name is still another program.
    fn others(&self) -> Vec<Server> {
        let mut servers = self.servers();
        servers.retain(|server| !send::ours(&server.uuid));
        servers
    }

    /// The first server of another process under that app and name. An id with no app matches
    /// on the name alone.
    fn find(&self, id: &SenderId) -> Option<Server> {
        self.others()
            .into_iter()
            .find(|s| s.name == id.name && (id.app.is_empty() || s.app == id.app))
    }

    fn put(&self, server: Server) {
        let mut servers = self.servers.lock().unwrap();
        let full = servers.len() >= MAX_SERVERS;
        match servers.iter().position(|s| s.uuid == server.uuid) {
            Some(at) if servers[at] == server => return,
            Some(at) => servers[at] = server,
            None if full => return,
            None => servers.push(server),
        }
        servers.sort();
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    fn keep(&self, alive: impl Fn(&Server) -> bool) {
        let mut servers = self.servers.lock().unwrap();
        let before = servers.len();
        servers.retain(alive);
        if servers.len() != before {
            self.generation.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// A server's description out of a notification, each string held to a length.
fn described(info: cf::Ref) -> Option<Server> {
    let uuid = cf::text(cf::value(info, KEY_UUID), MAX_UUID).filter(|uuid| !uuid.is_empty())?;
    let name = cf::text(cf::value(info, KEY_NAME), MAX_NAME).unwrap_or_default();
    let app = cf::text(cf::value(info, KEY_APP), MAX_NAME).unwrap_or_default();

    Some(Server { app, name, uuid })
}

extern "C" fn announced(_: cf::Ref, observer: *mut c_void, _: cf::Ref, _: cf::Ref, info: cf::Ref) {
    // SAFETY: the observer is the leaked registry.
    let registry = unsafe { &*(observer as *const Registry) };
    if let Some(server) = described(info) {
        registry.put(server);
    }
}

extern "C" fn retired(_: cf::Ref, observer: *mut c_void, _: cf::Ref, _: cf::Ref, info: cf::Ref) {
    // SAFETY: as above.
    let registry = unsafe { &*(observer as *const Registry) };
    if let Some(gone) = described(info) {
        registry.keep(|server| server.uuid != gone.uuid);
    }
}

extern "C" fn requested(_: cf::Ref, observer: *mut c_void, _: cf::Ref, _: cf::Ref, _: cf::Ref) {
    // SAFETY: as above.
    let registry = unsafe { &*(observer as *const Registry) };
    registry.requests.fetch_add(1, Ordering::Relaxed);
}

/// The callbacks above arrive on the main thread's run loop, whichever thread asked for them.
/// This one only asks, and then drops the servers that died.
fn watch(registry: &'static Registry) {
    const EVERY: f64 = 0.5;

    let observer = registry as *const Registry as *const c_void;
    cf::observe(observer, ANNOUNCE, announced);
    cf::observe(observer, UPDATE, announced);
    cf::observe(observer, RETIRE, retired);
    cf::observe(observer, REQUEST, requested);
    cf::post(REQUEST, None, None);

    loop {
        std::thread::sleep(Duration::from_secs_f64(EVERY));

        // A server that was killed never retires, and its port goes with it.
        let known = registry.servers();
        let dead: Vec<String> = known
            .into_iter()
            .filter(|server| cf::RemotePort::open(&server.uuid).is_none())
            .map(|server| server.uuid)
            .collect();
        if !dead.is_empty() {
            registry.keep(|server| !dead.contains(&server.uuid));
        }
    }
}

pub(crate) struct Directory;

impl Directory {
    pub(crate) fn watch() -> Self {
        registry();
        Self
    }

    /// Other processes' servers only. Two under one app and name are two entries here, and
    /// opening that id takes the first.
    pub(crate) fn senders(&self) -> Vec<SenderId> {
        registry()
            .others()
            .into_iter()
            .map(|server| SenderId {
                app: server.app,
                name: server.name,
            })
            .collect()
    }

    pub(crate) fn generation(&self) -> u64 {
        registry().generation.load(Ordering::Relaxed)
    }
}
