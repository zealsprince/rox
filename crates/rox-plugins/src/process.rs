use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use crate::env;
#[cfg(any(target_os = "linux", windows))]
use crate::sandbox;
#[cfg(target_os = "macos")]
use crate::sandbox;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{HELPER_ENV, MARK, helper_main, set_helper};

/// Without it every plugin start pops a console window.
#[cfg(windows)]
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The job and the lent handles have to be in place before the program can start one of its own,
/// since a child joins its parent's job and inherits its handles only as it's created.
#[cfg(windows)]
const CREATE_SUSPENDED: u32 = 0x0000_0004;

const STDERR_LINE: usize = 4096;

const LAST_LINES: usize = 2;
const LAST_LINE_MAX: usize = 200;

#[derive(Default)]
struct Tail {
    lines: std::sync::Mutex<std::collections::VecDeque<String>>,
    done: std::sync::atomic::AtomicBool,
}

impl Tail {
    fn push(&self, text: &str) {
        let line = crate::shown::plain(text, LAST_LINE_MAX, false);
        if line.is_empty() {
            return;
        }

        let mut lines = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        if lines.len() == LAST_LINES {
            lines.pop_front();
        }
        lines.push_back(line);
    }
}

pub struct Process {
    child: Child,
    tail: std::sync::Arc<Tail>,
    #[cfg(windows)]
    job: Option<job::Job>,
    handles: Vec<u64>,
    #[cfg(target_os = "linux")]
    listener: Option<std::os::fd::OwnedFd>,
    #[cfg(windows)]
    confined: Option<windows::Held>,
    #[cfg(windows)]
    proxy: Option<crate::proxy::Proxy>,
    #[cfg(target_os = "macos")]
    listener: Option<std::os::fd::OwnedFd>,
}

pub struct Pipes {
    pub stdin: ChildStdin,
    pub stdout: ChildStdout,
}

#[cfg(unix)]
pub type Lent<'a> = std::os::fd::BorrowedFd<'a>;

#[cfg(windows)]
#[derive(Clone, Copy)]
pub struct Lent<'a> {
    pub handle: std::os::windows::io::BorrowedHandle<'a>,
    pub access: u32,
}

pub enum Extra<'a> {
    None,
    Handle(Lent<'a>),
    Handles(Vec<Lent<'a>>),
}

impl<'a> Extra<'a> {
    fn lent(self) -> Vec<Lent<'a>> {
        match self {
            Extra::None => Vec::new(),
            Extra::Handle(lent) => vec![lent],
            Extra::Handles(lent) => lent,
        }
    }
}

pub fn spawn(id: &str, command: Command, dir: &Path) -> Result<(Process, Pipes), String> {
    spawn_with("plugin", id, command, dir, Extra::None)
}

pub fn spawn_with(
    kind: &'static str,
    id: &str,
    mut command: Command,
    dir: &Path,
    extra: Extra,
) -> Result<(Process, Pipes), String> {
    env::prepare(&mut command, Some(dir));
    start(kind, id, command, dir, extra, None)
}

/// When the sandbox can't be applied the child never runs, and nothing is started in its place.
#[cfg(target_os = "linux")]
pub fn spawn_confined(
    kind: &'static str,
    id: &str,
    mut command: Command,
    dir: &Path,
    extra: Extra,
    profile: &sandbox::Profile,
    abi: u32,
) -> Result<(Process, Pipes), String> {
    env::prepare(&mut command, Some(dir));
    profile.environment(&mut command)?;

    let (profile, short) = profile.narrow(&command, dir).map_err(|why| {
        format!(
            "rox couldn't ask Nix which store paths your programs are made of, so it needs your \
             approval again: {why}"
        )
    })?;
    if let Some(short) = &short {
        log::warn!("{kind} {id}: {short}");
    }

    let (process, pipes) = start(kind, id, command, dir, extra, Some((&profile, abi))).map_err(
        |why| match &short {
            Some(short) => format!("{why}. {short}"),
            None => why,
        },
    )?;
    if let Some(short) = &short {
        process.tail.push(short);
    }

    Ok((process, pipes))
}

/// The proxy is served before the start, since the launcher is told where its pipe is.
#[cfg(windows)]
pub fn spawn_confined(
    kind: &'static str,
    id: &str,
    mut command: Command,
    dir: &Path,
    extra: Extra,
    profile: &sandbox::Profile,
    proxy: Option<crate::proxy::Proxy>,
) -> Result<(Process, Pipes), String> {
    env::prepare(&mut command, Some(dir));
    profile.environment(&mut command)?;

    // Every part of it is the package's own, so a failure stops that package and no other.
    let at = proxy.as_ref().map(crate::proxy::Proxy::address);
    let launch = windows::Launch::prepare(profile, &mut command, at, &format!("{kind} {id}"))
        .map_err(|why| format!("the sandbox couldn't be applied: {why}"))?;

    let (mut process, pipes) = start(kind, id, command, dir, extra, Some(launch))?;
    process.proxy = proxy;

    Ok((process, pipes))
}

/// When the sandbox can't be applied the child never runs, and nothing is started in its place.
#[cfg(target_os = "macos")]
pub fn spawn_confined(
    kind: &'static str,
    id: &str,
    mut command: Command,
    dir: &Path,
    extra: Extra,
    profile: &sandbox::Profile,
) -> Result<(Process, Pipes), String> {
    // There's no network namespace to keep a listener in, so the proxy listens on a port of this
    // machine that rox picks for each start, and the profile lets the child reach that port alone.
    let listener = match profile.hosts.is_empty() {
        true => None,
        false => Some(
            std::net::TcpListener::bind(("127.0.0.1", 0))
                .map_err(|e| format!("could not listen for its proxy: {e}"))?,
        ),
    };
    let port = match &listener {
        Some(listener) => Some(
            listener
                .local_addr()
                .map_err(|e| format!("could not listen for its proxy: {e}"))?
                .port(),
        ),
        None => None,
    };
    let profile = match port {
        Some(port) => &profile.clone().listening(port),
        None => profile,
    };

    env::prepare(&mut command, Some(dir));
    profile.environment(&mut command)?;

    profile.check().map_err(|why| {
        sandbox::note_failure(&why);
        format!("the sandbox couldn't be applied: {why}")
    })?;

    // Before `start` hangs the lent fds on the command: a `pre_exec` can't be carried over to the
    // command sandbox-exec runs.
    let wrapped = profile.wrap(&command);
    log::info!(
        "{kind} {id}: sandboxed by Seatbelt: {}",
        profile.granted().join(", ")
    );

    let (mut process, pipes) = start(kind, id, wrapped, dir, extra, None)?;
    process.listener = listener.map(std::os::fd::OwnedFd::from);

    Ok((process, pipes))
}

#[cfg(target_os = "linux")]
type Confine<'a> = Option<(&'a sandbox::Profile, u32)>;
#[cfg(windows)]
type Confine<'a> = Option<windows::Launch>;
#[cfg(not(any(target_os = "linux", windows)))]
type Confine<'a> = Option<std::marker::PhantomData<&'a ()>>;

fn start(
    kind: &'static str,
    id: &str,
    mut command: Command,
    dir: &Path,
    extra: Extra,
    confine: Confine,
) -> Result<(Process, Pipes), String> {
    command
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
    }

    let lent = extra.lent();

    #[cfg(unix)]
    let _lent = match lent.as_slice() {
        [] => {
            unix::inherit_pipes_only(&mut command);
            Vec::new()
        }
        fds => unix::lend(&mut command, fds)?,
    };

    // After the lend closure, so the sandbox's own fds are numbered past where the lent ones land.
    #[cfg(target_os = "linux")]
    let sandbox = match confine {
        Some((profile, abi)) => {
            let past = unix::FD + lent.len() as std::os::fd::RawFd;
            let prepared = sandbox::prepare(profile, abi, past).inspect_err(|why| {
                sandbox::note_failure(why);
            })?;
            prepared.install(&mut command);
            Some(prepared)
        }
        None => None,
    };
    #[cfg(not(any(target_os = "linux", windows)))]
    let _ = confine;

    let spawned = command.spawn();

    #[cfg(target_os = "linux")]
    if spawned.is_err()
        && let Some(why) = sandbox.as_ref().and_then(sandbox::Prepared::failure)
    {
        match sandbox::Prepared::failed_network(&why) {
            true => sandbox::note_network_failure(&why),
            false => sandbox::note_failure(&why),
        }
        return Err(format!("the sandbox couldn't be applied: {why}"));
    }

    let mut child = spawned.map_err(|e| format!("could not start: {e}"))?;

    // A child that ran without sending its proxy listener is a sandbox that didn't apply.
    #[cfg(target_os = "linux")]
    let listener = match sandbox.as_ref() {
        Some(prepared) if confine.is_some_and(|(profile, _)| !profile.hosts.is_empty()) => {
            match prepared.listener() {
                Some(listener) => Some(listener),
                None => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("the sandbox couldn't be applied: no proxy listener".into());
                }
            }
        }
        _ => None,
    };

    #[cfg(target_os = "linux")]
    if let Some(sandbox) = &sandbox {
        log::info!(
            "{kind} {id}: sandboxed at Landlock ABI {}: {}",
            sandbox.abi(),
            sandbox.granted.join(", ")
        );
    }

    #[cfg(windows)]
    let job = match job::Job::adopt(&child, confine.is_some()) {
        Ok(job) => Some(job),
        // A confined package's desktop and window limits are on the job, so it never runs without.
        Err(e) if confine.is_some() => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("the sandbox couldn't be applied: no job: {e}"));
        }
        Err(e) => {
            log::warn!("{kind} {id}: no job object, its children may outlive it: {e}");
            None
        }
    };

    #[cfg(windows)]
    let mut handles = Vec::with_capacity(lent.len());
    #[cfg(windows)]
    for lent in &lent {
        match job::lend(&child, *lent) {
            Ok(value) => handles.push(value),
            Err(e) => {
                drop(job);
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("could not hand over the handle: {e}"));
            }
        }
    }
    #[cfg(unix)]
    let handles = Vec::new();

    #[cfg(windows)]
    if let Err(e) = job::resume(&child) {
        drop(job);
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("could not start: {e}"));
    }

    #[cfg(windows)]
    let (Some(mut stdin), Some(mut stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        let _ = child.kill();
        return Err("could not attach to the plugin's pipes".into());
    };
    #[cfg(not(windows))]
    let (Some(stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        let _ = child.kill();
        return Err("could not attach to the plugin's pipes".into());
    };

    #[cfg(windows)]
    let confined = match confine {
        Some(launch) => match launch.finish(dir, &handles, &mut stdin, &mut stdout) {
            Ok(held) => Some(held),
            Err(why) => {
                drop(job);
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("the sandbox couldn't be applied: {why}"));
            }
        },
        None => None,
    };

    let tag = format!("{kind} {id}");
    let tail = std::sync::Arc::new(Tail::default());
    #[cfg(target_os = "linux")]
    let narrowed =
        confine.is_some_and(|(profile, _)| !matches!(profile.store, sandbox::Store::Whole));
    #[cfg(not(target_os = "linux"))]
    let narrowed = false;
    let drained = std::thread::Builder::new()
        .name(format!("{kind}-{id}-stderr"))
        .spawn({
            let tail = tail.clone();
            move || drain_stderr(&tag, stderr, &tail, narrowed)
        });
    if let Err(e) = drained {
        log::warn!("{kind} {id}: stderr goes unread: {e}");
        tail.done.store(true, std::sync::atomic::Ordering::Release);
    }

    let process = Process {
        child,
        tail,
        #[cfg(windows)]
        job,
        handles,
        #[cfg(target_os = "linux")]
        listener,
        #[cfg(windows)]
        confined,
        #[cfg(windows)]
        proxy: None,
        #[cfg(target_os = "macos")]
        listener: None,
    };

    Ok((process, Pipes { stdin, stdout }))
}

#[cfg(unix)]
mod unix {
    use std::io;
    use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    pub const FD: RawFd = 3;

    /// A handle where another lands would be overwritten by that dup, and 0 to 2 by the pipes.
    pub fn lend(command: &mut Command, fds: &[BorrowedFd]) -> Result<Vec<OwnedFd>, String> {
        let count = RawFd::try_from(fds.len()).map_err(|_| "too many handles".to_string())?;
        let past = FD + count;

        let mut copies = Vec::with_capacity(fds.len());
        for fd in fds {
            // SAFETY: fcntl on a borrowed open fd; the result is a fresh fd this function owns.
            let copy = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_DUPFD_CLOEXEC, past) };
            if copy < 0 {
                return Err(format!(
                    "could not copy the handle: {}",
                    io::Error::last_os_error()
                ));
            }
            // SAFETY: `copy` was just opened and nothing else holds it.
            copies.push(unsafe { OwnedFd::from_raw_fd(copy) });
        }

        let sources: Vec<RawFd> = copies.iter().map(AsRawFd::as_raw_fd).collect();
        let limit = open_max();

        // SAFETY: the forked child makes only async-signal-safe calls on `sources`, allocated
        // before the fork.
        unsafe {
            command.pre_exec(move || {
                for (at, source) in (FD..).zip(&sources) {
                    // dup2 leaves the new fd without close-on-exec.
                    if libc::dup2(*source, at) < 0 {
                        return Err(io::Error::last_os_error());
                    }
                }

                close_from(past, limit);
                Ok(())
            });
        }

        Ok(copies)
    }

    pub fn inherit_pipes_only(command: &mut Command) {
        let limit = open_max();

        // SAFETY: the forked child makes only async-signal-safe calls: fcntl and close_range.
        unsafe {
            command.pre_exec(move || {
                close_from(3, limit);
                Ok(())
            });
        }
    }

    /// Marks every fd from `first` up close-on-exec: a linked library may open one without it.
    /// Runs in the forked child, so async-signal-safe calls only.
    unsafe fn close_from(first: RawFd, limit: RawFd) {
        // SAFETY: plain fd calls in the child; see the callers.
        unsafe {
            #[cfg(target_os = "linux")]
            {
                let marked = libc::syscall(
                    libc::SYS_close_range,
                    first as libc::c_uint,
                    libc::c_uint::MAX,
                    libc::CLOSE_RANGE_CLOEXEC,
                );
                if marked == 0 {
                    return;
                }
            }

            // Kernels before 5.11, and every other Unix.
            for fd in first..limit {
                let flags = libc::fcntl(fd, libc::F_GETFD);
                if flags >= 0 && flags & libc::FD_CLOEXEC == 0 {
                    libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC);
                }
            }
        }
    }

    /// Read here since getrlimit isn't on the async-signal-safe list.
    fn open_max() -> RawFd {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };

        // SAFETY: getrlimit writes the struct it's handed.
        let read = unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) };
        match read {
            0 => limit.rlim_cur.min(1 << 20) as RawFd,
            _ => 1024,
        }
    }
}

#[cfg(unix)]
pub fn never_block(stdin: &ChildStdin) -> io::Result<()> {
    use std::os::fd::AsRawFd;

    let fd = stdin.as_raw_fd();

    // SAFETY: fcntl on an fd `stdin` holds open for the call.
    let set = unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        flags >= 0 && libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) == 0
    };
    if !set {
        return Err(io::Error::last_os_error());
    }

    Ok(())
}

#[cfg(windows)]
pub fn never_block(_stdin: &ChildStdin) -> io::Result<()> {
    Ok(())
}

const STORE_HINT: &str = "The sandbox gives it only the store paths installed programs are made \
     of. Install what it needs, or name the program in its manifest.";

fn refused_store_path(line: &str) -> bool {
    line.contains("/nix/store/")
        && [
            "Permission denied",
            "PermissionError",
            "cannot open shared object file",
        ]
        .iter()
        .any(|sign| line.contains(sign))
}

fn drain_stderr(tag: &str, stderr: impl Read, tail: &Tail, mut narrowed: bool) {
    let mut reader = BufReader::new(stderr);
    let mut line = Vec::new();

    loop {
        match read_line(&mut reader, &mut line, STDERR_LINE) {
            Ok(Line::End) | Err(_) => {
                tail.done.store(true, std::sync::atomic::Ordering::Release);
                return;
            }

            Ok(Line::Whole | Line::Clipped) => {
                // The Console shows these lines, so no direction character from the package
                // reorders them.
                let text = crate::shown::plain(&String::from_utf8_lossy(&line), STDERR_LINE, false);
                if !text.is_empty() {
                    log::info!("{tag}: {text}");
                    tail.push(&text);
                }

                // Once is enough to say why, and a loop of refusals would fill the log.
                if narrowed && refused_store_path(&text) {
                    narrowed = false;
                    log::warn!("{tag}: {STORE_HINT}");
                    tail.push(STORE_HINT);
                }
            }
        }
    }
}

pub enum Line {
    Whole,
    Clipped,
    End,
}

pub fn read_line(reader: &mut impl BufRead, buf: &mut Vec<u8>, cap: usize) -> io::Result<Line> {
    buf.clear();
    let mut clipped = false;

    loop {
        let available = match reader.fill_buf() {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };

        if available.is_empty() {
            return Ok(match (buf.is_empty() && !clipped, clipped) {
                (true, _) => Line::End,
                (false, true) => Line::Clipped,
                (false, false) => Line::Whole,
            });
        }

        let (take, newline) = match available.iter().position(|b| *b == b'\n') {
            Some(at) => (at, true),
            None => (available.len(), false),
        };

        let room = cap.saturating_sub(buf.len());
        if take > room {
            clipped = true;
        }
        buf.extend_from_slice(&available[..take.min(room)]);
        reader.consume(take + usize::from(newline));

        if newline {
            return Ok(match clipped {
                true => Line::Clipped,
                false => Line::Whole,
            });
        }
    }
}

impl Process {
    pub fn pid(&self) -> u32 {
        #[cfg(windows)]
        if let Some(confined) = &self.confined {
            return confined.pid;
        }

        self.child.id()
    }

    #[cfg(windows)]
    pub fn take_proxy(&mut self) -> Option<crate::proxy::Proxy> {
        self.proxy.take()
    }

    #[cfg(target_os = "linux")]
    pub fn take_listener(&mut self) -> Option<std::os::fd::OwnedFd> {
        self.listener.take()
    }

    #[cfg(target_os = "macos")]
    pub fn take_listener(&mut self) -> Option<std::os::fd::OwnedFd> {
        self.listener.take()
    }

    pub fn handle(&self) -> Option<u64> {
        self.handles.first().copied()
    }

    pub fn handles(&self) -> &[u64] {
        &self.handles
    }

    pub fn last_words(&self, within: Duration) -> Vec<String> {
        let deadline = Instant::now() + within;
        while !self.tail.done.load(std::sync::atomic::Ordering::Acquire)
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(5));
        }

        let lines = self.tail.lines.lock().unwrap_or_else(|e| e.into_inner());
        lines.iter().cloned().collect()
    }

    pub fn exited(&mut self) -> Option<ExitStatus> {
        self.child.try_wait().ok().flatten()
    }

    pub fn wait_for(&mut self, within: Duration) -> bool {
        let deadline = Instant::now() + within;

        loop {
            if self.exited().is_some() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }

            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn kill(&mut self) {
        #[cfg(unix)]
        {
            // A child that re-grouped itself escapes, as it would from any shell.
            let group = self.child.id() as libc::pid_t;

            // SAFETY: kill(2) on our own child's group; no memory is shared.
            unsafe {
                libc::kill(-group, libc::SIGKILL);
            }
        }

        #[cfg(windows)]
        {
            self.job.take();
        }

        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(windows)]
mod job {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_UI_RESTRICTIONS,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicUIRestrictions,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };

    pub struct Job(HANDLE);

    // SAFETY: a job handle is a kernel object reference, usable from any thread.
    unsafe impl Send for Job {}

    impl Job {
        /// A confined job also can't reach the user's clipboard, windows, atoms or display
        /// settings, can't make a desktop, and a crash in it ends the process with no dialog.
        pub fn adopt(child: &Child, confined: bool) -> Result<Job, String> {
            // SAFETY: plain Win32 calls on handles this function owns or borrows from `child` for
            // the call.
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() {
                    return Err(std::io::Error::last_os_error().to_string());
                }
                let job = Job(handle);

                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if confined {
                    limits.BasicLimitInformation.LimitFlags |=
                        JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
                }
                let set = SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    &limits as *const _ as *const core::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if set == 0 {
                    return Err(std::io::Error::last_os_error().to_string());
                }

                if confined {
                    let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
                        UIRestrictionsClass: 0xFF,
                    };
                    let set = SetInformationJobObject(
                        job.0,
                        JobObjectBasicUIRestrictions,
                        &ui as *const _ as *const core::ffi::c_void,
                        std::mem::size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>() as u32,
                    );
                    if set == 0 {
                        return Err(std::io::Error::last_os_error().to_string());
                    }
                }

                if AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE) == 0 {
                    return Err(std::io::Error::last_os_error().to_string());
                }

                Ok(job)
            }
        }
    }

    /// Runs a child started suspended. The standard library keeps the main thread's handle to
    /// itself, so the thread is found by its process.
    pub fn resume(child: &Child) -> Result<(), String> {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
        };
        use windows_sys::Win32::System::Threading::{
            OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
        };

        let failed = || std::io::Error::last_os_error().to_string();

        // SAFETY: the snapshot and the thread handle are owned here and closed once, and `entry`
        // carries the size the calls check.
        unsafe {
            let threads = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if threads == INVALID_HANDLE_VALUE {
                return Err(failed());
            }
            let threads = OwnedHandle::from_raw_handle(threads.cast());

            let mut entry: THREADENTRY32 = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;

            let mut more = Thread32First(threads.as_raw_handle() as HANDLE, &mut entry);
            while more != 0 && entry.th32OwnerProcessID != child.id() {
                more = Thread32Next(threads.as_raw_handle() as HANDLE, &mut entry);
            }
            if more == 0 {
                return Err("its thread wasn't found".into());
            }

            let thread = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);
            if thread.is_null() {
                return Err(failed());
            }
            let thread = OwnedHandle::from_raw_handle(thread.cast());

            match ResumeThread(thread.as_raw_handle() as HANDLE) {
                u32::MAX => Err(failed()),
                _ => Ok(()),
            }
        }
    }

    /// Inheritable, as a lent fd is on Unix: a launcher, a `.cmd` or a venv's `python.exe` runs the
    /// real program as a child, which finds the block at the same value.
    pub fn lend(child: &Child, lent: super::Lent) -> Result<u64, String> {
        use windows_sys::Win32::Foundation::DuplicateHandle;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;

        let mut copy: HANDLE = std::ptr::null_mut();

        // SAFETY: both process handles are live, `lent` is open and `copy` is written by the call.
        // No options: the access is the one asked for, not the source's.
        let done = unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                lent.handle.as_raw_handle() as HANDLE,
                child.as_raw_handle() as HANDLE,
                &mut copy,
                lent.access,
                1,
                0,
            )
        };
        if done == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }

        Ok(copy as usize as u64)
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle came from CreateJobObjectW and is closed once.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

/// Run on Windows by hand: CI builds and tests on Linux.
#[cfg(all(test, windows))]
mod windows_tests {
    use std::io::Write;
    use std::os::windows::io::{AsHandle, FromRawHandle, OwnedHandle};

    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_READ, MapViewOfFile, PAGE_READWRITE,
    };

    use super::*;

    const BYTES: usize = 4096;

    fn section() -> OwnedHandle {
        // SAFETY: no file and no name, and the handle is owned from here.
        unsafe {
            let section = CreateFileMappingW(
                windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                BYTES as u32,
                std::ptr::null(),
            );
            assert!(!section.is_null(), "{}", io::Error::last_os_error());

            OwnedHandle::from_raw_handle(section.cast())
        }
    }

    /// The far end of the test below, run as a process of its own.
    #[test]
    #[ignore]
    fn maps_the_handle_on_stdin() {
        let mut line = String::new();
        io::stdin().read_line(&mut line).unwrap();
        let handle = line.trim().parse::<usize>().unwrap();

        // SAFETY: a map of a value that isn't a section here fails and returns null.
        let view = unsafe { MapViewOfFile(handle as _, FILE_MAP_READ, 0, 0, BYTES) };
        println!("mapped: {}", !view.Value.is_null());
    }

    #[test]
    fn a_program_a_wrapper_starts_can_map_what_was_lent() {
        let section = section();
        let dir = tempfile::tempdir().unwrap();
        let test = std::env::current_exe().unwrap();

        for wrapped in [false, true] {
            let mut command = match wrapped {
                true => Command::new("cmd.exe"),
                false => Command::new(&test),
            };
            if wrapped {
                command.arg("/C").arg(&test);
            }
            command.args([
                "--exact",
                "process::windows_tests::maps_the_handle_on_stdin",
                "--ignored",
                "--nocapture",
            ]);

            let lent = Lent {
                handle: section.as_handle(),
                access: FILE_MAP_READ,
            };
            let (process, mut pipes) =
                spawn_with("test", "wrapped", command, dir.path(), Extra::Handle(lent)).unwrap();
            writeln!(pipes.stdin, "{}", process.handle().unwrap()).unwrap();

            let mut said = String::new();
            pipes.stdout.read_to_string(&mut said).unwrap();
            assert!(said.contains("mapped: true"), "wrapped {wrapped}: {said}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(input: &[u8], cap: usize) -> Vec<(String, bool)> {
        let mut reader = BufReader::with_capacity(4, input);
        let mut buf = Vec::new();
        let mut out = Vec::new();

        loop {
            match read_line(&mut reader, &mut buf, cap).unwrap() {
                Line::End => return out,
                Line::Whole => out.push((String::from_utf8_lossy(&buf).into_owned(), false)),
                Line::Clipped => out.push((String::from_utf8_lossy(&buf).into_owned(), true)),
            }
        }
    }

    #[test]
    fn the_tail_keeps_the_last_lines_cleaned_and_capped() {
        let tail = Tail::default();
        drain_stderr(
            "renderer test",
            "first\nsecond\n\u{202E}third\n".as_bytes(),
            &tail,
            false,
        );
        tail.push(&"x".repeat(LAST_LINE_MAX * 2));

        let lines: Vec<String> = tail.lines.lock().unwrap().iter().cloned().collect();
        assert_eq!(lines.len(), LAST_LINES);
        assert_eq!(lines[0], "third", "a direction mark goes");
        assert!(lines[1].chars().count() <= LAST_LINE_MAX, "{}", lines[1]);
        assert!(tail.done.load(std::sync::atomic::Ordering::Acquire));
    }

    #[test]
    fn lines_split_on_newlines_across_small_buffers() {
        assert_eq!(
            lines(b"one\ntwo three\n\nlast", 64),
            vec![
                ("one".into(), false),
                ("two three".into(), false),
                ("".into(), false),
                ("last".into(), false),
            ]
        );
    }

    #[test]
    fn a_long_line_is_clipped_and_the_next_one_still_reads() {
        assert_eq!(
            lines(b"abcdefghij\nok\n", 4),
            vec![("abcd".into(), true), ("ok".into(), false)]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_plugin_gets_the_python_variables_and_its_bin_first_on_path() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-plugins-env-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg(r#"printf '%s\n%s\n%s\n' "$PYTHONUNBUFFERED" "$PYTHONUTF8" "$PATH""#);
        let (mut process, pipes) = spawn("env", command, &dir).unwrap();

        let mut out = String::new();
        let mut stdout = pipes.stdout;
        stdout.read_to_string(&mut out).unwrap();
        process.wait_for(Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&dir);

        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[..2], ["1", "1"], "{out}");

        let first = std::env::split_paths(lines[2]).next();
        assert_eq!(first, Some(dir.join("bin")), "{out}");
        assert_eq!(
            std::ffi::OsStr::new(lines[2]),
            crate::search::search_path(Some(&dir)),
            "the search path, whole"
        );
    }

    #[cfg(unix)]
    fn child_env(tag: &str, parent: &[(&str, &str)], escape: &[&str]) -> Vec<(String, String)> {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-plugins-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let mut command = Command::new("env");
        command.env("ROX_RENDER_API", "1");
        let parent = parent.iter().map(|(k, v)| (k.into(), v.into()));
        let escape: Vec<String> = escape.iter().map(|name| name.to_string()).collect();
        env::prepare_from(&mut command, Some(&dir), parent, &escape);

        let (mut process, pipes) = start("plugin", tag, command, &dir, Extra::None, None).unwrap();
        let mut out = String::new();
        let mut stdout = pipes.stdout;
        stdout.read_to_string(&mut out).unwrap();
        process.wait_for(Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&dir);

        let mut vars: Vec<(String, String)> = out
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        vars.sort();

        vars
    }

    #[cfg(unix)]
    const PARENT: &[(&str, &str)] = &[
        ("HOME", "/home/someone"),
        ("LANG", "de_DE.UTF-8"),
        ("LC_TIME", "en_DK.UTF-8"),
        ("SECRET_TOKEN", "hunter2"),
        ("AWS_SECRET_ACCESS_KEY", "key"),
        ("PYTHONPATH", "/somewhere/else"),
        ("ROX_PSEUDOLOCALE", "1"),
        ("RUST_BACKTRACE", "1"),
    ];

    #[cfg(unix)]
    #[test]
    fn a_package_sees_the_allowed_names_and_rox_additions_only() {
        let vars = child_env("env-exact", PARENT, &[]);
        let names: Vec<&str> = vars.iter().map(|(k, _)| k.as_str()).collect();

        assert_eq!(
            names,
            [
                "HOME",
                "LANG",
                "LC_TIME",
                "PATH",
                "PYTHONDONTWRITEBYTECODE",
                "PYTHONUNBUFFERED",
                "PYTHONUTF8",
                "ROX_RENDER_API",
            ],
            "{vars:?}"
        );
        assert!(vars.iter().all(|(_, v)| v != "hunter2"), "{vars:?}");
        assert!(vars.contains(&("HOME".into(), "/home/someone".into())));
    }

    #[cfg(unix)]
    #[test]
    fn the_escape_passes_a_named_variable() {
        let vars = child_env("env-escape", PARENT, &["RUST_BACKTRACE", "NOT_SET"]);

        assert!(
            vars.contains(&("RUST_BACKTRACE".into(), "1".into())),
            "{vars:?}"
        );
        assert!(
            !vars
                .iter()
                .any(|(k, _)| k == "NOT_SET" || k == "SECRET_TOKEN")
        );
    }

    #[cfg(unix)]
    fn lend_to(tag: &str, file: &std::fs::File, script: &str) -> String {
        use std::os::fd::AsFd;

        lend_with(tag, Extra::Handle(file.as_fd()), script)
    }

    #[cfg(unix)]
    fn lend_with(tag: &str, extra: Extra, script: &str) -> String {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-plugins-lend-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let mut command = Command::new("sh");
        command.arg("-c").arg(script);
        let (mut process, pipes) = spawn_with("renderer", tag, command, &dir, extra).unwrap();
        assert_eq!(process.handle(), None, "Unix names no handle: it's fd 3");
        assert!(process.handles().is_empty());

        let mut out = String::new();
        let mut stdout = pipes.stdout;
        stdout.read_to_string(&mut out).unwrap();
        process.wait_for(Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&dir);

        out
    }

    #[cfg(unix)]
    fn scratch_file(
        tmp: &tempfile::TempDir,
        tag: &str,
        text: &str,
    ) -> (std::path::PathBuf, std::fs::File) {
        let path = tmp
            .path()
            .join(format!("rox-plugins-{tag}-{}", std::process::id()));
        std::fs::write(&path, text).unwrap();
        let file = std::fs::File::open(&path).unwrap();

        (path, file)
    }

    #[cfg(unix)]
    #[test]
    fn the_extra_handle_arrives_as_fd_three() {
        let tmp = tempfile::tempdir().unwrap();
        let (path, file) = scratch_file(&tmp, "fd-three", "the frames\n");

        let out = lend_to("fd-three", &file, "cat <&3");
        let _ = std::fs::remove_file(&path);
        assert_eq!(out, "the frames\n");

        use std::io::{Seek, SeekFrom};
        let mut file = file;
        file.seek(SeekFrom::Start(0)).unwrap();
        let mut again = String::new();
        file.read_to_string(&mut again).unwrap();
        assert_eq!(again, "the frames\n");
    }

    #[cfg(unix)]
    fn careless_fd(tag: &str) -> (std::path::PathBuf, std::os::fd::OwnedFd) {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

        let tmp = tempfile::tempdir().unwrap();
        let (path, file) = scratch_file(&tmp, tag, "secret\n");
        // SAFETY: F_DUPFD makes a fresh fd, close-on-exec clear, owned here.
        let held = unsafe {
            let raw = libc::fcntl(file.as_raw_fd(), libc::F_DUPFD, 64);
            assert!(raw >= 64);
            OwnedFd::from_raw_fd(raw)
        };

        (path, held)
    }

    #[cfg(unix)]
    fn fd_probe(top: i32) -> String {
        format!(
            r#"n=0; while [ $n -le {top} ]; do [ -e /dev/fd/$n ] && printf '%s ' $n; n=$((n+1)); done"#
        )
    }

    #[cfg(unix)]
    #[test]
    fn no_other_fd_is_inherited() {
        use std::os::fd::AsRawFd;

        let (path, held) = careless_fd("no-leak");
        let raw = held.as_raw_fd();
        let tmp = tempfile::tempdir().unwrap();
        let (lent_path, lent) = scratch_file(&tmp, "no-leak-lent", "frames\n");

        let top = raw.max(lent.as_raw_fd()) + 16;
        let out = lend_to("no-leak", &lent, &fd_probe(top));
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&lent_path);

        let open: Vec<i32> = out.split_whitespace().map(|n| n.parse().unwrap()).collect();

        assert_eq!(open, [0, 1, 2, 3], "the child holds {out:?}; {raw} leaked");

        drop(held);
    }

    #[cfg(unix)]
    #[test]
    fn two_handles_arrive_as_fd_three_and_four_and_nothing_else_does() {
        use std::os::fd::{AsFd, AsRawFd};

        let (path, held) = careless_fd("two-leak");
        let raw = held.as_raw_fd();
        let tmp = tempfile::tempdir().unwrap();
        let (frames_path, frames) = scratch_file(&tmp, "two-frames", "frames\n");
        let (cover_path, cover) = scratch_file(&tmp, "two-cover", "cover\n");

        let top = raw.max(frames.as_raw_fd()).max(cover.as_raw_fd()) + 16;
        let script = format!("cat <&3; cat <&4; {}", fd_probe(top));
        let extra = Extra::Handles(vec![frames.as_fd(), cover.as_fd()]);
        let out = lend_with("two", extra, &script);
        for path in [&path, &frames_path, &cover_path] {
            let _ = std::fs::remove_file(path);
        }

        let (read, probed) = out.split_at(out.rfind('\n').unwrap() + 1);
        assert_eq!(read, "frames\ncover\n", "each in its own place, in order");

        let open: Vec<i32> = probed
            .split_whitespace()
            .map(|n| n.parse().unwrap())
            .collect();
        assert_eq!(
            open,
            [0, 1, 2, 3, 4],
            "the child holds {probed:?}; {raw} leaked"
        );

        drop(held);
    }

    #[cfg(unix)]
    #[test]
    fn a_plugin_inherits_only_its_pipes() {
        use std::os::fd::AsRawFd;

        let (path, held) = careless_fd("plain-no-leak");
        let raw = held.as_raw_fd();

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-plugins-plain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let mut command = Command::new("sh");
        command.arg("-c").arg(fd_probe(raw + 16));
        let (mut process, pipes) = spawn("plain-no-leak", command, &dir).unwrap();

        let mut out = String::new();
        let mut stdout = pipes.stdout;
        stdout.read_to_string(&mut out).unwrap();
        process.wait_for(Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&path);

        let open: Vec<i32> = out.split_whitespace().map(|n| n.parse().unwrap()).collect();
        assert_eq!(open, [0, 1, 2], "the plugin holds {out:?}; {raw} leaked");

        drop(held);
    }
}
