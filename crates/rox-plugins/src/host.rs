use std::collections::{HashMap, VecDeque};
use std::io::{BufReader, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::manifest::{self, Manifest};
use crate::process::{self, Line, Pipes, Process};
use crate::wire::{self, Inbound, Refused, Request};

pub const BACKOFF: [Duration; 4] = [
    Duration::from_secs(0),
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];

pub const CRASH_WINDOW: Duration = Duration::from_secs(10 * 60);

pub const STOPPED_AFTER_CRASHES: &str = "Stopped after repeated crashes";

#[derive(Clone, Copy, Debug)]
pub struct Timeouts {
    pub hello: Duration,
    pub listing: Duration,
    pub sync_first: Duration,
    pub open: Duration,
    pub read: Duration,
    pub cover: Duration,
    pub shutdown: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Timeouts {
            hello: Duration::from_secs(30),
            listing: Duration::from_secs(15),
            sync_first: Duration::from_secs(60),
            open: Duration::from_secs(20),
            read: Duration::from_secs(10),
            cover: Duration::from_secs(10),
            shutdown: Duration::from_secs(2),
        }
    }
}

pub struct HostConfig {
    pub dir: PathBuf,
    pub manifest: Manifest,
    pub config: Value,
    /// Outside its plugin folder, so nothing it writes changes its hash.
    pub data_dir: PathBuf,
    pub locale: String,
    pub timeouts: Timeouts,
    pub backoff: [Duration; 4],
    /// A start that can't be confined fails rather than run unconfined.
    #[cfg(any(target_os = "linux", windows))]
    pub confine: Option<(crate::sandbox::Profile, u32)>,
    #[cfg(any(target_os = "linux", windows))]
    pub net: Arc<dyn crate::proxy::Net>,
    /// The folders its card names, which it lists and opens through rox.
    pub files: Option<Arc<crate::files::Handover>>,
    /// A start that can't be confined fails rather than run unconfined.
    #[cfg(target_os = "macos")]
    pub confine: Option<crate::sandbox::Profile>,
    #[cfg(target_os = "macos")]
    pub net: Arc<dyn crate::proxy::Net>,
}

impl HostConfig {
    pub fn new(dir: PathBuf, manifest: Manifest, config: Value, data_dir: PathBuf) -> HostConfig {
        HostConfig {
            dir,
            manifest,
            config,
            data_dir,
            locale: String::new(),
            timeouts: Timeouts::default(),
            backoff: BACKOFF,
            #[cfg(any(target_os = "linux", windows))]
            confine: None,
            #[cfg(any(target_os = "linux", windows))]
            net: Arc::new(crate::proxy::System),
            files: None,
            #[cfg(target_os = "macos")]
            confine: None,
            #[cfg(target_os = "macos")]
            net: Arc::new(crate::proxy::System),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    Running,
    Stopped(String),
}

#[derive(Clone)]
pub struct Host(Arc<Shared>);

struct Shared {
    config: HostConfig,
    refusals: Arc<crate::hosts::Refusals>,
    life: Mutex<Life>,
    started: Condvar,
    next_id: AtomicU64,
}

struct Life {
    phase: Phase,
    crashes: VecDeque<Instant>,
}

enum Phase {
    Down,
    Starting,
    Up(Arc<Conn>),
    Stopped(String),
}

/// Answers to a plugin's own requests, queued and not yet written to its stdin. Past this rox
/// stops reading the plugin's requests until it reads its answers.
pub const ANSWERS_WAITING: usize = 16;

/// A line for the plugin's stdin. Whatever it holds is let go once the line is written.
struct Out {
    line: Vec<u8>,
    _held: Option<Held>,
}

impl From<Vec<u8>> for Out {
    fn from(line: Vec<u8>) -> Out {
        Out { line, _held: None }
    }
}

/// One queued answer, and the files slot its work took.
struct Held {
    waiting: Arc<Waiting>,
    _slot: Option<crate::files::Slot>,
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut count = self.waiting.count.lock().unwrap_or_else(|e| e.into_inner());
        *count -= 1;
        self.waiting.changed.notify_all();
    }
}

#[derive(Default)]
struct Waiting {
    count: Mutex<usize>,
    changed: Condvar,
}

impl Waiting {
    /// Blocks the reader while the plugin has ANSWERS_WAITING unread. A writer that ends drops
    /// what it held, so this never outlives the plugin's stdin.
    fn hold(self: &Arc<Self>) -> Held {
        let mut count = self.count.lock().unwrap_or_else(|e| e.into_inner());
        while *count >= ANSWERS_WAITING {
            count = self.changed.wait(count).unwrap_or_else(|e| e.into_inner());
        }
        *count += 1;

        Held {
            waiting: Arc::clone(self),
            _slot: None,
        }
    }
}

pub(crate) struct Conn {
    writer: Sender<Out>,
    answers: Arc<Waiting>,
    pending: Mutex<HashMap<u64, Sender<Result<Value, Refused>>>>,
    process: Mutex<Process>,
    dead: AtomicBool,
    #[cfg(any(target_os = "linux", windows))]
    proxy: Option<crate::proxy::Proxy>,
    #[cfg(target_os = "macos")]
    proxy: Option<crate::proxy::Proxy>,
}

pub struct Pending {
    rx: Receiver<Result<Value, Refused>>,
    id: u64,
    method: &'static str,
    sent: Instant,
    timeout: Duration,
    conn: Weak<Conn>,
}

impl Pending {
    pub fn wait(self) -> Result<Value, String> {
        self.answer().map_err(String::from)
    }

    /// [`Pending::wait`], with the link an error answer carried.
    pub fn answer(self) -> Result<Value, Refused> {
        if let Ok(result) = self.rx.try_recv() {
            return result;
        }

        let left = self.timeout.saturating_sub(self.sent.elapsed());

        match self.rx.recv_timeout(left) {
            Ok(result) => result,

            Err(RecvTimeoutError::Timeout) => {
                if let Some(conn) = self.conn.upgrade() {
                    conn.forget(self.id);
                }

                Err(format!(
                    "{} got no answer within {}s",
                    self.method,
                    self.timeout.as_secs_f32()
                )
                .into())
            }

            Err(RecvTimeoutError::Disconnected) => Err("the plugin exited".into()),
        }
    }

    pub fn sent(&self) -> Instant {
        self.sent
    }
}

impl Conn {
    fn forget(&self, id: u64) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.remove(&id);
        }
    }

    fn fail_all(&self, reason: &str) {
        let waiting: Vec<_> = match self.pending.lock() {
            Ok(mut pending) => pending.drain().collect(),
            Err(_) => return,
        };

        for (_, tx) in waiting {
            let _ = tx.send(Err(reason.into()));
        }
    }

    pub(crate) fn alive(&self) -> bool {
        !self.dead.load(Ordering::Acquire)
    }

    fn stop_proxy(&self) {
        #[cfg(any(target_os = "linux", windows))]
        if let Some(proxy) = &self.proxy {
            proxy.stop();
        }
        #[cfg(target_os = "macos")]
        if let Some(proxy) = &self.proxy {
            proxy.stop();
        }
    }
}

impl Host {
    pub fn new(config: HostConfig) -> Host {
        Host(Arc::new(Shared {
            config,
            refusals: Arc::default(),
            life: Mutex::new(Life {
                phase: Phase::Down,
                crashes: VecDeque::new(),
            }),
            started: Condvar::new(),
            next_id: AtomicU64::new(1),
        }))
    }

    pub fn id(&self) -> &str {
        &self.0.config.manifest.id
    }

    pub fn manifest(&self) -> &Manifest {
        &self.0.config.manifest
    }

    pub fn timeouts(&self) -> Timeouts {
        self.0.config.timeouts
    }

    pub fn refused(&self) -> Vec<crate::hosts::Refusal> {
        self.0.refusals.list()
    }

    pub fn status(&self) -> Status {
        let life = self.0.life.lock().unwrap();

        match &life.phase {
            Phase::Down => Status::Idle,
            Phase::Starting => Status::Running,
            Phase::Up(conn) if conn.alive() => Status::Running,
            Phase::Up(_) => Status::Idle,
            Phase::Stopped(reason) => Status::Stopped(reason.clone()),
        }
    }

    pub fn pid(&self) -> Option<u32> {
        let conn = self.current()?;
        let process = conn.process.lock().ok()?;

        Some(process.pid())
    }

    pub(crate) fn current(&self) -> Option<Arc<Conn>> {
        let life = self.0.life.lock().unwrap();

        match &life.phase {
            Phase::Up(conn) if conn.alive() => Some(Arc::clone(conn)),
            _ => None,
        }
    }

    pub fn ensure(&self) -> Result<(), String> {
        self.conn().map(|_| ())
    }

    pub(crate) fn conn(&self) -> Result<Arc<Conn>, String> {
        let mut life = self.0.life.lock().unwrap();

        loop {
            match &life.phase {
                Phase::Up(conn) if conn.alive() => return Ok(Arc::clone(conn)),

                Phase::Up(_) => life.phase = Phase::Down,

                Phase::Starting => life = self.0.started.wait(life).unwrap(),

                Phase::Stopped(reason) => return Err(reason.clone()),

                Phase::Down => break,
            }
        }

        let now = Instant::now();
        life.crashes
            .retain(|at| now.duration_since(*at) < CRASH_WINDOW);
        let backoff = self.0.config.backoff;
        let wait = match life.crashes.len() {
            0 => Duration::ZERO,
            n => backoff[(n - 1).min(backoff.len() - 1)],
        };

        life.phase = Phase::Starting;
        drop(life);

        if !wait.is_zero() {
            log::info!("plugin {}: restarting in {wait:?}", self.id());
            std::thread::sleep(wait);
        }

        let started = self.start();

        let mut life = self.0.life.lock().unwrap();
        let result = match (started, &life.phase) {
            (Ok(conn), Phase::Stopped(reason)) => {
                let reason = reason.clone();
                drop(life);
                self.hang_up(&conn);

                return Err(reason);
            }

            (Ok(conn), _) => {
                life.phase = Phase::Up(Arc::clone(&conn));
                Ok(conn)
            }

            (Err(e), Phase::Stopped(reason)) => Err(format!("{reason} ({e})")),

            (Err(e), _) => {
                // A plugin that can't start counts as a crash, so a broken one stops rather than
                // retry forever.
                Self::crashed(&mut life, self.id());
                Err(e)
            }
        };

        drop(life);
        self.0.started.notify_all();

        result
    }

    fn crashed(life: &mut Life, id: &str) {
        let now = Instant::now();
        life.crashes.push_back(now);
        life.crashes
            .retain(|at| now.duration_since(*at) < CRASH_WINDOW);

        life.phase = match life.crashes.len() > BACKOFF.len() {
            true => {
                log::warn!(
                    "plugin {id}: {} crashes in ten minutes, stopping it",
                    life.crashes.len()
                );
                Phase::Stopped(STOPPED_AFTER_CRASHES.into())
            }
            false => Phase::Down,
        };
    }

    /// Nothing else goes out before `hello` answers: every other caller waits in [`Host::conn`].
    fn start(&self) -> Result<Arc<Conn>, String> {
        let config = &self.0.config;
        let id = self.id().to_string();

        let command = manifest::entry_for(&config.manifest, &config.dir)?;
        let began = Instant::now();
        let (process, Pipes { stdin, stdout }) = self.spawn(&id, command)?;
        let spawned = began.elapsed();

        // Only the proxy changes the process.
        #[cfg(any(target_os = "linux", windows))]
        let mut process = process;

        #[cfg(any(target_os = "linux", windows))]
        let proxy = match self.serve_proxy(&id, &mut process) {
            Ok(proxy) => proxy,
            Err(e) => {
                process.kill();
                return Err(e);
            }
        };

        // On macOS the process carries the listener rox bound for it before the start.
        #[cfg(target_os = "macos")]
        let mut process = process;

        #[cfg(target_os = "macos")]
        let proxy = match self.serve_proxy(&id, &mut process) {
            Ok(proxy) => proxy,
            Err(e) => {
                process.kill();
                return Err(e);
            }
        };

        let (writer, lines) = mpsc::channel::<Out>();
        let conn = Arc::new(Conn {
            writer,
            answers: Arc::default(),
            pending: Mutex::new(HashMap::new()),
            process: Mutex::new(process),
            dead: AtomicBool::new(false),
            #[cfg(any(target_os = "linux", windows))]
            proxy,
            #[cfg(target_os = "macos")]
            proxy,
        });

        let tag = id.clone();
        std::thread::Builder::new()
            .name(format!("plugin-{id}-in"))
            .spawn(move || write_lines(&tag, stdin, lines))
            .map_err(|e| format!("could not start the writer: {e}"))?;

        let host = Arc::downgrade(&self.0);
        let reading = Arc::clone(&conn);
        let tag = id.clone();
        std::thread::Builder::new()
            .name(format!("plugin-{id}-out"))
            .spawn(move || read_answers(&tag, host, reading, stdout))
            .map_err(|e| format!("could not start the reader: {e}"))?;

        let mut params = json!({
            "api": config.manifest.api,
            "config": config.config,
            "data_dir": config.data_dir.to_string_lossy(),
            "platform": manifest::platform(),
            "features": wire::FEATURES,
        });
        // Offered only to a plugin with folders to hand over, so one without walks its own.
        if config.files.is_some()
            && let Some(features) = params["features"].as_array_mut()
        {
            features.push(json!(crate::files::FEATURE));
        }
        if !config.locale.is_empty() {
            params["locale"] = json!(config.locale);
        }
        let asked = Instant::now();
        let answer = std::fs::create_dir_all(&config.data_dir)
            .map_err(|e| format!("could not create {}: {e}", config.data_dir.display()))
            .and_then(|_| self.send_on(&conn, "hello", params, config.timeouts.hello))
            .and_then(Pending::wait);

        let hello: wire::Hello = match answer.and_then(wire::decode) {
            Ok(hello) => hello,
            Err(e) => {
                self.hang_up(&conn);
                return Err(format!("hello: {e}"));
            }
        };

        if !manifest::SUPPORTED_API.contains(&hello.api) {
            self.hang_up(&conn);
            return Err(format!("hello: the plugin speaks api {}", hello.api));
        }

        log::info!(
            "plugin {id}: {} {} up, spawned in {:.1} ms, hello answered in {:.1} ms",
            hello.name,
            hello.version,
            spawned.as_secs_f64() * 1000.0,
            asked.elapsed().as_secs_f64() * 1000.0
        );

        Ok(conn)
    }

    #[cfg(target_os = "linux")]
    fn spawn(&self, id: &str, command: std::process::Command) -> Result<(Process, Pipes), String> {
        let config = &self.0.config;
        let Some((profile, abi)) = &config.confine else {
            return process::spawn(id, command, &config.dir);
        };

        // A Landlock rule needs its folder to exist when the sandbox is built.
        std::fs::create_dir_all(&config.data_dir)
            .map_err(|e| format!("could not create {}: {e}", config.data_dir.display()))?;

        process::spawn_confined(
            "plugin",
            id,
            command,
            &config.dir,
            process::Extra::None,
            profile,
            *abi,
        )
    }

    /// The proxy is up before the start: the launcher is told where to reach it.
    #[cfg(windows)]
    fn spawn(&self, id: &str, command: std::process::Command) -> Result<(Process, Pipes), String> {
        let config = &self.0.config;
        let Some((profile, _)) = &config.confine else {
            return process::spawn(id, command, &config.dir);
        };

        std::fs::create_dir_all(&config.data_dir)
            .map_err(|e| format!("could not create {}: {e}", config.data_dir.display()))?;

        let proxy = match profile.hosts.is_empty() {
            true => None,
            false => {
                let listener = std::net::TcpListener::bind("127.0.0.1:0")
                    .map_err(|e| format!("could not start its proxy: {e}"))?;
                let proxy = crate::proxy::Proxy::serve(
                    &format!("plugin {id}"),
                    listener,
                    profile.hosts.clone(),
                    Arc::clone(&config.net),
                    Arc::clone(&self.0.refusals),
                )
                .map_err(|e| format!("could not start its proxy: {e}"))?;
                Some(proxy)
            }
        };

        process::spawn_confined(
            "plugin",
            id,
            command,
            &config.dir,
            process::Extra::None,
            profile,
            proxy,
        )
    }

    #[cfg(target_os = "macos")]
    fn spawn(&self, id: &str, command: std::process::Command) -> Result<(Process, Pipes), String> {
        let config = &self.0.config;
        let Some(profile) = &config.confine else {
            return process::spawn(id, command, &config.dir);
        };

        process::spawn_confined(
            "plugin",
            id,
            command,
            &config.dir,
            process::Extra::None,
            profile,
        )
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    fn spawn(&self, id: &str, command: std::process::Command) -> Result<(Process, Pipes), String> {
        process::spawn(id, command, &self.0.config.dir)
    }

    #[cfg(windows)]
    fn serve_proxy(
        &self,
        _id: &str,
        process: &mut Process,
    ) -> Result<Option<crate::proxy::Proxy>, String> {
        Ok(process.take_proxy())
    }

    #[cfg(target_os = "linux")]
    fn serve_proxy(
        &self,
        id: &str,
        process: &mut Process,
    ) -> Result<Option<crate::proxy::Proxy>, String> {
        let config = &self.0.config;
        let Some((profile, _)) = config.confine.as_ref().filter(|(p, _)| !p.hosts.is_empty())
        else {
            return Ok(None);
        };
        let listener = process
            .take_listener()
            .ok_or("the plugin's proxy has nothing to listen on")?;

        crate::proxy::Proxy::serve(
            &format!("plugin {id}"),
            listener,
            profile.hosts.clone(),
            Arc::clone(&config.net),
            Arc::clone(&self.0.refusals),
        )
        .map(Some)
        .map_err(|e| format!("could not start its proxy: {e}"))
    }

    #[cfg(target_os = "macos")]
    fn serve_proxy(
        &self,
        id: &str,
        process: &mut Process,
    ) -> Result<Option<crate::proxy::Proxy>, String> {
        let config = &self.0.config;
        let Some(profile) = config.confine.as_ref().filter(|p| !p.hosts.is_empty()) else {
            return Ok(None);
        };
        let listener = process
            .take_listener()
            .ok_or("the plugin's proxy has nothing to listen on")?;

        crate::proxy::Proxy::serve(
            &format!("plugin {id}"),
            listener,
            profile.hosts.clone(),
            Arc::clone(&config.net),
            Arc::clone(&self.0.refusals),
        )
        .map(Some)
        .map_err(|e| format!("could not start its proxy: {e}"))
    }

    pub(crate) fn send_on(
        &self,
        conn: &Arc<Conn>,
        method: &'static str,
        params: Value,
        timeout: Duration,
    ) -> Result<Pending, String> {
        if !conn.alive() {
            return Err("the plugin exited".into());
        }

        let id = self.0.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();

        conn.pending
            .lock()
            .map_err(|_| "the plugin's request table is poisoned")?
            .insert(id, tx);

        if conn
            .writer
            .send(Request::line(id, method, params).into())
            .is_err()
        {
            conn.forget(id);
            return Err("the plugin exited".into());
        }

        Ok(Pending {
            rx,
            id,
            method,
            sent: Instant::now(),
            timeout,
            conn: Arc::downgrade(conn),
        })
    }

    pub fn send(
        &self,
        method: &'static str,
        params: Value,
        timeout: Duration,
    ) -> Result<Pending, String> {
        let conn = self.conn()?;
        self.send_on(&conn, method, params, timeout)
    }

    pub fn call(
        &self,
        method: &'static str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        self.send(method, params, timeout)?.wait()
    }

    pub fn stop(&self, reason: &str) {
        let conn = {
            let mut life = self.0.life.lock().unwrap();
            let phase = std::mem::replace(&mut life.phase, Phase::Stopped(reason.to_string()));

            match phase {
                Phase::Up(conn) => Some(conn),
                _ => None,
            }
        };
        self.0.started.notify_all();

        if let Some(conn) = conn {
            let grace = self.timeouts().shutdown;
            let asked = self
                .send_on(&conn, "shutdown", Value::Null, grace)
                .and_then(Pending::wait);
            if let Err(e) = asked {
                log::info!("plugin {}: shutdown: {e}", self.id());
            }

            self.hang_up(&conn);
        }
    }

    pub fn hang_up_now(&self, reason: &str) {
        let conn = {
            let mut life = self.0.life.lock().unwrap();
            match std::mem::replace(&mut life.phase, Phase::Stopped(reason.to_string())) {
                Phase::Up(conn) => Some(conn),
                _ => None,
            }
        };
        self.0.started.notify_all();

        if let Some(conn) = conn {
            self.hang_up_within(&conn, Duration::ZERO);
        }
    }

    pub fn revive(&self) {
        let mut life = self.0.life.lock().unwrap();
        if matches!(life.phase, Phase::Stopped(_)) {
            life.phase = Phase::Down;
            life.crashes.clear();
        }
    }

    fn hang_up_within(&self, conn: &Arc<Conn>, grace: Duration) {
        conn.dead.store(true, Ordering::Release);
        conn.fail_all("the plugin stopped");
        conn.stop_proxy();

        if let Ok(mut process) = conn.process.lock() {
            if !grace.is_zero() {
                process.wait_for(grace);
            }
            process.kill();
        }
    }

    fn hang_up(&self, conn: &Arc<Conn>) {
        self.hang_up_within(conn, Duration::from_millis(200));
    }
}

fn write_lines(id: &str, mut stdin: std::process::ChildStdin, lines: Receiver<Out>) {
    for out in lines {
        let written = stdin.write_all(&out.line).and_then(|_| stdin.flush());
        if let Err(e) = written {
            log::debug!("plugin {id}: stdin closed: {e}");
            return;
        }
    }
}

/// The work goes to a thread of its own, so a slow drive never holds up the plugin's answers.
fn called(
    id: &str,
    host: &Weak<Shared>,
    conn: &Arc<Conn>,
    rid: Value,
    method: &str,
    params: &Value,
) {
    let held = conn.answers.hold();
    let reply = |result, held| {
        let _ = conn.writer.send(Out {
            line: wire::answer_line(&rid, result),
            _held: Some(held),
        });
    };

    let files = host.upgrade().and_then(|host| host.config.files.clone());
    let (Some(files), true) = (files, crate::files::is_ask(method)) else {
        return reply(Err(format!("rox doesn't answer {method}")), held);
    };

    let ask = match crate::files::parse(method, params) {
        Ok(ask) => ask,
        Err(why) => return reply(Err(why), held),
    };
    let Some(slot) = files.begin() else {
        return reply(
            Err(format!(
                "{} requests are waiting: wait for an answer before asking again",
                crate::files::IN_FLIGHT
            )),
            held,
        );
    };

    let pid = conn
        .process
        .lock()
        .map(|process| process.pid())
        .unwrap_or(0);
    let writer = conn.writer.clone();
    let tag = id.to_string();
    let rid_out = rid.clone();
    let spawned = std::thread::Builder::new()
        .name(format!("plugin-{id}-files"))
        .spawn(move || {
            let result = slot.handover().answer(&ask, pid);
            if let Err(why) = &result {
                log::debug!("plugin {tag}: {ask:?}: {why}");
            }

            // The slot stays taken until the plugin's stdin has the answer.
            let mut held = held;
            held._slot = Some(slot);
            let _ = writer.send(Out {
                line: wire::answer_line(&rid_out, result),
                _held: Some(held),
            });
        });
    if spawned.is_err() {
        let _ = conn
            .writer
            .send(wire::answer_line(&rid, Err("rox couldn't take the request".into())).into());
    }
}

fn read_answers(id: &str, host: Weak<Shared>, conn: Arc<Conn>, stdout: std::process::ChildStdout) {
    let mut reader = BufReader::new(stdout);
    let mut line = Vec::new();

    loop {
        match process::read_line(&mut reader, &mut line, wire::MAX_FRAME) {
            Ok(Line::Whole) if line.is_empty() => {}

            Ok(Line::Whole) => match wire::parse_line(&line) {
                Inbound::Answer { id: rid, result } => {
                    let waiting = conn.pending.lock().ok().and_then(|mut p| p.remove(&rid));
                    match waiting {
                        Some(tx) => {
                            let _ = tx.send(result);
                        }
                        None => log::debug!("plugin {id}: late or unknown answer to {rid}"),
                    }
                }

                Inbound::Call {
                    id: rid,
                    method,
                    params,
                } => called(id, &host, &conn, rid, &method, &params),

                Inbound::Junk(why) => log::warn!("plugin {id}: {why}"),
            },

            Ok(Line::Clipped) => {
                log::warn!(
                    "plugin {id}: dropped a frame over {} bytes",
                    wire::MAX_FRAME
                )
            }

            Ok(Line::End) | Err(_) => break,
        }
    }

    // The crash is filed before the connection reads as dead, so no caller restarts it uncounted.
    let expected = conn.dead.load(Ordering::Acquire);
    if !expected && let Some(host) = host.upgrade() {
        let mut life = host.life.lock().unwrap();
        if matches!(&life.phase, Phase::Up(up) if Arc::ptr_eq(up, &conn)) {
            log::warn!("plugin {id}: exited unexpectedly");
            Host::crashed(&mut life, id);
        }
    }

    conn.dead.store(true, Ordering::Release);
    conn.fail_all("the plugin exited");
    conn.stop_proxy();

    if let Ok(mut process) = conn.process.lock() {
        if process.wait_for(Duration::from_millis(500)) {
            log::debug!("plugin {id}: exit status {:?}", process.exited());
        }

        process.kill();
    }
}
