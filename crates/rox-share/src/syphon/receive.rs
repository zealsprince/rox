//! A Syphon client on a thread of its own.
//!
//! The server's surface is another program's memory. It's looked up and read only here, after
//! its format and size are checked, and what leaves this thread is pixels in memory rox
//! allocated.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use super::cf::{self, LocalPort, RemotePort, Shape, Surface};
use super::{
    ADD_FOR_FRAMES, ADD_FOR_INFO, NEW_FRAME, REMOVE_FOR_FRAMES, REMOVE_FOR_INFO, RETIRED,
    SEND_TIMEOUT, SURFACE_ID, archive, new_uuid, platform, registry,
};
use crate::{Error, Frame, MAX_SIDE, SenderId, Status};

const TICK: Duration = Duration::from_millis(8);

/// The bit that says a surface id has arrived, above the id's 32.
const HAVE_ID: u64 = 1 << 32;

pub(crate) struct Receiver {
    shared: Arc<Shared>,
}

struct Shared {
    stop: AtomicBool,
    status: StdMutex<Status>,
    frame: StdMutex<Option<Arc<Frame>>>,
}

impl Receiver {
    /// A Syphon server may have no name, so an id needs only one of its two parts.
    pub(crate) fn open(id: &SenderId, _adapter_luid: Option<[u8; 8]>) -> Result<Self, Error> {
        let bad = |text: &str| text.len() > 255 || text.contains('\0');
        if id.name.is_empty() && id.app.is_empty() || bad(&id.name) || bad(&id.app) {
            return Err(Error::BadName);
        }

        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            status: StdMutex::new(Status::Waiting),
            frame: StdMutex::new(None),
        });

        registry();
        let (id, thread) = (id.clone(), shared.clone());
        std::thread::Builder::new()
            .name("rox-share receiver".into())
            .spawn(move || run(id, thread))
            .map_err(|e| platform("receiver thread", e))?;

        Ok(Self { shared })
    }

    pub(crate) fn frame(&self, after: u64) -> Option<Arc<Frame>> {
        let frame = self.shared.frame.lock().unwrap();
        frame.as_ref().filter(|f| f.serial > after).cloned()
    }

    pub(crate) fn status(&self) -> Status {
        self.shared.status.lock().unwrap().clone()
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

/// What the server said, written by the port's callback for the thread.
#[derive(Default)]
struct Inbox {
    surface: AtomicU64,
    frames: AtomicU64,
    retired: AtomicBool,
}

extern "C" fn heard(_: cf::Ref, kind: i32, data: cf::Ref, info: *mut c_void) -> cf::Ref {
    // SAFETY: the port is closed before the inbox it points at is dropped.
    let inbox = unsafe { &*(info as *const Inbox) };

    // Any program can send this port anything. Only these three mean something, and the one
    // payload is a number that fits a surface id.
    match kind {
        NEW_FRAME => {
            inbox.frames.fetch_add(1, Ordering::Relaxed);
        }

        SURFACE_ID => {
            if let Some(id) = archive::unpack_number(data).and_then(|id| u32::try_from(id).ok()) {
                inbox
                    .surface
                    .store(HAVE_ID | u64::from(id), Ordering::Relaxed);
                inbox.frames.fetch_add(1, Ordering::Relaxed);
            }
        }

        RETIRED => inbox.retired.store(true, Ordering::Relaxed),

        _ => {}
    }

    std::ptr::null()
}

/// One server joined as a client.
struct Link {
    uuid: String,
    shown: String,
    client: String,
    remote: RemotePort,
    port: Option<LocalPort>,
    inbox: Arc<Inbox>,
    surface: Option<(u32, Surface, Shape)>,
    refused: Option<u32>,
    seed: Option<u32>,
    frames: u64,
}

impl Link {
    fn join(id: &SenderId) -> Option<Link> {
        let server = registry().find(id)?;
        let remote = RemotePort::open(&server.uuid)?;

        let client = new_uuid();
        let inbox = Arc::new(Inbox::default());
        let port = LocalPort::open(&client, heard, Arc::as_ptr(&inbox) as *mut c_void)?;

        let me = archive::pack_text(&client);
        remote.send(ADD_FOR_INFO, me.as_ref(), SEND_TIMEOUT);
        remote.send(ADD_FOR_FRAMES, me.as_ref(), SEND_TIMEOUT);

        let shown = SenderId {
            app: server.app,
            name: server.name,
        };
        Some(Link {
            uuid: server.uuid,
            shown: shown.to_string(),
            client,
            remote,
            port: Some(port),
            inbox,
            surface: None,
            refused: None,
            seed: None,
            frames: 0,
        })
    }

    fn alive(&self) -> bool {
        !self.inbox.retired.load(Ordering::Relaxed) && self.remote.alive()
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        if self.alive() {
            let me = archive::pack_text(&self.client);
            self.remote
                .send(REMOVE_FOR_FRAMES, me.as_ref(), SEND_TIMEOUT);
            self.remote.send(REMOVE_FOR_INFO, me.as_ref(), SEND_TIMEOUT);
        }
        if let Some(port) = self.port.take() {
            port.close();
        }
    }
}

fn run(id: SenderId, shared: Arc<Shared>) {
    let set = |s: Status| {
        let mut status = shared.status.lock().unwrap();
        if *status != s {
            *status = s;
        }
    };

    let mut link: Option<Link> = None;
    let mut serial = 0u64;

    while !shared.stop.load(Ordering::Relaxed) {
        std::thread::sleep(TICK);

        // A server that retired or died is let go, and its name is looked for again.
        if link.as_ref().is_some_and(|link| !link.alive()) {
            link = None;
        }
        if link.is_none() {
            link = Link::join(&id);
            if link.is_none() {
                set(Status::Waiting);
                continue;
            }
        }
        let Some(link) = link.as_mut() else {
            continue;
        };

        let told = link.inbox.surface.load(Ordering::Relaxed);
        if told & HAVE_ID == 0 {
            set(Status::Waiting);
            continue;
        }
        let surface_id = told as u32;

        if link.surface.as_ref().map(|(id, ..)| *id) != Some(surface_id) {
            link.surface = None;
            link.seed = None;
            if link.refused == Some(surface_id) {
                continue;
            }

            match open(surface_id) {
                Ok((surface, shape)) => {
                    link.refused = None;
                    link.surface = Some((surface_id, surface, shape));
                }
                Err(err) => {
                    log::warn!("Syphon server {:?} ({}): {err}", link.shown, link.uuid);
                    link.refused = Some(surface_id);
                    set(Status::Stopped(err));
                    continue;
                }
            }
        }
        let Some((_, surface, shape)) = &link.surface else {
            continue;
        };

        // A server that draws with the GPU never moves the seed, and one that writes the
        // bytes may not send a message per frame. Either is a new frame.
        let (frames, seed) = (link.inbox.frames.load(Ordering::Relaxed), surface.seed());
        if frames == link.frames && link.seed == Some(seed) {
            continue;
        }
        link.frames = frames;
        link.seed = Some(seed);

        if let Some(rgba) = read(surface, *shape) {
            serial += 1;
            *shared.frame.lock().unwrap() = Some(Arc::new(Frame {
                width: shape.width as u32,
                height: shape.height as u32,
                rgba: Arc::new(rgba),
                serial,
            }));
            set(Status::Live {
                name: link.shown.clone(),
            });
        }
    }
}

/// Looks the surface up and holds it to what a picture needs. Its size and format are the
/// surface's own, never anything a message said.
fn open(id: u32) -> Result<(Surface, Shape), Error> {
    let surface = Surface::lookup(id).ok_or_else(|| platform("surface", "not found"))?;

    match surface.readable(MAX_SIDE as usize) {
        Ok(shape) => Ok((surface, shape)),
        Err(Some((width, height))) => Err(Error::TooLarge {
            width: width.min(u32::MAX as usize) as u32,
            height: height.min(u32::MAX as usize) as u32,
        }),
        Err(None) => Err(platform("surface", "not one plane of BGRA")),
    }
}

/// The surface's rows, bottom first as BGRA, copied out top first as RGBA.
fn read(surface: &Surface, shape: Shape) -> Option<Vec<u8>> {
    let row = shape.width * 4;
    let mut rgba = vec![0u8; row * shape.height];

    surface.locked(false, |base| {
        for (y, to) in rgba.chunks_exact_mut(row).enumerate() {
            // SAFETY: `readable` held every row to the surface's allocation, and the surface
            // is locked while they're read.
            let from = unsafe {
                std::slice::from_raw_parts(
                    base.add((shape.height - 1 - y) * shape.stride).cast_const(),
                    row,
                )
            };

            for (out, px) in to
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(from.as_chunks::<4>().0)
            {
                out[0] = px[2];
                out[1] = px[1];
                out[2] = px[0];
                out[3] = px[3];
            }
        }
    })?;

    Some(rgba)
}
