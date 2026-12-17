//! A Syphon server on a thread of its own.
//!
//! The surface clients read is global: any program of the user's can look it up by id and
//! write it. rox only ever writes it, so a stranger's writing changes what clients see and
//! nothing rox shows.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex as StdMutex, Once, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

use super::cf::{self, Cf, LocalPort, RemotePort, Surface};
use super::{
    ADD_FOR_FRAMES, ADD_FOR_INFO, ANNOUNCE, KEY_APP, KEY_NAME, KEY_SURFACES, KEY_UUID, KEY_VERSION,
    MAX_UUID, NEW_FRAME, REMOVE_FOR_FRAMES, REMOVE_FOR_INFO, RETIRE, RETIRED, SEND_TIMEOUT,
    SURFACE_ID, SURFACE_IOSURFACE, SURFACE_TYPE, archive, new_uuid, platform, registry,
};
use crate::{Alpha, Error, MAX_SIDE, Picture, Status, Texture};

/// Syphon tells its clients of each frame, so the thread looks for a new picture about twice
/// a display frame at 60 Hz.
const TICK: Duration = Duration::from_millis(8);

const MAX_CLIENTS: usize = 64;
const MAX_PENDING: usize = 256;

pub(crate) struct Sender {
    tx: Option<mpsc::Sender<Picture>>,
    status: Arc<StdMutex<Status>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Sender {
    pub(crate) fn start(name: &str) -> Result<Self, Error> {
        let (tx, rx) = mpsc::channel();
        let status = Arc::new(StdMutex::new(Status::Waiting));
        let stop = Arc::new(AtomicBool::new(false));

        let wanted = name.to_string();
        let (shared, stopping) = (status.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("rox-share sender".into())
            .spawn(move || run(wanted, rx, shared, stopping))
            .map_err(|e| platform("sender thread", e))?;

        Ok(Self {
            tx: Some(tx),
            status,
            stop,
            thread: Some(thread),
        })
    }

    pub(crate) fn publish(&self, picture: Picture) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(picture);
        }
    }

    pub(crate) fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }
}

impl Drop for Sender {
    // Waits for the thread, so the server is retired by the time this returns. The thread
    // wakes within a tick and no message it sends waits longer than `SEND_TIMEOUT`.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.tx.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What clients asked of the server, queued by the port's callback for the thread.
struct Inbox {
    asked: StdMutex<Vec<(i32, String)>>,
}

extern "C" fn heard(_: cf::Ref, kind: i32, data: cf::Ref, info: *mut c_void) -> cf::Ref {
    // SAFETY: the port is closed before the inbox it points at is dropped.
    let inbox = unsafe { &*(info as *const Inbox) };

    // Any program can send this port anything: one short string, or it's ignored.
    if (ADD_FOR_INFO..=REMOVE_FOR_FRAMES).contains(&kind)
        && let Some(client) = archive::unpack_text(data)
        && !client.is_empty()
        && client.len() <= MAX_UUID
    {
        let mut asked = inbox.asked.lock().unwrap();
        if asked.len() < MAX_PENDING {
            asked.push((kind, client));
        }
    }

    std::ptr::null()
}

/// The picture to copy from.
enum Source {
    Pixels {
        width: u32,
        height: u32,
        rgba: Arc<Vec<u8>>,
        alpha: Alpha,
    },
    Texture {
        texture: Texture,
        seed: Option<u32>,
    },
}

/// Descriptions of the servers this process has announced, so a process that exits with a
/// sender still alive retires it on the way out. A killed one can't, and clients drop its
/// name when its port stops answering.
static LIVE: StdMutex<Vec<(String, Cf)>> = StdMutex::new(Vec::new());

/// Whether this process announced the server with that UUID.
pub(super) fn ours(uuid: &str) -> bool {
    let live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    live.iter().any(|(known, _)| known == uuid)
}

unsafe extern "C" {
    fn atexit(handler: extern "C" fn()) -> i32;
}

extern "C" fn retire_all() {
    let Ok(mut live) = LIVE.try_lock() else {
        return;
    };
    for (uuid, description) in live.drain(..) {
        cf::post(RETIRE, Some(&cf::string(&uuid)), Some(&description));
    }
}

struct Server {
    uuid: String,
    name: String,
    description: Cf,
    port: Option<LocalPort>,
    inbox: Arc<Inbox>,
    info: Vec<(String, RemotePort)>,
    frames: Vec<(String, RemotePort)>,
    out: Option<(Surface, u32, u32)>,
    announced: bool,
    requests: u64,
    /// The surface is behind the source: nobody was reading when it changed.
    stale: bool,
}

impl Server {
    fn open(name: String) -> Result<Server, Error> {
        let uuid = new_uuid();
        let inbox = Arc::new(Inbox {
            asked: StdMutex::new(Vec::new()),
        });
        let port = LocalPort::open(&uuid, heard, Arc::as_ptr(&inbox) as *mut c_void)
            .ok_or_else(|| platform("message port", "not made"))?;

        let surface = cf::dictionary(&[(
            cf::string(SURFACE_TYPE).as_ref(),
            cf::string(SURFACE_IOSURFACE).as_ref(),
        )]);
        let (version, shown, id, app, surfaces) = (
            cf::number(0),
            cf::string(&name),
            cf::string(&uuid),
            cf::string(&cf::app_name()),
            cf::array(&[surface.as_ref()]),
        );
        let (k_version, k_name, k_uuid, k_app, k_surfaces) = (
            cf::string(KEY_VERSION),
            cf::string(KEY_NAME),
            cf::string(KEY_UUID),
            cf::string(KEY_APP),
            cf::string(KEY_SURFACES),
        );
        let description = cf::dictionary(&[
            (k_version.as_ref(), version.as_ref()),
            (k_name.as_ref(), shown.as_ref()),
            (k_uuid.as_ref(), id.as_ref()),
            (k_app.as_ref(), app.as_ref()),
            (k_surfaces.as_ref(), surfaces.as_ref()),
        ]);

        Ok(Server {
            uuid,
            name,
            description,
            port: Some(port),
            inbox,
            info: Vec::new(),
            frames: Vec::new(),
            out: None,
            announced: false,
            requests: registry().requests.load(Ordering::Relaxed),
            stale: true,
        })
    }

    fn announce(&mut self) {
        static AT_EXIT: Once = Once::new();
        // SAFETY: a plain function with nothing to unwind into.
        AT_EXIT.call_once(|| unsafe {
            atexit(retire_all);
        });

        if !self.announced {
            self.announced = true;
            LIVE.lock()
                .unwrap()
                .push((self.uuid.clone(), self.description.clone()));
        }
        cf::post(
            ANNOUNCE,
            Some(&cf::string(&self.uuid)),
            Some(&self.description),
        );
    }

    /// Clients that joined or left since the last tick.
    fn hear(&mut self) {
        let asked = std::mem::take(&mut *self.inbox.asked.lock().unwrap());

        for (kind, client) in asked {
            match kind {
                ADD_FOR_INFO | ADD_FOR_FRAMES => {
                    let list = match kind {
                        ADD_FOR_INFO => &mut self.info,
                        _ => &mut self.frames,
                    };
                    if list.len() >= MAX_CLIENTS || list.iter().any(|(known, _)| *known == client) {
                        continue;
                    }
                    let Some(port) = RemotePort::open(&client) else {
                        continue;
                    };

                    if kind == ADD_FOR_INFO {
                        if let Some((surface, ..)) = &self.out {
                            let id = archive::pack_number(i64::from(surface.id()));
                            port.send(SURFACE_ID, id.as_ref(), SEND_TIMEOUT);
                        }
                    } else {
                        self.stale = true;
                    }
                    list.push((client, port));
                }

                REMOVE_FOR_INFO => self.info.retain(|(known, _)| *known != client),

                _ => self.frames.retain(|(known, _)| *known != client),
            }
        }
    }

    /// A surface of that size, made and told to every client when the one held is another.
    fn surface(&mut self, width: u32, height: u32) -> Result<(), Error> {
        if matches!(&self.out, Some((_, w, h)) if (*w, *h) == (width, height)) {
            return Ok(());
        }

        let surface =
            Surface::global(width, height).ok_or_else(|| platform("surface", "not made"))?;
        let id = archive::pack_number(i64::from(surface.id()));
        self.out = Some((surface, width, height));
        self.stale = true;

        self.info
            .retain(|(_, port)| port.send(SURFACE_ID, id.as_ref(), SEND_TIMEOUT));
        self.announce();
        Ok(())
    }

    /// Tells every frame client, and drops the ones that stopped listening.
    fn told(&mut self) {
        let mut gone = Vec::new();
        self.frames.retain(|(client, port)| {
            let heard = port.send(NEW_FRAME, None, SEND_TIMEOUT);
            if !heard {
                gone.push(client.clone());
            }
            heard
        });
        self.info.retain(|(client, _)| !gone.contains(client));
    }

    fn retire(&mut self) {
        if let Some(port) = self.port.take() {
            port.close();
        }
        if !self.announced {
            return;
        }

        for (_, port) in &self.info {
            port.send(RETIRED, None, SEND_TIMEOUT);
        }
        LIVE.lock().unwrap().retain(|(uuid, _)| *uuid != self.uuid);
        cf::post(
            RETIRE,
            Some(&cf::string(&self.uuid)),
            Some(&self.description),
        );
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.retire();
    }
}

fn run(
    name: String,
    rx: mpsc::Receiver<Picture>,
    status: Arc<StdMutex<Status>>,
    stop: Arc<AtomicBool>,
) {
    let set = |s: Status| *status.lock().unwrap() = s;

    let mut server = match Server::open(name) {
        Ok(server) => server,
        Err(err) => {
            set(Status::Stopped(err));
            return;
        }
    };
    let mut source: Option<Source> = None;

    while !stop.load(Ordering::Relaxed) {
        // The newest picture wins.
        let mut next = match rx.recv_timeout(TICK) {
            Ok(picture) => Some(picture),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        while let Ok(newer) = rx.try_recv() {
            next = Some(newer);
        }
        if let Some(picture) = next {
            server.stale = true;
            source = Some(match picture {
                Picture::Pixels {
                    width,
                    height,
                    rgba,
                    alpha,
                } => Source::Pixels {
                    width,
                    height,
                    rgba,
                    alpha,
                },
                Picture::Texture(texture) => Source::Texture {
                    texture,
                    seed: None,
                },
            });
        }

        server.hear();

        let requests = registry().requests.load(Ordering::Relaxed);
        if requests != server.requests {
            server.requests = requests;
            if server.announced {
                server.announce();
            }
        }

        let Some(source) = source.as_mut() else {
            continue;
        };
        match copy(&mut server, source) {
            Ok(()) => set(Status::Live {
                name: server.name.clone(),
            }),
            Err(None) => {}
            Err(Some(err)) => {
                log::warn!("Syphon sender {:?}: {err}", server.name);
                set(Status::Stopped(err));
                return;
            }
        }
    }
}

/// Copies the source into the surface when it's newer and someone is reading. `Err(None)` is
/// a picture that isn't there yet.
fn copy(server: &mut Server, source: &mut Source) -> Result<(), Option<Error>> {
    let too_large = |width: u32, height: u32| Error::TooLarge { width, height };

    match source {
        Source::Pixels {
            width,
            height,
            rgba,
            alpha,
        } => {
            let (width, height) = (*width, *height);
            if width == 0 || height == 0 {
                return Err(None);
            }
            if width > MAX_SIDE || height > MAX_SIDE {
                return Err(Some(too_large(width, height)));
            }
            if rgba.len() < width as usize * height as usize * 4 {
                return Err(Some(platform("pixels", "shorter than their size")));
            }

            server.surface(width, height)?;
            if !server.stale || server.frames.is_empty() && server.info.is_empty() {
                return Ok(());
            }

            let row = width as usize * 4;
            write(server, |y| &rgba[y * row..(y + 1) * row], true, *alpha)?;
        }

        Source::Texture { texture, seed } => {
            let from = &texture.surface.0;
            let shape = match from.readable(MAX_SIDE as usize) {
                Ok(shape) => shape,
                Err(Some((width, height))) => {
                    return Err(Some(too_large(width as u32, height as u32)));
                }
                Err(None) => return Err(Some(platform("texture", "not a BGRA surface"))),
            };

            server.surface(shape.width as u32, shape.height as u32)?;
            let now = from.seed();
            if *seed != Some(now) {
                server.stale = true;
            }
            if !server.stale || server.frames.is_empty() && server.info.is_empty() {
                return Ok(());
            }

            let alpha = texture.alpha;
            let row = shape.width * 4;
            let done = from.locked(false, |base| {
                // SAFETY: `readable` held every row to the surface's allocation, and the
                // surface is locked for as long as the rows are read.
                let rows = |y: usize| unsafe {
                    std::slice::from_raw_parts(base.add(y * shape.stride).cast_const(), row)
                };
                write(server, rows, false, alpha)
            });
            match done {
                Some(written) => written?,
                None => return Err(None),
            }
            *seed = Some(now);
        }
    }

    server.stale = false;
    server.told();
    Ok(())
}

/// Writes rows given top first into the surface bottom first, as straight-alpha BGRA.
fn write<'a>(
    server: &Server,
    rows: impl Fn(usize) -> &'a [u8],
    swap: bool,
    alpha: Alpha,
) -> Result<(), Option<Error>> {
    let Some((surface, width, height)) = &server.out else {
        return Err(None);
    };
    let shape = surface
        .readable(MAX_SIDE as usize)
        .map_err(|_| Some(platform("surface", "not the one made")))?;
    let (width, height) = (*width as usize, *height as usize);
    if (shape.width, shape.height) != (width, height) {
        return Err(Some(platform("surface", "not the size made")));
    }
    let straighten = alpha == Alpha::Premultiplied;
    let table = straighten.then(unpremultiply);

    surface
        .locked(true, |base| {
            for y in 0..height {
                let from = rows(y);
                // SAFETY: as in `copy`, for the surface this server made.
                let to = unsafe {
                    std::slice::from_raw_parts_mut(
                        base.add((height - 1 - y) * shape.stride),
                        width * 4,
                    )
                };

                match (swap, table) {
                    (false, None) => to.copy_from_slice(from),
                    (false, Some(table)) => straighten_row(to, from, table),
                    (true, _) => swapped_row(to, from, table),
                }
            }
        })
        .ok_or(None)
}

/// A premultiplied BGRA row made straight. A sent panel is mostly clear or opaque, so eight
/// pixels at a time are copied whole when their alphas are all one or the other. At 1920 by
/// 1080 and 60 frames a second the pixel-at-a-time loop alone took over half a core.
fn straighten_row(to: &mut [u8], from: &[u8], table: &[u8]) {
    const BLOCK: usize = 32;

    let (outs, out_rest) = to.as_chunks_mut::<BLOCK>();
    let (ins, in_rest) = from.as_chunks::<BLOCK>();
    for (out, px) in outs.iter_mut().zip(ins) {
        let (mut all, mut any) = (255u8, 0u8);
        for alpha in px.iter().skip(3).step_by(4) {
            all &= alpha;
            any |= alpha;
        }

        if all == 255 {
            *out = *px;
        } else if any == 0 {
            *out = [0; BLOCK];
        } else {
            straighten(out, px, table);
        }
    }

    straighten(out_rest, in_rest, table);
}

fn straighten(to: &mut [u8], from: &[u8], table: &[u8]) {
    for (out, px) in to
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(from.as_chunks::<4>().0)
    {
        let at = usize::from(px[3]) << 8;
        *out = [
            table[at | usize::from(px[0])],
            table[at | usize::from(px[1])],
            table[at | usize::from(px[2])],
            px[3],
        ];
    }
}

/// An RGBA row as BGRA, made straight when there's a table.
fn swapped_row(to: &mut [u8], from: &[u8], table: Option<&[u8]>) {
    for (out, px) in to
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(from.as_chunks::<4>().0)
    {
        *out = match table {
            Some(table) => {
                let at = usize::from(px[3]) << 8;
                [
                    table[at | usize::from(px[2])],
                    table[at | usize::from(px[1])],
                    table[at | usize::from(px[0])],
                    px[3],
                ]
            }
            None => [px[2], px[1], px[0], px[3]],
        };
    }
}

/// A channel's straight value by `alpha << 8 | premultiplied`.
fn unpremultiply() -> &'static [u8] {
    static TABLE: OnceLock<Vec<u8>> = OnceLock::new();

    TABLE.get_or_init(|| {
        let mut table = vec![0u8; 256 * 256];
        for alpha in 1..256usize {
            for value in 0..256usize {
                let straight = (value * 255 + alpha / 2) / alpha;
                table[alpha << 8 | value] = straight.min(255) as u8;
            }
        }
        table
    })
}
