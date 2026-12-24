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
use rox_panel_api::pace::Clock;
use rox_panel_api::panel::AppState;
use rox_plugins::process::{self, Line};
use rox_plugins::renderer_settings::{self, RendererSetting};
use rox_services::renderers::{self, HostKind, Refused, Session, Sizes};
use rox_viz::signal::{Signal, SignalHub, Source as SignalSource};

use crate::canvas::bbox;
use crate::canvas::texture::{Fill, Frame, Kept, Lender, Picture, TextureView, WHOLE};

mod wire;

mod files;
mod share;
pub(crate) use share::{agree, share_choices, share_id};
pub(crate) use wire::*;
mod status_ui;
pub(crate) use status_ui::*;
mod sizing;
pub(crate) use sizing::*;
mod shown;
pub(crate) use shown::*;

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

    fn files(&self) -> Option<files::Desk> {
        None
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
    tags: bool,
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
        max_fps: Option<u32>,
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
        // gpui makes external textures on Linux, FreeBSD and Windows. The start re-checks the manifest.
        cfg!(any(
            target_os = "linux",
            target_os = "freebsd",
            target_os = "windows"
        )) && renderers::asks(&self.id).is_some_and(|asks| asks.gpu)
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
        max_fps: Option<u32>,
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
            max_fps,
        )?;
        let spectrum = spectrum.filter(|_| session.asks().spectrum);

        let wants = Wants {
            palette: session.asks().palette,
            cover: session.asks().cover,
            // The spectrum grant carries the tempo, and its card row says so.
            tempo: session.asks().spectrum,
            tags: session.asks().tags,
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

    fn files(&self) -> Option<files::Desk> {
        self.run.files()
    }
}

fn desk(session: &Session) -> Option<files::Desk> {
    Some(files::Desk::new(session.files()?, session.pid()?))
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

    fn files(&self) -> Option<files::Desk> {
        desk(&self.0)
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

    fn files(&self) -> Option<files::Desk> {
        desk(&self.session)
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
    announced: AtomicU64,
    published: AtomicU64,
    refused: AtomicU64,
}

/// Running totals over every session of one target, for a frame rate readout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Counts {
    /// Frame and texture announces read from the renderer, before newer ones replace older.
    pub(crate) announced: u64,
    /// Frames handed to the view.
    pub(crate) shown: u64,
    pub(crate) torn: u64,
    pub(crate) refused: u64,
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
    max_fps: Option<u32>,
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
    /// Another program's picture that isn't showing, and why.
    Held(share::Held),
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
    #[allow(clippy::too_many_arguments)]
    fn spawn_with(
        tag: &str,
        host: Box<dyn Host>,
        ceiling: Spec,
        want: [u32; 2],
        stored: serde_json::Value,
        max_fps: Option<u32>,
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
                max_fps,
                texture_resizes: false,
            }),
            wake: Condvar::new(),
            copies: AtomicU64::new(0),
            torn: AtomicU64::new(0),
            textures: AtomicU64::new(0),
            lines: AtomicU64::new(0),
            announced: AtomicU64::new(0),
            published: AtomicU64::new(0),
            refused: AtomicU64::new(0),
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
            if let Some(tags) = &feed.tags {
                out.name_tags(tags);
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

    fn tags(&self, tags: &Tags) {
        self.send(|out| out.name_tags(tags));
    }

    fn corners(&self, corners: Corners) {
        if self.shared.lock().out.corners == corners {
            return;
        }

        self.send(|out| out.name_corners(corners));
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

    fn max_fps(&self, max_fps: Option<u32>) {
        let mut state = self.shared.lock();
        if state.max_fps == max_fps {
            return;
        }

        state.max_fps = max_fps;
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

    fn counts(&self) -> Counts {
        let shared = &self.shared;
        Counts {
            announced: shared.announced.load(Ordering::Relaxed),
            shown: shared.published.load(Ordering::Relaxed),
            torn: shared.torn.load(Ordering::Relaxed),
            refused: shared.refused.load(Ordering::Relaxed),
        }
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
    MaxFps(Option<u32>),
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
            let (want, stored, seen, max_fps) = {
                let state = self.shared.lock();
                (
                    state.want,
                    state.stored.clone(),
                    state.stored_seq,
                    state.max_fps,
                )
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
            let started = self
                .host
                .start(&mapping, texture.as_deref(), want, &stored, max_fps);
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
                let desk = run.files();
                std::thread::Builder::new()
                    .name(format!("target-{}-read", self.tag))
                    .spawn(move || read(shared, session, stdout, limits, desk))
            };
            let mut told = Told {
                now: draw,
                before: None,
                resizes: wants.resizes,
                extent,
                settings,
                seen,
                max_fps,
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
        // A renderer that draws past the limit is held to it here: its newest frame is taken no
        // more often than the limit allows, and the frames between are never copied.
        let mut taking = Clock::default();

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
                        if !paused && state.max_fps != told.max_fps {
                            break Job::MaxFps(state.max_fps);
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
                    let held_until = taking.due(state.max_fps, now);
                    if copy
                        && free
                        && held_until.is_none()
                        && let Some(announced) = state.pending.take()
                    {
                        taking.went(state.max_fps, now);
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
                        soonest(held_until.unwrap_or(now + POOL_RETRY));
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
                Job::MaxFps(max_fps) => {
                    told.max_fps = max_fps;
                    Some(max_fps_line(max_fps))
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
                            self.shared.refused.fetch_add(1, Ordering::Relaxed);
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
        self.shared.published.fetch_add(1, Ordering::Relaxed);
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
    max_fps: Option<u32>,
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

fn max_fps_line(max_fps: Option<u32>) -> String {
    format!("{}\n", serde_json::json!({ "max_fps": max_fps }))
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

#[derive(Default)]
struct Outbox {
    wants: Wants,
    pool: Option<String>,
    pool_due: bool,
    palette: Option<String>,
    palette_due: bool,
    corners: Corners,
    corners_due: bool,
    cover: Option<CoverAsk>,
    cover_due: bool,
    tempo: Option<Tempo>,
    tempo_due: bool,
    tags: Option<Tags>,
    tags_due: bool,
    signals: Option<String>,
    last_words: bool,
    pointer: VecDeque<Pointer>,
    last_move: Option<Instant>,
    files: VecDeque<String>,
}

/// Answers to file requests waiting for stdin. One past it is dropped, and the renderer waits
/// its own timeout.
const FILES_WAITING: usize = 16;

impl Outbox {
    fn answer(&mut self, line: String) -> bool {
        if self.files.len() >= FILES_WAITING {
            return false;
        }

        self.files.push_back(line);
        true
    }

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

    fn name_corners(&mut self, corners: Corners) {
        if self.corners != corners {
            self.corners = corners;
            self.corners_due = true;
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

    fn name_tags(&mut self, tags: &Tags) {
        if self.tags.as_ref() != Some(tags) {
            self.tags = Some(tags.clone());
            self.tags_due = self.wants.tags;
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
        // A renderer takes a window it hears nothing about for a square one.
        self.corners_due = self.corners != Corners::default();
        self.cover_due = wants.cover && self.cover.is_some();
        self.tempo_due = wants.tempo && self.tempo.is_some();
        self.tags_due = wants.tags && self.tags.is_some();
        self.signals = None;
        self.last_words = false;
        self.pointer.clear();
        self.last_move = None;
        self.files.clear();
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

        if self.corners_due {
            self.corners_due = false;
            return Ok(self.corners.line());
        }

        if self.tempo_due
            && self.wants.tempo
            && let Some(tempo) = &self.tempo
        {
            self.tempo_due = false;
            return Ok(tempo.line());
        }

        if self.tags_due
            && self.wants.tags
            && let Some(tags) = &self.tags
        {
            self.tags_due = false;
            return Ok(tags.line());
        }

        if let Some(answer) = self.files.pop_front() {
            return Ok(answer);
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

fn read(
    shared: Arc<Shared>,
    session: u64,
    stdout: Box<dyn Read + Send>,
    limits: Limits,
    mut desk: Option<files::Desk>,
) {
    let mut reader = BufReader::with_capacity(4096, stdout);
    let mut line = Vec::with_capacity(ANNOUNCE_MAX);
    // Only a session with folders to hand over reads a line longer than an announce.
    let cap = match desk {
        Some(_) => files::LINE_MAX,
        None => ANNOUNCE_MAX,
    };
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
        match process::read_line(&mut reader, &mut line, cap) {
            Ok(Line::End) | Err(_) => break End::Closed,
            Ok(Line::Clipped) => {}
            Ok(Line::Whole) => {
                if line.len() < ANNOUNCE_MAX
                    && let Some(announced) = announced(&line)
                {
                    newest = Some(announced);
                    shared.announced.fetch_add(1, Ordering::Relaxed);
                } else if let Some(desk) = desk.as_mut() {
                    let shared = shared.clone();
                    desk.ask(&line, Instant::now(), move |answer| {
                        let mut state = shared.lock();
                        if state.session == session && state.out.answer(answer) {
                            drop(state);
                            shared.wake.notify_all();
                        }
                    });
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

fn announced(line: &[u8]) -> Option<Announced> {
    if let Some((_, slot)) = rox_frames::parse_announce(line) {
        return Some(Announced::Slot(slot));
    }
    if rox_frames::parse_texture_announce(line).is_some() {
        return Some(Announced::Texture(None));
    }

    rox_frames::parse_sized_texture_announce(line).map(|(_, w, h)| Announced::Texture(Some([w, h])))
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
    inner: Inner,
}

enum Inner {
    Renderer {
        source: Source,
        executor: BackgroundExecutor,
        _wake: Task<()>,
    },
    /// Another program's picture, through `rox_share`.
    Share(share::Incoming),
}

impl Target {
    pub(crate) fn new<V: 'static>(
        id: &str,
        ceiling: [u32; 2],
        want: [u32; 2],
        stored: &serde_json::Value,
        max_fps: Option<u32>,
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
            inner: Inner::Renderer {
                source: Source::spawn_with(
                    id,
                    Box::new(host),
                    spec,
                    within_limits(want),
                    stored.clone(),
                    max_fps,
                    LIMITS,
                    notify,
                ),
                executor: cx.background_executor().clone(),
                _wake: wake,
            },
        }
    }

    pub(crate) fn share<V: 'static>(
        id: rox_share::SenderId,
        max_fps: Option<u32>,
        cx: &mut Context<V>,
    ) -> Target {
        Target {
            inner: Inner::Share(share::Incoming::new(id, max_fps, cx)),
        }
    }

    pub(crate) fn take(&self) -> Option<Picture> {
        match &self.inner {
            Inner::Renderer { source, .. } => source.take(),
            Inner::Share(incoming) => incoming.take(),
        }
    }

    pub(crate) fn texture_resizes(&self) -> bool {
        match &self.inner {
            Inner::Renderer { source, .. } => source.shared.lock().texture_resizes,
            Inner::Share(_) => false,
        }
    }

    pub(crate) fn texture_asked(&self) -> bool {
        match &self.inner {
            Inner::Renderer { source, .. } => source.shared.asked().is_some(),
            Inner::Share(_) => false,
        }
    }

    pub(crate) fn texture_released(&self) -> bool {
        match &self.inner {
            Inner::Renderer { source, .. } => source.shared.lock().released,
            Inner::Share(_) => false,
        }
    }

    pub(crate) fn lender(&self) -> Arc<dyn Lender> {
        match &self.inner {
            Inner::Renderer { source, .. } => source.shared.clone(),
            Inner::Share(incoming) => incoming.lender(),
        }
    }

    pub(crate) fn hold(&self) {
        match &self.inner {
            Inner::Renderer { source, .. } => source.hold(),
            Inner::Share(_) => {}
        };
    }

    pub(crate) fn rest(&self, on: bool) {
        match &self.inner {
            Inner::Renderer { source, .. } => source.rest(on),
            Inner::Share(incoming) => incoming.rest(on),
        };
    }

    pub(crate) fn feed(&self, feed: &Feed) {
        match &self.inner {
            Inner::Renderer { source, .. } => source.feed(feed),
            Inner::Share(_) => {}
        };
    }

    pub(crate) fn resize(&self, want: [u32; 2]) {
        match &self.inner {
            Inner::Renderer { source, .. } => source.resize(want),
            Inner::Share(_) => {}
        };
    }

    pub(crate) fn configure(&self, stored: &serde_json::Value) {
        match &self.inner {
            Inner::Renderer { source, .. } => source.configure(stored),
            Inner::Share(_) => {}
        };
    }

    /// Told to a running session at once, or at the end of a pause.
    pub(crate) fn max_fps(&self, max_fps: Option<u32>) {
        match &self.inner {
            Inner::Renderer { source, .. } => source.max_fps(max_fps),
            Inner::Share(incoming) => incoming.max_fps(max_fps),
        };
    }

    pub(crate) fn point(&self, pointer: Pointer) {
        match &self.inner {
            Inner::Renderer { source, .. } => source.point(pointer),
            Inner::Share(_) => {}
        };
    }

    pub(crate) fn corners(&self, corners: Corners) {
        match &self.inner {
            Inner::Renderer { source, .. } => source.corners(corners),
            Inner::Share(_) => {}
        };
    }

    pub(crate) fn cover(&self, ask: &CoverAsk) {
        match &self.inner {
            Inner::Renderer { source, .. } => source.cover(ask),
            Inner::Share(_) => {}
        };
    }

    pub(crate) fn tempo(&self, tempo: &Tempo) {
        match &self.inner {
            Inner::Renderer { source, .. } => source.tempo(tempo),
            Inner::Share(_) => {}
        };
    }

    pub(crate) fn tags(&self, tags: &Tags) {
        match &self.inner {
            Inner::Renderer { source, .. } => source.tags(tags),
            Inner::Share(_) => {}
        };
    }

    pub(crate) fn name(&self) -> Option<String> {
        match &self.inner {
            Inner::Renderer { source, .. } => source.name(),
            Inner::Share(incoming) => incoming.name(),
        }
    }

    pub(crate) fn status(&self) -> Status {
        match &self.inner {
            Inner::Renderer { source, .. } => source.status(),
            Inner::Share(incoming) => incoming.status(),
        }
    }

    pub(crate) fn counts(&self) -> Counts {
        match &self.inner {
            Inner::Renderer { source, .. } => source.counts(),
            Inner::Share(incoming) => incoming.counts(),
        }
    }

    pub(crate) fn start_again(&self) {
        match &self.inner {
            Inner::Renderer { source, .. } => source.start_again(),
            Inner::Share(incoming) => incoming.start_again(),
        };
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        let Inner::Renderer {
            source, executor, ..
        } = &mut self.inner
        else {
            return;
        };

        if let Some(thread) = source.stop() {
            executor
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

pub(crate) fn renderer_id(owner: &str) -> Option<&str> {
    owner.strip_prefix(OWNER_PREFIX).filter(|id| !id.is_empty())
}

pub(crate) fn owner_of(id: &str) -> String {
    format!("{OWNER_PREFIX}{id}")
}

#[cfg(test)]
mod tests;
