//! The render target item (ADR 37): a canvas item whose picture a renderer,
//! a program outside rox, draws. Each target runs one renderer session at a
//! time through [`renderers::start`]'s gate, hands it a frame mapping rox
//! made, and paints the frames it announces through the texture body. This
//! module starts nothing the gate refuses, and approves and enables nothing.
//!
//! Under ADR 35 everything a renderer sends is a stranger's: an announce is
//! a slot number checked by `rox-frames`, a frame is bytes copied out of a
//! read-only mapping and checked for size, and the pace of announces is
//! capped. A renderer that stalls, floods, lies or dies costs rox that
//! target's picture and nothing else. The UI thread never waits on one: it
//! takes an `Arc` out of a mutex only rox's own threads hold, and only ever
//! briefly.
//!
//! Each target has a supervisor thread, which makes the mapping, starts and
//! restarts the session, copies frames and writes to the renderer's stdin,
//! and per session a reader thread on its stdout. A frame is copied only
//! once the canvas has taken the last one, and published with a wake to
//! the canvas, which never asks for frames on its own. A target the canvas
//! doesn't draw pauses its renderer, so a hidden one costs nothing. The
//! supervisor also keeps the target's status and its last refusal for the
//! inspector, and wakes the canvas only when one of them moves.
//!
//! A renderer whose manifest says `gpu` can also be lent a GPU texture the
//! target owns, on Linux. Only the canvas can make one, inside its window,
//! and only the supervisor can spawn, so the supervisor asks and waits a
//! bounded time while the canvas registers it on its next paint, then lends
//! it beside the mapping, which is always made and lent as the fallback. A
//! `t` line copies nothing: it repaints that texture. rox never imports the
//! renderer's memory, never waits on anything the renderer controls, and
//! believes nothing the renderer says about the texture.
//!
//! Outward a renderer gets what its enable card names and nothing more: the
//! signal pool's values with the playing position, read on frames the
//! canvas already draws, and the pointer over its own surface. One whose
//! approved manifest asks gets the theme's colours, and the playing track's
//! cover as pixels through a second mapping rox writes and it only reads.
//! The canvas hands those lines to the supervisor through a small bounded
//! outbox, and a renderer that stops reading loses lines instead of holding
//! rox up.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::io::{BufReader, Read};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, BackgroundExecutor, Context, Entity, Rgba, SharedString, Task, Window, div,
    prelude::*, px, svg,
};
use rox_canvas::{CanvasItem, CanvasState, Content, ImageFit, Projected, TargetSize};
use rox_design::assets::icons;
use rox_design::palette::{self, Palette, Seed};
use rox_design::tokens;
use rox_frames::cover::{self, Cover};
use rox_frames::{ANNOUNCE_MAX, Mapping, Refusal, Spec};
use rox_plugins::process::{self, Line};
use rox_plugins::renderer_settings::{self, RendererSetting};
use rox_services::renderers::{self, HostKind, Refused, Session, Sizes};
use rox_viz::signal::{Signal, SignalHub, Source as SignalSource};

use crate::canvas::bbox;
use crate::canvas::texture::{Fill, Frame, Kept, Lender, Picture, TextureView, WHOLE};

/// What a target's `owner` starts with: renderers are packages, named the
/// way a plugin's panel names its plugin.
const OWNER_PREFIX: &str = "plugin:";

/// Frame buffers per target: the one published, the one the canvas and
/// gpui's upload hold, and the one being copied into.
const POOL: usize = 3;

/// How long the supervisor waits for a reader to see its stdout close
/// after the renderer is killed. Only a grandchild that left the process
/// group keeps it open past that.
const READER_GRACE: Duration = Duration::from_secs(1);

/// How soon a line the renderer's full stdin refused is tried again.
const RESEND: Duration = Duration::from_millis(50);

/// How soon a copy waiting on a free buffer looks again.
const POOL_RETRY: Duration = Duration::from_millis(4);

/// How often a paused session, whose stdout isn't read, is checked for an
/// exit.
const PAUSED_CHECK: Duration = Duration::from_secs(1);

/// Pointer lines held for a renderer that isn't keeping up. Past this the
/// oldest move goes first, then a scroll, then a leave, and a press only
/// when nothing else is left to drop.
const POINTER_QUEUE: usize = 64;

/// The least time between two moves sent, about a frame at 120 Hz. Moves
/// that come sooner are folded into the one waiting.
const MOVE_GAP: Duration = Duration::from_millis(8);

/// A pool name past this many characters is cut on the wire. Names come
/// from the user and from imported workspaces and objects.
const NAME_MAX: usize = 64;

/// The rules a session is held to.
#[derive(Clone, Copy, Debug)]
struct Limits {
    /// A published frame the canvas hasn't taken for this long pauses the
    /// renderer: nothing is drawing the target.
    idle: Duration,
    /// More than this many stdout lines in each of `flood_spans` spans in a
    /// row stops the renderer. S5 measured a flood taking a core in rox's
    /// reader.
    flood_lines: u32,
    flood_span: Duration,
    flood_spans: u32,
    /// This many refused slots in a row stops the renderer: one that lies
    /// about its frames every time is broken.
    refused_run: u32,
    /// How long a session waits for the canvas to make its GPU texture
    /// before it starts with shared memory alone. The canvas makes it on its
    /// next paint, which a window that isn't drawn never gets to.
    texture_wait: Duration,
}

const LIMITS: Limits = Limits {
    idle: Duration::from_millis(500),
    flood_lines: 500,
    flood_span: Duration::from_secs(1),
    flood_spans: 2,
    refused_run: 60,
    texture_wait: Duration::from_secs(2),
};

/// One renderer session, as the supervisor holds it.
trait Run: Send {
    /// Writes what it can of `bytes` without waiting on the renderer.
    fn send(&mut self, bytes: &[u8]) -> Sent;

    /// Whether the renderer is gone. Asking reaps it.
    fn exited(&self) -> bool;

    /// rox ended it from outside: a switch-off or a quit. Such an exit is
    /// never counted against the renderer.
    fn stopped(&self) -> bool;

    /// Closes stdin, gives it a moment, then kills it and its group.
    fn stop(&mut self);

    /// The last lines it wrote to stderr, once it's stopped.
    fn last_words(&self) -> Vec<String> {
        Vec::new()
    }
}

enum Sent {
    /// This many bytes went, from the front.
    Wrote(usize),
    /// The pipe had no room; try again later.
    Full,
    Closed,
}

/// A session, its stdout, and what it was granted past the pool and the
/// pointer.
struct Started {
    run: Box<dyn Run>,
    stdout: Box<dyn Read + Send>,
    wants: Wants,
    /// The cover mapping lent to it, only when `wants.cover`.
    cover: Option<Cover>,
    /// The size `hello` told it to draw at.
    draw: [u32; 2],
    /// Its settings, for a renderer that declares any.
    settings: Option<Settled>,
}

/// A session's settings: what its approved manifest declares, and the
/// values it was last sent.
struct Settled {
    declared: Vec<RendererSetting>,
    sent: serde_json::Map<String, serde_json::Value>,
}

/// The grants a session holds beyond what every renderer gets, from the
/// manifest the gate approved. Each gates its own lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Wants {
    palette: bool,
    cover: bool,
    /// It was lent the GPU texture, so a `t` line is one to show.
    texture: bool,
    /// It reads sizes on the wire, and its mapping is the target's ceiling.
    resizes: bool,
}

/// Where sessions come from: the renderer host, or a test's pipes.
trait Host: Send + 'static {
    /// `texture` is the target's GPU texture, for a session to be lent
    /// beside the mapping when the renderer asks for it. `draw` is the size
    /// it starts drawing at, and `stored` the target's settings for it.
    fn start(
        &mut self,
        mapping: &Mapping,
        texture: Option<&gpui::ExternalTexture>,
        draw: [u32; 2],
        stored: &serde_json::Value,
    ) -> Result<Started, Refused>;

    /// Whether a session should be offered the GPU texture: the renderer
    /// asks, and this platform can make one.
    fn wants_texture(&self) -> bool {
        false
    }

    /// Whether the renderer reads sizes on the wire, so its session gets a
    /// mapping at the target's ceiling and follows its box without a
    /// restart. The start reads the manifest again through the gate.
    fn resizes(&self) -> bool {
        false
    }

    /// When it may start again after an exit, None once it's stopped.
    fn due(&self) -> Option<Duration>;

    /// Counts an exit rox didn't ask for.
    fn note_exit(&self);

    /// The renderer's display name.
    fn name(&self) -> Option<String>;

    /// Why it wouldn't start now, for a target rox stopped from outside.
    fn refusal(&self) -> Option<Refused> {
        None
    }

    /// Forgets its exits: the user pressed Start Again.
    fn forgive(&self) {}

    /// Keeps what it said on its way out, for its stopped line and its row.
    fn note_words(&self, _said: Vec<String>) {}
}

/// A renderer package started through the gate.
struct Renderer {
    id: String,
    host: HostKind,
}

impl Host for Renderer {
    fn wants_texture(&self) -> bool {
        // gpui makes an external texture on Linux and FreeBSD alone. The
        // start reads the manifest again through the gate and lends it only
        // if that one asks too.
        cfg!(any(target_os = "linux", target_os = "freebsd"))
            && renderers::asks(&self.id).is_some_and(|asks| asks.gpu)
    }

    fn resizes(&self) -> bool {
        renderers::asks(&self.id).is_some_and(|asks| asks.resizes)
    }

    fn start(
        &mut self,
        mapping: &Mapping,
        texture: Option<&gpui::ExternalTexture>,
        draw: [u32; 2],
        stored: &serde_json::Value,
    ) -> Result<Started, Refused> {
        // Made only for a manifest that asks. The start reads the manifest
        // again through the gate and lends it only if that one asks too.
        let asks_cover = renderers::asks(&self.id).is_some_and(|asks| asks.cover);
        let cover = asks_cover
            .then(|| {
                Cover::create()
                    .inspect_err(|e| log::warn!("render target {}: no cover mapping: {e}", self.id))
                    .ok()
            })
            .flatten();

        // The app's one spectrum mapping, held for as long as the session
        // runs. Lent only if the gate's manifest asks too.
        let asks_spectrum = renderers::asks(&self.id).is_some_and(|asks| asks.spectrum);
        let spectrum = asks_spectrum.then(crate::canvas::spectrum::lease).flatten();

        let sizes = Sizes {
            draw,
            frames: [mapping.spec().width(), mapping.spec().height()],
        };
        let mut session = renderers::start(
            &self.id,
            lent(mapping),
            cover.as_ref().map(lent_cover),
            spectrum.as_ref().map(|lease| lease.lent()),
            texture,
            sizes,
            stored,
            self.host,
        )?;
        let spectrum = spectrum.filter(|_| session.asks().spectrum);

        let wants = Wants {
            palette: session.asks().palette,
            cover: session.asks().cover,
            texture: session.asks().gpu,
            resizes: session.asks().resizes,
        };
        let draw = session.sizes().draw;
        let settings = (!session.asks().settings.is_empty()).then(|| Settled {
            declared: session.asks().settings.clone(),
            sent: session.settings().clone(),
        });
        let cover = cover.filter(|_| wants.cover);

        let Some(stdout) = session.stdout.take() else {
            return Err(Refused::Start("no stdout".into()));
        };

        // A renderer that stops reading its stdin must not stall the
        // supervisor, which also tears the session down.
        if let Some(stdin) = &session.stdin
            && let Err(e) = process::never_block(stdin)
        {
            log::warn!("render target {}: stdin may block: {e}", self.id);
        }

        let run: Box<dyn Run> = match spectrum {
            Some(lease) => Box::new(Leased {
                run: Box::new(Live::new(session, &self.id)),
                _lease: lease,
            }),
            None => Box::new(Live::new(session, &self.id)),
        };

        Ok(Started {
            run,
            stdout: Box::new(stdout),
            wants,
            cover,
            draw,
            settings,
        })
    }

    fn due(&self) -> Option<Duration> {
        renderers::due(&self.id)
    }

    fn note_exit(&self) {
        renderers::note_exit(&self.id);
    }

    fn name(&self) -> Option<String> {
        renderers::all()
            .into_iter()
            .find(|renderer| renderer.id == self.id)
            .map(|renderer| renderer.name)
    }

    fn refusal(&self) -> Option<Refused> {
        renderers::refusal(&self.id)
    }

    fn forgive(&self) {
        renderers::forgive(&self.id);
    }

    fn note_words(&self, said: Vec<String>) {
        renderers::note_words(&self.id, said);
    }
}

#[cfg(unix)]
fn lent(mapping: &Mapping) -> process::Lent<'_> {
    mapping.child_handle()
}

/// Never compiled: no Windows target builds here.
#[cfg(windows)]
fn lent(mapping: &Mapping) -> process::Lent<'_> {
    process::Lent {
        handle: mapping.child_handle(),
        access: rox_frames::CHILD_ACCESS,
    }
}

#[cfg(unix)]
fn lent_cover(cover: &Cover) -> process::Lent<'_> {
    cover.child_handle()
}

/// Never compiled: no Windows target builds here. Map read only.
#[cfg(windows)]
fn lent_cover(mapping: &Cover) -> process::Lent<'_> {
    process::Lent {
        handle: mapping.child_handle(),
        access: cover::CHILD_ACCESS,
    }
}

/// A session granted the spectrum, with its lease, which goes back when
/// the supervisor drops the run at the session's end.
struct Leased {
    run: Box<dyn Run>,
    _lease: crate::canvas::spectrum::Lease,
}

impl Run for Leased {
    fn send(&mut self, bytes: &[u8]) -> Sent {
        self.run.send(bytes)
    }

    fn exited(&self) -> bool {
        self.run.exited()
    }

    fn stopped(&self) -> bool {
        self.run.stopped()
    }

    fn stop(&mut self) {
        self.run.stop();
    }

    fn last_words(&self) -> Vec<String> {
        self.run.last_words()
    }
}

/// A session with its stdin still inside, so a stop gets the grace.
#[cfg(unix)]
struct Live(Session);

#[cfg(unix)]
impl Live {
    fn new(session: Session, _id: &str) -> Live {
        Live(session)
    }
}

#[cfg(unix)]
impl Run for Live {
    fn send(&mut self, bytes: &[u8]) -> Sent {
        use std::io::{ErrorKind, Write};

        let Some(stdin) = self.0.stdin.as_mut() else {
            return Sent::Closed;
        };

        // Non-blocking: up to `PIPE_BUF` goes whole or not at all, and a
        // longer line can go in part.
        match stdin.write(bytes) {
            Ok(0) => Sent::Full,
            Ok(n) => Sent::Wrote(n),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                Sent::Full
            }
            Err(_) => Sent::Closed,
        }
    }

    fn exited(&self) -> bool {
        self.0.exited()
    }

    fn stopped(&self) -> bool {
        self.0.stopped()
    }

    fn stop(&mut self) {
        self.0.stop();
    }

    fn last_words(&self) -> Vec<String> {
        self.0.last_words()
    }
}

/// Lines a Windows session's writer thread holds before `send` says full.
#[cfg(windows)]
const WRITER_LINES: usize = 16;

/// How long a stop waits for the writer thread to hand stdin back.
#[cfg(windows)]
const WRITER_GRACE: Duration = Duration::from_millis(100);

/// Never compiled: no Windows target builds here. Windows pipes stay
/// blocking (`process::never_block`), so the writes go on a thread of their
/// own and `send` only ever hands a line to its bounded channel.
#[cfg(windows)]
struct Live {
    session: Session,
    lines: Option<std::sync::mpsc::SyncSender<Vec<u8>>>,
    /// Hands stdin back once the channel closes, so the stop still gets its
    /// grace. One stuck on a full pipe is killed with the renderer.
    writer: Option<JoinHandle<Option<std::process::ChildStdin>>>,
}

#[cfg(windows)]
impl Live {
    fn new(mut session: Session, id: &str) -> Live {
        let Some(mut stdin) = session.stdin.take() else {
            return Live {
                session,
                lines: None,
                writer: None,
            };
        };

        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(WRITER_LINES);
        let writer = std::thread::Builder::new()
            .name(format!("target-{id}-write"))
            .spawn(move || {
                use std::io::Write;

                while let Ok(line) = rx.recv() {
                    if stdin.write_all(&line).and_then(|_| stdin.flush()).is_err() {
                        return None;
                    }
                }
                Some(stdin)
            });

        match writer {
            Ok(writer) => Live {
                session,
                lines: Some(tx),
                writer: Some(writer),
            },
            Err(e) => {
                log::warn!("render target {id}: no writer thread, it gets no lines: {e}");
                Live {
                    session,
                    lines: None,
                    writer: None,
                }
            }
        }
    }
}

#[cfg(windows)]
impl Run for Live {
    fn send(&mut self, bytes: &[u8]) -> Sent {
        use std::sync::mpsc::TrySendError;

        let Some(lines) = &self.lines else {
            return Sent::Closed;
        };

        match lines.try_send(bytes.to_vec()) {
            Ok(()) => Sent::Wrote(bytes.len()),
            Err(TrySendError::Full(_)) => Sent::Full,
            Err(TrySendError::Disconnected(_)) => Sent::Closed,
        }
    }

    fn exited(&self) -> bool {
        self.session.exited()
    }

    fn stopped(&self) -> bool {
        self.session.stopped()
    }

    fn stop(&mut self) {
        self.lines.take();

        if let Some(writer) = self.writer.take() {
            let until = Instant::now() + WRITER_GRACE;
            while !writer.is_finished() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }

            if writer.is_finished()
                && let Ok(Some(stdin)) = writer.join()
            {
                self.session.stdin = Some(stdin);
            }
        }

        self.session.stop();
    }

    fn last_words(&self) -> Vec<String> {
        self.session.last_words()
    }
}

/// What the supervisor, the reader and the canvas share. The lock is held
/// only to read or flip these fields: never across a copy out of the
/// mapping, a write to the renderer or a read of its stdout.
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    /// Slot copies made, for the tests and the logs.
    copies: AtomicU64,
    /// Copies thrown away because the renderer wrote the slot under them.
    torn: AtomicU64,
    /// Texture frames shown, for the tests.
    textures: AtomicU64,
    /// Lines read off the renderer's stdout, every session's.
    lines: AtomicU64,
}

struct State {
    /// The newest frame, for the canvas to take.
    frame: Option<Picture>,
    /// The canvas has the newest frame, so the next copy is worth making.
    taken: bool,
    /// When the newest frame was published.
    published_at: Instant,
    /// The newest announce, not yet acted on.
    pending: Option<Announced>,
    /// The canvas didn't draw the item.
    held: bool,
    /// Paused for the music, with the last frame still drawn: the target's
    /// own setting, while playback is paused or stopped.
    rested: bool,
    /// A frame went untaken past the idle limit.
    idle: bool,
    /// The session being read, so an old session's reader stops.
    session: u64,
    /// How the current session's reader ended.
    ended: Option<End>,
    /// The last session whose reader has returned.
    read_done: u64,
    /// The last session the supervisor ended. A paused session's reader
    /// waits on the pause, so this is what wakes it to go.
    finished: u64,
    /// Try starting again: the renderers' switches moved, or Start Again.
    retry: bool,
    /// Start Again was pressed, so the exit count goes before the retry.
    forgive: bool,
    phase: Phase,
    /// The last refusal, kept for the status line until a session starts.
    refused: Option<Refused>,
    /// The target is gone.
    stop: bool,
    name: Option<String>,
    /// Lines from the canvas waiting for the renderer.
    out: Outbox,
    /// The GPU texture, on its way from the canvas to the supervisor.
    lend: Lend,
    /// The item moved to another window, which can't paint the texture
    /// the session was lent.
    moved: bool,
    /// The target stopped and let its texture go: the canvas frees its own.
    released: bool,
    /// The size the target would like drawn now, held to its ceiling. A
    /// renderer that resizes is told it; one that doesn't starts at it.
    want: [u32; 2],
    /// The target's settings for the renderer, as it stores them, and a
    /// count that moves with each change.
    stored: serde_json::Value,
    stored_seq: u64,
    /// The session draws into the GPU texture at the sizes it's told, so a
    /// new size is drawn over the frame on show.
    texture_resizes: bool,
}

/// What an announce line named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Announced {
    /// `f`: a frame in this slot of the mapping, to copy and check.
    Slot(u32),
    /// `t`: a frame in the GPU texture, to show as the memory holds it, with
    /// the size it says it was drawn at when it names one.
    Texture(Option<[u32; 2]>),
}

/// The GPU texture's handoff. The canvas can make one only inside its
/// window, on a paint, and the supervisor lends it at spawn. One is made per
/// target and lent to each of its sessions; it goes with the target.
enum Lend {
    /// None asked for yet, or the renderer doesn't ask.
    Idle,
    /// The supervisor waits for the canvas to make one at this size.
    Asked { width: u32, height: u32 },
    /// Made. The fd is rox's own copy, closed when the target goes.
    Ready(Arc<gpui::ExternalTexture>),
    /// The window couldn't make one: shared memory for the target's life.
    Refused,
}

impl State {
    fn paused(&self) -> bool {
        self.held || self.idle || self.rested
    }

    /// Paused because nothing draws it, which a take ends.
    fn unseen(&self) -> bool {
        self.held || self.idle
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Not started yet, or waiting out the restart schedule.
    Starting,
    Running,
    /// Waiting for the switches to move or Start Again.
    Resting,
}

/// What a target's status line says, read from its state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    /// Not started yet, or waiting to start again, with the reason the last
    /// start failed if it did.
    Starting(Option<String>),
    Running,
    /// Running, and paused because the canvas doesn't draw it.
    Paused,
    /// Running, and paused for the music, its last frame still drawn.
    Resting,
    /// Not running until something changes. None when rox stopped it and
    /// the gate would let it run now.
    Stopped(Option<Refused>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// stdout closed: the renderer exited, or was killed.
    Closed,
    Flood,
}

/// Why a session ended.
#[derive(Debug, PartialEq, Eq)]
enum Exit {
    Stop,
    Closed,
    Flood,
    Lies,
    /// Its texture stayed with a window the item left: start again with one
    /// made where it is now.
    Moved,
    /// A setting the renderer reads only at its start changed.
    Restart,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wait<'a>(
        &self,
        state: MutexGuard<'a, State>,
        within: Option<Duration>,
    ) -> MutexGuard<'a, State> {
        match within {
            Some(within) => {
                self.wake
                    .wait_timeout(state, within)
                    .unwrap_or_else(|e| e.into_inner())
                    .0
            }
            None => self.wake.wait(state).unwrap_or_else(|e| e.into_inner()),
        }
    }
}

/// Every target alive, so a change to the renderers' switches reaches the
/// ones resting on a refusal.
static LIVE: Mutex<Vec<Weak<Shared>>> = Mutex::new(Vec::new());

/// The supervisor and its shared state, without gpui, so the tests drive it
/// with a fake host.
struct Source {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Source {
    /// `ceiling` is the mapping a renderer that resizes gets, `want` the
    /// size its first session draws at.
    fn spawn_with(
        tag: &str,
        host: Box<dyn Host>,
        ceiling: Spec,
        want: [u32; 2],
        stored: serde_json::Value,
        limits: Limits,
        notify: Box<dyn Fn() + Send>,
    ) -> Source {
        let want = held_to(want, [ceiling.width(), ceiling.height()]);
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                frame: None,
                taken: true,
                published_at: Instant::now(),
                pending: None,
                held: false,
                rested: false,
                idle: false,
                session: 0,
                ended: None,
                read_done: 0,
                finished: 0,
                retry: false,
                forgive: false,
                phase: Phase::Starting,
                refused: None,
                stop: false,
                name: None,
                out: Outbox::default(),
                lend: Lend::Idle,
                moved: false,
                released: false,
                want,
                stored,
                stored_seq: 0,
                texture_resizes: false,
            }),
            wake: Condvar::new(),
            copies: AtomicU64::new(0),
            torn: AtomicU64::new(0),
            textures: AtomicU64::new(0),
            lines: AtomicU64::new(0),
        });

        if let Ok(mut live) = LIVE.lock() {
            live.retain(|shared| shared.strong_count() > 0);
            live.push(Arc::downgrade(&shared));
        }

        let supervisor = Supervisor {
            shared: shared.clone(),
            host,
            ceiling,
            limits,
            notify,
            tag: tag.to_string(),
            pool: Pool::default(),
            published: 0,
            tally: Tally::default(),
        };
        let thread = std::thread::Builder::new()
            .name(format!("target-{tag}"))
            .spawn(move || supervisor.run());
        if let Err(e) = &thread {
            log::warn!("render target {tag}: no supervisor: {e}");
        }

        Source {
            shared,
            thread: thread.ok(),
        }
    }

    /// The newest frame. Taking it is what says the target is drawn: it
    /// lets the next copy go and resumes a renderer paused for being unseen.
    /// One resting for the music stays paused, and this is its last frame.
    fn take(&self) -> Option<Picture> {
        let mut state = self.shared.lock();
        let wanted = (!state.taken && state.pending.is_some()) || state.unseen();

        state.taken = true;
        state.held = false;
        state.idle = false;
        let frame = state.frame.clone();
        drop(state);

        if wanted {
            self.shared.wake.notify_all();
        }
        frame
    }

    /// The canvas didn't draw the item this frame.
    fn hold(&self) {
        let mut state = self.shared.lock();
        if state.held {
            return;
        }

        state.held = true;
        state.out.pause();
        drop(state);
        self.shared.wake.notify_all();
    }

    /// Pauses the renderer for the music, or lets it go on. The same pause
    /// as being unseen, and it composes with it: either keeps it paused.
    fn rest(&self, on: bool) {
        let mut state = self.shared.lock();
        if state.rested == on {
            return;
        }

        state.rested = on;
        if on {
            state.out.pause();
        }
        drop(state);
        self.shared.wake.notify_all();
    }

    /// This frame's reading, for a target drawn this frame.
    fn feed(&self, feed: &Feed) {
        self.send(|out| {
            out.name_pool(&feed.pool);
            if let Some(palette) = &feed.palette {
                out.name_palette(palette);
            }
            if let Some(ask) = &feed.cover {
                out.ask_cover(ask);
            }
            if let Some(line) = &feed.signals {
                out.signals = Some(line.clone());
                out.last_words = !feed.playing;
            }
        });
    }

    /// The playing track moved, between frames.
    fn cover(&self, ask: &CoverAsk) {
        self.send(|out| out.ask_cover(ask));
    }

    fn point(&self, pointer: Pointer) {
        self.send(|out| out.point(pointer));
    }

    /// Queues lines for a session that runs and isn't paused, and for no
    /// other: a paused or stopped target is sent nothing.
    fn send(&self, queue: impl FnOnce(&mut Outbox)) {
        let mut state = self.shared.lock();
        if state.phase != Phase::Running || state.paused() {
            return;
        }

        queue(&mut state.out);
        drop(state);
        self.shared.wake.notify_all();
    }

    fn name(&self) -> Option<String> {
        self.shared.lock().name.clone()
    }

    /// The size the target would like drawn now. A renderer that resizes
    /// hears it on the wire; one that doesn't starts at it next time.
    fn resize(&self, want: [u32; 2]) {
        let want = within_limits(want);
        let mut state = self.shared.lock();
        if state.want == want {
            return;
        }

        state.want = want;
        drop(state);
        self.shared.wake.notify_all();
    }

    /// The target's settings for the renderer, as it stores them.
    fn configure(&self, stored: &serde_json::Value) {
        let mut state = self.shared.lock();
        if state.stored == *stored {
            return;
        }

        state.stored = stored.clone();
        state.stored_seq += 1;
        drop(state);
        self.shared.wake.notify_all();
    }

    fn status(&self) -> Status {
        let state = self.shared.lock();

        match state.phase {
            Phase::Starting => Status::Starting(match &state.refused {
                Some(Refused::Start(why)) => Some(why.clone()),
                _ => None,
            }),
            Phase::Running if state.unseen() => Status::Paused,
            Phase::Running if state.rested => Status::Resting,
            Phase::Running => Status::Running,
            Phase::Resting => Status::Stopped(state.refused.clone()),
        }
    }

    /// Clears the exit count and tries again. The gate still decides, so
    /// this never runs what it refuses.
    fn start_again(&self) {
        {
            let mut state = self.shared.lock();
            state.retry = true;
            state.forgive = true;
        }
        self.shared.wake.notify_all();
    }

    /// Asks the supervisor to wind down. Joining is the caller's.
    fn stop(&mut self) -> Option<JoinHandle<()>> {
        self.shared.lock().stop = true;
        self.shared.wake.notify_all();
        self.thread.take()
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        // Detached when no one joined it. It ends on its own once it sees
        // the flag.
        let _ = self.stop();
    }
}

// The canvas's side of the handoff, on the UI thread. Each call holds the
// state's lock only to read or set the handoff, and never waits.
impl Lender for Shared {
    fn asked(&self) -> Option<(u32, u32)> {
        match self.lock().lend {
            Lend::Asked { width, height } => Some((width, height)),
            _ => None,
        }
    }

    fn lend(&self, made: Result<gpui::ExternalTexture, String>) {
        let mut state = self.lock();

        // One that comes when nothing asks is dropped, which closes its fd.
        let Lend::Asked { width, height } = state.lend else {
            return;
        };
        state.lend = match made {
            Ok(texture) if (texture.width, texture.height) == (width, height) => {
                Lend::Ready(Arc::new(texture))
            }
            _ => Lend::Refused,
        };

        drop(state);
        self.wake.notify_all();
    }

    fn released(&self) -> bool {
        std::mem::take(&mut self.lock().released)
    }

    fn lost(&self) {
        {
            let mut state = self.lock();
            state.lend = Lend::Idle;
            state.moved = true;

            // The new window's texture holds nothing until the next `t`.
            if let Some(Picture::External { .. }) = state.frame {
                state.frame = None;
            }
        }
        self.wake.notify_all();
    }
}

/// The buffers frames are copied into. One is free when only the pool
/// holds it.
#[derive(Default)]
struct Pool {
    buffers: Vec<Arc<Vec<u8>>>,
}

impl Pool {
    fn free(&mut self) -> Option<usize> {
        if let Some(ix) = self
            .buffers
            .iter_mut()
            .position(|buffer| Arc::get_mut(buffer).is_some())
        {
            return Some(ix);
        }

        if self.buffers.len() < POOL {
            self.buffers.push(Arc::new(Vec::new()));
            return Some(self.buffers.len() - 1);
        }
        None
    }

    fn has_free(&self) -> bool {
        self.buffers.len() < POOL
            || self
                .buffers
                .iter()
                .any(|buffer| Arc::strong_count(buffer) == 1)
    }
}

struct Supervisor {
    shared: Arc<Shared>,
    host: Box<dyn Host>,
    /// The largest the target draws at: the mapping a renderer that resizes
    /// gets. One that doesn't gets a mapping at its one size.
    ceiling: Spec,
    limits: Limits,
    notify: Box<dyn Fn() + Send>,
    tag: String,
    pool: Pool,
    /// Frames published across every session, so a restarted renderer's
    /// first frame is new to the texture.
    published: u64,
    /// What the current session's copies came to, for its closing log line.
    tally: Tally,
}

/// One session's copies by outcome. A renderer author's only view of why
/// frames don't show, so it goes to the log once, when the session ends.
#[derive(Default)]
struct Tally {
    copied: u64,
    /// `t` lines shown.
    texture: u64,
    torn: u64,
    empty: u64,
    size: u64,
    /// `t` lines from a session lent no texture.
    unlent: u64,
    /// `size` lines sent.
    sizes: u64,
    /// The stdout line count when the session began.
    lines_from: u64,
}

enum Job {
    Pause(bool),
    /// Tell a renderer that resizes to draw at this size from now on.
    Size([u32; 2]),
    /// The target's settings moved, to this count.
    Settings(serde_json::Value, u64),
    /// A line from the outbox.
    Send(String),
    /// Write the cover the canvas asked for into the mapping, then say so.
    Cover(CoverAsk),
    /// Finish what the pipe refused last time.
    Flush,
    Copy(Announced),
}

impl Supervisor {
    fn run(mut self) {
        let mut session = 0u64;

        loop {
            let name = self.host.name();
            let forgive = {
                let mut state = self.shared.lock();
                if state.stop {
                    return;
                }
                state.retry = false;
                state.name = name;
                std::mem::take(&mut state.forgive)
            };
            if forgive {
                self.host.forgive();
            }

            // A renderer that resizes gets the ceiling, so a new size is a
            // line and never a new mapping. One that doesn't gets its one
            // size, the target's as the session starts.
            let resizes = self.host.resizes();
            let (want, stored, seen) = {
                let state = self.shared.lock();
                (state.want, state.stored.clone(), state.stored_seq)
            };
            let spec = match resizes {
                true => Ok(self.ceiling),
                false => Spec::new(want[0], want[1]),
            };

            let mapping = match spec.and_then(Mapping::create) {
                Ok(mapping) => mapping,
                Err(e) => {
                    log::warn!("render target {}: no frame mapping: {e}", self.tag);
                    self.set(
                        Phase::Resting,
                        Some(Refused::Start(format!("no frame mapping: {e}"))),
                    );
                    if !self.rest() {
                        return;
                    }
                    continue;
                }
            };

            // The frames are made and lent either way: they're the fallback.
            let extent = [mapping.spec().width(), mapping.spec().height()];
            let texture = self.texture(extent);
            if self.shared.lock().stop {
                return;
            }
            let started = self.host.start(&mapping, texture.as_deref(), want, &stored);
            drop(texture);

            let Started {
                mut run,
                stdout,
                wants,
                mut cover,
                draw,
                settings,
            } = match started {
                Ok(started) => started,

                // A failed start already counts as an exit.
                Err(Refused::Start(why)) => {
                    log::info!("render target {}: didn't start: {why}", self.tag);
                    drop(mapping);
                    self.set(Phase::Starting, Some(Refused::Start(why)));
                    if !self.after_exit() {
                        return;
                    }
                    continue;
                }

                Err(refused) => {
                    log::info!("render target {}: not started: {refused}", self.tag);
                    drop(mapping);
                    self.set(Phase::Resting, Some(refused));
                    self.clear();
                    if !self.rest() {
                        return;
                    }
                    continue;
                }
            };

            session += 1;
            self.tally = Tally {
                lines_from: self.shared.lines.load(Ordering::Relaxed),
                ..Tally::default()
            };
            {
                let mut state = self.shared.lock();
                state.session = session;
                state.ended = None;
                state.pending = None;
                state.texture_resizes = wants.texture && wants.resizes;
                state.out.restart(wants);
            }
            self.set(Phase::Running, None);

            let reader = {
                let shared = self.shared.clone();
                let limits = self.limits;
                std::thread::Builder::new()
                    .name(format!("target-{}-read", self.tag))
                    .spawn(move || read(shared, session, stdout, limits))
            };
            let mut told = Told {
                now: draw,
                before: None,
                resizes: wants.resizes,
                extent,
                settings,
                seen,
            };
            let exit = match &reader {
                Ok(_) => self.drive(
                    run.as_mut(),
                    &mapping,
                    cover.as_mut(),
                    wants.texture,
                    &mut told,
                ),
                Err(e) => {
                    log::warn!("render target {}: nothing reads it: {e}", self.tag);
                    Exit::Stop
                }
            };

            // Before the stop's grace: a new size's session starts on a
            // supervisor of its own meanwhile, and its line would come first.
            self.log_tally();

            // Asked before the stop, which sets it too.
            let ours = run.stopped();
            run.stop();
            let said = match ours {
                true => Vec::new(),
                false => run.last_words(),
            };
            drop(run);
            self.join_reader(session, reader.ok());
            drop(mapping);
            drop(cover);

            match exit {
                Exit::Stop => return,

                // rox's doing, so no exit is counted and nothing waits.
                Exit::Moved => {
                    log::info!("render target {}: moved window, starting again", self.tag);
                }
                Exit::Restart => {
                    log::info!(
                        "render target {}: a setting it reads at its start changed, starting again",
                        self.tag
                    );
                }

                // A switch-off or a quit. Only a poke after it starts it
                // again, so a quit never restarts one.
                Exit::Closed if ours => {
                    log::info!("render target {}: stopped by rox", self.tag);
                    self.shared.lock().retry = false;
                    self.set(Phase::Resting, self.host.refusal());
                    self.clear();
                    if !self.rest() {
                        return;
                    }
                }

                Exit::Closed | Exit::Flood | Exit::Lies => {
                    match exit {
                        Exit::Flood => log::warn!(
                            "render target {}: stopped, more than {} lines a second",
                            self.tag,
                            self.limits.flood_lines
                        ),
                        Exit::Lies => log::warn!(
                            "render target {}: stopped, {} refused frames in a row",
                            self.tag,
                            self.limits.refused_run
                        ),
                        _ => log::info!("render target {}: the renderer exited", self.tag),
                    }

                    self.host.note_words(said);
                    self.host.note_exit();
                    if !self.after_exit() {
                        return;
                    }
                }
            }
        }
    }

    /// The GPU texture this session is lent, when the renderer asks for one
    /// on a platform that makes them: the target's, made the first time and
    /// lent again to every restart. The wait is on the canvas's next paint,
    /// bounded, and never on the renderer. A session that outlasts it starts
    /// on shared memory alone, and a texture the canvas makes later goes to
    /// the next session.
    fn texture(&self, [width, height]: [u32; 2]) -> Option<Arc<gpui::ExternalTexture>> {
        if !self.host.wants_texture() {
            return None;
        }

        let until = Instant::now() + self.limits.texture_wait;
        let mut state = self.shared.lock();

        // One made at another size, for a session of a renderer that
        // doesn't resize before the box moved, goes back for a new one.
        if let Lend::Ready(held) = &state.lend
            && (held.width, held.height) != (width, height)
        {
            state.lend = Lend::Idle;
            state.released = true;

            // The frame on show is in the texture going away, and the new
            // one holds nothing until this session's first `t`.
            if let Some(Picture::External { .. }) = state.frame {
                state.frame = None;
            }
        }
        if let Lend::Idle = state.lend {
            state.lend = Lend::Asked { width, height };
            drop(state);
            (self.notify)();
            state = self.shared.lock();
        }

        loop {
            match &state.lend {
                Lend::Ready(texture) => return Some(texture.clone()),
                Lend::Refused => return None,
                Lend::Idle | Lend::Asked { .. } => {}
            }

            let now = Instant::now();
            if state.stop {
                return None;
            }
            if now >= until {
                log::info!(
                    "render target {}: no texture from the canvas, this session uses shared memory",
                    self.tag
                );
                return None;
            }
            state = self.shared.wait(state, Some(until - now));
        }
    }

    /// Waits out the restart schedule with the last frame still showing, or
    /// rests empty once the renderer is stopped. False when the target goes.
    fn after_exit(&mut self) -> bool {
        match self.host.due() {
            Some(wait) => {
                // A failed start keeps its reason on show through the wait.
                let failed = match &self.shared.lock().refused {
                    Some(Refused::Start(why)) => Some(Refused::Start(why.clone())),
                    _ => None,
                };
                self.set(Phase::Starting, failed);
                self.sleep(wait)
            }
            None => {
                log::info!("render target {}: stopped after repeated exits", self.tag);
                self.set(Phase::Resting, Some(Refused::Stopped));
                self.clear();
                self.rest()
            }
        }
    }

    /// Moves the status line, and wakes the canvas only when it moved, so a
    /// target resting or retrying costs the canvas no frames.
    fn set(&self, phase: Phase, refused: Option<Refused>) {
        let moved = {
            let mut state = self.shared.lock();
            let moved = state.phase != phase || state.refused != refused;
            state.phase = phase;
            state.refused = refused;
            moved
        };

        if moved {
            (self.notify)();
        }
    }

    /// Until `wait` is up. False when the target goes.
    fn sleep(&self, wait: Duration) -> bool {
        let until = Instant::now() + wait;
        let mut state = self.shared.lock();

        loop {
            if state.stop {
                return false;
            }
            let now = Instant::now();
            if now >= until {
                return true;
            }
            state = self.shared.wait(state, Some(until - now));
        }
    }

    /// Until the renderers' switches move. False when the target goes.
    fn rest(&self) -> bool {
        let mut state = self.shared.lock();

        loop {
            if state.stop {
                return false;
            }
            if state.retry {
                return true;
            }
            state = self.shared.wait(state, None);
        }
    }

    /// A stopped target draws empty, and gives its texture back until it
    /// starts again: a switched-off renderer's target holds no GPU memory.
    fn clear(&self) {
        let had = {
            let mut state = self.shared.lock();
            let lent = matches!(state.lend, Lend::Ready(_) | Lend::Asked { .. });
            if lent {
                state.lend = Lend::Idle;
                state.released = true;
            }
            state.frame.take().is_some() || lent
        };

        if had {
            (self.notify)();
        }
    }

    /// One session's life: copies on announce, pause lines on change, and
    /// the canvas's lines while it runs unpaused. `textured` is whether the
    /// session was lent the GPU texture.
    fn drive(
        &mut self,
        run: &mut dyn Run,
        mapping: &Mapping,
        mut cover: Option<&mut Cover>,
        textured: bool,
        told: &mut Told,
    ) -> Exit {
        let limits = self.limits;
        let mut told_paused = false;
        let mut pipe = Pipe::default();
        let mut resend_at: Option<Instant> = None;
        let mut refused = 0u32;
        let mut last_seq = 0u64;

        loop {
            let job = {
                let mut state = self.shared.lock();

                loop {
                    if state.stop {
                        return Exit::Stop;
                    }
                    match state.ended.take() {
                        Some(End::Closed) => return Exit::Closed,
                        Some(End::Flood) => return Exit::Flood,
                        None => {}
                    }
                    if std::mem::take(&mut state.moved) && textured {
                        return Exit::Moved;
                    }

                    let now = Instant::now();
                    let idle_at = state.published_at + limits.idle;
                    if !state.taken && !state.idle && now >= idle_at {
                        state.idle = true;
                        state.out.pause();
                    }

                    let paused = state.paused();
                    if resend_at.is_some_and(|at| now >= at) {
                        resend_at = None;
                    }

                    // The pause line goes in order behind what the pipe
                    // holds, and nothing queued goes until it's told to go on.
                    let mut line_at = None;
                    if resend_at.is_none() {
                        if pipe.busy() {
                            break Job::Flush;
                        }
                        if paused != told_paused {
                            if paused && let Some(line) = state.out.take_last_words() {
                                break Job::Send(line);
                            }
                            break Job::Pause(paused);
                        }

                        // A new size and new settings go ahead of anything
                        // drawn for them.
                        let want = held_to(state.want, told.extent);
                        if !paused && told.resizes && want != told.now {
                            break Job::Size(want);
                        }
                        if !paused && state.stored_seq != told.seen {
                            break Job::Settings(state.stored.clone(), state.stored_seq);
                        }
                        if !paused
                            && cover.is_some()
                            && let Some(ask) = state.out.take_cover()
                        {
                            break Job::Cover(ask);
                        }
                        if !paused {
                            match state.out.next(now) {
                                Ok(line) => break Job::Send(line),
                                Err(at) => line_at = at,
                            }
                        }
                    }

                    // A texture frame needs no buffer, so only a slot waits
                    // on the pool.
                    let copy = !paused && state.taken && state.pending.is_some();
                    let free = match state.pending {
                        Some(Announced::Slot(_)) => self.pool.has_free(),
                        _ => true,
                    };
                    if copy
                        && free
                        && let Some(announced) = state.pending.take()
                    {
                        break Job::Copy(announced);
                    }

                    // Only what can come due needs a timeout. With nothing
                    // pending the thread sleeps until it's woken.
                    let mut within: Option<Duration> = None;
                    let mut soonest = |at: Instant| {
                        let left = at.saturating_duration_since(now);
                        within = Some(within.map_or(left, |w| w.min(left)));
                    };
                    if !state.taken && !state.idle {
                        soonest(idle_at);
                    }
                    if let Some(at) = resend_at.or(line_at) {
                        soonest(at);
                    }
                    if copy {
                        soonest(now + POOL_RETRY);
                    }
                    if paused {
                        soonest(now + PAUSED_CHECK);
                    }

                    state = self.shared.wait(state, within);

                    // Its stdout goes unread while paused, so an exit shows
                    // only here.
                    if state.paused() {
                        drop(state);
                        if run.exited() {
                            return Exit::Closed;
                        }
                        state = self.shared.lock();
                    }
                }
            };

            let line = match job {
                Job::Pause(on) => {
                    told_paused = on;
                    Some(pause_line(on))
                }
                Job::Size(size) => {
                    told.before = Some(told.now);
                    told.now = size;
                    self.tally.sizes += 1;
                    log::info!(
                        "render target {}: told to draw at {}x{}",
                        self.tag,
                        size[0],
                        size[1]
                    );
                    Some(size_line(size))
                }
                Job::Settings(stored, seq) => {
                    told.seen = seq;
                    match told.settle(&stored) {
                        Settle::Restart => return Exit::Restart,
                        Settle::Line(line) => Some(line),
                        Settle::Same => None,
                    }
                }
                Job::Send(line) => Some(line),
                Job::Flush => None,

                // Off the UI thread and outside the lock: the decode is the
                // memo's, so targets after the first only copy.
                Job::Cover(ask) => cover.as_deref_mut().map(|cover| {
                    let pixels = cover_pixels(&ask);
                    let seq = cover.write(pixels.as_deref().map(Vec::as_slice));
                    cover_line(pixels.is_some().then_some(seq))
                }),

                Job::Copy(announced) => {
                    let copied = match announced {
                        Announced::Slot(slot) => self.copy(mapping, slot, told, &mut last_seq),
                        Announced::Texture(size) => self.show_texture(textured, told, size),
                    };
                    match copied {
                        Copied::Shown | Copied::Old => refused = 0,
                        Copied::Torn => {}
                        Copied::Refused => {
                            refused += 1;
                            if refused >= limits.refused_run {
                                return Exit::Lies;
                            }
                        }
                    }
                    continue;
                }
            };

            if let Some(line) = line {
                pipe.put(line);
            }
            if let Sent::Full = pipe.flush(run) {
                resend_at = Some(Instant::now() + RESEND);
            }
        }
    }

    fn copy(&mut self, mapping: &Mapping, slot: u32, told: &Told, last_seq: &mut u64) -> Copied {
        let Some(ix) = self.pool.free() else {
            return Copied::Old;
        };
        let Some(buffer) = Arc::get_mut(&mut self.pool.buffers[ix]) else {
            return Copied::Old;
        };

        self.shared.copies.fetch_add(1, Ordering::Relaxed);
        let read = mapping.copy_slot_sized(slot, |w, h| told.takes([w, h]), buffer);

        let (seq, width, height) = match read {
            rox_frames::Read::Whole {
                seq, width, height, ..
            } => {
                self.tally.copied += 1;
                (seq, width, height)
            }

            // Mid-write when the copy began, or rewritten under it.
            rox_frames::Read::Torn | rox_frames::Read::Refused(Refusal::Writing) => {
                self.shared.torn.fetch_add(1, Ordering::Relaxed);
                self.tally.torn += 1;
                return Copied::Torn;
            }

            rox_frames::Read::Refused(why) => {
                match why {
                    Refusal::Empty => self.tally.empty += 1,
                    Refusal::Size { .. } => self.tally.size += 1,
                    // Writing counts as torn above, and the reader passes
                    // on only slots 0 and 1.
                    Refusal::Writing | Refusal::NoSuchSlot(_) => {}
                }
                return Copied::Refused;
            }
        };

        // An announce for a slot already shown, or rewound.
        if seq <= *last_seq {
            return Copied::Old;
        }
        *last_seq = seq;
        self.published += 1;

        self.publish(Picture::Frame(Frame {
            width,
            height,
            rgba8: self.pool.buffers[ix].clone(),
            seq: self.published,
        }));
        Copied::Shown
    }

    /// A `t` line. The frame is in a texture rox allocated and owns, so
    /// there's nothing to copy and nothing the renderer says to believe: all
    /// the line can do is have the canvas paint that texture again, or the
    /// part of it the line names. One from a session lent no texture is
    /// refused like a slot that lies, and so is one naming a size this
    /// session wasn't told: the rest of the texture holds nothing rox can
    /// vouch for.
    fn show_texture(&mut self, textured: bool, told: &Told, size: Option<[u32; 2]>) -> Copied {
        if !textured {
            self.tally.unlent += 1;
            return Copied::Refused;
        }

        // A renderer that doesn't resize fills the texture, and can say so
        // either way. One that does has to name what it drew.
        let drawn = match (size, told.resizes) {
            (Some(size), _) if told.takes(size) => size,
            (None, false) => told.extent,
            _ => {
                self.tally.size += 1;
                return Copied::Refused;
            }
        };

        self.tally.texture += 1;
        self.published += 1;
        self.shared.textures.fetch_add(1, Ordering::Relaxed);
        self.publish(Picture::External {
            width: drawn[0],
            height: drawn[1],
            extent: told.extent,
        });
        Copied::Shown
    }

    fn publish(&self, picture: Picture) {
        {
            let mut state = self.shared.lock();
            state.frame = Some(picture);
            state.taken = false;
            state.published_at = Instant::now();
        }
        (self.notify)();
    }

    fn log_tally(&self) {
        let tally = &self.tally;
        let lines = self.shared.lines.load(Ordering::Relaxed) - tally.lines_from;
        let refused = tally.empty + tally.size + tally.unlent;

        log::info!(
            "render target {}: session ended, {} frames copied, {} texture frames, {} torn, \
             {refused} refused ({} unwritten, {} wrong size, {} texture frames with no texture), \
             {lines} lines read, {} sizes told",
            self.tag,
            tally.copied,
            tally.texture,
            tally.torn,
            tally.empty,
            tally.size,
            tally.unlent,
            tally.sizes,
        );
    }

    fn join_reader(&self, session: u64, reader: Option<JoinHandle<()>>) {
        let Some(reader) = reader else {
            return;
        };

        let until = Instant::now() + READER_GRACE;
        let mut state = self.shared.lock();
        state.finished = session;
        self.shared.wake.notify_all();

        while state.read_done < session && Instant::now() < until {
            let left = until.saturating_duration_since(Instant::now());
            state = self.shared.wait(state, Some(left));
        }
        let done = state.read_done >= session;
        drop(state);

        if done {
            let _ = reader.join();
        } else {
            log::warn!(
                "render target {}: its stdout is still open after the kill, leaving the reader",
                self.tag
            );
        }
    }
}

/// What a session was told and can be held to: the size it draws at, the
/// one before that while a frame drawn at it may still arrive, and the
/// settings it was sent.
struct Told {
    now: [u32; 2],
    before: Option<[u32; 2]>,
    resizes: bool,
    /// The mapping's size, and the texture's: the most it can draw at.
    extent: [u32; 2],
    settings: Option<Settled>,
    /// The count of the stored settings last looked at.
    seen: u64,
}

/// What a change to the stored settings comes to for a running session.
enum Settle {
    /// This line tells it.
    Line(String),
    /// A setting it reads only at its start moved.
    Restart,
    /// Nothing it's sent moved.
    Same,
}

impl Told {
    /// A frame drawn at `size` is one this session was told to draw: the
    /// size now, or the one just before it, while the renderer catches up.
    fn takes(&self, size: [u32; 2]) -> bool {
        size == self.now || Some(size) == self.before
    }

    /// The stored settings, held to the declaration again, against what it
    /// was last sent.
    fn settle(&mut self, stored: &serde_json::Value) -> Settle {
        let Some(settled) = self.settings.as_mut() else {
            return Settle::Same;
        };

        let (values, _) = renderer_settings::values(&settled.declared, stored);
        if renderer_settings::restarts(&settled.declared, &settled.sent, &values) {
            return Settle::Restart;
        }
        if values == settled.sent {
            return Settle::Same;
        }

        let line = settings_line(&values);
        settled.sent = values;
        Settle::Line(line)
    }
}

/// `want` inside `extent`, shape kept: a box that outgrows the ceiling
/// draws at the largest size of its shape that fits, and is scaled up.
fn held_to(want: [u32; 2], extent: [u32; 2]) -> [u32; 2] {
    if want[0] <= extent[0] && want[1] <= extent[1] {
        return want;
    }

    let k =
        (extent[0] as f32 / want[0].max(1) as f32).min(extent[1] as f32 / want[1].max(1) as f32);
    let side = |v: u32, most: u32| ((v as f32 * k).floor() as u32).clamp(1, most);
    [side(want[0], extent[0]), side(want[1], extent[1])]
}

/// `{"size": {"width": w, "height": h}}`: draw at this size from the next
/// frame on.
fn size_line([width, height]: [u32; 2]) -> String {
    format!(
        "{}\n",
        serde_json::json!({ "size": { "width": width, "height": height } })
    )
}

/// `{"settings": {...}}`: every declared setting's value, the whole set.
fn settings_line(values: &serde_json::Map<String, serde_json::Value>) -> String {
    format!("{}\n", serde_json::json!({ "settings": values }))
}

enum Copied {
    Shown,
    /// Nothing new: already shown, or no buffer free.
    Old,
    Torn,
    Refused,
}

fn pause_line(on: bool) -> String {
    format!("{}\n", serde_json::json!({ "pause": on }))
}

/// The bytes of the one line on its way, so a line the pipe took in part is
/// finished before the next starts.
#[derive(Default)]
struct Pipe {
    bytes: Vec<u8>,
    sent: usize,
}

impl Pipe {
    fn busy(&self) -> bool {
        self.sent < self.bytes.len()
    }

    fn put(&mut self, line: String) {
        debug_assert!(!self.busy(), "a line goes only into an empty pipe");
        self.bytes = line.into_bytes();
        self.sent = 0;
    }

    fn flush(&mut self, run: &mut dyn Run) -> Sent {
        while self.busy() {
            match run.send(&self.bytes[self.sent..]) {
                Sent::Wrote(0) | Sent::Full => return Sent::Full,
                Sent::Wrote(n) => self.sent += n,
                Sent::Closed => {
                    self.sent = self.bytes.len();
                    return Sent::Closed;
                }
            }
        }
        Sent::Wrote(self.bytes.len())
    }
}

// ── What a renderer is sent ──
//
// The boundary of ADR 37's trust rules. Past `hello` and `pause`, a renderer
// is sent exactly what its enable card names (`plugins::grants`): the
// music's signals, as the pool's values, names, kinds and bands with the
// playing position, and the pointer while it's over the target's own
// surface. One whose approved manifest asks also gets the theme's colours,
// and the playing track's cover as pixels with a counter, never its path or
// any word about the track. No other key or item's input crosses here. A
// new kind of line needs a new grant and new card copy first.

/// One frame's reading for every target a canvas draws.
pub(crate) struct Feed {
    pool: String,
    /// None once playback stopped and the signals came to rest.
    signals: Option<String>,
    /// Playback runs, as `signals` says.
    playing: bool,
    /// The palette line, for a renderer granted it.
    palette: Option<String>,
    /// The playing track's cover, for a renderer granted it.
    cover: Option<CoverAsk>,
}

/// Which cover a renderer should hold now: the playing track's, read from
/// the thumbnail store. Compared by the track alone. The path never leaves
/// rox: the renderer gets pixels.
#[derive(Clone, Default)]
pub(crate) struct CoverAsk {
    track: Option<PathBuf>,
    store: Option<Store>,
}

type Store = Arc<Mutex<rox_library::rusqlite::Connection>>;

impl CoverAsk {
    pub(crate) fn new(track: Option<PathBuf>, store: Option<Store>) -> CoverAsk {
        CoverAsk { track, store }
    }

    fn same(&self, other: &CoverAsk) -> bool {
        self.track == other.track
    }
}

/// `{"palette": {...}}`: the theme's colours as a window shows them once
/// any ease lands, with the cover's own two when song theming is on. A
/// renderer can tell from them when the album changes, never which album.
/// `stage` is the solid colour around the canvas's items, None when there
/// isn't one rox can name.
pub(crate) fn palette_line(colours: &Palette, art: Option<&Seed>, stage: Option<Rgba>) -> String {
    let hex = |color: gpui::Rgba| serde_json::Value::from(palette::to_hex(color));

    let mut named = serde_json::json!({
        "background": hex(colours.bg_root),
        "surface": hex(colours.bg_panel),
        "text": hex(colours.text),
        "muted": hex(colours.text_muted),
        "accent": hex(colours.accent),
        "highlight": hex(colours.highlight),
        "dark": !palette::reads_light(colours.bg_root),
    });

    if let Some(stage) = stage {
        named["stage"] = hex(stage);
    }
    if let Some(seed) = art {
        if let Some(primary) = seed.primary {
            named["art_primary"] = hex(primary);
        }
        if let Some(secondary) = seed.secondary {
            named["art_secondary"] = hex(secondary);
        }
    }

    format!("{}\n", serde_json::json!({ "palette": named }))
}

/// A signal as the card and the canvas editor list it: its kind and band,
/// after the renderer's name for it when it gives one, so a name can't pass
/// for another kind of signal. A total names what it adds up, found by id
/// in `among`, the pool and the signals being added with it.
pub(crate) fn signal_words(signal: &Signal, among: &[Signal]) -> String {
    let unnamed = Signal {
        name: String::new(),
        ..signal.clone()
    };

    // The input is worded alone, so a total over a total can't recurse.
    let input = signal
        .aggregate()
        .and_then(|(of, rate)| Some((among.iter().find(|s| s.id == of && of != signal.id)?, rate)));
    let kind = match input {
        Some((input, rate)) => rox_i18n::t!(
            "signal-label-total-of",
            signal = signal_words(input, &[]),
            rate = rox_i18n::format::format_float(f64::from(rate), 2)
        )
        .to_string(),
        None => rox_panel_api::signal_ui::signal_label(&unnamed),
    };

    match signal.given_name() {
        Some(name) => {
            rox_i18n::t!("canvas-target-signal-named", name = name, signal = kind).to_string()
        }
        None => kind,
    }
}

/// The signals a renderer follows that the pool lacks, worded for a prompt.
/// A total among them can follow a pool signal or another one added.
pub(crate) fn words_for(missing: &[Signal], pool: &[Signal]) -> Vec<String> {
    let among: Vec<Signal> = pool.iter().chain(missing).cloned().collect();
    missing
        .iter()
        .map(|signal| signal_words(signal, &among))
        .collect()
}

/// `{"cover": n}` after a write, n the even counter in the mapping, and
/// `{"cover": null}` when nothing plays or the track has no cover.
fn cover_line(seq: Option<u64>) -> String {
    format!("{}\n", serde_json::json!({ "cover": seq }))
}

/// The last cover worked out, shared by every target, so a second target
/// for the same track copies rather than decodes again.
static COVER_MEMO: Mutex<Option<(PathBuf, Square)>> = Mutex::new(None);

/// A cover's square, or None for a track without one.
type Square = Option<Arc<Vec<u8>>>;

/// The playing track's cover as the mapping's square, from the 256 pixel
/// thumbnail the library's own art cache keeps. Blocking: a cover's first
/// sight reads the file. Never on the UI thread, and never the network: a
/// remote row answers only from the store.
fn cover_pixels(ask: &CoverAsk) -> Square {
    let track = ask.track.as_ref()?;
    let mut memo = COVER_MEMO.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((held, pixels)) = memo.as_ref()
        && held == track
    {
        return pixels.clone();
    }

    let pixels = ask
        .store
        .as_ref()
        .and_then(|store| rox_library::thumbs::thumbnail(store, track))
        .and_then(|bytes| cover_square(&bytes))
        .map(Arc::new);
    *memo = Some((track.clone(), pixels.clone()));

    pixels
}

/// An image file's bytes scaled to fit the cover square, letterboxed.
fn cover_square(bytes: &[u8]) -> Option<Vec<u8>> {
    let image = image::load_from_memory(bytes).ok()?.into_rgba8();
    let [_, _, width, height] = cover::fit(image.width(), image.height())?;

    let image = match (image.width(), image.height()) == (width, height) {
        true => image,
        false => {
            image::imageops::resize(&image, width, height, image::imageops::FilterType::Triangle)
        }
    };

    cover::letterbox(image.as_raw(), width, height)
}

/// `{"pool": [{"id": 3, "name": "Bass", "kind": "band", "low": 30, "high":
/// 120}, ...]}`, in pool order.
fn pool_line(pool: &[Signal]) -> String {
    let named: Vec<serde_json::Value> = pool.iter().map(wire_signal).collect();
    format!("{}\n", serde_json::json!({ "pool": named }))
}

/// One pool entry. Past the name it carries a fixed word and whole numbers
/// only: what kind of signal it is and the band it listens to, which a
/// renamed signal no longer says. Its gate and smoothing stay rox's.
fn wire_signal(signal: &Signal) -> serde_json::Value {
    let mut entry = serde_json::json!({
        "id": signal.id,
        "name": wire_name(signal),
        "kind": wire_kind(&signal.source),
    });

    if let Some((low, high)) = signal.source.band() {
        entry["low"] = hz(low).into();
        entry["high"] = hz(high).into();
    }
    entry
}

fn wire_kind(source: &SignalSource) -> &'static str {
    match source {
        SignalSource::Band { .. } => "band",
        SignalSource::Level => "level",
        SignalSource::Onset { .. } => "onset",
        SignalSource::Beat { .. } => "beat",
        SignalSource::Trigger { .. } => "trigger",
        SignalSource::Aggregate { .. } => "aggregate",
    }
}

/// Whole hertz. `band` keeps it inside the spectrum, so it's always finite.
fn hz(value: f32) -> u32 {
    value.round() as u32
}

/// The user's name for a signal, or one worded from its source. English in
/// any UI language, as every machine contract is.
fn wire_name(signal: &Signal) -> String {
    if let Some(name) = signal.given_name() {
        return name.chars().take(NAME_MAX).collect();
    }

    let kind = wire_kind(&signal.source);
    match (signal.source, signal.source.band()) {
        (SignalSource::Aggregate { of, .. }, _) => format!("total of {of}"),
        (_, Some((lo, hi))) => format!("{kind} {}-{} Hz", hz(lo), hz(hi)),
        (_, None) => kind.to_string(),
    }
}

/// `{"signals": [...], "time": t, "playing": p}`: each pool signal's gated
/// value in pool order, as routes read it, the playing position in seconds,
/// and whether playback runs.
fn signals_line(pool: &[Signal], hub: &SignalHub, time: f64, playing: bool) -> String {
    let values: Vec<f64> = pool
        .iter()
        .map(|signal| rounded(f64::from(hub.value(signal.id).unwrap_or(0.)), 4))
        .collect();
    let line = serde_json::json!({
        "signals": values,
        "time": rounded(time, 3),
        "playing": playing,
    });
    format!("{line}\n")
}

/// A finite number to `places` decimals, so a line reads 0.3 and not
/// 0.30000001192092896.
fn rounded(value: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    if value.is_finite() {
        (value * scale).round() / scale
    } else {
        0.
    }
}

/// One pointer event on a target's surface, 0 to 1 across it from its
/// top-left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Pointer {
    Move([f32; 2]),
    Down([f32; 2], &'static str),
    Up([f32; 2], &'static str),
    /// Where, and how far in lines.
    Scroll([f32; 2], [f32; 2]),
    /// Off the surface. It carries no point, and it ends any press.
    Leave,
}

impl Pointer {
    fn line(&self) -> String {
        let at = |[x, y]: [f32; 2]| (rounded(f64::from(x), 4), rounded(f64::from(y), 4));

        let pointer = match *self {
            Pointer::Move(p) => {
                let (x, y) = at(p);
                serde_json::json!({ "kind": "move", "x": x, "y": y })
            }
            Pointer::Down(p, button) => {
                let (x, y) = at(p);
                serde_json::json!({ "kind": "down", "x": x, "y": y, "button": button })
            }
            Pointer::Up(p, button) => {
                let (x, y) = at(p);
                serde_json::json!({ "kind": "up", "x": x, "y": y, "button": button })
            }
            Pointer::Scroll(p, delta) => {
                let (x, y) = at(p);
                let (dx, dy) = at(delta);
                serde_json::json!({ "kind": "scroll", "x": x, "y": y, "dx": dx, "dy": dy })
            }
            Pointer::Leave => serde_json::json!({ "kind": "leave" }),
        };
        format!("{}\n", serde_json::json!({ "pointer": pointer }))
    }

    /// Which goes first from a full queue: the lowest.
    fn keep(&self) -> u8 {
        match self {
            Pointer::Move(_) => 0,
            Pointer::Scroll(..) => 1,
            Pointer::Leave => 2,
            Pointer::Down(..) | Pointer::Up(..) => 3,
        }
    }
}

/// What the canvas has for a renderer and the pipe hasn't taken. Bounded
/// whatever the renderer does: the newest pool line, the newest palette and
/// cover, the newest signals line, and at most [`POINTER_QUEUE`] pointer
/// events.
#[derive(Default)]
struct Outbox {
    /// What this session was granted. The palette and the cover go only
    /// where it says so.
    wants: Wants,
    /// The pool's line as the canvas last gave it.
    pool: Option<String>,
    /// This session hasn't been sent that line yet.
    pool_due: bool,
    /// The palette's line as the canvas last gave it.
    palette: Option<String>,
    palette_due: bool,
    /// The cover as the canvas last asked for it.
    cover: Option<CoverAsk>,
    cover_due: bool,
    /// Lossy: a newer reading replaces one not yet sent.
    signals: Option<String>,
    /// `signals` says playback stopped. It goes even when a pause comes
    /// behind it, so a renderer that rests hears why.
    last_words: bool,
    pointer: VecDeque<Pointer>,
    last_move: Option<Instant>,
}

impl Outbox {
    fn name_pool(&mut self, line: &str) {
        if self.pool.as_deref() != Some(line) {
            self.pool = Some(line.to_string());
            self.pool_due = true;
        }
    }

    fn name_palette(&mut self, line: &str) {
        if self.palette.as_deref() != Some(line) {
            self.palette = Some(line.to_string());
            self.palette_due = self.wants.palette;
        }
    }

    fn ask_cover(&mut self, ask: &CoverAsk) {
        if !self.cover.as_ref().is_some_and(|held| held.same(ask)) {
            self.cover = Some(ask.clone());
            self.cover_due = self.wants.cover;
        }
    }

    /// The cover to write next, once, for a session granted it.
    fn take_cover(&mut self) -> Option<CoverAsk> {
        if !(self.cover_due && self.wants.cover) {
            return None;
        }

        self.cover_due = false;
        self.cover.clone()
    }

    fn point(&mut self, pointer: Pointer) {
        // A move behind a move still waiting folds into it.
        if let (Pointer::Move(at), Some(Pointer::Move(waiting))) =
            (pointer, self.pointer.back_mut())
        {
            *waiting = at;
            return;
        }

        if self.pointer.len() >= POINTER_QUEUE {
            let least = self.pointer.iter().map(Pointer::keep).min().unwrap_or(0);
            if let Some(ix) = self.pointer.iter().position(|p| p.keep() == least) {
                self.pointer.remove(ix);
            }
        }
        self.pointer.push_back(pointer);
    }

    /// A new session hasn't heard the pool, the palette or the cover, and
    /// nothing queued was for it.
    fn restart(&mut self, wants: Wants) {
        self.wants = wants;
        self.pool_due = self.pool.is_some();
        self.palette_due = wants.palette && self.palette.is_some();
        self.cover_due = wants.cover && self.cover.is_some();
        self.signals = None;
        self.last_words = false;
        self.pointer.clear();
        self.last_move = None;
    }

    /// Paused: what was waiting is stale by the time it goes on, but for a
    /// signals line saying playback stopped.
    fn pause(&mut self) {
        if !self.last_words {
            self.signals = None;
        }
        self.pointer.clear();
    }

    /// The signals line saying playback stopped, to send ahead of a pause,
    /// after the pool it reads if that hasn't gone yet.
    fn take_last_words(&mut self) -> Option<String> {
        if !self.last_words {
            return None;
        }

        if self.pool_due
            && let Some(pool) = &self.pool
        {
            self.pool_due = false;
            return Some(pool.clone());
        }

        self.last_words = false;
        self.signals.take()
    }

    /// The next line due at `now`. Otherwise when a move held back for
    /// [`MOVE_GAP`] comes due, or None with nothing waiting.
    fn next(&mut self, now: Instant) -> Result<String, Option<Instant>> {
        if self.pool_due
            && let Some(pool) = &self.pool
        {
            self.pool_due = false;
            return Ok(pool.clone());
        }

        if self.palette_due
            && self.wants.palette
            && let Some(palette) = &self.palette
        {
            self.palette_due = false;
            return Ok(palette.clone());
        }

        let mut held = None;
        if let Some(head) = self.pointer.front() {
            // Only a lone move waits: anything behind it keeps the order.
            let due = self.last_move.map(|at| at + MOVE_GAP);
            let lone = self.pointer.len() == 1;
            match (head, due) {
                (Pointer::Move(_), Some(due)) if lone && now < due => held = Some(due),
                _ => {
                    if let Some(pointer) = self.pointer.pop_front() {
                        if let Pointer::Move(_) = pointer {
                            self.last_move = Some(now);
                        }
                        return Ok(pointer.line());
                    }
                }
            }
        }

        if let Some(line) = self.signals.take() {
            self.last_words = false;
            return Ok(line);
        }
        Err(held)
    }
}

/// The session's stdout, line by line, until it closes or floods. Only the
/// newest announce among the lines already waiting is passed on. While the
/// session is paused nothing is read, so a renderer that keeps announcing
/// fills its own pipe and blocks there.
fn read(shared: Arc<Shared>, session: u64, stdout: Box<dyn Read + Send>, limits: Limits) {
    let mut reader = BufReader::with_capacity(4096, stdout);
    let mut line = Vec::with_capacity(ANNOUNCE_MAX);
    let mut rate = Rate::new(limits);
    let mut newest = None;

    let end = loop {
        if reader.buffer().is_empty() {
            let mut state = shared.lock();
            let over = |state: &State| state.session != session || state.finished >= session;
            while state.paused() && !over(&state) && !state.stop {
                state = shared.wait(state, None);
            }
            if over(&state) || state.stop {
                break End::Closed;
            }
        }

        // The cap counts the newline, which `read_line` strips.
        match process::read_line(&mut reader, &mut line, ANNOUNCE_MAX) {
            Ok(Line::End) | Err(_) => break End::Closed,
            Ok(Line::Clipped) => {}
            Ok(Line::Whole) => {
                if line.len() < ANNOUNCE_MAX {
                    if let Some((_, slot)) = rox_frames::parse_announce(&line) {
                        newest = Some(Announced::Slot(slot));
                    } else if rox_frames::parse_texture_announce(&line).is_some() {
                        newest = Some(Announced::Texture(None));
                    } else if let Some((_, w, h)) = rox_frames::parse_sized_texture_announce(&line)
                    {
                        newest = Some(Announced::Texture(Some([w, h])));
                    }
                }
            }
        }

        shared.lines.fetch_add(1, Ordering::Relaxed);
        if rate.note(Instant::now()) {
            break End::Flood;
        }

        if reader.buffer().contains(&b'\n') {
            continue;
        }
        if let Some(announced) = newest.take() {
            let mut state = shared.lock();
            if state.session != session {
                break End::Closed;
            }
            state.pending = Some(announced);

            // Until the canvas takes the last frame the supervisor has
            // nothing to do with it, and the take wakes it.
            let copies = state.taken && !state.paused();
            drop(state);
            if copies {
                shared.wake.notify_all();
            }
        }
    };

    let mut state = shared.lock();
    if state.session == session {
        state.ended = Some(end);
    }
    state.read_done = state.read_done.max(session);
    drop(state);
    shared.wake.notify_all();
}

/// Lines per span, and how many spans in a row ran over.
struct Rate {
    limits: Limits,
    since: Option<Instant>,
    lines: u32,
    over: u32,
}

impl Rate {
    fn new(limits: Limits) -> Rate {
        Rate {
            limits,
            since: None,
            lines: 0,
            over: 0,
        }
    }

    /// Counts one line. True once the flood rule is broken.
    fn note(&mut self, now: Instant) -> bool {
        let span = self.limits.flood_span;
        let since = *self.since.get_or_insert(now);
        let spans = now.saturating_duration_since(since).as_nanos() / span.as_nanos().max(1);

        if spans > 0 {
            let flooded = self.lines > self.limits.flood_lines;
            // A span with no lines in it breaks the run.
            self.over = if flooded && spans == 1 {
                self.over + 1
            } else {
                0
            };
            self.lines = 0;
            self.since = Some(since + span * u32::try_from(spans).unwrap_or(u32::MAX));
        }

        self.lines = self.lines.saturating_add(1);
        let running = u32::from(self.lines > self.limits.flood_lines);
        self.over + running >= self.limits.flood_spans
    }
}

/// One render target's session, as the canvas holds it. Dropping it stops
/// the renderer, off the UI thread.
pub(crate) struct Target {
    source: Source,
    executor: BackgroundExecutor,
    _wake: Task<()>,
}

impl Target {
    /// Starts supervising renderer `id`, drawing at `want` inside `ceiling`
    /// with the target's `stored` settings, for `host`. Nothing blocks here:
    /// the gate and the spawn run on the supervisor.
    pub(crate) fn new<V: 'static>(
        id: &str,
        ceiling: [u32; 2],
        want: [u32; 2],
        stored: &serde_json::Value,
        host: HostKind,
        cx: &mut Context<V>,
    ) -> Target {
        let [width, height] = within_limits(ceiling);

        // `Spec::new` clamps to the same range, so this only fails on a
        // platform that can't address the largest frame.
        let spec = match Spec::new(width, height) {
            Ok(spec) => spec,
            Err(e) => {
                log::warn!("render target {id}: {e}");
                Spec::new(16, 16).expect("the smallest spec fits")
            }
        };

        let (tx, rx) = async_channel::bounded::<()>(1);
        let wake = cx.spawn(async move |this, cx| {
            while rx.recv().await.is_ok() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });

        let host = Renderer {
            id: id.to_string(),
            host,
        };
        let notify = Box::new(move || {
            let _ = tx.try_send(());
        });

        Target {
            source: Source::spawn_with(
                id,
                Box::new(host),
                spec,
                within_limits(want),
                stored.clone(),
                LIMITS,
                notify,
            ),
            executor: cx.background_executor().clone(),
            _wake: wake,
        }
    }

    /// The newest frame, if the renderer has drawn one. Call it only for a
    /// target that is drawn this frame.
    pub(crate) fn take(&self) -> Option<Picture> {
        self.source.take()
    }

    /// The supervisor waits for the canvas to make the GPU texture.
    /// Whether the session draws each new size into the GPU texture the
    /// canvas samples, over the frame on show.
    pub(crate) fn texture_resizes(&self) -> bool {
        self.source.shared.lock().texture_resizes
    }

    pub(crate) fn texture_asked(&self) -> bool {
        self.source.shared.asked().is_some()
    }

    /// The target stopped and let its texture go, and the view hasn't freed
    /// its own yet.
    pub(crate) fn texture_released(&self) -> bool {
        self.source.shared.lock().released
    }

    pub(crate) fn lender(&self) -> Arc<dyn Lender> {
        self.source.shared.clone()
    }

    /// The canvas skipped the item, so its renderer can pause.
    pub(crate) fn hold(&self) {
        self.source.hold();
    }

    /// Paused for the music while `on`, with its last frame still showing.
    pub(crate) fn rest(&self, on: bool) {
        self.source.rest(on);
    }

    pub(crate) fn feed(&self, feed: &Feed) {
        self.source.feed(feed);
    }

    /// The size the target would like drawn now, in device pixels.
    pub(crate) fn resize(&self, want: [u32; 2]) {
        self.source.resize(want);
    }

    /// The target's settings for the renderer, as it stores them.
    pub(crate) fn configure(&self, stored: &serde_json::Value) {
        self.source.configure(stored);
    }

    pub(crate) fn point(&self, pointer: Pointer) {
        self.source.point(pointer);
    }

    pub(crate) fn cover(&self, ask: &CoverAsk) {
        self.source.cover(ask);
    }

    pub(crate) fn name(&self) -> Option<String> {
        self.source.name()
    }

    pub(crate) fn status(&self) -> Status {
        self.source.status()
    }

    pub(crate) fn start_again(&self) {
        self.source.start_again();
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        // The stop waits out the renderer's grace, so it's joined on the
        // background executor and never here.
        if let Some(thread) = self.source.stop() {
            self.executor
                .spawn(async move {
                    let _ = thread.join();
                })
                .detach();
        }
    }
}

/// The renderers' switches moved: every target resting on a refusal tries
/// again, and the gate decides. The plugins' apply calls it.
pub(crate) fn renderers_moved(_cx: &mut App) {
    let live: Vec<Arc<Shared>> = LIVE
        .lock()
        .map(|live| live.iter().filter_map(Weak::upgrade).collect())
        .unwrap_or_default();

    for shared in live {
        shared.lock().retry = true;
        shared.wake.notify_all();
    }
}

/// How ready a listed renderer is to run, as a picker marks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Readiness {
    /// Installed, approved and switched on: it starts when shown.
    Ready,
    /// Switched off, or new or changed since its approval: its enable card
    /// switches it on.
    Off,
    /// It doesn't load: only the Renderers page says why.
    Broken,
}

impl Readiness {
    /// Through the gate, without starting anything. One stopped after its
    /// exits, or that failed to start, is switched on: Start Again is its fix.
    pub(crate) fn of(id: &str) -> Readiness {
        match renderers::refusal(id) {
            Some(Refused::Off | Refused::NotApproved | Refused::Tier) => Readiness::Off,
            Some(Refused::Missing | Refused::Broken(_) | Refused::NotRenderer) => Readiness::Broken,
            Some(Refused::Stopped | Refused::Size | Refused::Start(_) | Refused::NoProgram(_))
            | None => Readiness::Ready,
        }
    }
}

/// Every installed renderer as the pickers list it: its owner, its label,
/// and how ready it is. One that isn't ready stays pickable, and picking it
/// offers its enable card.
pub(crate) fn renderer_choices(renderers: &[renderers::Renderer]) -> Vec<Choice> {
    renderers
        .iter()
        .map(|renderer| Choice {
            owner: owner_of(&renderer.id),
            label: renderer_label(renderer),
            ready: Readiness::of(&renderer.id),
        })
        .collect()
}

/// One installed renderer in a picker.
#[derive(Clone, Debug)]
pub(crate) struct Choice {
    pub(crate) owner: String,
    pub(crate) label: String,
    pub(crate) ready: Readiness,
}

impl Choice {
    /// Its label with a quiet mark when it isn't ready, worded now, so a
    /// list held across a language switch words it in the new language.
    pub(crate) fn shown(&self) -> SharedString {
        let label = self.label.as_str();
        match self.ready {
            Readiness::Ready => SharedString::from(label.to_string()),
            Readiness::Off => rox_i18n::t!("canvas-target-renderer-off", label = label),
            Readiness::Broken => rox_i18n::t!("canvas-target-renderer-broken", label = label),
        }
    }
}

/// A renderer's name in a list: its manifest's label, or its name when the
/// label is blank.
pub(crate) fn renderer_label(renderer: &renderers::Renderer) -> String {
    match renderer.label.trim().is_empty() {
        true => renderer.name.clone(),
        false => renderer.label.clone(),
    }
}

/// A status line's words for renderer `id`, everywhere a target's status
/// shows: the prompt in its box, the canvas inspector, the Renderer panel
/// and the backdrop row. A renderer never switched on here is told apart
/// from one that changed on disk since its yes.
pub(crate) fn status_words(id: Option<&str>, status: &Status) -> SharedString {
    let never = matches!(status, Status::Stopped(Some(Refused::NotApproved)))
        && id.is_some_and(renderers::never_approved);

    // A missing renderer is named from the catalog, which says whether it
    // lists one by this id.
    if let (Status::Stopped(Some(Refused::Missing)), Some(id)) = (status, id) {
        let need = crate::needs::missing(id);
        return rox_i18n::t!("canvas-target-needs", need = need.words.to_string());
    }

    let reason = worded(status, never);
    let said = match status {
        Status::Stopped(None | Some(Refused::Stopped)) => {
            id.map(renderers::last_words).unwrap_or_default()
        }
        _ => Vec::new(),
    };

    with_words(reason, &said)
}

/// The reason, then what the renderer last wrote to stderr behind it.
fn with_words(reason: SharedString, said: &[String]) -> SharedString {
    match said.is_empty() {
        true => reason,
        false => rox_i18n::t!(
            "canvas-target-last-words",
            reason = reason.to_string(),
            words = said.join(" / ")
        ),
    }
}

fn worded(status: &Status, never: bool) -> SharedString {
    match status {
        Status::Stopped(Some(Refused::NotApproved)) if never => {
            rox_i18n::t!("canvas-target-refused-never")
        }
        Status::Starting(None) => rox_i18n::t!("canvas-target-starting"),
        Status::Starting(Some(why)) => {
            rox_i18n::t!("canvas-target-retrying", error = why.as_str())
        }
        Status::Running => rox_i18n::t!("canvas-target-running"),
        Status::Paused => rox_i18n::t!("canvas-target-paused"),
        Status::Resting => rox_i18n::t!("canvas-target-resting"),
        Status::Stopped(None) => rox_i18n::t!("canvas-target-stopped"),
        Status::Stopped(Some(refused)) => match refused {
            Refused::Missing => rox_i18n::t!("canvas-target-refused-missing"),
            Refused::Broken(_) => rox_i18n::t!("canvas-target-refused-broken"),
            Refused::NotRenderer => rox_i18n::t!("canvas-target-refused-not-renderer"),
            Refused::NotApproved => rox_i18n::t!("canvas-target-refused-not-approved"),
            Refused::Tier => rox_i18n::t!("canvas-target-refused-tier"),
            Refused::Off => rox_i18n::t!("canvas-target-refused-off"),
            Refused::Stopped => rox_i18n::t!("canvas-target-refused-stopped"),
            Refused::NoProgram(programs) => rox_i18n::t!(
                "canvas-target-refused-no-program",
                count = programs.len() as u64,
                programs = programs.join(", ")
            ),
            Refused::Size => rox_i18n::t!(
                "canvas-target-refused-size",
                min_width = *renderers::WIDTHS.start() as u64,
                min_height = *renderers::HEIGHTS.start() as u64,
                max_width = *renderers::WIDTHS.end() as u64,
                max_height = *renderers::HEIGHTS.end() as u64
            ),
            Refused::Start(why) => {
                rox_i18n::t!("canvas-target-refused-start", error = why.as_str())
            }
        },
    }
}

/// What a stopped target's status line offers to do about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fix {
    /// Off, or new or changed since approval: the enable card, raised here.
    SwitchOn,
    /// Missing or broken: only the Renderers page can say why.
    Settings,
    /// Stopped after its exits, or by rox: the gate would let it run.
    StartAgain,
    /// Not installed, and the catalog lists it or hasn't been read: the
    /// Catalog, opened on it. Its install runs from there.
    Catalog,
}

/// `id` is the renderer the target names.
pub(crate) fn status_fix(id: Option<&str>, status: &Status) -> Option<Fix> {
    match status {
        Status::Stopped(Some(Refused::Off | Refused::NotApproved | Refused::Tier)) => {
            Some(Fix::SwitchOn)
        }
        Status::Stopped(Some(Refused::Missing)) => match id.map(crate::needs::missing) {
            Some(need) if need.act.is_some() => Some(Fix::Catalog),
            _ => Some(Fix::Settings),
        },
        Status::Stopped(Some(
            Refused::Broken(_) | Refused::NotRenderer | Refused::NoProgram(_),
        )) => Some(Fix::Settings),
        Status::Stopped(None | Some(Refused::Stopped | Refused::Start(_))) => Some(Fix::StartAgain),
        _ => None,
    }
}

/// A fix's label, icon and element key.
fn fix_words(fix: Fix) -> (SharedString, &'static str, &'static str) {
    match fix {
        Fix::SwitchOn => (
            rox_i18n::t!("canvas-target-switch-on"),
            icons::POWER,
            "canvas-target-switch-on",
        ),
        Fix::Settings => (
            rox_i18n::t!("canvas-target-open-settings"),
            icons::SETTINGS,
            "canvas-target-open-settings",
        ),
        Fix::StartAgain => (
            rox_i18n::t!("canvas-target-start-again"),
            icons::REFRESH_CW,
            "canvas-target-start-again",
        ),
        Fix::Catalog => (
            rox_i18n::t!("need-find"),
            icons::DOWNLOAD,
            "canvas-target-find",
        ),
    }
}

/// The status line's button for `fix`. Switch On only raises the card: the
/// card's own Switch On is what approves.
pub(crate) fn fix_button<P: 'static>(
    fix: Fix,
    press: impl Fn(&mut P, Fix, &mut Window, &mut Context<P>) + 'static,
    cx: &mut Context<P>,
) -> AnyElement {
    let (label, icon, key) = fix_words(fix);

    rox_panel_kit::ui::small_button(
        label,
        icon,
        false,
        cx.listener(move |this, _, window, cx| press(this, fix, window, cx)),
    )
    .keyed(key)
    .into_any_element()
}

/// What an empty target offers: a renderer to pick, or the fix for what
/// stopped the one it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    Pick,
    Fix(Fix),
}

/// The line a target with no picture shows in its place, and what it
/// offers. The Renderer panel and a canvas target outside design mode say
/// the same thing.
#[derive(Clone, Debug)]
pub(crate) struct Prompt {
    pub(crate) words: SharedString,
    pub(crate) ask: Option<Ask>,
}

/// None while it's starting, running or paused: its picture is on the way,
/// or the last one holds. `id` is the renderer the target names.
pub(crate) fn prompt_for(
    id: Option<&str>,
    status: Option<&Status>,
    installed: bool,
) -> Option<Prompt> {
    match status {
        // A target that names a renderer nothing has installed says which.
        None if !installed && id.is_some() => {
            let missing = Status::Stopped(Some(Refused::Missing));
            Some(Prompt {
                words: status_words(id, &missing),
                ask: status_fix(id, &missing).map(Ask::Fix),
            })
        }
        None if !installed => Some(Prompt {
            words: rox_i18n::t!("canvas-target-panel-none"),
            ask: Some(Ask::Fix(Fix::Settings)),
        }),
        None => Some(Prompt {
            words: rox_i18n::t!("canvas-target-panel-empty"),
            ask: Some(Ask::Pick),
        }),
        Some(status @ (Status::Stopped(_) | Status::Starting(Some(_)))) => Some(Prompt {
            words: status_words(id, status),
            ask: status_fix(id, status).map(Ask::Fix),
        }),
        Some(_) => None,
    }
}

impl Ask {
    /// What the prompt's press does, worded as its button.
    fn words(self) -> (SharedString, &'static str, &'static str) {
        match self {
            Ask::Pick => (
                rox_i18n::t!("canvas-target-panel-pick"),
                icons::MONITOR_PLAY,
                "canvas-target-pick",
            ),
            Ask::Fix(fix) => fix_words(fix),
        }
    }
}

/// The prompt's button for `ask`. Pick a Renderer opens the list, and every
/// fix is [`fix_button`]'s: Switch On only raises the card.
pub(crate) fn ask_button<P: 'static>(
    ask: Ask,
    press: impl Fn(&mut P, Ask, &mut Window, &mut Context<P>) + 'static,
    cx: &mut Context<P>,
) -> AnyElement {
    let (label, icon, key) = ask.words();

    rox_panel_kit::ui::small_button(
        label,
        icon,
        false,
        cx.listener(move |this, _, window, cx| press(this, ask, window, cx)),
    )
    .keyed(key)
    .into_any_element()
}

/// Under this height the prompt drops its icon, so the line and the press
/// still fit.
const PROMPT_ICON_MIN: f32 = 140.;

/// The prompt card's widest, so a line in a wide box stays a short one.
const PROMPT_MAX_W: f32 = 320.;

/// An empty target's prompt outside design mode, centred in the box its
/// picture would fill. A tilted target gets the box around its projected
/// corners: text can't be drawn in perspective. The whole card is the
/// press, so a box too narrow for the button's words still takes one.
fn prompt_box(
    corners: &[[f32; 2]; 4],
    prompt: Prompt,
    press: Option<impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static>,
) -> AnyElement {
    let (origin, extent) = bbox(corners);
    let action = prompt.ask.map(Ask::words);

    // A card under the line, so it reads on glass as well as on a flat
    // stage. The menu surface ignores the look's surface opacity.
    let card = div()
        .id("canvas-target-prompt")
        .flex()
        .flex_col()
        .items_center()
        .gap(tokens::SPACE_XS)
        // A set width, so a long line wraps before the card's height is
        // worked out rather than after.
        .w(px((extent[0] - 16.).clamp(0., PROMPT_MAX_W)))
        .px(tokens::SPACE_MD)
        .py(tokens::SPACE_SM)
        .rounded(tokens::RADIUS)
        .bg(palette::alpha(palette::bg_menu_opaque(), 0xd8))
        .border_1()
        .border_color(palette::border())
        .when(extent[1] >= PROMPT_ICON_MIN, |d| {
            d.child(
                svg()
                    .path(icons::MONITOR_PLAY)
                    .size(px(20.))
                    .flex_none()
                    .text_color(palette::text_muted()),
            )
        })
        .child(
            div()
                .w_full()
                .text_sm()
                .text_center()
                .text_color(palette::text_muted())
                .child(prompt.words),
        )
        .when_some(action, |d, (label, icon, _)| {
            d.child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(tokens::SPACE_XS)
                    .text_xs()
                    .text_color(palette::accent())
                    .child(
                        svg()
                            .path(icon)
                            .size(px(12.))
                            .flex_none()
                            .text_color(palette::accent()),
                    )
                    .child(div().min_w_0().text_center().child(label)),
            )
        })
        .when_some(press, |d, press| {
            d.cursor_pointer()
                .hover(|d| d.bg(palette::bg_menu_opaque()))
                .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                    cx.stop_propagation();
                    press(event, window, cx);
                })
        });

    div()
        .absolute()
        .left(px(origin[0]))
        .top(px(origin[1]))
        .w(px(extent[0]))
        .h(px(extent[1]))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .child(card)
        .into_any_element()
}

/// The renderer an owner names, if it names one.
pub(crate) fn renderer_id(owner: &str) -> Option<&str> {
    owner.strip_prefix(OWNER_PREFIX).filter(|id| !id.is_empty())
}

/// The owner a target saves for renderer `id`.
pub(crate) fn owner_of(id: &str) -> String {
    format!("{OWNER_PREFIX}{id}")
}

/// Every renderer a render target anywhere in `value` names, by id: an item,
/// an object's item, a Renderer panel or a whole layout dump.
pub(crate) fn named_renderers(value: &serde_json::Value, out: &mut BTreeSet<String>) {
    match value {
        serde_json::Value::Object(map) => {
            let target = map.get("kind").and_then(serde_json::Value::as_str) == Some("target");
            if target
                && let Some(id) = map
                    .get("owner")
                    .and_then(serde_json::Value::as_str)
                    .and_then(renderer_id)
            {
                out.insert(id.to_string());
            }

            // A Renderer panel names its renderer the way a plugin's panel
            // names its plugin, in the owner its config holds.
            let panel = map.get("panel_name").and_then(serde_json::Value::as_str)
                == Some(crate::panels::renderer::PANEL_NAME);
            if panel
                && let Some(id) = map
                    .get("info")
                    .and_then(|info| info.pointer("/panel/owner"))
                    .and_then(serde_json::Value::as_str)
                    .and_then(renderer_id)
            {
                out.insert(id.to_string());
            }

            map.values().for_each(|child| named_renderers(child, out));
        }

        serde_json::Value::Array(items) => {
            items.iter().for_each(|child| named_renderers(child, out));
        }

        _ => {}
    }
}

/// What a session is for: a renderer, sized one way. A new key is a new
/// session. A following target's box can move under one key: a renderer
/// that resizes hears the new size, and one that doesn't keeps its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Key {
    pub(crate) owner: String,
    pub(crate) size: Sizing,
}

/// How a target's pixels are chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sizing {
    /// Exactly these, whatever the box.
    Fixed([u32; 2]),
    /// The box's device pixels at rest, times this percent.
    Follow(u32),
}

/// The render scales a following target offers, in percent.
pub(crate) const SCALES: [u32; 5] = [50, 75, 100, 150, 200];

/// The step a following size is rounded to, so a box dragged a pixel at a
/// time tells the renderer one size every 16.
const SIZE_STEP: u32 = 16;

/// How long a following box's size has to hold before the renderer hears
/// it: past a drag's pauses, short of feeling slow.
const SETTLE: Duration = Duration::from_millis(250);

/// The largest any display shows, in device pixels: the ceiling where
/// there's none to ask.
const NO_DISPLAY: [f32; 2] = [1920., 1080.];

fn key_of(content: &Content) -> Option<Key> {
    match content {
        Content::Target {
            owner,
            width,
            height,
            sizing,
            scale,
            ..
        } => Some(Key {
            owner: owner.clone(),
            size: match sizing {
                TargetSize::Fixed => Sizing::Fixed([*width, *height]),
                TargetSize::Follow => Sizing::Follow(*scale),
            },
        }),
        _ => None,
    }
}

/// A size held to what a renderer can draw.
fn within_limits([width, height]: [u32; 2]) -> [u32; 2] {
    [
        width.clamp(*renderers::WIDTHS.start(), *renderers::WIDTHS.end()),
        height.clamp(*renderers::HEIGHTS.start(), *renderers::HEIGHTS.end()),
    ]
}

/// The most a following target can draw at with this scale: the largest
/// display's pixels on each side, times the scale, held to what a renderer
/// can draw. A renderer that resizes gets its mapping and its texture at
/// this size for the session's life, and a box that outgrows it is scaled
/// up rather than restarted.
pub(crate) fn ceiling(cx: &App, device: f32, percent: u32) -> [u32; 2] {
    let largest = cx
        .displays()
        .iter()
        .map(|display| display.bounds().size)
        .fold(None, |most: Option<[f32; 2]>, size| {
            let size = [f32::from(size.width), f32::from(size.height)];
            Some(most.map_or(size, |most| [most[0].max(size[0]), most[1].max(size[1])]))
        })
        .map(|logical| logical.map(|side| side * device))
        .unwrap_or(NO_DISPLAY);

    let scale = percent as f32 / 100.;
    within_limits(largest.map(|side| (side * scale).ceil().max(0.) as u32))
}

/// The size a following target draws at for a box of `room` device pixels:
/// the room times the scale, held to the ceiling with its shape kept, and
/// rounded to [`SIZE_STEP`].
fn follow_size(room: [f32; 2], percent: u32, ceiling: [u32; 2]) -> [u32; 2] {
    let scale = percent as f32 / 100.;
    let wanted = room.map(|side| (side * scale).max(1.));

    let k = (ceiling[0] as f32 / wanted[0])
        .min(ceiling[1] as f32 / wanted[1])
        .min(1.);
    let step = |side: f32, most: u32| {
        let steps = (side * k / SIZE_STEP as f32).round().max(1.) as u32;
        (steps * SIZE_STEP).min(most)
    };

    within_limits([step(wanted[0], ceiling[0]), step(wanted[1], ceiling[1])])
}

/// Where a picture of one shape goes in a box of another: the part of the
/// box it covers, as fractions of it, and the part of the picture that
/// shows, 0 to 1 across and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fitted {
    /// Left, top, width, height, as fractions of the box.
    pub(crate) rect: [f32; 4],
    pub(crate) crop: gpui::Bounds<f32>,
}

const WHOLE_BOX: [f32; 4] = [0., 0., 1., 1.];

/// `picture` in a box of `room`, by `fit`: contain keeps the whole picture
/// with bands, cover fills the box and crops the middle, stretch fills it
/// and squeezes.
pub(crate) fn fit_box(fit: ImageFit, picture: [u32; 2], room: [f32; 2]) -> Fitted {
    let whole = Fitted {
        rect: WHOLE_BOX,
        crop: WHOLE,
    };
    if picture[0] == 0 || picture[1] == 0 || room[0] <= 0. || room[1] <= 0. {
        return whole;
    }

    let shape = picture[0] as f32 / picture[1] as f32;
    let space = room[0] / room[1];

    match fit {
        ImageFit::Stretch => whole,

        ImageFit::Contain if space > shape => {
            let width = shape / space;
            Fitted {
                rect: [(1. - width) / 2., 0., width, 1.],
                crop: WHOLE,
            }
        }

        ImageFit::Contain => {
            let height = space / shape;
            Fitted {
                rect: [0., (1. - height) / 2., 1., height],
                crop: WHOLE,
            }
        }

        ImageFit::Cover if space > shape => {
            let shown = shape / space;
            Fitted {
                rect: WHOLE_BOX,
                crop: gpui::Bounds::new(gpui::point(0., (1. - shown) / 2.), gpui::size(1., shown)),
            }
        }

        ImageFit::Cover => {
            let shown = space / shape;
            Fitted {
                rect: WHOLE_BOX,
                crop: gpui::Bounds::new(gpui::point((1. - shown) / 2., 0.), gpui::size(shown, 1.)),
            }
        }
    }
}

impl Fitted {
    /// Where a point 0 to 1 across the box falls on the picture, or None
    /// over the bands around a contained one.
    pub(crate) fn surface(&self, at: [f32; 2]) -> Option<[f32; 2]> {
        let [left, top, width, height] = self.rect;
        if width <= 0. || height <= 0. {
            return None;
        }

        let across = [(at[0] - left) / width, (at[1] - top) / height];
        if !(0. ..=1.).contains(&across[0]) || !(0. ..=1.).contains(&across[1]) {
            return None;
        }

        let crop = self.crop;
        Some([
            crop.origin.x + across[0] * crop.size.width,
            crop.origin.y + across[1] * crop.size.height,
        ])
    }

    /// The part of `face` the picture covers, through the face's own
    /// perspective, so a contained picture on a tilted item tilts with it.
    fn on(&self, face: Projected) -> Projected {
        if self.rect == WHOLE_BOX {
            return face;
        }

        let [left, top, width, height] = self.rect;
        let units = [
            [left, top],
            [left + width, top],
            [left + width, top + height],
            [left, top + height],
        ];

        let mut corners = face.corners;
        for (out, unit) in corners.iter_mut().zip(units) {
            match rox_canvas::quad_point(&face.corners, unit) {
                Some(point) => *out = point,
                None => return face,
            }
        }
        Projected { corners, ..face }
    }
}

/// Where a target draws this frame, and what decides its size.
pub(crate) struct Place<'a> {
    /// The box on screen, panel-relative.
    pub(crate) face: Projected,
    /// The box's size at rest in device pixels: what a following target
    /// draws at before its scale, and the shape the picture is fitted to.
    pub(crate) room: [f32; 2],
    pub(crate) fit: ImageFit,
    /// A button is held, so a drag may still be moving the box.
    pub(crate) pressed: bool,
    /// The most a following session starting now can draw at.
    pub(crate) ceiling: [u32; 2],
    /// The target's settings for its renderer, as it stores them.
    pub(crate) settings: &'a serde_json::Value,
    /// The picture fills the element it's painted in, fitted to that
    /// element's bounds at paint: a host whose own box comes a frame late,
    /// as a panel's does, still paints at its size that frame.
    pub(crate) fill: bool,
}

/// How long a copy of the last frame stands in for a renderer that hasn't
/// drawn the size it was told. One that ignores a size line gets its frames
/// shown again after this.
const HOLD_MAX: Duration = Duration::from_secs(1);

/// How soon a paint comes back to see whether the copy has landed, or the
/// displays have been named.
const TICK: Duration = Duration::from_millis(8);

/// A copy of the frame on show, painted in its place while a renderer that
/// draws into the GPU texture moves to a new size. The texture is one
/// image, sampled whenever the window paints, so the renderer's first frame
/// at the new size lands under whatever rectangle the window samples until
/// that frame's announce is read. The copy is made first, the size line
/// goes once the GPU has run it, and the copy shows until a frame at the
/// new size has been announced.
struct Holding {
    /// The frame on show's size, and the copy's.
    size: [u32; 2],
    since: Instant,
    /// The size line went.
    told: bool,
}

/// What a paint does about the size it wants.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// Hand the session the size now.
    Tell,
    /// The copy hasn't landed: paint again soon and tell nothing yet.
    Wait,
    /// The size went, and the copy stands in until a frame at it comes.
    Hold,
}

/// A renderer drawing into the GPU texture hears a new size only once a copy
/// of the frame on show has landed, and that copy shows until a frame at the
/// new size comes or [`HOLD_MAX`] passes. Everything else hears it at once.
/// `sent` is the size last handed over, `kept` where the copy stands.
fn hold_step(
    holding: &mut Option<Holding>,
    (sent, want): (Option<[u32; 2]>, [u32; 2]),
    picture: Option<&Picture>,
    texture_resizes: bool,
    kept: impl FnOnce() -> Kept,
    now: Instant,
) -> Step {
    if holding.is_none()
        && sent.is_some_and(|sent| sent != want)
        && texture_resizes
        && let Some(Picture::External { width, height, .. }) = picture
    {
        *holding = Some(Holding {
            size: [*width, *height],
            since: now,
            told: false,
        });
    }

    let Some(held) = holding.as_mut() else {
        return Step::Tell;
    };

    if held.told {
        // Copied frames are whole by the counter, and no picture has nothing
        // to cover.
        let arrived = match picture {
            Some(Picture::External { width, height, .. }) => Some([*width, *height]) == sent,
            Some(Picture::Frame(_)) | None => true,
        };
        if arrived || now.duration_since(held.since) >= HOLD_MAX {
            *holding = None;
        }
        return Step::Hold;
    }

    match kept() {
        Kept::Landed => {
            held.told = true;
            Step::Tell
        }
        Kept::Failed => {
            *holding = None;
            Step::Tell
        }

        // The copy is made and run on paints, which a renderer's frames bring
        // anyway. This one comes while it pauses too.
        Kept::Waiting | Kept::Copying => Step::Wait,
    }
}

/// One render target's session and the view that paints it: a canvas item's,
/// or a Renderer panel's whole body. Both hosts draw through
/// [`Shown::paint`], so a target behaves the same in either.
pub(crate) struct Shown {
    key: Key,
    /// Where the picture is shown, which every session's `hello` names.
    host: HostKind,
    /// None for an owner that names no renderer.
    target: Option<Target>,
    view: Option<Entity<TextureView>>,
    /// The size the session was last told, and a new one with when it was
    /// first seen, until it holds.
    told: Option<[u32; 2]>,
    settling: Option<([u32; 2], Instant)>,
    _settle: Option<Task<()>>,
    /// The ceiling the session was made with.
    ceiling: Option<[u32; 2]>,
    /// The size last handed to the session, and the copy that stands in
    /// while a size reaches a renderer drawing into the GPU texture.
    sent: Option<[u32; 2]>,
    holding: Option<Holding>,
    /// A paint asked for soon: the copy landing, or the displays.
    _tick: Option<Task<()>>,
    /// Where the last picture went in the box, for the pointer.
    fitted: Fitted,
    /// The pointer was over the picture.
    over: bool,
}

impl Shown {
    pub(crate) fn new(key: Key, host: HostKind) -> Shown {
        Shown {
            key,
            host,
            target: None,
            view: None,
            told: None,
            settling: None,
            _settle: None,
            ceiling: None,
            sent: None,
            holding: None,
            _tick: None,
            fitted: Fitted {
                rect: WHOLE_BOX,
                crop: WHOLE,
            },
            over: false,
        }
    }

    pub(crate) fn key(&self) -> &Key {
        &self.key
    }

    pub(crate) fn target(&self) -> Option<&Target> {
        self.target.as_ref()
    }

    /// The size to draw at now. A fixed one is its own. A following one
    /// starts at the box's, and moves to a new box size only once that has
    /// held for [`SETTLE`] with no button down, so a drag tells the
    /// renderer once.
    fn want<V: 'static>(&mut self, place: &Place, cx: &mut Context<V>) -> [u32; 2] {
        let percent = match self.key.size {
            Sizing::Fixed(size) => return within_limits(size),
            Sizing::Follow(percent) => percent,
        };

        let ceiling = self.ceiling.unwrap_or(place.ceiling);
        let want = follow_size(place.room, percent, ceiling);
        let Some(told) = self.told else {
            self.told = Some(want);
            return want;
        };
        if want == told {
            self.settling = None;
            return told;
        }

        let now = Instant::now();
        let since = match self.settling {
            Some((size, since)) if size == want => since,
            _ => {
                self.settling = Some((want, now));
                now
            }
        };

        let held = now.duration_since(since);
        if held >= SETTLE && !place.pressed {
            self.settling = None;
            self.told = Some(want);
            return want;
        }

        // Look again once it may have held, or the drag has ended.
        let wait = SETTLE.saturating_sub(held) + Duration::from_millis(20);
        self._settle = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        }));
        told
    }

    /// This frame's picture in `place`, and whether there was one. The
    /// session starts the first time it's drawn. `rest` pauses it for the
    /// music, with its last frame still on show. The view paints while a
    /// texture is to be made or freed, since only its paint has the window
    /// in hand.
    pub(crate) fn paint<V: 'static>(
        &mut self,
        place: Place,
        rest: bool,
        feed: Option<&Feed>,
        cx: &mut Context<V>,
    ) -> (Option<AnyElement>, bool) {
        let want = self.want(&place, cx);

        if self.target.is_none()
            && let Some(id) = renderer_id(&self.key.owner)
        {
            // The first paint after launch can come before the platform has
            // named its displays, and a following session made then would
            // keep the fallback ceiling for its whole life.
            if matches!(self.key.size, Sizing::Follow(_)) && cx.displays().is_empty() {
                self.tick(cx);
                return (None, false);
            }

            let ceiling = match self.key.size {
                Sizing::Fixed(size) => size,
                Sizing::Follow(_) => place.ceiling,
            };
            self.ceiling = Some(ceiling);
            self.target = Some(Target::new(
                id,
                ceiling,
                want,
                place.settings,
                self.host,
                cx,
            ));
        }
        if let Some(target) = &self.target {
            target.configure(place.settings);
        }

        // Before the take, so a target resting for the music keeps its last
        // frame on show and its renderer paused. One going to rest hears
        // that playback stopped first.
        if let Some(target) = &self.target {
            if rest && let Some(feed) = feed {
                target.feed(feed);
            }
            target.rest(rest);
        }
        let picture = self.target.as_ref().and_then(Target::take);
        if !rest && let (Some(target), Some(feed)) = (&self.target, feed) {
            target.feed(feed);
        }
        self.size_to(want, picture.as_ref(), cx);

        let busy = self
            .target
            .as_ref()
            .is_some_and(|target| target.texture_asked() || target.texture_released());
        let Some(target) = self.target.as_ref().filter(|_| picture.is_some() || busy) else {
            return (None, false);
        };

        // Fitted to the shape of what shows: the copy while one stands in,
        // or the picture's own, which for a renderer catching up with a new
        // size is still the old one.
        let held = self.holding.as_ref().map(|holding| holding.size);
        let shape = held.or(picture.as_ref().map(Picture::size)).unwrap_or(want);
        self.fitted = fit_box(place.fit, shape, place.room);
        let crop = self.fitted.crop;

        let view = match &self.view {
            Some(view) => view.clone(),
            None => {
                let lender = target.lender();
                let view = cx.new(|cx| TextureView::lending(lender, cx));
                self.view = Some(view.clone());
                view
            }
        };
        let showing = picture.is_some();
        let face = match place.fill {
            true => place.face,
            false => self.fitted.on(place.face),
        };
        #[cfg(debug_assertions)]
        trace_paint(
            &self.key.owner,
            [self.told, self.sent, held],
            want,
            place.room,
            picture.as_ref(),
            crop,
            &face,
        );
        let fill = place.fill.then_some(Fill { fit: place.fit });
        view.update(cx, |view, _| {
            view.show(picture);
            view.place(Some(face));
            view.crop((crop != WHOLE).then_some(crop));
            view.fill(fill);
            view.keep(held);
        });

        (Some(view.into_any_element()), showing)
    }

    /// Hands the session the size to draw at, through [`hold_step`].
    fn size_to<V: 'static>(
        &mut self,
        want: [u32; 2],
        picture: Option<&Picture>,
        cx: &mut Context<V>,
    ) {
        let Some(target) = &self.target else {
            return;
        };

        let view = self.view.clone();
        let kept = || view.map_or(Kept::Failed, |view| view.read(cx).kept());
        let step = hold_step(
            &mut self.holding,
            (self.sent, want),
            picture,
            target.texture_resizes(),
            kept,
            Instant::now(),
        );

        match step {
            Step::Tell => {
                target.resize(want);
                self.sent = Some(want);
            }
            Step::Wait => self.tick(cx),
            Step::Hold => {}
        }
    }

    /// Paints the host again shortly, whether or not anything else does.
    fn tick<V: 'static>(&mut self, cx: &mut Context<V>) {
        self._tick = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TICK).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        }));
    }

    /// A pointer event at a point 0 to 1 across the box, mapped onto the
    /// picture through its fit. One over the bands around a contained
    /// picture is off the surface: the renderer hears one leave, then
    /// nothing until the pointer is back on it.
    pub(crate) fn aim(&mut self, pointer: Pointer) -> Option<Pointer> {
        let on = |at: [f32; 2]| self.fitted.surface(at);

        let mapped = match pointer {
            Pointer::Move(at) => on(at).map(Pointer::Move),
            Pointer::Down(at, button) => on(at).map(|at| Pointer::Down(at, button)),
            Pointer::Up(at, button) => on(at).map(|at| Pointer::Up(at, button)),
            Pointer::Scroll(at, lines) => on(at).map(|at| Pointer::Scroll(at, lines)),
            Pointer::Leave => None,
        };

        match mapped {
            Some(pointer) => {
                self.over = true;
                Some(pointer)
            }
            None if self.over => {
                self.over = false;
                Some(Pointer::Leave)
            }
            None => None,
        }
    }

    /// Not drawn this frame: its renderer can pause.
    pub(crate) fn hold(&self) {
        if let Some(target) = &self.target {
            target.hold();
        }
    }

    /// Frees what its view holds in `window`, which is in hand here.
    pub(crate) fn release(&self, window: &mut Window, cx: &mut App) {
        if let Some(view) = &self.view {
            view.update(cx, |view, cx| view.release(window, cx));
        }
    }

    /// The host moves to another window and keeps the session; see
    /// [`Targets::carry`].
    pub(crate) fn carry(&self, window: &mut Window, cx: &mut App) {
        if let Some(view) = &self.view {
            view.update(cx, |view, cx| view.leave(window, cx));
        }
    }
}

/// This frame's reading for the targets a host draws, and the cover they
/// follow. A canvas holds one for all its targets, a Renderer panel one of
/// its own.
#[derive(Default)]
pub(crate) struct Reading {
    /// This frame's reading, for every target drawn in it.
    feed: Option<Feed>,
    /// Playback stopped and the signals are still falling to rest.
    tail: bool,
    /// The playing track's cover as last asked for.
    cover: CoverAsk,
    /// Playback runs, as this frame's reading saw it. A target set to rest
    /// with the music pauses while it doesn't.
    playing: bool,
}

impl Reading {
    /// Reads the hub for this frame's targets. Once playback stops the
    /// signals go on only until they come to rest, so a paused host reads
    /// the hub no more. Call it only on a frame the host draws anyway.
    pub(crate) fn read(
        &mut self,
        hub: &SignalHub,
        running: bool,
        time: impl FnOnce() -> f64,
        palette: String,
    ) {
        self.playing = running;
        let send = if running {
            self.tail = true;
            true
        } else if self.tail {
            self.tail = hub.settling();
            true
        } else {
            false
        };

        let pool = hub.pool();
        self.feed = Some(Feed {
            pool: pool_line(&pool),
            signals: send.then(|| signals_line(&pool, hub, time(), running)),
            playing: running,
            palette: Some(palette),
            cover: Some(self.cover.clone()),
        });
    }

    pub(crate) fn feed(&self) -> Option<&Feed> {
        self.feed.as_ref()
    }

    pub(crate) fn playing(&self) -> bool {
        self.playing
    }

    /// The playing track moved. Answers whether it's news, so the host tells
    /// every target that runs now, without a frame drawn for it.
    pub(crate) fn follow_cover(&mut self, ask: &CoverAsk) -> bool {
        if self.cover.same(ask) {
            return false;
        }

        self.cover = ask.clone();
        true
    }
}

/// One canvas's render targets, by item id.
#[derive(Default)]
pub(crate) struct Targets {
    shown: HashMap<String, Shown>,
    reading: Reading,
    /// Whether any renderer is installed, as of a plugin generation: the
    /// list is read off disk, and an empty target's prompt asks every frame.
    installed: Option<(u64, bool)>,
    /// The window the canvas left and the renderers its targets ran, until
    /// it's drawn again.
    left: Option<(gpui::WindowId, Vec<String>)>,
    /// The window's device pixels per layout pixel, as of this frame.
    device: f32,
}

/// Whether any item in the canvas, a group's child included, is a render
/// target.
pub(crate) fn holds_targets(canvas: &CanvasState) -> bool {
    let mut found = false;
    canvas.walk(&mut |item, _| found |= matches!(item.content, Content::Target { .. }));
    found
}

/// Whether any render target in the canvas rests while the music doesn't
/// play.
pub(crate) fn holds_resting(canvas: &CanvasState) -> bool {
    let mut found = false;
    canvas
        .walk(&mut |item, _| found |= matches!(item.content, Content::Target { rests: true, .. }));
    found
}

impl Targets {
    /// The window this frame draws in, for the targets' device pixels.
    pub(crate) fn window(&mut self, window: &Window) {
        self.device = window.scale_factor();
    }

    /// Reads the hub for this frame's targets: see [`Reading::read`].
    pub(crate) fn read(
        &mut self,
        hub: &SignalHub,
        running: bool,
        time: impl FnOnce() -> f64,
        palette: String,
    ) {
        self.reading.read(hub, running, time, palette);
    }

    /// The playing track moved. Every target that runs hears it now,
    /// without a frame drawn for it, and one paused hears it on its next.
    pub(crate) fn follow_cover(&mut self, ask: CoverAsk) {
        if !self.reading.follow_cover(&ask) {
            return;
        }

        for target in self
            .shown
            .values()
            .filter_map(|shown| shown.target.as_ref())
        {
            target.cover(&ask);
        }
    }

    /// A pointer event for target `id`, at a point 0 to 1 across its box.
    /// The canvas sends one only off design mode, over the front item,
    /// inside its quad.
    pub(crate) fn point(&mut self, id: &str, pointer: Pointer) {
        let Some(shown) = self.shown.get_mut(id) else {
            return;
        };

        if let Some(pointer) = shown.aim(pointer)
            && let Some(target) = &shown.target
        {
            target.point(pointer);
        }
    }

    /// Whether any renderer is installed, read again only when the plugins
    /// move.
    fn any_installed(&mut self) -> bool {
        let generation = rox_services::plugins::generation();
        match self.installed {
            Some((seen, installed)) if seen == generation => installed,
            _ => {
                let installed = !renderers::all().is_empty();
                self.installed = Some((generation, installed));
                installed
            }
        }
    }

    /// The item's elements this frame: its newest frame on `face`, or while
    /// it has none, in design mode its box with the renderer's name, and
    /// outside it the prompt that says why, unless the item turns that off.
    /// None for a face off the stage, which counts as not drawn. While its
    /// supervisor waits for a GPU texture the view paints too, since only
    /// its paint can make one.
    ///
    /// `rest` is the item's size at rest in layout pixels, which a following
    /// target draws at in device pixels. `press` answers the prompt's button
    /// for the item with this id.
    pub(crate) fn element<V: 'static>(
        &mut self,
        item: &CanvasItem,
        face: Option<Projected>,
        rest: [f32; 2],
        design: bool,
        press: impl Fn(&mut V, &str, Ask, &mut Window, &mut Context<V>) + 'static,
        cx: &mut Context<V>,
    ) -> Vec<AnyElement> {
        let Some(key) = key_of(&item.content) else {
            return Vec::new();
        };
        let Content::Target {
            rests,
            fit,
            config,
            prompt,
            ..
        } = &item.content
        else {
            return Vec::new();
        };
        let picked = renderer_id(&key.owner).is_some();
        let installed = !design && *prompt && !picked && self.any_installed();
        let device = if self.device > 0. { self.device } else { 1. };
        let ceiling = match key.size {
            Sizing::Follow(percent) => ceiling(cx, device, percent),
            Sizing::Fixed(size) => size,
        };

        let shown = self
            .shown
            .entry(item.id.clone())
            .or_insert_with(|| Shown::new(key.clone(), HostKind::Target));
        if shown.key != key {
            *shown = Shown::new(key.clone(), HostKind::Target);
        }

        let Some(face) = face else {
            shown.hold();
            return Vec::new();
        };

        let place = Place {
            face,
            room: rest.map(|side| side * device),
            fit: *fit,
            pressed: false,
            ceiling,
            settings: config,
            fill: false,
        };
        let resting = *rests && !self.reading.playing();
        let (view, showing) = shown.paint(place, resting, self.reading.feed(), cx);
        let mut elements: Vec<AnyElement> = view.into_iter().collect();
        if showing {
            return elements;
        }

        if design {
            let name = shown
                .target
                .as_ref()
                .and_then(Target::name)
                .or_else(|| renderer_id(&key.owner).map(str::to_string))
                .unwrap_or_default();
            elements.push(empty_box(&face.corners, name));
            return elements;
        }

        if !*prompt {
            return elements;
        }

        // As the inspector reads it: a picked renderer with no session yet
        // is paused until it's drawn.
        let status = picked.then(|| shown.target.as_ref().map_or(Status::Paused, Target::status));
        if let Some(prompt) = prompt_for(renderer_id(&key.owner), status.as_ref(), installed) {
            let id = item.id.clone();
            let press = prompt.ask.map(|ask| {
                cx.listener(move |this: &mut V, _: &gpui::MouseDownEvent, window, cx| {
                    press(this, &id, ask, window, cx)
                })
            });
            elements.push(prompt_box(&face.corners, prompt, press));
        }
        elements
    }

    /// The status line for a target item. None when its owner names no
    /// renderer. One the canvas hasn't drawn yet has no session, and reads as
    /// paused until it's drawn.
    pub(crate) fn status(&self, item: &CanvasItem) -> Option<Status> {
        let key = key_of(&item.content)?;
        renderer_id(&key.owner)?;

        let target = self
            .shown
            .get(&item.id)
            .filter(|shown| shown.key == key)
            .and_then(|shown| shown.target.as_ref());
        Some(target.map_or(Status::Paused, Target::status))
    }

    /// The size target `id`'s session was last told to draw at while it
    /// follows its box. None for a fixed size or one not drawn yet.
    pub(crate) fn drawn(&self, id: &str) -> Option<[u32; 2]> {
        self.shown.get(id)?.told
    }

    pub(crate) fn start_again(&self, id: &str) {
        if let Some(target) = self.shown.get(id).and_then(|shown| shown.target.as_ref()) {
            target.start_again();
        }
    }

    /// The canvas skipped the item this frame.
    pub(crate) fn hold(&self, id: &str) {
        if let Some(shown) = self.shown.get(id) {
            shown.hold();
        }
    }

    /// Stops the targets whose items are gone, or whose renderer or size
    /// moved: a new size is a new session.
    pub(crate) fn keep(&mut self, canvas: &CanvasState, window: &mut Window, cx: &mut App) {
        self.shown.retain(|id, shown| {
            let kept = canvas
                .find(id)
                .and_then(|item| key_of(&item.content))
                .is_some_and(|key| key == shown.key);

            if !kept {
                shown.release(window, cx);
            }
            kept
        });
    }

    /// The canvas moves to another window with its targets, and each keeps
    /// its session. Their textures belong to this window and go here.
    pub(crate) fn carry(&mut self, window: &mut Window, cx: &mut App) {
        for shown in self.shown.values() {
            shown.carry(window, cx);
        }
    }

    /// Every target stops: the canvas left its window.
    pub(crate) fn clear(&mut self, window: &mut Window, cx: &mut App) {
        let ran = self
            .shown
            .values()
            .filter(|shown| shown.target.is_some())
            .filter_map(|shown| renderer_id(&shown.key.owner).map(str::to_string))
            .collect();
        self.left = Some((window.window_handle().window_id(), ran));

        for shown in self.shown.values() {
            shown.release(window, cx);
        }
        self.shown.clear();
    }

    /// The canvas draws in `window`. One cleared out of another window and
    /// drawn here starts its targets again, and the log says so in the words
    /// a moved supervisor uses. A Pop Out doesn't clear them, so it never
    /// lands here. A tab moved within its window restarts them, and says
    /// nothing.
    pub(crate) fn arrive(&mut self, window: &Window) {
        let Some((from, ran)) = self.left.take() else {
            return;
        };
        if from == window.window_handle().window_id() {
            return;
        }

        for id in ran {
            log::info!("render target {id}: moved window, starting again");
        }
    }
}

/// Whether `ROX_TRACE_TARGETS` asks a debug build to log every paint of a
/// render target, for catching a single bad frame in a log.
#[cfg(debug_assertions)]
pub(crate) fn tracing() -> bool {
    static ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var_os("ROX_TRACE_TARGETS").is_some());
    *ON
}

/// One paint of a target: what it was told, what the picture names, the
/// texels it samples, the box it fills, and a few of a copied frame's pixels.
#[cfg(debug_assertions)]
fn trace_paint(
    owner: &str,
    [told, sent, held]: [Option<[u32; 2]>; 3],
    want: [u32; 2],
    room: [f32; 2],
    picture: Option<&Picture>,
    crop: gpui::Bounds<f32>,
    face: &Projected,
) {
    if !tracing() {
        return;
    }
    let crop = match (held, picture) {
        (None, Some(picture)) => picture.source(crop),
        _ => crop,
    };

    let pixel = |frame: &Frame, x: u32, y: u32| {
        let at = (y.min(frame.height - 1) * frame.width + x.min(frame.width - 1)) as usize * 4;
        frame
            .rgba8
            .get(at..at + 3)
            .map_or([0; 3], |p| [p[0], p[1], p[2]])
    };
    let (kind, size, extent, seq, sample) = match picture {
        Some(Picture::Frame(frame)) if frame.width > 0 && frame.height > 0 => {
            let [w, h] = [frame.width, frame.height];
            let sample = [
                pixel(frame, 2, 2),
                pixel(frame, w / 2, h / 4),
                pixel(frame, w - 3, h - 3),
            ];
            ("copy", [w, h], [w, h], frame.seq, format!("{sample:?}"))
        }
        Some(Picture::Frame(_)) => ("copy", [0, 0], [0, 0], 0, String::new()),
        Some(Picture::External {
            width,
            height,
            extent,
        }) => ("texture", [*width, *height], *extent, 0, String::new()),
        None => ("none", [0, 0], [0, 0], 0, String::new()),
    };
    let (kind, extent) = match held {
        Some(size) => ("kept", size),
        None => (kind, extent),
    };
    let rect = [
        crop.origin.x * extent[0] as f32,
        crop.origin.y * extent[1] as f32,
        crop.size.width * extent[0] as f32,
        crop.size.height * extent[1] as f32,
    ];
    let (origin, span) = bbox(&face.corners);

    log::info!(
        "trace {owner}: at {} room {:.0}x{:.0} told {told:?} sent {sent:?} want {want:?} {kind} {}x{} seq {seq} \
         rect {:.0},{:.0} {:.0}x{:.0} of {}x{} box {:.0},{:.0} {:.0}x{:.0} px {sample}",
        rox_frames::clock_ns(),
        room[0],
        room[1],
        size[0],
        size[1],
        rect[0],
        rect[1],
        rect[2],
        rect[3],
        extent[0],
        extent[1],
        origin[0],
        origin[1],
        span[0],
        span[1],
    );
}

/// Design mode's mark for a target with no picture: its box, and the
/// renderer's name as the package gives it.
fn empty_box(corners: &[[f32; 2]; 4], name: String) -> AnyElement {
    let (origin, extent) = bbox(corners);

    div()
        .absolute()
        .left(px(origin[0]))
        .top(px(origin[1]))
        .w(px(extent[0]))
        .h(px(extent[1]))
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_dashed()
        .border_color(palette::text_faint())
        .text_xs()
        .text_color(palette::text_faint())
        .child(SharedString::from(name))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, PipeReader, PipeWriter, Write};
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use std::sync::mpsc;

    use rox_frames::Writer;
    use rox_frames::cover::{CoverRead, CoverReader};

    use super::*;

    const SIZE: (u32, u32) = (16, 16);

    /// What the test holds of one fake session.
    struct Fake {
        writer: Writer,
        stdout: Arc<Mutex<Option<PipeWriter>>>,
        /// Lines rox wrote to the renderer's stdin.
        stdin: mpsc::Receiver<String>,
        /// It was lent the GPU texture.
        textured: bool,
    }

    impl Fake {
        fn announce(&self, lines: &str) {
            if let Some(out) = self.stdout.lock().unwrap().as_mut() {
                out.write_all(lines.as_bytes()).unwrap();
            }
        }

        /// The renderer exits: its stdout closes.
        fn exit(&self) {
            self.stdout.lock().unwrap().take();
        }

        fn told(&self) -> Option<String> {
            self.stdin.recv_timeout(Duration::from_secs(2)).ok()
        }
    }

    struct FakeRun {
        stdin: Option<PipeWriter>,
        stdout: Arc<Mutex<Option<PipeWriter>>>,
        /// A renderer that never reads: its pipe is always full.
        stuck: Arc<AtomicBool>,
    }

    impl Run for FakeRun {
        fn send(&mut self, bytes: &[u8]) -> Sent {
            if self.stuck.load(Ordering::SeqCst) {
                return Sent::Full;
            }

            match self.stdin.as_mut().map(|stdin| stdin.write_all(bytes)) {
                Some(Ok(())) => Sent::Wrote(bytes.len()),
                _ => Sent::Closed,
            }
        }

        fn exited(&self) -> bool {
            self.stdout.lock().unwrap().is_none()
        }

        fn stopped(&self) -> bool {
            false
        }

        fn stop(&mut self) {
            self.stdin.take();
            self.stdout.lock().unwrap().take();
        }
    }

    /// Each start's size to draw at and stored settings.
    type Starts = Arc<Mutex<Vec<([u32; 2], serde_json::Value)>>>;

    #[derive(Clone)]
    struct FakeHost {
        /// What each session is granted past the pool and the pointer.
        wants: Wants,
        sessions: mpsc::Sender<Fake>,
        exits: Arc<AtomicUsize>,
        due: Arc<Mutex<Option<Duration>>>,
        /// What the gate says, None to let it start.
        refuse: Arc<Mutex<Option<Refused>>>,
        /// The cover mapping the next session is lent.
        cover: Arc<Mutex<Option<Cover>>>,
        forgiven: Arc<AtomicUsize>,
        stuck: Arc<AtomicBool>,
        /// Its manifest says `gpu`.
        gpu: bool,
        /// Its manifest says `resizes`.
        resizes: bool,
        /// Its manifest declares these settings.
        settings: Vec<RendererSetting>,
        /// What each start was handed: the size to draw at and the stored
        /// settings.
        starts: Starts,
    }

    impl Host for FakeHost {
        fn wants_texture(&self) -> bool {
            self.gpu
        }

        fn resizes(&self) -> bool {
            self.resizes
        }

        fn start(
            &mut self,
            mapping: &Mapping,
            texture: Option<&gpui::ExternalTexture>,
            draw: [u32; 2],
            stored: &serde_json::Value,
        ) -> Result<Started, Refused> {
            if let Some(refused) = self.refuse.lock().unwrap().clone() {
                return Err(refused);
            }
            self.starts.lock().unwrap().push((draw, stored.clone()));

            // Lent only where the manifest asks, as `renderers::start` does.
            let textured = texture.is_some() && self.gpu;

            // SAFETY: the only writer for this mapping.
            let writer = unsafe { Writer::open(mapping.child_handle(), *mapping.spec()) }.unwrap();
            let (stdout_r, stdout_w) = std::io::pipe().unwrap();
            let (stdin_r, stdin_w) = std::io::pipe().unwrap();
            let stdout = Arc::new(Mutex::new(Some(stdout_w)));

            self.sessions
                .send(Fake {
                    writer,
                    stdout: stdout.clone(),
                    stdin: lines_of(stdin_r),
                    textured,
                })
                .unwrap();

            let run = FakeRun {
                stdin: Some(stdin_w),
                stdout,
                stuck: self.stuck.clone(),
            };
            // As `renderers::start` does: one that doesn't resize draws at
            // the mapping's size, and its settings are held to the manifest.
            let frames = [mapping.spec().width(), mapping.spec().height()];
            let settings = (!self.settings.is_empty()).then(|| Settled {
                declared: self.settings.clone(),
                sent: renderer_settings::values(&self.settings, stored).0,
            });
            Ok(Started {
                run: Box::new(run),
                stdout: Box::new(stdout_r),
                wants: Wants {
                    texture: textured,
                    resizes: self.resizes,
                    ..self.wants
                },
                cover: self.cover.lock().unwrap().take(),
                draw: if self.resizes { draw } else { frames },
                settings,
            })
        }

        fn due(&self) -> Option<Duration> {
            *self.due.lock().unwrap()
        }

        fn note_exit(&self) {
            self.exits.fetch_add(1, Ordering::SeqCst);
        }

        fn name(&self) -> Option<String> {
            Some("Fake".into())
        }

        fn forgive(&self) {
            self.forgiven.fetch_add(1, Ordering::SeqCst);
            *self.due.lock().unwrap() = Some(Duration::ZERO);
        }
    }

    fn lines_of(pipe: PipeReader) -> mpsc::Receiver<String> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(pipe).lines() {
                let Ok(line) = line else { return };
                if tx.send(line).is_err() {
                    return;
                }
            }
        });
        rx
    }

    struct Rig {
        source: Source,
        host: FakeHost,
        sessions: mpsc::Receiver<Fake>,
        /// The renderer's view of the cover mapping, when it's granted one.
        cover: Option<CoverReader>,
        /// Wakes the supervisor gave the canvas.
        wakes: Arc<AtomicUsize>,
    }

    impl Rig {
        fn new(limits: Limits) -> Rig {
            Rig::refusing(limits, None)
        }

        fn refusing(limits: Limits, refused: Option<Refused>) -> Rig {
            Rig::granted(limits, refused, Wants::default())
        }

        /// A renderer whose manifest says `gpu`.
        fn gpu(limits: Limits) -> Rig {
            Rig::made(limits, None, Wants::default(), true)
        }

        fn granted(limits: Limits, refused: Option<Refused>, wants: Wants) -> Rig {
            Rig::made(limits, refused, wants, false)
        }

        fn made(limits: Limits, refused: Option<Refused>, wants: Wants, gpu: bool) -> Rig {
            let spec = Spec::new(SIZE.0, SIZE.1).unwrap();
            Rig::built(Build {
                limits,
                refused,
                wants,
                gpu,
                resizes: false,
                settings: Vec::new(),
                ceiling: spec,
                want: [SIZE.0, SIZE.1],
                stored: serde_json::Value::Null,
            })
        }

        /// A renderer that reads sizes, with a mapping at `ceiling` and a
        /// first session drawing at `want`.
        fn resizing(ceiling: (u32, u32), want: [u32; 2], gpu: bool) -> Rig {
            Rig::built(Build {
                limits: slow(),
                refused: None,
                wants: Wants::default(),
                gpu,
                resizes: true,
                settings: Vec::new(),
                ceiling: Spec::new(ceiling.0, ceiling.1).unwrap(),
                want,
                stored: serde_json::Value::Null,
            })
        }

        /// A renderer declaring `settings`, with the target's `stored`.
        fn configured(settings: serde_json::Value, stored: serde_json::Value) -> Rig {
            Rig::built(Build {
                limits: slow(),
                refused: None,
                wants: Wants::default(),
                gpu: false,
                resizes: false,
                settings: serde_json::from_value(settings).unwrap(),
                ceiling: Spec::new(SIZE.0, SIZE.1).unwrap(),
                want: [SIZE.0, SIZE.1],
                stored,
            })
        }

        fn built(build: Build) -> Rig {
            let Build {
                limits,
                refused,
                wants,
                gpu,
                resizes,
                settings,
                ceiling,
                want,
                stored,
            } = build;
            let (tx, sessions) = mpsc::channel();
            let cover = wants.cover.then(|| Cover::create().unwrap());
            let reader = cover
                .as_ref()
                .map(|cover| CoverReader::open(cover.child_handle()).unwrap());
            let host = FakeHost {
                wants,
                cover: Arc::new(Mutex::new(cover)),
                sessions: tx,
                exits: Arc::default(),
                due: Arc::new(Mutex::new(Some(Duration::ZERO))),
                refuse: Arc::new(Mutex::new(refused)),
                forgiven: Arc::default(),
                stuck: Arc::default(),
                gpu,
                resizes,
                settings,
                starts: Arc::default(),
            };
            let wakes = Arc::new(AtomicUsize::new(0));
            let counted = wakes.clone();
            let source = Source::spawn_with(
                "test",
                Box::new(host.clone()),
                ceiling,
                want,
                stored,
                limits,
                Box::new(move || {
                    counted.fetch_add(1, Ordering::SeqCst);
                }),
            );

            Rig {
                source,
                host,
                sessions,
                cover: reader,
                wakes,
            }
        }

        fn wakes(&self) -> usize {
            self.wakes.load(Ordering::SeqCst)
        }

        /// The size the supervisor asks the canvas for, once it asks.
        fn asked(&self) -> (u32, u32) {
            let mut asked = None;
            until("the ask", || {
                asked = self.source.shared.asked();
                asked.is_some()
            });
            asked.unwrap_or_default()
        }

        /// Plays the canvas: answers the ask with a texture, or the window's
        /// refusal.
        fn lend(&self, made: Result<(), &str>) {
            let (width, height) = self.asked();
            self.source.shared.lend(
                made.map(|()| texture(width, height))
                    .map_err(str::to_string),
            );
        }

        fn session(&self) -> Fake {
            self.sessions
                .recv_timeout(Duration::from_secs(2))
                .expect("a session starts")
        }

        fn copies(&self) -> u64 {
            self.source.shared.copies.load(Ordering::SeqCst)
        }

        fn exits(&self) -> usize {
            self.host.exits.load(Ordering::SeqCst)
        }

        /// The published frame, without taking it.
        fn peek(&self) -> Option<Frame> {
            match self.source.shared.lock().frame.clone()? {
                Picture::Frame(frame) => Some(frame),
                Picture::External { .. } => None,
            }
        }

        /// How many texture frames were shown, while one is the published
        /// frame.
        fn peek_texture(&self) -> Option<u64> {
            match self.source.shared.lock().frame.clone()? {
                Picture::External { .. } => {
                    Some(self.source.shared.textures.load(Ordering::SeqCst))
                }
                Picture::Frame(_) => None,
            }
        }

        fn finish(mut self) {
            if let Some(thread) = self.source.stop() {
                thread.join().unwrap();
            }
        }
    }

    struct Build {
        limits: Limits,
        refused: Option<Refused>,
        wants: Wants,
        gpu: bool,
        resizes: bool,
        settings: Vec<RendererSetting>,
        ceiling: Spec,
        want: [u32; 2],
        stored: serde_json::Value,
    }

    /// A texture as gpui hands one over. Its memory is never touched here,
    /// so any fd stands in.
    fn texture(width: u32, height: u32) -> gpui::ExternalTexture {
        gpui::ExternalTexture {
            #[cfg(unix)]
            fd: std::fs::File::open("/dev/null").unwrap().into(),
            width,
            height,
            allocation_size: u64::from(width * height * 4),
            memory_type: 0,
            format: 37,
            view_formats: vec![43, 37],
            flags: 8,
            usage: 0x1f,
            tiling: 0,
            layout: 1,
            device_uuid: [1; 16],
            driver_uuid: [2; 16],
        }
    }

    /// Every pixel of frame `n`.
    fn pattern(n: u64) -> impl FnOnce(&mut [u8]) {
        move |pixels| pixels.fill(n as u8)
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !done() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn settle() {
        std::thread::sleep(Duration::from_millis(100));
    }

    fn slow() -> Limits {
        Limits {
            idle: Duration::from_secs(60),
            ..LIMITS
        }
    }

    /// The next line rox wrote that isn't a pause, as JSON.
    fn next_said(fake: &Fake) -> serde_json::Value {
        loop {
            let line = fake.told().expect("a line");
            let value: serde_json::Value = serde_json::from_str(&line).unwrap();
            if value.get("pause").is_none() {
                return value;
            }
        }
    }

    #[test]
    fn a_renderer_that_resizes_is_told_a_size_and_shown_frames_at_it() {
        let rig = Rig::resizing((64, 32), [32, 16], false);
        let mut fake = rig.session();
        assert_eq!(
            rig.host.starts.lock().unwrap()[0].0,
            [32, 16],
            "it starts at the size the target wants"
        );
        until("running", || rig.source.status() == Status::Running);

        // Its first frames at the size it started at, in a mapping at the
        // ceiling.
        fake.writer.frame_at(0, 32, 16, pattern(1));
        fake.announce(
            "f 0 0
",
        );
        until("the first frame", || rig.peek().is_some());
        let frame = rig.peek().unwrap();
        assert_eq!((frame.width, frame.height), (32, 16));
        assert_eq!(frame.rgba8.len(), 32 * 16 * 4);
        rig.source.take();

        // A new size is one line, and the session goes on.
        rig.source.resize([48, 24]);
        assert_eq!(
            next_said(&fake),
            serde_json::json!({ "size": { "width": 48, "height": 24 } })
        );

        // A frame it drew before it read the line still shows, at its size.
        fake.writer.frame_at(1, 32, 16, pattern(2));
        fake.announce(
            "f 1 1
",
        );
        until("the old size's frame", || {
            rig.peek().is_some_and(|f| f.seq == 2)
        });
        assert_eq!(rig.peek().map(|f| f.width), Some(32));
        rig.source.take();

        fake.writer.frame_at(2, 48, 24, pattern(3));
        fake.announce(
            "f 2 0
",
        );
        until("the new size's frame", || {
            rig.peek().is_some_and(|f| f.seq == 3)
        });
        assert_eq!(rig.peek().map(|f| (f.width, f.height)), Some((48, 24)));
        rig.source.take();

        // One more size, and the one two back is refused.
        rig.source.resize([64, 32]);
        assert_eq!(
            next_said(&fake)["size"],
            serde_json::json!({ "width": 64, "height": 32 })
        );
        fake.writer.frame_at(3, 32, 16, pattern(4));
        fake.announce(
            "f 3 1
",
        );
        settle();
        assert_eq!(
            rig.peek().map(|f| f.seq),
            Some(3),
            "a stale size isn't shown"
        );

        assert_eq!(
            rig.host.starts.lock().unwrap().len(),
            1,
            "never started again"
        );
        rig.finish();
    }

    #[test]
    fn a_box_past_the_ceiling_is_drawn_at_its_shape_inside_it() {
        assert_eq!(held_to([128, 32], [64, 32]), [64, 16]);
        assert_eq!(held_to([40, 20], [64, 32]), [40, 20]);
        assert_eq!(held_to([64, 128], [64, 32]), [16, 32]);

        let rig = Rig::resizing((64, 32), [32, 16], false);
        let fake = rig.session();
        until("running", || rig.source.status() == Status::Running);

        rig.source.resize([256, 64]);
        assert_eq!(
            next_said(&fake)["size"],
            serde_json::json!({ "width": 64, "height": 16 })
        );
        rig.finish();
    }

    #[test]
    fn a_renderer_that_doesnt_resize_keeps_its_size_and_hears_nothing() {
        let rig = Rig::new(slow());
        let mut fake = rig.session();
        until("running", || rig.source.status() == Status::Running);

        rig.source.resize([8, 8]);
        settle();
        assert!(
            fake.stdin.try_recv().is_err(),
            "no size line for a renderer that doesn't read one"
        );

        // It draws at its one size, which shows.
        fake.writer.frame(0, pattern(1));
        fake.announce(
            "f 0 0
",
        );
        until("a frame", || rig.peek().is_some());
        assert_eq!(rig.peek().map(|f| (f.width, f.height)), Some(SIZE));

        // Its next session starts at the size the target wants by then.
        fake.exit();
        let _next = rig.session();
        let starts = rig.host.starts.lock().unwrap().clone();
        assert_eq!(starts.len(), 2);
        assert_eq!(
            starts[1].0,
            [16, 16],
            "the want, held to what a renderer draws"
        );
        rig.finish();
    }

    #[test]
    fn a_texture_frame_names_the_corner_it_drew() {
        let rig = Rig::resizing((64, 32), [32, 16], true);
        assert_eq!(rig.asked(), (64, 32), "the texture is made at the ceiling");
        rig.lend(Ok(()));
        let fake = rig.session();
        until("running", || rig.source.status() == Status::Running);

        fake.announce(&rox_frames::sized_texture_announce(0, 32, 16));
        until("the texture frame", || rig.peek_texture().is_some());
        let Some(Picture::External {
            width,
            height,
            extent,
        }) = rig.source.take()
        else {
            panic!("a texture frame");
        };
        assert_eq!((width, height, extent), (32, 16, [64, 32]));

        // Bare, or at a size it wasn't told, it's refused: the rest of the
        // texture holds nothing rox can vouch for.
        fake.announce(
            "t 1
",
        );
        fake.announce(&rox_frames::sized_texture_announce(2, 16, 16));
        settle();
        assert_eq!(rig.source.shared.textures.load(Ordering::SeqCst), 1);
        rig.finish();
    }

    #[test]
    fn a_setting_goes_on_a_line_and_a_restart_one_starts_it_again() {
        let declared = serde_json::json!([
            {
                "key": "look", "type": "enum", "title": "Look",
                "choices": [{ "value": "ember", "label": "Ember" }, { "value": "ice", "label": "Ice" }]
            },
            { "key": "rate", "type": "number", "title": "Rate", "min": 10, "max": 60, "step": 10, "default": 60, "apply": "restart" }
        ]);
        let rig = Rig::configured(declared, serde_json::json!({ "look": "ice", "old": 1 }));
        let fake = rig.session();
        until("running", || rig.source.status() == Status::Running);

        rig.source
            .configure(&serde_json::json!({ "look": "ember", "old": 1 }));
        assert_eq!(
            next_said(&fake),
            serde_json::json!({ "settings": { "look": "ember", "rate": 60 } }),
            "the whole set, the undeclared key left out"
        );

        // A value the declaration doesn't take reads as its default, which
        // is what it was sent already, so nothing goes.
        rig.source
            .configure(&serde_json::json!({ "look": "lava", "old": 1 }));
        rig.source.configure(&serde_json::json!({ "look": "ice" }));
        assert_eq!(next_said(&fake)["settings"]["look"], "ice");

        rig.source
            .configure(&serde_json::json!({ "look": "ember", "rate": 30 }));
        let _again = rig.session();
        let starts = rig.host.starts.lock().unwrap().clone();
        assert_eq!(starts.len(), 2, "a restart setting starts it again");
        assert_eq!(starts[1].1["rate"], 30);
        assert_eq!(rig.exits(), 0, "and that isn't counted as an exit");
        rig.finish();
    }

    fn external(width: u32, height: u32) -> Picture {
        Picture::External {
            width,
            height,
            extent: [1920, 1080],
        }
    }

    #[test]
    fn a_new_size_on_the_texture_waits_for_the_copy_then_a_frame_at_it() {
        let mut holding = None;
        let now = Instant::now();
        let (old, new) = ([960, 540], [1920, 1072]);
        let shown = external(960, 540);
        let step = |holding: &mut Option<Holding>, sent, picture: &Picture, kept| {
            hold_step(
                holding,
                (Some(sent), new),
                Some(picture),
                true,
                || kept,
                now,
            )
        };

        assert_eq!(step(&mut holding, old, &shown, Kept::Waiting), Step::Wait);
        assert_eq!(
            holding.as_ref().map(|h| h.size),
            Some(old),
            "the copy is the frame on show"
        );
        assert_eq!(step(&mut holding, old, &shown, Kept::Copying), Step::Wait);
        assert_eq!(step(&mut holding, old, &shown, Kept::Landed), Step::Tell);

        // Told: frames at the old size still come, and the copy stays.
        assert_eq!(step(&mut holding, new, &shown, Kept::Landed), Step::Hold);
        assert!(holding.is_some());
        assert_eq!(
            step(&mut holding, new, &external(1920, 1072), Kept::Landed),
            Step::Hold
        );
        assert!(holding.is_none(), "a frame at the new size ends it");

        let at = hold_step(
            &mut holding,
            (Some(new), new),
            Some(&external(1920, 1072)),
            true,
            || Kept::Waiting,
            now,
        );
        assert_eq!(at, Step::Tell, "nothing new to hold");
        assert!(holding.is_none());
    }

    #[test]
    fn a_new_size_goes_at_once_where_nothing_is_drawn_over() {
        let now = Instant::now();
        let sizes = (Some([960, 540]), [1920, 1072]);
        let frame = Picture::Frame(Frame {
            width: 960,
            height: 540,
            rgba8: Arc::new(vec![0; 960 * 540 * 4]),
            seq: 1,
        });
        let cases: [(Option<&Picture>, bool); 4] = [
            (Some(&frame), true),
            (Some(&external(960, 540)), false),
            (None, true),
            (Some(&external(960, 540)), true),
        ];

        // Copied frames, a renderer that doesn't resize, nothing on show,
        // and a window that can't copy.
        for (i, (picture, resizes)) in cases.into_iter().enumerate() {
            let mut holding = None;
            let kept = if i == 3 { Kept::Failed } else { Kept::Waiting };
            assert_eq!(
                hold_step(&mut holding, sizes, picture, resizes, || kept, now),
                Step::Tell,
                "case {i}"
            );
            assert!(holding.is_none(), "case {i}");
        }

        let mut holding = None;
        assert_eq!(
            hold_step(
                &mut holding,
                (None, [960, 540]),
                None,
                true,
                || Kept::Waiting,
                now
            ),
            Step::Tell,
            "the first size"
        );
    }

    #[test]
    fn a_renderer_that_never_draws_the_new_size_is_shown_again() {
        let since = Instant::now();
        let mut holding = Some(Holding {
            size: [960, 540],
            since,
            told: true,
        });
        let sizes = (Some([1920, 1072]), [1920, 1072]);
        let old = external(960, 540);

        let soon = since + Duration::from_millis(500);
        assert_eq!(
            hold_step(&mut holding, sizes, Some(&old), true, || Kept::Landed, soon),
            Step::Hold
        );
        assert!(holding.is_some());
        assert_eq!(
            hold_step(
                &mut holding,
                sizes,
                Some(&old),
                true,
                || Kept::Landed,
                since + HOLD_MAX
            ),
            Step::Hold
        );
        assert!(holding.is_none());
    }

    #[test]
    fn a_follow_size_is_the_room_times_the_scale_in_steps() {
        let ceiling = [3840, 2160];
        assert_eq!(follow_size([1000., 563.], 100, ceiling), [1008, 560]);
        assert_eq!(follow_size([1000., 563.], 50, ceiling), [496, 288]);
        assert_eq!(follow_size([1000., 563.], 200, ceiling), [2000, 1120]);
        assert_eq!(
            follow_size([4., 3.], 100, ceiling),
            [16, 16],
            "the smallest"
        );

        // Past the ceiling, held to it with its shape.
        assert_eq!(follow_size([3000., 1000.], 200, ceiling), [3840, 1280]);
        assert_eq!(follow_size([1920., 1080.], 100, [960, 540]), [960, 540]);
    }

    #[test]
    fn fit_contains_covers_or_stretches() {
        let close = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4);

        // A 16:9 picture in a square box.
        let contain = fit_box(ImageFit::Contain, [1280, 720], [400., 400.]);
        assert!(
            close(contain.rect, [0., 0.21875, 1., 0.5625]),
            "{:?}",
            contain.rect
        );
        assert_eq!(contain.crop, WHOLE);

        let cover = fit_box(ImageFit::Cover, [1280, 720], [400., 400.]);
        assert_eq!(cover.rect, WHOLE_BOX);
        assert!((cover.crop.size.width - 0.5625).abs() < 1e-4);
        assert!((cover.crop.origin.x - 0.21875).abs() < 1e-4);

        let stretch = fit_box(ImageFit::Stretch, [1280, 720], [400., 400.]);
        assert_eq!((stretch.rect, stretch.crop), (WHOLE_BOX, WHOLE));

        // The pointer lands on the picture, not the bands.
        assert_eq!(contain.surface([0.5, 0.5]), Some([0.5, 0.5]));
        assert_eq!(contain.surface([0.5, 0.1]), None, "over the top band");
        let [x, y] = cover.surface([0., 1.]).unwrap();
        assert!((x - 0.21875).abs() < 1e-4 && y == 1.);
    }

    #[test]
    fn the_newest_announce_wins() {
        let rig = Rig::new(slow());
        let mut fake = rig.session();

        fake.writer.frame(1, pattern(1));
        fake.writer.frame(2, pattern(2));
        fake.announce("f 1 1\nf 2 0\n");

        until("a frame", || rig.peek().is_some());
        settle();

        let frame = rig.peek().unwrap();
        assert_eq!(rig.copies(), 1, "the older announce got no copy");
        assert_eq!(frame.seq, 1);
        assert!(frame.rgba8.iter().all(|&b| b == 2), "frame 2's pixels");

        rig.finish();
    }

    #[test]
    fn no_copy_is_made_until_the_last_is_taken() {
        let rig = Rig::new(slow());
        let mut fake = rig.session();

        fake.writer.frame(0, pattern(10));
        fake.announce("f 0 0\n");
        until("the first frame", || rig.peek().is_some());

        fake.writer.frame(1, pattern(11));
        fake.announce("f 1 1\n");
        settle();
        assert_eq!(rig.copies(), 1, "nothing took the first, so no second copy");
        assert_eq!(rig.peek().map(|f| f.seq), Some(1));

        let Some(Picture::Frame(first)) = rig.source.take() else {
            panic!("a frame");
        };
        assert_eq!(first.seq, 1);

        until("the second frame", || {
            rig.peek().is_some_and(|f| f.seq == 2)
        });
        assert_eq!(rig.copies(), 2);
        assert!(rig.peek().unwrap().rgba8.iter().all(|&b| b == 11));

        rig.finish();
    }

    #[test]
    fn a_torn_frame_is_dropped() {
        let rig = Rig::new(slow());
        let mut fake = rig.session();
        let torn = || rig.source.shared.torn.load(Ordering::SeqCst);

        // Announced while the slot is still being written.
        let stdout = fake.stdout.clone();
        fake.writer.frame(0, |pixels| {
            pixels.fill(7);
            if let Some(out) = stdout.lock().unwrap().as_mut() {
                out.write_all(b"f 0 0\n").unwrap();
            }
            until("the copy to start", || torn() == 1);
        });

        settle();
        assert_eq!(rig.peek().map(|f| f.seq), None, "nothing torn is published");
        assert_eq!(rig.exits(), 0, "a torn copy isn't a lie");

        // The same slot announced whole shows.
        fake.announce("f 0 0\n");
        until("the frame", || rig.peek().is_some());
        assert!(rig.peek().unwrap().rgba8.iter().all(|&b| b == 7));

        rig.finish();
    }

    #[test]
    fn a_run_of_refused_frames_stops_it() {
        let rig = Rig::new(Limits {
            refused_run: 5,
            ..slow()
        });
        let fake = rig.session();

        // Slot 1 was never written, so every announce of it is refused.
        for _ in 0..5 {
            let before = rig.copies();
            fake.announce("f 3 1\n");
            until("the copy", || rig.copies() > before);
        }

        until("the exit", || rig.exits() == 1);
        assert!(
            fake.stdout.lock().unwrap().is_none(),
            "the session was stopped"
        );

        let _again = rig.session();
        assert_eq!(rig.peek().map(|f| f.seq), None);

        rig.finish();
    }

    #[test]
    fn a_flood_stops_it() {
        let rig = Rig::new(Limits {
            flood_lines: 20,
            flood_span: Duration::from_millis(50),
            ..slow()
        });
        let fake = rig.session();

        // Junk lines, so it's the rate and not a refusal that stops it.
        let stdout = fake.stdout.clone();
        let flooding = std::thread::spawn(move || {
            loop {
                let mut out = stdout.lock().unwrap();
                let Some(pipe) = out.as_mut() else { return };
                if pipe.write_all(b"junk\n").is_err() {
                    return;
                }
            }
        });

        until("the exit", || rig.exits() == 1);
        flooding.join().unwrap();
        assert_eq!(rig.copies(), 0);

        let _again = rig.session();
        rig.finish();
    }

    #[test]
    fn an_exit_keeps_the_last_frame() {
        let rig = Rig::new(slow());
        *rig.host.due.lock().unwrap() = Some(Duration::from_secs(60));
        let mut fake = rig.session();

        fake.writer.frame(0, pattern(5));
        fake.announce("f 0 0\n");
        until("a frame", || rig.peek().is_some());
        assert!(rig.source.take().is_some());

        fake.exit();
        until("the exit", || rig.exits() == 1);
        settle();
        assert!(
            rig.source.take().is_some(),
            "the last frame shows through the wait"
        );
        assert!(
            rig.sessions.try_recv().is_err(),
            "no restart before it's due"
        );
        rig.finish();

        // Once it's stopped for good, it draws empty.
        let rig = Rig::new(slow());
        *rig.host.due.lock().unwrap() = None;
        let mut fake = rig.session();

        fake.writer.frame(0, pattern(5));
        fake.announce("f 0 0\n");
        until("a frame", || rig.peek().is_some());

        fake.exit();
        until("the exit", || rig.exits() == 1);
        until("the frame to go", || rig.peek().is_none());
        rig.finish();
    }

    #[test]
    fn pause_stops_the_reading() {
        let rig = Rig::new(slow());
        let mut fake = rig.session();

        rig.source.hold();
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));

        fake.writer.frame(0, pattern(9));
        fake.announce("f 0 0\n");
        settle();
        assert_eq!(rig.copies(), 0, "a paused target copies nothing");
        assert!(rig.peek().is_none());

        // Drawn again: told to go on, and the waiting announce is read.
        rig.source.take();
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
        until("the frame", || rig.peek().is_some());

        rig.finish();
    }

    #[test]
    fn resting_for_the_music_pauses_and_keeps_the_last_frame() {
        let rig = Rig::new(slow());
        let mut fake = rig.session();

        fake.writer.frame(0, pattern(4));
        fake.announce("f 0 0\n");
        until("a frame", || rig.peek().is_some());
        assert!(rig.source.take().is_some());

        rig.source.rest(true);
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
        assert_eq!(rig.source.status(), Status::Resting);

        // Drawn while it rests: the same frame, and the renderer stays put.
        fake.writer.frame(1, pattern(8));
        fake.announce("f 1 1\n");
        settle();
        let held = match rig.source.take() {
            Some(Picture::Frame(frame)) => frame.rgba8[0],
            _ => panic!("a resting target still paints its last frame"),
        };
        assert_eq!(held, 4);
        assert_eq!(rig.copies(), 1, "nothing new is copied while it rests");
        assert!(fake.stdin.try_recv().is_err(), "and nothing is sent");

        // The music again: on at once, and the waiting announce goes through.
        rig.source.rest(false);
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
        until("the new frame", || {
            rig.peek().is_some_and(|frame| frame.rgba8[0] == 8)
        });
        assert_eq!(rig.source.status(), Status::Running);

        rig.finish();
    }

    #[test]
    fn a_target_going_to_rest_hears_playback_stopped_first() {
        let rig = Rig::new(slow());
        let fake = rig.session();
        until("running", || rig.source.status() == Status::Running);

        let pool = r#"{"pool":[{"id":1,"name":"level"}]}"#;
        let stopped = r#"{"signals":[0.0],"time":4.0,"playing":false}"#;
        rig.source.feed(&Feed {
            playing: false,
            ..feed(pool, stopped)
        });
        rig.source.rest(true);

        assert_eq!(fake.told().as_deref(), Some(pool));
        assert_eq!(fake.told().as_deref(), Some(stopped));
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));

        rig.finish();
    }

    #[test]
    fn a_pool_changed_during_a_pause_goes_on_the_resume() {
        let rig = Rig::new(slow());
        let fake = rig.session();
        until("running", || rig.source.status() == Status::Running);

        let before = r#"{"pool":[{"id":1,"name":"Bass"}]}"#;
        let after = r#"{"pool":[{"id":1,"name":"Bass"},{"id":2,"name":"level"}]}"#;
        let signals = r#"{"signals":[0.1],"time":0.0,"playing":true}"#;
        rig.source.feed(&feed(before, signals));
        assert_eq!(fake.told().as_deref(), Some(before));
        assert_eq!(fake.told().as_deref(), Some(signals));

        // Edited while it rests: nothing goes, as nothing does while paused.
        rig.source.rest(true);
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
        rig.source.feed(&feed(after, signals));
        settle();
        assert!(fake.stdin.try_recv().is_err());

        // The resume's first paint names the pool as it is now.
        rig.source.rest(false);
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
        rig.source.feed(&feed(after, signals));
        assert_eq!(fake.told().as_deref(), Some(after));
        assert_eq!(fake.told().as_deref(), Some(signals));

        rig.finish();
    }

    #[test]
    fn a_rest_and_a_hide_each_keep_it_paused() {
        let rig = Rig::new(slow());
        let fake = rig.session();

        rig.source.rest(true);
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
        rig.source.hold();
        assert_eq!(rig.source.status(), Status::Paused, "unseen reads first");

        // The music comes back while it's hidden: still paused.
        rig.source.rest(false);
        settle();
        assert!(fake.stdin.try_recv().is_err());

        // Shown again while the music is stopped: still paused.
        rig.source.rest(true);
        rig.source.take();
        settle();
        assert!(fake.stdin.try_recv().is_err());
        assert_eq!(rig.source.status(), Status::Resting);

        // Both lifted: told to go on, once.
        rig.source.rest(false);
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
        settle();
        assert!(fake.stdin.try_recv().is_err());

        rig.finish();
    }

    #[test]
    fn a_paused_sessions_reader_goes_when_it_ends() {
        let rig = Rig::new(slow());
        *rig.host.due.lock().unwrap() = None;
        let fake = rig.session();

        rig.source.hold();
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));

        // The exit shows only on the paused check, and the reader is
        // waiting on the pause, not on the pipe.
        fake.exit();
        until("the exit", || rig.exits() == 1);
        until("the reader", || rig.source.shared.lock().read_done >= 1);
        rig.finish();
    }

    #[test]
    fn an_untaken_frame_pauses_it() {
        let rig = Rig::new(Limits {
            idle: Duration::from_millis(50),
            ..LIMITS
        });
        let mut fake = rig.session();

        fake.writer.frame(0, pattern(1));
        fake.announce("f 0 0\n");

        // Nothing takes it, as when the canvas isn't drawn.
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));

        rig.source.take();
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
        rig.finish();
    }

    #[test]
    fn the_flood_rule_needs_spans_in_a_row() {
        let limits = Limits {
            flood_lines: 3,
            flood_span: Duration::from_secs(1),
            flood_spans: 2,
            ..LIMITS
        };
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);

        // Four lines in one span, then a quiet span, then four more.
        let mut rate = Rate::new(limits);
        for ms in [0, 1, 2, 3, 2500, 2501, 2502] {
            assert!(!rate.note(at(ms)), "{ms}");
        }

        // Over in two spans running is a flood.
        let mut rate = Rate::new(limits);
        for ms in [0, 1, 2, 3, 1000, 1001, 1002] {
            assert!(!rate.note(at(ms)), "{ms}");
        }
        assert!(rate.note(at(1003)));
    }

    #[test]
    fn the_status_line_follows_the_session() {
        let rig = Rig::new(slow());
        let status = || rig.source.status();
        let fake = rig.session();

        until("running", || status() == Status::Running);

        rig.source.hold();
        assert_eq!(status(), Status::Paused, "held this frame");
        rig.source.take();
        assert_eq!(status(), Status::Running);

        // The fifth exit: stopped until Start Again.
        *rig.host.due.lock().unwrap() = None;
        fake.exit();
        until("stopped", || {
            status() == Status::Stopped(Some(Refused::Stopped))
        });

        rig.source.start_again();
        let _again = rig.session();
        until("running again", || status() == Status::Running);
        assert_eq!(rig.host.forgiven.load(Ordering::SeqCst), 1);

        rig.finish();
    }

    #[test]
    fn a_refusal_stays_on_the_status_line_until_it_starts() {
        let rig = Rig::refusing(slow(), Some(Refused::NotApproved));
        let status = || rig.source.status();

        until("the refusal", || {
            status() == Status::Stopped(Some(Refused::NotApproved))
        });
        assert!(rig.sessions.try_recv().is_err());

        // Approved on the Plugins page, and the switches moved.
        *rig.host.refuse.lock().unwrap() = None;
        rig.source.shared.lock().retry = true;
        rig.source.shared.wake.notify_all();

        let _fake = rig.session();
        until("running", || status() == Status::Running);
        rig.finish();
    }

    #[test]
    fn a_failed_start_says_why_while_it_waits() {
        let rig = Rig::refusing(slow(), Some(Refused::Start("no python3".into())));
        *rig.host.due.lock().unwrap() = Some(Duration::from_secs(60));

        until("the reason", || {
            rig.source.status() == Status::Starting(Some("no python3".into()))
        });
        rig.finish();
    }

    fn feed(pool: &str, signals: &str) -> Feed {
        Feed {
            pool: format!("{pool}\n"),
            signals: Some(format!("{signals}\n")),
            playing: true,
            palette: None,
            cover: None,
        }
    }

    /// A frame's reading with a palette line and a cover asked for.
    fn full_feed(palette: &str, cover: CoverAsk) -> Feed {
        Feed {
            pool: "{\"pool\":[]}\n".into(),
            signals: Some("{\"signals\":[],\"time\":0.0}\n".into()),
            playing: true,
            palette: Some(format!("{palette}\n")),
            cover: Some(cover),
        }
    }

    /// Every pointer line queued, oldest first.
    fn drain(out: &mut Outbox, now: Instant) -> Vec<String> {
        std::iter::from_fn(|| out.next(now).ok())
            .map(|line| line.trim_end().to_string())
            .collect()
    }

    #[test]
    fn moves_coalesce_and_presses_dont() {
        let mut out = Outbox::default();
        let start = Instant::now();

        for x in [0.1, 0.2, 0.3] {
            out.point(Pointer::Move([x, 0.5]));
        }
        out.point(Pointer::Down([0.3, 0.5], "left"));
        out.point(Pointer::Up([0.3, 0.5], "left"));
        out.point(Pointer::Down([0.3, 0.5], "left"));
        out.point(Pointer::Up([0.3, 0.5], "left"));
        out.point(Pointer::Move([0.4, 0.5]));
        out.point(Pointer::Move([0.5, 0.5]));

        assert_eq!(
            drain(&mut out, start),
            [
                r#"{"pointer":{"kind":"move","x":0.3,"y":0.5}}"#,
                r#"{"pointer":{"kind":"down","x":0.3,"y":0.5,"button":"left"}}"#,
                r#"{"pointer":{"kind":"up","x":0.3,"y":0.5,"button":"left"}}"#,
                r#"{"pointer":{"kind":"down","x":0.3,"y":0.5,"button":"left"}}"#,
                r#"{"pointer":{"kind":"up","x":0.3,"y":0.5,"button":"left"}}"#,
            ],
            "a press keeps its place between the moves around it"
        );

        // The move after the presses waits out the gap from the last move,
        // folding in any that come meanwhile.
        assert_eq!(out.next(start), Err(Some(start + MOVE_GAP)));
        out.point(Pointer::Move([0.6, 0.5]));
        assert_eq!(
            drain(&mut out, start + MOVE_GAP),
            [r#"{"pointer":{"kind":"move","x":0.6,"y":0.5}}"#]
        );

        // Anything behind a waiting move sends it at once, in order.
        let later = start + MOVE_GAP;
        out.point(Pointer::Move([0.8, 0.5]));
        out.point(Pointer::Leave);
        assert_eq!(
            drain(&mut out, later),
            [
                r#"{"pointer":{"kind":"move","x":0.8,"y":0.5}}"#,
                r#"{"pointer":{"kind":"leave"}}"#,
            ]
        );
    }

    #[test]
    fn a_full_channel_drops_moves_first() {
        let mut out = Outbox::default();
        let press = |n: usize| Pointer::Down([n as f32 / 100., 0.], "left");

        // Presses, scrolls and moves, a third each.
        for n in 0..POINTER_QUEUE {
            out.point(match n % 3 {
                0 => press(n),
                1 => Pointer::Scroll([0., 0.], [0., 1.]),
                _ => Pointer::Move([n as f32 / 100., 0.]),
            });
        }
        let moves = |out: &Outbox| {
            out.pointer
                .iter()
                .filter(|p| matches!(p, Pointer::Move(_)))
                .count()
        };
        let scrolls = |out: &Outbox| {
            out.pointer
                .iter()
                .filter(|p| matches!(p, Pointer::Scroll(..)))
                .count()
        };
        let (had_moves, had_scrolls) = (moves(&out), scrolls(&out));
        assert_eq!(out.pointer.len(), POINTER_QUEUE);

        // Each press past the bound takes the oldest move, then the scrolls.
        for n in 0..had_moves {
            out.point(press(100 + n));
            assert_eq!(moves(&out), had_moves - n - 1);
            assert_eq!(scrolls(&out), had_scrolls);
        }
        for n in 0..had_scrolls {
            out.point(press(200 + n));
            assert_eq!(scrolls(&out), had_scrolls - n - 1);
        }
        assert_eq!(out.pointer.len(), POINTER_QUEUE);
        assert!(
            out.pointer.iter().all(|p| p.keep() == 3),
            "only presses left"
        );

        // Full of presses, the oldest press goes, and the bound holds.
        let oldest = out.pointer[0];
        out.point(press(300));
        assert_eq!(out.pointer.len(), POINTER_QUEUE);
        assert_ne!(out.pointer[0], oldest);

        // The signals line is lossy: a newer one replaces one not sent.
        out.signals = Some("old".into());
        out.signals = Some("new".into());
        out.pointer.clear();
        assert_eq!(out.next(Instant::now()), Ok("new".to_string()));
        assert_eq!(out.next(Instant::now()), Err(None));
    }

    #[test]
    fn nothing_is_sent_while_paused() {
        let rig = Rig::new(slow());
        let fake = rig.session();
        until("running", || rig.source.status() == Status::Running);

        rig.source.hold();
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));

        rig.source
            .feed(&feed(r#"{"pool":[]}"#, r#"{"signals":[0.5],"time":1.0}"#));
        rig.source.point(Pointer::Down([0.5, 0.5], "left"));
        rig.source.point(Pointer::Move([0.5, 0.5]));
        settle();
        assert!(
            fake.stdin.try_recv().is_err(),
            "a paused target gets nothing"
        );

        // Drawn again, it's told to go on before anything else.
        rig.source.take();
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
        settle();
        assert!(
            fake.stdin.try_recv().is_err(),
            "what came in while paused is dropped"
        );

        rig.source
            .feed(&feed(r#"{"pool":[]}"#, r#"{"signals":[0.25],"time":2.0}"#));
        assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
        assert_eq!(
            fake.told().as_deref(),
            Some(r#"{"signals":[0.25],"time":2.0}"#)
        );

        // Stopped for good: nothing more goes.
        *rig.host.due.lock().unwrap() = None;
        fake.exit();
        until("stopped", || {
            rig.source.status() == Status::Stopped(Some(Refused::Stopped))
        });
        rig.source
            .feed(&feed(r#"{"pool":[]}"#, r#"{"signals":[1.0],"time":3.0}"#));
        rig.source.point(Pointer::Move([0.1, 0.1]));
        assert!(rig.source.shared.lock().out.pointer.is_empty());
        assert!(rig.source.shared.lock().out.signals.is_none());

        rig.finish();
    }

    #[test]
    fn the_pool_is_named_once_and_again_when_it_changes() {
        let rig = Rig::new(slow());
        let fake = rig.session();
        until("running", || rig.source.status() == Status::Running);

        let a = r#"{"pool":[{"id":1,"name":"Bass"}]}"#;
        let b = r#"{"pool":[{"id":1,"name":"Kick"}]}"#;

        rig.source.feed(&feed(a, r#"{"signals":[0.1],"time":0.0}"#));
        assert_eq!(fake.told().as_deref(), Some(a));
        assert_eq!(
            fake.told().as_deref(),
            Some(r#"{"signals":[0.1],"time":0.0}"#)
        );

        rig.source.feed(&feed(a, r#"{"signals":[0.2],"time":0.1}"#));
        assert_eq!(
            fake.told().as_deref(),
            Some(r#"{"signals":[0.2],"time":0.1}"#),
            "the same pool isn't named twice"
        );

        rig.source.feed(&feed(b, r#"{"signals":[0.3],"time":0.2}"#));
        assert_eq!(fake.told().as_deref(), Some(b));
        assert_eq!(
            fake.told().as_deref(),
            Some(r#"{"signals":[0.3],"time":0.2}"#)
        );

        // A restarted renderer hears the pool again after its hello.
        fake.exit();
        let again = rig.session();
        until("running again", || rig.source.status() == Status::Running);
        rig.source.feed(&feed(b, r#"{"signals":[0.4],"time":0.3}"#));
        assert_eq!(again.told().as_deref(), Some(b));
        assert_eq!(
            again.told().as_deref(),
            Some(r#"{"signals":[0.4],"time":0.3}"#)
        );

        rig.finish();
    }

    #[test]
    fn a_renderer_that_never_reads_holds_nothing_up() {
        let rig = Rig::new(slow());
        rig.host.stuck.store(true, Ordering::SeqCst);
        let fake = rig.session();
        until("running", || rig.source.status() == Status::Running);

        let start = Instant::now();
        for n in 0..10_000 {
            let x = (n % 100) as f32 / 100.;
            rig.source
                .feed(&feed(r#"{"pool":[]}"#, r#"{"signals":[0.5],"time":1.0}"#));
            rig.source.point(Pointer::Move([x, x]));
            rig.source.point(Pointer::Down([x, x], "left"));
        }
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "queueing never waits on the renderer: {:?}",
            start.elapsed()
        );
        assert!(rig.source.shared.lock().out.pointer.len() <= POINTER_QUEUE);

        // It starts reading: the pool, then what's left, newest signals last.
        rig.host.stuck.store(false, Ordering::SeqCst);
        assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
        let mut last = String::new();
        while let Some(line) = fake.told() {
            last = line;
            if last.starts_with(r#"{"signals""#) {
                break;
            }
        }
        assert_eq!(last, r#"{"signals":[0.5],"time":1.0}"#);

        rig.finish();
    }

    /// A pipe that takes a few bytes a call, and is full every other call.
    struct Trickle {
        got: Vec<u8>,
        calls: usize,
    }

    impl Run for Trickle {
        fn send(&mut self, bytes: &[u8]) -> Sent {
            self.calls += 1;
            if self.calls.is_multiple_of(2) {
                return Sent::Full;
            }

            let n = bytes.len().min(3);
            self.got.extend_from_slice(&bytes[..n]);
            Sent::Wrote(n)
        }

        fn exited(&self) -> bool {
            false
        }

        fn stopped(&self) -> bool {
            false
        }

        fn stop(&mut self) {}
    }

    #[test]
    fn a_line_taken_in_part_is_finished_before_the_next() {
        let mut run = Trickle {
            got: Vec::new(),
            calls: 0,
        };
        let mut pipe = Pipe::default();

        for line in [
            "{\"pool\":[{\"id\":1,\"name\":\"Bass\"}]}\n",
            "{\"pause\":true}\n",
        ] {
            pipe.put(line.to_string());
            while let Sent::Full = pipe.flush(&mut run) {}
            assert!(!pipe.busy());
        }

        assert_eq!(
            String::from_utf8(run.got).unwrap(),
            "{\"pool\":[{\"id\":1,\"name\":\"Bass\"}]}\n{\"pause\":true}\n"
        );
    }

    /// `NAME = value` from the stand-in host, which keeps its own copy of
    /// these limits.
    fn stand_in(name: &str) -> u64 {
        let source = include_str!("../../../../examples/renderers/standin.py");
        source
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{name} = ")))
            .and_then(|value| value.split_whitespace().next())
            .and_then(|value| value.parse().ok())
            .unwrap_or_else(|| panic!("standin.py has no {name}"))
    }

    #[test]
    fn the_stand_in_holds_a_renderer_to_these_limits() {
        assert_eq!(stand_in("FLOOD_LINES"), u64::from(LIMITS.flood_lines));
        assert_eq!(
            stand_in("FLOOD_SPAN_MS"),
            LIMITS.flood_span.as_millis() as u64
        );
        assert_eq!(stand_in("FLOOD_SPANS"), u64::from(LIMITS.flood_spans));
        assert_eq!(stand_in("REFUSED_RUN"), u64::from(LIMITS.refused_run));
        assert_eq!(stand_in("MOVE_GAP_MS"), MOVE_GAP.as_millis() as u64);
    }

    #[test]
    fn the_lines_say_only_what_the_card_names() {
        let named = Signal {
            id: 3,
            name: " Bass ".into(),
            ..Signal::default()
        };
        let level = Signal {
            id: 4,
            source: SignalSource::Level,
            ..Signal::default()
        };
        let long = Signal {
            id: 5,
            name: "x".repeat(NAME_MAX * 2),
            ..Signal::default()
        };
        let onset = Signal {
            id: 6,
            source: SignalSource::Onset {
                lo: 2000.4,
                hi: 99_999.,
            },
            smooth: 0.9,
            threshold: 0.5,
            ..Signal::default()
        };
        let total = Signal {
            id: 7,
            source: SignalSource::Aggregate { of: 3, rate: 2. },
            reset_on_track: true,
            ..Signal::default()
        };
        let beat = Signal {
            id: 8,
            source: SignalSource::Beat { lo: 30., hi: 120. },
            threshold: 0.4,
            ..Signal::default()
        };

        let pool = pool_line(&[named, level.clone(), long, onset, total, beat]);
        let read: serde_json::Value = serde_json::from_str(&pool).expect("json");

        // A signal's kind and the band it listens to describe the signal, so
        // they sit under the card's "Gets the music's signals". Its threshold
        // and smoothing are how rox shapes the value, and never go.
        assert_eq!(
            read["pool"][0],
            serde_json::json!({ "id": 3, "name": "Bass", "kind": "band", "low": 30, "high": 120 })
        );
        assert_eq!(
            read["pool"][1],
            serde_json::json!({ "id": 4, "name": "level", "kind": "level" })
        );
        assert_eq!(
            read["pool"][2]["name"].as_str().map(str::len),
            Some(NAME_MAX)
        );
        assert_eq!(
            read["pool"][3],
            serde_json::json!({
                "id": 6, "name": "onset 2000-20000 Hz", "kind": "onset", "low": 2000, "high": 20000,
            }),
            "the band as the hub hears it, clamped to the spectrum"
        );
        assert_eq!(
            read["pool"][4],
            serde_json::json!({ "id": 7, "name": "total of 3", "kind": "aggregate" })
        );
        assert_eq!(
            read["pool"][5],
            serde_json::json!({
                "id": 8, "name": "beat 30-120 Hz", "kind": "beat", "low": 30, "high": 120,
            })
        );
        assert_eq!(pool.matches('\n').count(), 1, "one line");

        assert_eq!(
            Pointer::Scroll([0.25, 1.], [0., -1.]).line(),
            "{\"pointer\":{\"kind\":\"scroll\",\"x\":0.25,\"y\":1.0,\"dx\":0.0,\"dy\":-1.0}}\n"
        );
        assert_eq!(rounded(f64::NAN, 4), 0.);

        // The values, the position and whether playback runs. Whether the
        // music plays is part of what the playing position means, under the
        // same card line, and says nothing about the track.
        let hub = SignalHub::unfed(vec![level.clone()]);
        let line: serde_json::Value =
            serde_json::from_str(&signals_line(&[level], &hub, 61.23456, false)).expect("json");
        assert_eq!(
            line,
            serde_json::json!({ "signals": [0.0], "time": 61.235, "playing": false })
        );

        // A renderer granted nothing past the pool and the pointer is sent
        // no palette and written no cover, whatever the canvas hands over.
        let mut out = Outbox::default();
        out.restart(Wants::default());
        out.name_pool("{\"pool\":[]}\n");
        out.name_palette(&palette_line(&Palette::default(), None, None));
        out.ask_cover(&CoverAsk::new(Some("a.flac".into()), None));
        assert_eq!(out.take_cover().map(|ask| ask.track), None);
        assert_eq!(
            drain(&mut out, Instant::now()),
            [r#"{"pool":[]}"#],
            "nothing new for a renderer that didn't ask"
        );
    }

    #[test]
    fn a_renderer_that_asks_for_nothing_is_sent_nothing_new() {
        let rig = Rig::new(slow());
        let fake = rig.session();
        until("running", || rig.source.status() == Status::Running);

        // No texture asked of the canvas, none lent, and a `t` shows nothing.
        assert!(!fake.textured);
        assert_eq!(rig.source.shared.asked(), None);
        assert!(matches!(rig.source.shared.lock().lend, Lend::Idle));

        let ask = CoverAsk::new(Some("never-sent.flac".into()), None);
        rig.source.feed(&full_feed(
            r##"{"palette":{"accent":"#ff0000"}}"##,
            ask.clone(),
        ));
        rig.source.cover(&ask);

        assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
        assert_eq!(fake.told().as_deref(), Some(r#"{"signals":[],"time":0.0}"#));
        settle();
        assert!(fake.stdin.try_recv().is_err(), "no palette, no cover");

        rig.finish();
    }

    #[test]
    fn a_texture_frame_is_shown_with_no_copy_and_one_wake() {
        let rig = Rig::gpu(slow());
        assert_eq!(rig.asked(), SIZE, "the target's own size");
        rig.lend(Ok(()));
        let fake = rig.session();
        assert!(fake.textured);
        until("running", || rig.source.status() == Status::Running);
        settle();

        for n in 0..3u64 {
            let before = rig.wakes();
            fake.announce(&rox_frames::texture_announce(n));
            until("the texture frame", || rig.peek_texture() == Some(n + 1));
            settle();

            assert_eq!(rig.wakes(), before + 1, "one wake for announce {n}");
            assert_eq!(rig.copies(), 0, "nothing copied");
            assert!(rig.source.take().is_some());
        }

        rig.finish();
    }

    #[test]
    fn whichever_was_announced_last_paints() {
        let rig = Rig::gpu(slow());
        rig.lend(Ok(()));
        let mut fake = rig.session();

        fake.writer.frame(0, pattern(3));
        fake.announce("f 0 0\n");
        until("the slot frame", || rig.peek().is_some_and(|f| f.seq == 1));
        assert!(rig.source.take().is_some());

        // Back on the texture, after a slot.
        fake.announce("t 1\n");
        until("the texture", || rig.peek_texture() == Some(1));
        assert!(rig.source.take().is_some());

        // A fallback mid-session: a slot after the texture paints the slot.
        fake.writer.frame(1, pattern(4));
        fake.announce("f 1 1\n");
        until("the slot again", || rig.peek().is_some_and(|f| f.seq == 3));
        assert!(rig.peek().unwrap().rgba8.iter().all(|&b| b == 4));
        assert!(rig.source.take().is_some());

        // Both waiting at once: the newer one wins, and it's the texture.
        fake.announce("f 1 1\nt 2\n");
        until("the texture again", || rig.peek_texture() == Some(2));
        assert_eq!(
            rig.copies(),
            2,
            "the slot behind the newer line got no copy"
        );

        rig.finish();
    }

    #[test]
    fn a_texture_announce_from_a_renderer_lent_none_is_refused() {
        let rig = Rig::new(Limits {
            refused_run: 5,
            ..slow()
        });
        let fake = rig.session();
        assert!(!fake.textured);

        for n in 0..5 {
            fake.announce(&format!("t {n}\n"));
            settle();
        }

        until("the exit", || rig.exits() == 1);
        assert_eq!(rig.copies(), 0);
        assert!(rig.source.shared.lock().frame.is_none(), "nothing shown");

        let _again = rig.session();
        rig.finish();
    }

    #[test]
    fn a_session_the_canvas_gives_no_texture_starts_on_shared_memory() {
        let rig = Rig::gpu(Limits {
            texture_wait: Duration::from_millis(100),
            refused_run: 1,
            ..slow()
        });

        // The canvas never paints in time: the session starts without it, and
        // the frames still go through the slots.
        let mut fake = rig.session();
        assert!(!fake.textured);
        fake.writer.frame(0, pattern(6));
        fake.announce("f 0 0\n");
        until("the slot frame", || rig.peek().is_some());

        // The canvas paints late. This session's `t` is refused, and the
        // next session gets the texture.
        assert!(rig.source.take().is_some());
        rig.lend(Ok(()));
        fake.announce("t 1\n");
        until("the exit", || rig.exits() == 1);
        let again = rig.session();
        assert!(again.textured, "made late, lent to the next session");

        rig.finish();
    }

    #[test]
    fn a_window_that_cant_make_one_leaves_it_on_shared_memory() {
        let rig = Rig::gpu(slow());
        rig.lend(Err("unsupported"));

        let mut fake = rig.session();
        assert!(!fake.textured);
        fake.writer.frame(0, pattern(2));
        fake.announce("f 0 0\n");
        until("the slot frame", || rig.peek().is_some());

        // Never asked again in the target's life.
        fake.exit();
        let again = rig.session();
        assert!(!again.textured);
        assert_eq!(rig.source.shared.asked(), None);

        rig.finish();
    }

    #[test]
    fn a_restart_is_lent_the_same_texture() {
        let rig = Rig::gpu(slow());
        rig.lend(Ok(()));

        for _ in 0..3 {
            let fake = rig.session();
            assert!(fake.textured);
            assert_eq!(rig.source.shared.asked(), None, "made once");
            fake.exit();
        }

        rig.finish();
    }

    #[test]
    fn a_new_texture_for_another_size_drops_the_frame_the_old_one_held() {
        let rig = Rig::gpu(slow());
        rig.lend(Ok(()));
        let fake = rig.session();
        fake.announce("t 0\n");
        until("the texture frame", || rig.peek_texture().is_some());

        // A renderer that doesn't resize starts again at the box's new size,
        // in a new texture that holds nothing yet.
        rig.source.take();
        rig.source.resize([32, 16]);
        fake.exit();
        assert_eq!(rig.asked(), (32, 16));
        assert!(
            rig.source.shared.lock().frame.is_none(),
            "nothing painted from it"
        );

        rig.lend(Ok(()));
        let again = rig.session();
        assert!(again.textured);
        again.announce("t 0\n");
        until("its first frame", || rig.peek_texture().is_some());

        rig.finish();
    }

    #[test]
    fn a_stopped_target_gives_its_texture_back() {
        let rig = Rig::gpu(slow());
        *rig.host.due.lock().unwrap() = None;
        rig.lend(Ok(()));
        let fake = rig.session();
        assert!(fake.textured);

        // The fifth exit: stopped, empty, and holding no texture.
        fake.exit();
        until("stopped", || {
            rig.source.status() == Status::Stopped(Some(Refused::Stopped))
        });
        assert!(matches!(rig.source.shared.lock().lend, Lend::Idle));
        assert!(
            rig.source.shared.released(),
            "the canvas is told to free its own"
        );
        assert!(!rig.source.shared.released(), "once");

        // Start Again asks the canvas for a new one.
        rig.source.start_again();
        rig.lend(Ok(()));
        assert!(rig.session().textured);

        rig.finish();
    }

    #[test]
    fn a_move_to_another_window_starts_again_with_a_new_texture() {
        let rig = Rig::gpu(slow());
        rig.lend(Ok(()));
        let fake = rig.session();
        assert!(fake.textured);
        fake.announce("t 0\n");
        until("the texture frame", || rig.peek_texture().is_some());

        // The canvas painted in another window than the texture's.
        rig.source.shared.lost();
        assert!(
            rig.source.shared.lock().frame.is_none(),
            "nothing to paint yet"
        );
        rig.lend(Ok(()));

        let again = rig.session();
        assert!(again.textured, "lent the one made in the new window");
        assert!(
            fake.stdout.lock().unwrap().is_none(),
            "the old session stopped"
        );
        assert_eq!(rig.exits(), 0, "rox's doing, not the renderer's");

        rig.finish();
    }

    #[test]
    fn a_move_on_shared_memory_keeps_the_session() {
        let rig = Rig::new(slow());
        let mut fake = rig.session();
        assert!(!fake.textured);
        fake.writer.frame(0, pattern(3));
        fake.announce("f 0 0\n");
        until("the slot frame", || rig.peek().is_some());

        // A window move tells the supervisor; with no texture lent there's
        // nothing that belongs to the old window.
        rig.source.shared.lost();
        assert!(rig.source.take().is_some(), "the frame from before");
        fake.writer.frame(1, pattern(4));
        fake.announce("f 1 1\n");
        until("the next frame", || rig.copies() == 2);

        assert!(
            rig.sessions.try_recv().is_err(),
            "no second session started"
        );
        assert!(fake.stdout.lock().unwrap().is_some(), "still running");
        assert_eq!(rig.exits(), 0);

        rig.finish();
    }

    #[test]
    fn the_flood_rule_counts_texture_announces() {
        let rig = Rig::gpu(Limits {
            flood_lines: 20,
            flood_span: Duration::from_millis(50),
            ..slow()
        });
        rig.lend(Ok(()));
        let fake = rig.session();

        let stdout = fake.stdout.clone();
        let flooding = std::thread::spawn(move || {
            loop {
                let mut out = stdout.lock().unwrap();
                let Some(pipe) = out.as_mut() else { return };
                if pipe.write_all(b"t 1\n").is_err() {
                    return;
                }
            }
        });

        until("the exit", || rig.exits() == 1);
        flooding.join().unwrap();

        let _again = rig.session();
        rig.finish();
    }

    #[test]
    fn a_paused_texture_target_shows_nothing_new() {
        let rig = Rig::gpu(slow());
        rig.lend(Ok(()));
        let fake = rig.session();
        until("running", || rig.source.status() == Status::Running);

        rig.source.hold();
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
        fake.announce("t 0\n");
        settle();
        assert_eq!(
            rig.peek_texture(),
            None,
            "a paused target shows nothing new"
        );

        // Drawn again: told to go on, and the waiting announce is read.
        rig.source.take();
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
        until("the texture frame", || rig.peek_texture().is_some());

        rig.finish();
    }

    #[test]
    fn the_palette_goes_once_per_change_and_never_while_paused() {
        let wants = Wants {
            palette: true,
            ..Wants::default()
        };
        let rig = Rig::granted(slow(), None, wants);
        let fake = rig.session();
        until("running", || rig.source.status() == Status::Running);

        let red = r##"{"palette":{"accent":"#ff0000"}}"##;
        let blue = r##"{"palette":{"accent":"#0000ff"}}"##;
        let green = r##"{"palette":{"accent":"#00ff00"}}"##;
        let signals = r#"{"signals":[],"time":0.0}"#;

        rig.source.feed(&full_feed(red, CoverAsk::default()));
        assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
        assert_eq!(fake.told().as_deref(), Some(red));
        assert_eq!(fake.told().as_deref(), Some(signals));

        rig.source.feed(&full_feed(red, CoverAsk::default()));
        assert_eq!(
            fake.told().as_deref(),
            Some(signals),
            "the same palette isn't sent twice"
        );

        rig.source.feed(&full_feed(blue, CoverAsk::default()));
        assert_eq!(fake.told().as_deref(), Some(blue));
        assert_eq!(fake.told().as_deref(), Some(signals));

        // Paused, the change waits, and the state on resume goes once.
        rig.source.hold();
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
        rig.source.feed(&full_feed(red, CoverAsk::default()));
        settle();
        assert!(fake.stdin.try_recv().is_err(), "nothing while paused");

        rig.source.take();
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
        rig.source.feed(&full_feed(green, CoverAsk::default()));
        assert_eq!(fake.told().as_deref(), Some(green));
        assert_eq!(fake.told().as_deref(), Some(signals));
        settle();
        assert!(fake.stdin.try_recv().is_err());

        rig.finish();
    }

    /// A thumbnail store holding one picture under `key`.
    fn store_with(key: &str, width: u32, height: u32, rgba: [u8; 4]) -> Store {
        let dir =
            std::env::temp_dir().join(format!("rox-target-cover-{key}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = rox_library::thumbs::open(&dir.join("thumbs.db")).unwrap();

        let picture = image::RgbaImage::from_pixel(width, height, image::Rgba(rgba));
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(picture)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        rox_library::thumbs::store_bytes(&conn, png.get_ref(), key).unwrap();

        Arc::new(Mutex::new(conn))
    }

    fn pixel(square: &[u8], x: u32, y: u32) -> [u8; 4] {
        let at = (y * cover::STRIDE + x * 4) as usize;
        [square[at], square[at + 1], square[at + 2], square[at + 3]]
    }

    #[test]
    fn the_cover_is_written_whole_then_named_by_its_counter() {
        let wants = Wants {
            cover: true,
            ..Wants::default()
        };
        let rig = Rig::granted(slow(), None, wants);
        let fake = rig.session();
        until("running", || rig.source.status() == Status::Running);
        let reader = rig.cover.as_ref().unwrap();
        let mut got = Vec::new();

        let key = "target-test-wide-red";
        let store = store_with(key, 64, 32, [255, 0, 0, 255]);
        let playing = CoverAsk::new(Some(key.into()), Some(store.clone()));

        rig.source.feed(&full_feed("{}", playing.clone()));
        assert_eq!(fake.told().as_deref(), Some(r#"{"cover":2}"#));
        assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
        assert_eq!(reader.read(&mut got), CoverRead::Whole(2));

        // 64 by 32 fits as 256 by 128, with bands above and below.
        assert_eq!(pixel(&got, 128, 10), [0, 0, 0, 0]);
        assert_eq!(pixel(&got, 128, 250), [0, 0, 0, 0]);
        let [r, g, b, a] = pixel(&got, 128, 128);
        assert!(
            r > 200 && g < 60 && b < 60 && a == 255,
            "{:?}",
            (r, g, b, a)
        );

        // Asked again for the same track, nothing goes.
        rig.source.cover(&playing);
        settle();
        assert_eq!(fake.told().as_deref(), Some(r#"{"signals":[],"time":0.0}"#));
        assert!(fake.stdin.try_recv().is_err());

        // Nothing playing is a transparent square and a null.
        rig.source.cover(&CoverAsk::new(None, Some(store.clone())));
        assert_eq!(fake.told().as_deref(), Some(r#"{"cover":null}"#));
        assert_eq!(reader.read(&mut got), CoverRead::Whole(4));
        assert!(got.iter().all(|&b| b == 0));

        // A track change while paused waits for the resume, then goes once.
        rig.source.hold();
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
        rig.source.cover(&playing);
        settle();
        assert!(fake.stdin.try_recv().is_err(), "nothing while paused");
        assert_eq!(reader.seq(), 4, "and nothing written");

        rig.source.take();
        assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
        rig.source.feed(&full_feed("{}", playing));
        assert_eq!(fake.told().as_deref(), Some(r#"{"cover":6}"#));
        assert_eq!(reader.read(&mut got), CoverRead::Whole(6));

        rig.finish();
    }

    #[test]
    fn a_tall_cover_is_letterboxed_left_and_right() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            50,
            100,
            image::Rgba([0, 0, 255, 255]),
        ))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();

        let square = cover_square(png.get_ref()).unwrap();
        assert_eq!(square.len(), cover::PIXEL_BYTES);
        assert_eq!(pixel(&square, 10, 128), [0, 0, 0, 0]);
        assert_eq!(pixel(&square, 128, 128), [0, 0, 255, 255]);
        assert_eq!(pixel(&square, 245, 128), [0, 0, 0, 0]);
        assert_eq!(cover_square(b"not a picture"), None);

        assert_eq!(
            renderers::COVER_SIDE,
            cover::SIZE,
            "hello's size is the mapping's"
        );
    }

    #[test]
    fn the_palette_line_names_its_colours() {
        let keys = |line: &str| {
            let read: serde_json::Value = serde_json::from_str(line).unwrap();
            let named = read["palette"].as_object().unwrap().clone();
            (named.keys().cloned().collect::<Vec<_>>(), named)
        };

        let dark = palette_line(&Palette::default(), None, None);
        assert_eq!(dark.matches('\n').count(), 1, "one line");
        let (names, named) = keys(&dark);
        assert_eq!(
            names,
            [
                "background",
                "surface",
                "text",
                "muted",
                "accent",
                "highlight",
                "dark"
            ]
        );
        assert_eq!(named["background"], "#121212");
        assert_eq!(named["accent"], "#ffb300");
        assert_eq!(named["dark"], true);

        let (_, light) = keys(&palette_line(&Palette::light(), None, None));
        assert_eq!(light["dark"], false);

        // The stage goes after the theme's own colours, only when there's
        // one solid colour around the canvas's items.
        let stage = Some(gpui::rgb(0x202020));
        let (names, named) = keys(&palette_line(&Palette::default(), None, stage));
        assert_eq!(names.last().map(String::as_str), Some("stage"));
        assert_eq!(named["stage"], "#202020");

        let seed = Seed {
            primary: Some(gpui::rgb(0xff0000)),
            secondary: Some(gpui::rgb(0x0000ff)),
            lightness: 0.5,
        };
        let (names, named) = keys(&palette_line(&Palette::default(), Some(&seed), None));
        assert!(names.contains(&"art_primary".to_string()));
        assert_eq!(named["art_primary"], "#ff0000");
        assert_eq!(named["art_secondary"], "#0000ff");

        let grey = Seed {
            primary: None,
            secondary: None,
            lightness: 0.5,
        };
        let (names, _) = keys(&palette_line(&Palette::default(), Some(&grey), None));
        assert_eq!(names.len(), 7, "a cover with no colour adds none");
    }

    #[test]
    fn a_dump_names_the_renderers_its_targets_use() {
        let dump = serde_json::json!({
            "items": [
                { "id": "a", "content": { "kind": "target", "owner": "plugin:bars" } },
                { "id": "g", "content": { "kind": "group", "items": [
                    { "id": "b", "content": { "kind": "target", "owner": "plugin:waves" } },
                ] } },
                { "id": "p", "panel_name": "plugin-panel", "owner": "plugin:tones" },
                { "id": "c", "content": { "kind": "target", "owner": "" } },
                {
                    "panel_name": "renderer",
                    "children": [],
                    "info": { "panel": { "owner": "plugin:ember", "width": 1280 } },
                },
                {
                    "panel_name": "source browser",
                    "info": { "panel": { "owner": "plugin:radio" } },
                },
            ],
        });

        let mut named = BTreeSet::new();
        named_renderers(&dump, &mut named);
        assert_eq!(
            named.into_iter().collect::<Vec<_>>(),
            ["bars", "ember", "waves"],
            "a Renderer panel names its renderer; a plugin panel's owner is a plugin"
        );
    }

    #[test]
    fn only_a_plugin_owner_names_a_renderer() {
        assert_eq!(renderer_id("plugin:bars"), Some("bars"));
        assert_eq!(renderer_id("plugin:"), None);
        assert_eq!(renderer_id("bars"), None);
        assert_eq!(renderer_id(""), None);
    }

    #[test]
    fn an_empty_target_says_why_and_offers_the_fix() {
        let none = prompt_for(None, None, false).expect("nothing installed says so");
        assert_eq!(none.words, rox_i18n::t!("canvas-target-panel-none"));
        assert_eq!(none.ask, Some(Ask::Fix(Fix::Settings)));

        let unpicked = prompt_for(None, None, true).expect("nothing picked says so");
        assert_eq!(unpicked.words, rox_i18n::t!("canvas-target-panel-empty"));
        assert_eq!(unpicked.ask, Some(Ask::Pick));

        // Switched off or never approved, it only raises the card.
        for refused in [Refused::Off, Refused::NotApproved, Refused::Tier] {
            let stopped = Status::Stopped(Some(refused));
            let prompt = prompt_for(None, Some(&stopped), true).expect("a stopped one says so");
            assert_eq!(prompt.words, status_words(None, &stopped));
            assert_eq!(prompt.ask, Some(Ask::Fix(Fix::SwitchOn)));
        }

        let missing = Status::Stopped(Some(Refused::Missing));
        let prompt = prompt_for(None, Some(&missing), true).expect("a missing one says so");
        assert_eq!(prompt.ask, Some(Ask::Fix(Fix::Settings)));

        let quit = Status::Stopped(Some(Refused::Stopped));
        let prompt = prompt_for(None, Some(&quit), true).expect("one that quit says so");
        assert_eq!(prompt.ask, Some(Ask::Fix(Fix::StartAgain)));

        // Retrying on its own: the line, and nothing to press.
        let retrying = Status::Starting(Some("no python3".into()));
        let prompt = prompt_for(None, Some(&retrying), true).expect("a retry says why");
        assert_eq!(prompt.ask, None);

        // A picture on the way, or the last one held, isn't covered up.
        for status in [
            Status::Starting(None),
            Status::Running,
            Status::Paused,
            Status::Resting,
        ] {
            assert!(
                prompt_for(None, Some(&status), true).is_none(),
                "{status:?}"
            );
        }
    }

    #[test]
    fn a_renderer_never_switched_on_says_so_in_every_place() {
        let refused = Status::Stopped(Some(Refused::NotApproved));
        assert_eq!(
            worded(&refused, true),
            rox_i18n::t!("canvas-target-refused-never")
        );
        assert_eq!(
            worded(&refused, false),
            rox_i18n::t!("canvas-target-refused-not-approved")
        );

        // Only the approval refusal has a never-switched-on wording.
        let off = Status::Stopped(Some(Refused::Off));
        assert_eq!(worded(&off, true), worded(&off, false));
        assert_eq!(status_words(None, &refused), worded(&refused, false));
    }
}
