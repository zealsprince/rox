//! Frames go out as an `Arc` the worker reclaims: copying measured 2.6 ms of UI thread per frame at 776x1049.
//! Failure is [`Status::Failed`], never a panic: a machine with no GL still gets every other panel.

pub mod context;
mod gl;
pub mod library;
pub mod notes;
pub mod thumbs;
mod worker;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};

pub use library::{PresetLibrary, Rotation};
pub use notes::NoteKind;

#[derive(Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba8: Arc<Vec<u8>>,
    pub seq: u64,
}

#[derive(Clone, Debug)]
pub enum Status {
    Starting,
    Running {
        preset: Option<PathBuf>,
        projectm_version: String,
        renderer: String,
        gl_version: String,
    },
    Failed(String),
}

#[derive(Clone, Debug)]
pub enum Event {
    PresetChanged(PathBuf),
    PresetFailed {
        path: PathBuf,
        message: String,
    },
    PresetNote {
        path: PathBuf,
        kind: NoteKind,
        detail: String,
    },
}

pub enum Command {
    Resize {
        width: u32,
        height: u32,
    },
    LoadPreset {
        path: PathBuf,
        smooth: bool,
    },
    NextPreset {
        smooth: bool,
    },
    PreviousPreset {
        smooth: bool,
    },
    SetRotation(Rotation),
    SetLibrary {
        library: PresetLibrary,
        rotation: Rotation,
    },
    SetLocked(bool),
    SetPresetDuration(f64),
    SetBeatSensitivity(f32),
    SetHardCut(bool),
    SetFps(u32),
    Pause,
    Resume,
}

pub struct EngineOptions {
    pub feed: Arc<rox_viz::AudioFeed>,
    pub library: PresetLibrary,
    pub preset: Option<PathBuf>,
    pub fps: u32,
    pub width: u32,
    pub height: u32,
}

pub(crate) struct Shared {
    pub(crate) seq: AtomicU64,
    pub(crate) readback_micros: AtomicU64,
    pub(crate) frame: Mutex<Option<Frame>>,
    pub(crate) status: Mutex<Status>,
    pub(crate) events: Mutex<Vec<Event>>,
}

impl Shared {
    fn new() -> Shared {
        Shared {
            seq: AtomicU64::new(0),
            readback_micros: AtomicU64::new(0),
            frame: Mutex::new(None),
            status: Mutex::new(Status::Starting),
            events: Mutex::new(Vec::new()),
        }
    }

    pub(crate) fn set_status(&self, status: Status) {
        *self.status.lock().unwrap() = status;
    }

    pub(crate) fn push_event(&self, event: Event) {
        self.push_events([event]);
    }

    pub(crate) fn push_events(&self, batch: impl IntoIterator<Item = Event>) {
        let mut events = self.events.lock().unwrap();

        if events.len() < 64 {
            events.extend(batch);
        }
    }
}

/// A wait at all avoids two GL contexts alive at once; a bound, because the quit path runs this on
/// the UI thread and a hung driver call must not hang the quit.
const STAND_DOWN: Duration = Duration::from_millis(400);

#[derive(Clone)]
pub struct Engine {
    inner: Arc<EngineInner>,
}

struct EngineInner {
    commands: Mutex<Option<Sender<Command>>>,
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
    finished: Receiver<()>,
}

impl Engine {
    pub fn spawn(options: EngineOptions) -> Engine {
        let shared = Arc::new(Shared::new());
        let (commands, receiver) = crossbeam_channel::unbounded();

        let worker_shared = Arc::clone(&shared);

        let (ran, finished) = crossbeam_channel::bounded::<()>(0);
        let worker = std::thread::Builder::new()
            .name("rox-milkdrop".to_string())
            .spawn(move || {
                let _ran = ran;
                worker::run(options, receiver, worker_shared);
            })
            .ok();

        if worker.is_none() {
            shared.set_status(Status::Failed(
                "rox could not start the Milkdrop render thread".to_string(),
            ));
        }

        Engine {
            inner: Arc::new(EngineInner {
                commands: Mutex::new(Some(commands)),
                shared,
                worker: Mutex::new(worker),
                finished,
            }),
        }
    }

    pub fn send(&self, command: Command) {
        if let Some(commands) = self.inner.commands.lock().unwrap().as_ref() {
            let _ = commands.send(command);
        }
    }

    pub fn stop(&self) {
        self.inner.commands.lock().unwrap().take();
    }

    pub fn wait(&self) -> bool {
        self.inner.wait()
    }

    pub fn frame_after(&self, after: u64) -> Option<Frame> {
        if self.inner.shared.seq.load(Ordering::Acquire) <= after {
            return None;
        }
        let frame = self.inner.shared.frame.lock().unwrap();
        let frame = frame.as_ref()?;
        if frame.seq <= after {
            return None;
        }
        Some(frame.clone())
    }

    /// The newest frame's number, 0 before the first is read back.
    pub fn seq(&self) -> u64 {
        self.inner.shared.seq.load(Ordering::Acquire)
    }

    pub fn last_readback_micros(&self) -> u64 {
        self.inner.shared.readback_micros.load(Ordering::Relaxed)
    }

    pub fn status(&self) -> Status {
        self.inner.shared.status.lock().unwrap().clone()
    }

    pub fn preset(&self) -> Option<PathBuf> {
        match self.status() {
            Status::Running { preset, .. } => preset,
            _ => None,
        }
    }

    pub fn take_events(&self) -> Vec<Event> {
        std::mem::take(&mut *self.inner.shared.events.lock().unwrap())
    }
}

impl EngineInner {
    /// Waits on `finished`, not the join: a join has no timeout.
    fn wait(&self) -> bool {
        !matches!(
            self.finished.recv_timeout(STAND_DOWN),
            Err(RecvTimeoutError::Timeout)
        )
    }
}

impl Drop for EngineInner {
    fn drop(&mut self) {
        self.commands.lock().unwrap().take();

        let Some(worker) = self.worker.lock().unwrap().take() else {
            return;
        };

        if self.wait() {
            let _ = worker.join();
            return;
        }

        log::warn!(
            "milkdrop engine did not stand down in {} ms; leaving its thread to the exit guard",
            STAND_DOWN.as_millis()
        );
    }
}
