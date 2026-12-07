//! Everything a renderer sends is a stranger's: announces are checked, frames are
//! copied out of a read-only mapping, and the UI thread never waits on one.

use std::collections::{HashMap, VecDeque};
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
use rox_library::cue::TrackKey;
use rox_panel_api::panel::AppState;
use rox_plugins::process::{self, Line};
use rox_plugins::renderer_settings::{self, RendererSetting};
use rox_services::renderers::{self, HostKind, Refused, Session, Sizes};
use rox_viz::signal::{Signal, SignalHub, Source as SignalSource};

use crate::canvas::bbox;
use crate::canvas::texture::{Fill, Frame, Kept, Lender, Picture, TextureView, WHOLE};

const OWNER_PREFIX: &str = "plugin:";

const POOL: usize = 3;

const READER_GRACE: Duration = Duration::from_secs(1);

const RESEND: Duration = Duration::from_millis(50);

const POOL_RETRY: Duration = Duration::from_millis(4);

const PAUSED_CHECK: Duration = Duration::from_secs(1);

const POINTER_QUEUE: usize = 64;

const MOVE_GAP: Duration = Duration::from_millis(8);

const NAME_MAX: usize = 64;

#[derive(Clone, Copy, Debug)]
struct Limits {
    idle: Duration,
    /// Measured: a flood took a core in rox's reader.
    flood_lines: u32,
    flood_span: Duration,
    flood_spans: u32,
    refused_run: u32,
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

trait Run: Send {
    fn send(&mut self, bytes: &[u8]) -> Sent;

    fn exited(&self) -> bool;

    fn stopped(&self) -> bool;

    fn stop(&mut self);

    fn last_words(&self) -> Vec<String> {
        Vec::new()
    }
}

enum Sent {
    Wrote(usize),
    Full,
    Closed,
}

struct Started {
    run: Box<dyn Run>,
    stdout: Box<dyn Read + Send>,
    wants: Wants,
    cover: Option<Cover>,
    draw: [u32; 2],
    settings: Option<Settled>,
}

struct Settled {
    declared: Vec<RendererSetting>,
    sent: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Wants {
    palette: bool,
    cover: bool,
    tempo: bool,
    texture: bool,
    resizes: bool,
}

trait Host: Send + 'static {
    fn start(
        &mut self,
        mapping: &Mapping,
        texture: Option<&gpui::ExternalTexture>,
        draw: [u32; 2],
        stored: &serde_json::Value,
    ) -> Result<Started, Refused>;

    fn wants_texture(&self) -> bool {
        false
    }

    fn resizes(&self) -> bool {
        false
    }

    fn due(&self) -> Option<Duration>;

    fn note_exit(&self);

    fn name(&self) -> Option<String>;

    fn refusal(&self) -> Option<Refused> {
        None
    }

    fn forgive(&self) {}

    fn note_words(&self, _said: Vec<String>) {}
}

struct Renderer {
    id: String,
    host: HostKind,
}

impl Host for Renderer {
    fn wants_texture(&self) -> bool {
        // gpui makes external textures on Linux and FreeBSD only. The start re-checks the manifest.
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
        let asks_cover = renderers::asks(&self.id).is_some_and(|asks| asks.cover);
        let cover = asks_cover
            .then(|| {
                Cover::create()
                    .inspect_err(|e| log::warn!("render target {}: no cover mapping: {e}", self.id))
                    .ok()
            })
            .flatten();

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
            // The spectrum grant carries the tempo, and its card row says so.
            tempo: session.asks().spectrum,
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

        // A renderer that stops reading stdin must not stall the supervisor.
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

#[cfg(windows)]
fn lent_cover(mapping: &Cover) -> process::Lent<'_> {
    process::Lent {
        handle: mapping.child_handle(),
        access: cover::CHILD_ACCESS,
    }
}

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

        // Non-blocking: up to `PIPE_BUF` goes whole or not at all, a longer line in part.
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

#[cfg(windows)]
const WRITER_LINES: usize = 16;

#[cfg(windows)]
const WRITER_GRACE: Duration = Duration::from_millis(100);

/// Windows pipes stay blocking (`process::never_block`), so writes go through a thread.
#[cfg(windows)]
struct Live {
    session: Session,
    lines: Option<std::sync::mpsc::SyncSender<Vec<u8>>>,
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

/// Held only to read or flip fields: never across a mapping copy, a renderer write or a read.
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    copies: AtomicU64,
    torn: AtomicU64,
    textures: AtomicU64,
    lines: AtomicU64,
}

struct State {
    frame: Option<Picture>,
    taken: bool,
    published_at: Instant,
    pending: Option<Announced>,
    held: bool,
    rested: bool,
    idle: bool,
    session: u64,
    ended: Option<End>,
    read_done: u64,
    finished: u64,
    retry: bool,
    forgive: bool,
    phase: Phase,
    refused: Option<Refused>,
    stop: bool,
    name: Option<String>,
    out: Outbox,
    lend: Lend,
    moved: bool,
    released: bool,
    want: [u32; 2],
    stored: serde_json::Value,
    stored_seq: u64,
    texture_resizes: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Announced {
    Slot(u32),
    Texture(Option<[u32; 2]>),
}

enum Lend {
    Idle,
    Asked { width: u32, height: u32 },
    Ready(Arc<gpui::ExternalTexture>),
    Refused,
}

impl State {
    fn paused(&self) -> bool {
        self.held || self.idle || self.rested
    }

    fn unseen(&self) -> bool {
        self.held || self.idle
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Starting,
    Running,
    Resting,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Starting(Option<String>),
    Running,
    Paused,
    Resting,
    Stopped(Option<Refused>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Closed,
    Flood,
}

#[derive(Debug, PartialEq, Eq)]
enum Exit {
    Stop,
    Closed,
    Flood,
    Lies,
    Moved,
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

static LIVE: Mutex<Vec<Weak<Shared>>> = Mutex::new(Vec::new());

struct Source {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Source {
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

    fn feed(&self, feed: &Feed) {
        self.send(|out| {
            out.name_pool(&feed.pool);
            if let Some(palette) = &feed.palette {
                out.name_palette(palette);
            }
            if let Some(ask) = &feed.cover {
                out.ask_cover(ask);
            }
            if let Some(tempo) = &feed.tempo {
                out.name_tempo(tempo);
            }
            if let Some(line) = &feed.signals {
                out.signals = Some(line.clone());
                out.last_words = !feed.playing;
            }
        });
    }

    fn cover(&self, ask: &CoverAsk) {
        self.send(|out| out.ask_cover(ask));
    }

    fn tempo(&self, tempo: &Tempo) {
        self.send(|out| out.name_tempo(tempo));
    }

    fn point(&self, pointer: Pointer) {
        self.send(|out| out.point(pointer));
    }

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

    fn start_again(&self) {
        {
            let mut state = self.shared.lock();
            state.retry = true;
            state.forgive = true;
        }
        self.shared.wake.notify_all();
    }

    fn stop(&mut self) -> Option<JoinHandle<()>> {
        self.shared.lock().stop = true;
        self.shared.wake.notify_all();
        self.thread.take()
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

impl Lender for Shared {
    fn asked(&self) -> Option<(u32, u32)> {
        match self.lock().lend {
            Lend::Asked { width, height } => Some((width, height)),
            _ => None,
        }
    }

    fn lend(&self, made: Result<gpui::ExternalTexture, String>) {
        let mut state = self.lock();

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

            if let Some(Picture::External { .. }) = state.frame {
                state.frame = None;
            }
        }
        self.wake.notify_all();
    }
}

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
    ceiling: Spec,
    limits: Limits,
    notify: Box<dyn Fn() + Send>,
    tag: String,
    pool: Pool,
    published: u64,
    tally: Tally,
}

#[derive(Default)]
struct Tally {
    copied: u64,
    texture: u64,
    torn: u64,
    empty: u64,
    size: u64,
    unlent: u64,
    sizes: u64,
    lines_from: u64,
}

enum Job {
    Pause(bool),
    Size([u32; 2]),
    Settings(serde_json::Value, u64),
    Send(String),
    Cover(CoverAsk),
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

            self.log_tally();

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

                Exit::Moved => {
                    log::info!("render target {}: moved window, starting again", self.tag);
                }
                Exit::Restart => {
                    log::info!(
                        "render target {}: a setting it reads at its start changed, starting again",
                        self.tag
                    );
                }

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

    fn texture(&self, [width, height]: [u32; 2]) -> Option<Arc<gpui::ExternalTexture>> {
        if !self.host.wants_texture() {
            return None;
        }

        let until = Instant::now() + self.limits.texture_wait;
        let mut state = self.shared.lock();

        if let Lend::Ready(held) = &state.lend
            && (held.width, held.height) != (width, height)
        {
            state.lend = Lend::Idle;
            state.released = true;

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

    fn after_exit(&mut self) -> bool {
        match self.host.due() {
            Some(wait) => {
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

            rox_frames::Read::Torn | rox_frames::Read::Refused(Refusal::Writing) => {
                self.shared.torn.fetch_add(1, Ordering::Relaxed);
                self.tally.torn += 1;
                return Copied::Torn;
            }

            rox_frames::Read::Refused(why) => {
                match why {
                    Refusal::Empty => self.tally.empty += 1,
                    Refusal::Size { .. } => self.tally.size += 1,
                    Refusal::Writing | Refusal::NoSuchSlot(_) => {}
                }
                return Copied::Refused;
            }
        };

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

    /// A `t` with no texture lent, or at a size this session wasn't told, is refused.
    fn show_texture(&mut self, textured: bool, told: &Told, size: Option<[u32; 2]>) -> Copied {
        if !textured {
            self.tally.unlent += 1;
            return Copied::Refused;
        }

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

struct Told {
    now: [u32; 2],
    before: Option<[u32; 2]>,
    resizes: bool,
    extent: [u32; 2],
    settings: Option<Settled>,
    seen: u64,
}

enum Settle {
    Line(String),
    Restart,
    Same,
}

impl Told {
    fn takes(&self, size: [u32; 2]) -> bool {
        size == self.now || Some(size) == self.before
    }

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

fn held_to(want: [u32; 2], extent: [u32; 2]) -> [u32; 2] {
    if want[0] <= extent[0] && want[1] <= extent[1] {
        return want;
    }

    let k =
        (extent[0] as f32 / want[0].max(1) as f32).min(extent[1] as f32 / want[1].max(1) as f32);
    let side = |v: u32, most: u32| ((v as f32 * k).floor() as u32).clamp(1, most);
    [side(want[0], extent[0]), side(want[1], extent[1])]
}

fn size_line([width, height]: [u32; 2]) -> String {
    format!(
        "{}\n",
        serde_json::json!({ "size": { "width": width, "height": height } })
    )
}

fn settings_line(values: &serde_json::Map<String, serde_json::Value>) -> String {
    format!("{}\n", serde_json::json!({ "settings": values }))
}

enum Copied {
    Shown,
    Old,
    Torn,
    Refused,
}

fn pause_line(on: bool) -> String {
    format!("{}\n", serde_json::json!({ "pause": on }))
}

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
// Exactly what the enable card names (`plugins::grants`). A new line needs a new grant first.

pub(crate) struct Feed {
    pool: String,
    signals: Option<String>,
    playing: bool,
    palette: Option<String>,
    cover: Option<CoverAsk>,
    tempo: Option<Tempo>,
}

/// The path never leaves rox: the renderer gets pixels.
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

/// The track goes no further than rox: it only makes a new track send the line again.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Tempo {
    track: Option<TrackKey>,
    bpm: Option<f32>,
}

impl Tempo {
    fn line(&self) -> String {
        let bpm = self.bpm.map(|bpm| rounded(f64::from(bpm), 2));
        format!("{}\n", serde_json::json!({ "tempo": bpm }))
    }
}

static TEMPO_MEMO: Mutex<Option<(TrackKey, u64, Option<f32>)>> = Mutex::new(None);

/// None between two tracks of one queue, so the last tempo holds through the gap.
pub(crate) fn playing_tempo(state: &AppState, cx: &App) -> Option<Tempo> {
    let player = state.player.read(cx);
    let now = player.now_playing();
    if now.is_none() && player.is_active() && !player.queue_ended() {
        return None;
    }
    let Some(track) = now.map(|now| now.key) else {
        return Some(Tempo::default());
    };

    let library = state.library.read(cx);
    let revision = library.revision();
    let mut memo = TEMPO_MEMO.lock().unwrap_or_else(|e| e.into_inner());
    let bpm = match memo.as_ref() {
        Some((held, at, bpm)) if *held == track && *at == revision => *bpm,
        _ => {
            let bpm = library.tempo_for_key(&track);
            *memo = Some((track.clone(), revision, bpm));
            bpm
        }
    };

    Some(Tempo {
        track: Some(track),
        bpm,
    })
}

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

pub(crate) fn signal_words(signal: &Signal, among: &[Signal]) -> String {
    let unnamed = Signal {
        name: String::new(),
        ..signal.clone()
    };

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

pub(crate) fn words_for(missing: &[Signal], pool: &[Signal]) -> Vec<String> {
    let among: Vec<Signal> = pool.iter().chain(missing).cloned().collect();
    missing
        .iter()
        .map(|signal| signal_words(signal, &among))
        .collect()
}

fn cover_line(seq: Option<u64>) -> String {
    format!("{}\n", serde_json::json!({ "cover": seq }))
}

static COVER_MEMO: Mutex<Option<(PathBuf, Square)>> = Mutex::new(None);

type Square = Option<Arc<Vec<u8>>>;

/// Blocking, so never on the UI thread, and never the network: a remote row reads the store.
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

fn pool_line(pool: &[Signal]) -> String {
    let named: Vec<serde_json::Value> = pool.iter().map(wire_signal).collect();
    format!("{}\n", serde_json::json!({ "pool": named }))
}

/// A signal's gate and smoothing are rox's and never go on the wire.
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

fn hz(value: f32) -> u32 {
    value.round() as u32
}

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

fn rounded(value: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    if value.is_finite() {
        (value * scale).round() / scale
    } else {
        0.
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Pointer {
    Move([f32; 2]),
    Down([f32; 2], &'static str),
    Up([f32; 2], &'static str),
    Scroll([f32; 2], [f32; 2]),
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

    fn keep(&self) -> u8 {
        match self {
            Pointer::Move(_) => 0,
            Pointer::Scroll(..) => 1,
            Pointer::Leave => 2,
            Pointer::Down(..) | Pointer::Up(..) => 3,
        }
    }
}

#[derive(Default)]
struct Outbox {
    wants: Wants,
    pool: Option<String>,
    pool_due: bool,
    palette: Option<String>,
    palette_due: bool,
    cover: Option<CoverAsk>,
    cover_due: bool,
    tempo: Option<Tempo>,
    tempo_due: bool,
    signals: Option<String>,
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

    fn name_tempo(&mut self, tempo: &Tempo) {
        if self.tempo.as_ref() != Some(tempo) {
            self.tempo = Some(tempo.clone());
            self.tempo_due = self.wants.tempo;
        }
    }

    fn take_cover(&mut self) -> Option<CoverAsk> {
        if !(self.cover_due && self.wants.cover) {
            return None;
        }

        self.cover_due = false;
        self.cover.clone()
    }

    fn point(&mut self, pointer: Pointer) {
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

    fn restart(&mut self, wants: Wants) {
        self.wants = wants;
        self.pool_due = self.pool.is_some();
        self.palette_due = wants.palette && self.palette.is_some();
        self.cover_due = wants.cover && self.cover.is_some();
        self.tempo_due = wants.tempo && self.tempo.is_some();
        self.signals = None;
        self.last_words = false;
        self.pointer.clear();
        self.last_move = None;
    }

    fn pause(&mut self) {
        if !self.last_words {
            self.signals = None;
        }
        self.pointer.clear();
    }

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

        if self.tempo_due
            && self.wants.tempo
            && let Some(tempo) = &self.tempo
        {
            self.tempo_due = false;
            return Ok(tempo.line());
        }

        let mut held = None;
        if let Some(head) = self.pointer.front() {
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

    fn note(&mut self, now: Instant) -> bool {
        let span = self.limits.flood_span;
        let since = *self.since.get_or_insert(now);
        let spans = now.saturating_duration_since(since).as_nanos() / span.as_nanos().max(1);

        if spans > 0 {
            let flooded = self.lines > self.limits.flood_lines;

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

pub(crate) struct Target {
    source: Source,
    executor: BackgroundExecutor,
    _wake: Task<()>,
}

impl Target {
    pub(crate) fn new<V: 'static>(
        id: &str,
        ceiling: [u32; 2],
        want: [u32; 2],
        stored: &serde_json::Value,
        host: HostKind,
        cx: &mut Context<V>,
    ) -> Target {
        let [width, height] = within_limits(ceiling);

        // `Spec::new` clamps to the same range: this fails only where the largest frame can't fit.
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

    pub(crate) fn take(&self) -> Option<Picture> {
        self.source.take()
    }

    pub(crate) fn texture_resizes(&self) -> bool {
        self.source.shared.lock().texture_resizes
    }

    pub(crate) fn texture_asked(&self) -> bool {
        self.source.shared.asked().is_some()
    }

    pub(crate) fn texture_released(&self) -> bool {
        self.source.shared.lock().released
    }

    pub(crate) fn lender(&self) -> Arc<dyn Lender> {
        self.source.shared.clone()
    }

    pub(crate) fn hold(&self) {
        self.source.hold();
    }

    pub(crate) fn rest(&self, on: bool) {
        self.source.rest(on);
    }

    pub(crate) fn feed(&self, feed: &Feed) {
        self.source.feed(feed);
    }

    pub(crate) fn resize(&self, want: [u32; 2]) {
        self.source.resize(want);
    }

    pub(crate) fn configure(&self, stored: &serde_json::Value) {
        self.source.configure(stored);
    }

    pub(crate) fn point(&self, pointer: Pointer) {
        self.source.point(pointer);
    }

    pub(crate) fn cover(&self, ask: &CoverAsk) {
        self.source.cover(ask);
    }

    pub(crate) fn tempo(&self, tempo: &Tempo) {
        self.source.tempo(tempo);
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
        if let Some(thread) = self.source.stop() {
            self.executor
                .spawn(async move {
                    let _ = thread.join();
                })
                .detach();
        }
    }
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Readiness {
    Ready,
    Off,
    Broken,
}

impl Readiness {
    pub(crate) fn of(id: &str) -> Readiness {
        Readiness::of_refusal(renderers::refusal(id))
    }

    pub(crate) fn of_refusal(refusal: Option<Refused>) -> Readiness {
        match refusal {
            Some(Refused::Off | Refused::NotApproved | Refused::Tier) => Readiness::Off,
            Some(Refused::Missing | Refused::Broken(_) | Refused::NotRenderer) => Readiness::Broken,
            Some(Refused::Stopped | Refused::Size | Refused::Start(_) | Refused::NoProgram(_))
            | None => Readiness::Ready,
        }
    }
}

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

#[derive(Clone, Debug)]
pub(crate) struct Choice {
    pub(crate) owner: String,
    pub(crate) label: String,
    pub(crate) ready: Readiness,
}

impl Choice {
    pub(crate) fn shown(&self) -> SharedString {
        let label = self.label.as_str();
        match self.ready {
            Readiness::Ready => SharedString::from(label.to_string()),
            Readiness::Off => rox_i18n::t!("canvas-target-renderer-off", label = label),
            Readiness::Broken => rox_i18n::t!("canvas-target-renderer-broken", label = label),
        }
    }
}

pub(crate) fn renderer_label(renderer: &renderers::Renderer) -> String {
    match renderer.label.trim().is_empty() {
        true => renderer.name.clone(),
        false => renderer.label.clone(),
    }
}

pub(crate) fn status_words(id: Option<&str>, status: &Status) -> SharedString {
    let never = matches!(status, Status::Stopped(Some(Refused::NotApproved)))
        && id.is_some_and(renderers::never_approved);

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fix {
    SwitchOn,
    Settings,
    StartAgain,
    Catalog,
}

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

/// Switch On only raises the card: the card's own Switch On is what approves.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    Pick,
    Fix(Fix),
}

#[derive(Clone, Debug)]
pub(crate) struct Prompt {
    pub(crate) words: SharedString,
    pub(crate) ask: Option<Ask>,
}

pub(crate) fn prompt_for(
    id: Option<&str>,
    status: Option<&Status>,
    installed: bool,
) -> Option<Prompt> {
    match status {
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

const PROMPT_ICON_MIN: f32 = 140.;

const PROMPT_MAX_W: f32 = 320.;

fn prompt_box(
    corners: &[[f32; 2]; 4],
    prompt: Prompt,
    press: Option<impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static>,
) -> AnyElement {
    let (origin, extent) = bbox(corners);
    let action = prompt.ask.map(Ask::words);

    let card = div()
        .id("canvas-target-prompt")
        .flex()
        .flex_col()
        .items_center()
        .gap(tokens::SPACE_XS)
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

pub(crate) fn renderer_id(owner: &str) -> Option<&str> {
    owner.strip_prefix(OWNER_PREFIX).filter(|id| !id.is_empty())
}

pub(crate) fn owner_of(id: &str) -> String {
    format!("{OWNER_PREFIX}{id}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Key {
    pub(crate) owner: String,
    pub(crate) size: Sizing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sizing {
    Fixed([u32; 2]),
    Follow(u32),
}

pub(crate) const SCALES: [u32; 5] = [50, 75, 100, 150, 200];

const SIZE_STEP: u32 = 16;

const SETTLE: Duration = Duration::from_millis(250);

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

fn within_limits([width, height]: [u32; 2]) -> [u32; 2] {
    [
        width.clamp(*renderers::WIDTHS.start(), *renderers::WIDTHS.end()),
        height.clamp(*renderers::HEIGHTS.start(), *renderers::HEIGHTS.end()),
    ]
}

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fitted {
    pub(crate) rect: [f32; 4],
    pub(crate) crop: gpui::Bounds<f32>,
}

const WHOLE_BOX: [f32; 4] = [0., 0., 1., 1.];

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

pub(crate) struct Place<'a> {
    pub(crate) face: Projected,
    pub(crate) room: [f32; 2],
    pub(crate) fit: ImageFit,
    pub(crate) pressed: bool,
    pub(crate) ceiling: [u32; 2],
    pub(crate) settings: &'a serde_json::Value,
    pub(crate) fill: bool,
}

const HOLD_MAX: Duration = Duration::from_secs(1);

const TICK: Duration = Duration::from_millis(8);

/// Sampled every paint, so a new size's first frame lands under the old rect until announced.
struct Holding {
    size: [u32; 2],
    since: Instant,
    told: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Tell,
    Wait,
    Hold,
}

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

        Kept::Waiting | Kept::Copying => Step::Wait,
    }
}

pub(crate) struct Shown {
    key: Key,
    host: HostKind,
    target: Option<Target>,
    view: Option<Entity<TextureView>>,
    told: Option<[u32; 2]>,
    settling: Option<([u32; 2], Instant)>,
    _settle: Option<Task<()>>,
    ceiling: Option<[u32; 2]>,
    sent: Option<[u32; 2]>,
    holding: Option<Holding>,
    _tick: Option<Task<()>>,
    fitted: Fitted,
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

        let wait = SETTLE.saturating_sub(held) + Duration::from_millis(20);
        self._settle = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        }));
        told
    }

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
            // Displays can be unnamed on the first paint, which strands a session on the fallback.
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

    fn tick<V: 'static>(&mut self, cx: &mut Context<V>) {
        self._tick = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TICK).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        }));
    }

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

    pub(crate) fn hold(&self) {
        if let Some(target) = &self.target {
            target.hold();
        }
    }

    pub(crate) fn release(&self, window: &mut Window, cx: &mut App) {
        if let Some(view) = &self.view {
            view.update(cx, |view, cx| view.release(window, cx));
        }
    }

    pub(crate) fn carry(&self, window: &mut Window, cx: &mut App) {
        if let Some(view) = &self.view {
            view.update(cx, |view, cx| view.leave(window, cx));
        }
    }
}

#[derive(Default)]
pub(crate) struct Reading {
    feed: Option<Feed>,
    tail: bool,
    cover: CoverAsk,
    tempo: Option<Tempo>,
    playing: bool,
}

impl Reading {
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
            tempo: self.tempo.clone(),
        });
    }

    pub(crate) fn feed(&self) -> Option<&Feed> {
        self.feed.as_ref()
    }

    pub(crate) fn playing(&self) -> bool {
        self.playing
    }

    pub(crate) fn follow_cover(&mut self, ask: &CoverAsk) -> bool {
        if self.cover.same(ask) {
            return false;
        }

        self.cover = ask.clone();
        true
    }

    pub(crate) fn follow_tempo(&mut self, tempo: &Tempo) -> bool {
        if self.tempo.as_ref() == Some(tempo) {
            return false;
        }

        self.tempo = Some(tempo.clone());
        true
    }
}

#[derive(Default)]
pub(crate) struct Targets {
    shown: HashMap<String, Shown>,
    reading: Reading,
    installed: Option<(u64, bool)>,
    left: Option<(gpui::WindowId, Vec<String>)>,
    device: f32,
}

pub(crate) fn holds_targets(canvas: &CanvasState) -> bool {
    let mut found = false;
    canvas.walk(&mut |item, _| found |= matches!(item.content, Content::Target { .. }));
    found
}

pub(crate) fn holds_resting(canvas: &CanvasState) -> bool {
    let mut found = false;
    canvas
        .walk(&mut |item, _| found |= matches!(item.content, Content::Target { rests: true, .. }));
    found
}

impl Targets {
    pub(crate) fn window(&mut self, window: &Window) {
        self.device = window.scale_factor();
    }

    pub(crate) fn read(
        &mut self,
        hub: &SignalHub,
        running: bool,
        time: impl FnOnce() -> f64,
        palette: String,
    ) {
        self.reading.read(hub, running, time, palette);
    }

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

    pub(crate) fn follow_tempo(&mut self, tempo: Tempo) {
        if !self.reading.follow_tempo(&tempo) {
            return;
        }

        for target in self
            .shown
            .values()
            .filter_map(|shown| shown.target.as_ref())
        {
            target.tempo(&tempo);
        }
    }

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

    pub(crate) fn drawn(&self, id: &str) -> Option<[u32; 2]> {
        self.shown.get(id)?.told
    }

    pub(crate) fn start_again(&self, id: &str) {
        if let Some(target) = self.shown.get(id).and_then(|shown| shown.target.as_ref()) {
            target.start_again();
        }
    }

    pub(crate) fn hold(&self, id: &str) {
        if let Some(shown) = self.shown.get(id) {
            shown.hold();
        }
    }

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

    pub(crate) fn carry(&mut self, window: &mut Window, cx: &mut App) {
        for shown in self.shown.values() {
            shown.carry(window, cx);
        }
    }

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

#[cfg(debug_assertions)]
pub(crate) fn tracing() -> bool {
    static ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var_os("ROX_TRACE_TARGETS").is_some());
    *ON
}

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
mod tests;
