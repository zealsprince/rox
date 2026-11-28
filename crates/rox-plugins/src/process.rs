//! Spawning a plugin and killing it with everything it started. A plugin
//! runs with the user's permissions, so the one thing the host owes the user
//! is that switching it off, or quitting rox, leaves nothing of it running.
//!
//! Unix puts the plugin in its own process group and signals the group.
//! Windows assigns it to a job object that kills everything in it when the
//! handle closes; a grandchild spawned between the spawn and the assignment
//! escapes, and the contract accepts that.

use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use crate::env;
#[cfg(target_os = "linux")]
use crate::sandbox;

/// Without it every plugin start pops a console window.
#[cfg(windows)]
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Longest stderr line kept; the rest of the line is dropped.
const STDERR_LINE: usize = 4096;

/// The last stderr lines a child's [`Process::last_words`] gives back, and
/// the most characters kept of each: enough for "program: not found" or a
/// stack trace's last line, never a page.
const LAST_LINES: usize = 2;
const LAST_LINE_MAX: usize = 200;

/// The end of a child's stderr, as its drain thread reads it.
#[derive(Default)]
struct Tail {
    lines: std::sync::Mutex<std::collections::VecDeque<String>>,
    /// The drain reached the end of the pipe.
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
    /// The lent handles' values inside the child, in lending order, on
    /// Windows only.
    handles: Vec<u64>,
    /// The socket a plugin with a host list listens on in its own network
    /// namespace, for its proxy to serve.
    #[cfg(target_os = "linux")]
    listener: Option<std::os::fd::OwnedFd>,
}

pub struct Pipes {
    pub stdin: ChildStdin,
    pub stdout: ChildStdout,
}

/// A handle rox lends a child, borrowed for the spawn.
#[cfg(unix)]
pub type Lent<'a> = std::os::fd::BorrowedFd<'a>;

/// A handle rox lends a child, borrowed for the spawn, with the rights the
/// child's copy gets. Never more than the child needs: a section lent for
/// frames is mapped and nothing else.
#[cfg(windows)]
#[derive(Clone, Copy)]
pub struct Lent<'a> {
    pub handle: std::os::windows::io::BorrowedHandle<'a>,
    pub access: u32,
}

/// What a child gets beside its three pipes.
pub enum Extra<'a> {
    /// Nothing, which is what a plugin gets: on Unix every fd past 2 is
    /// closed at exec.
    None,
    /// One handle: fd 3 on Unix, with every other fd closed at exec. On
    /// Windows a copy with the lent access is made in the child once it
    /// runs, and [`Process::handle`] says its value.
    Handle(Lent<'a>),
    /// Several, in order: fd 3, 4 and on up on Unix, with every fd past the
    /// last closed at exec. On Windows a copy of each, and
    /// [`Process::handles`] says their values in the same order.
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

/// Starts `command` in the plugin folder with its pipes attached, in the
/// environment [`env::prepare`] makes: PATH is the plugin's search path, so
/// what it runs resolves the way the Plugins page reported it.
pub fn spawn(id: &str, command: Command, dir: &Path) -> Result<(Process, Pipes), String> {
    spawn_with("plugin", id, command, dir, Extra::None)
}

/// [`spawn`], lending the child one more handle. `kind` leads the child's
/// log lines, its stderr included: `plugin` or `renderer`.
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

/// [`spawn_with`], confined by `profile` with Landlock's rules at `abi`
/// (ADR 38). Its caches, temp files and home point at the profile's cache
/// folder. When the sandbox can't be applied the child never runs, the
/// failure is noted with [`sandbox::note_failure`], and nothing is started
/// in its place.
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
    start(kind, id, command, dir, extra, Some((profile, abi)))
}

/// What confines a child: a profile and the Landlock ABI to build it at.
#[cfg(target_os = "linux")]
type Confine<'a> = Option<(&'a sandbox::Profile, u32)>;
#[cfg(not(target_os = "linux"))]
type Confine<'a> = Option<std::marker::PhantomData<&'a ()>>;

/// [`spawn_with`] once the environment is set.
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
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let lent = extra.lent();

    // Held until the spawn returns: the child dups them onto fd 3 and up.
    #[cfg(unix)]
    let _lent = match lent.as_slice() {
        [] => {
            unix::inherit_pipes_only(&mut command);
            Vec::new()
        }
        fds => unix::lend(&mut command, fds)?,
    };

    // After the lend closure, so the lent handles are in place first, and
    // the sandbox's own fds are numbered past where they land.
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
    #[cfg(not(target_os = "linux"))]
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

    // A host list's proxy listener, made in the child's own namespace. A
    // child that ran without sending one is a sandbox that didn't apply.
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
    let job = match job::Job::adopt(&child) {
        Ok(job) => Some(job),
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

    let (Some(stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        let _ = child.kill();
        return Err("could not attach to the plugin's pipes".into());
    };

    let tag = format!("{kind} {id}");
    let tail = std::sync::Arc::new(Tail::default());
    let drained = std::thread::Builder::new()
        .name(format!("{kind}-{id}-stderr"))
        .spawn({
            let tail = tail.clone();
            move || drain_stderr(&tag, stderr, &tail)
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
    };

    Ok((process, Pipes { stdin, stdout }))
}

#[cfg(unix)]
mod unix {
    use std::io;
    use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    /// The fd the first lent handle arrives as.
    pub const FD: RawFd = 3;

    /// Sets the child up to get `fds` as fd 3, 4 and on, and nothing past
    /// them. Answers copies of `fds` numbered above the last of those, to
    /// keep open until the spawn returns.
    ///
    /// The copies are what the child dups from. A handle that already sits
    /// where another lands would be overwritten by that dup, and one at 0 to
    /// 2 is overwritten by the pipes before `pre_exec` runs.
    pub fn lend(command: &mut Command, fds: &[BorrowedFd]) -> Result<Vec<OwnedFd>, String> {
        let count = RawFd::try_from(fds.len()).map_err(|_| "too many handles".to_string())?;
        let past = FD + count;

        let mut copies = Vec::with_capacity(fds.len());
        for fd in fds {
            // SAFETY: fcntl on a borrowed open fd; the result is a fresh fd
            // this function owns.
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

        // SAFETY: the closure runs in the forked child before exec and only
        // makes async-signal-safe calls: dup2, fcntl and close_range. It
        // reads `sources`, allocated before the fork, and allocates nothing.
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

    /// Sets the child up to keep its three pipes and nothing past them.
    pub fn inherit_pipes_only(command: &mut Command) {
        let limit = open_max();

        // SAFETY: the closure runs in the forked child before exec and only
        // makes async-signal-safe calls: fcntl and close_range.
        unsafe {
            command.pre_exec(move || {
                close_from(3, limit);
                Ok(())
            });
        }
    }

    /// rox holds its database, sockets and audio devices open, and a library
    /// rox links may open an fd without close-on-exec. Every fd from `first`
    /// up is marked so it closes at exec. Runs in the forked child, so only
    /// async-signal-safe calls.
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

    /// The highest fd number the walk in [`close_from`] tries, read here
    /// since getrlimit isn't on the async-signal-safe list.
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

/// Makes rox's end of a child's stdin refuse a write the pipe has no room
/// for, rather than wait on a child that stopped reading. A line of at most
/// `PIPE_BUF` bytes then goes whole or not at all.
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

/// Windows leaves the pipe blocking: `PIPE_NOWAIT` is a legacy mode on an
/// anonymous pipe, and nothing here has been compiled for Windows to try it.
#[cfg(windows)]
pub fn never_block(_stdin: &ChildStdin) -> io::Result<()> {
    Ok(())
}

/// `tag` is the child's kind and id, as its lines lead with them.
fn drain_stderr(tag: &str, stderr: impl Read, tail: &Tail) {
    let mut reader = BufReader::new(stderr);
    let mut line = Vec::new();

    loop {
        match read_line(&mut reader, &mut line, STDERR_LINE) {
            Ok(Line::End) | Err(_) => {
                tail.done.store(true, std::sync::atomic::Ordering::Release);
                return;
            }

            Ok(Line::Whole | Line::Clipped) => {
                // The Console shows these lines, so no direction character
                // from the package reorders what's around them.
                let text = crate::shown::plain(&String::from_utf8_lossy(&line), STDERR_LINE, false);
                if !text.is_empty() {
                    log::info!("{tag}: {text}");
                    tail.push(&text);
                }
            }
        }
    }
}

pub enum Line {
    Whole,
    /// Longer than the cap; `buf` holds the head and the rest was skipped.
    Clipped,
    End,
}

/// One line into `buf`, newline stripped, never holding more than `cap`
/// bytes however long the line runs.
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
        self.child.id()
    }

    /// The socket the proxy serves, once: a plugin with a host list listens
    /// on it in its own network namespace. None for any other child.
    #[cfg(target_os = "linux")]
    pub fn take_listener(&mut self) -> Option<std::os::fd::OwnedFd> {
        self.listener.take()
    }

    /// The first lent handle's value in the child on Windows. None on Unix,
    /// where it is always fd 3, and when nothing was lent.
    pub fn handle(&self) -> Option<u64> {
        self.handles.first().copied()
    }

    /// Every lent handle's value in the child on Windows, in lending order.
    /// Empty on Unix, where they are fd 3 and up.
    pub fn handles(&self) -> &[u64] {
        &self.handles
    }

    /// The last lines it wrote to stderr, cleaned by the one text filter and
    /// capped. Waits up to `within` for the drain to reach the end of the
    /// pipe, which it does once the child and anything holding its stderr
    /// are gone.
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

    /// True once it's gone, false if it's still running at the deadline.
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

    /// The plugin and everything it started. Safe to call twice.
    pub fn kill(&mut self) {
        #[cfg(unix)]
        {
            // `process_group(0)` made the plugin its group's leader, so its pid
            // is the group id. A child that re-grouped itself escapes, as it
            // would from any shell.
            let group = self.child.id() as libc::pid_t;

            // SAFETY: kill(2) on our own child's group; no memory is shared.
            unsafe {
                libc::kill(-group, libc::SIGKILL);
            }
        }

        #[cfg(windows)]
        {
            // Closing the last handle kills every process in the job.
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
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    pub struct Job(HANDLE);

    // SAFETY: a job handle is a kernel object reference, usable from any thread.
    unsafe impl Send for Job {}

    impl Job {
        pub fn adopt(child: &Child) -> Result<Job, String> {
            // SAFETY: plain Win32 calls on handles this function owns or borrows
            // from `child` for the duration of the call.
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() {
                    return Err(std::io::Error::last_os_error().to_string());
                }
                let job = Job(handle);

                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let set = SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    &limits as *const _ as *const core::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if set == 0 {
                    return Err(std::io::Error::last_os_error().to_string());
                }

                if AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE) == 0 {
                    return Err(std::io::Error::last_os_error().to_string());
                }

                Ok(job)
            }
        }
    }

    /// Copies `lent` into the running child with the lent access only, and
    /// answers the copy's value there. Nothing is inheritable: the copy
    /// lands in that one process.
    pub fn lend(child: &Child, lent: super::Lent) -> Result<u64, String> {
        use windows_sys::Win32::Foundation::DuplicateHandle;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;

        let mut copy: HANDLE = std::ptr::null_mut();

        // SAFETY: both process handles are live for the call, `lent` is a
        // borrowed open handle, and `copy` is written by the call. No
        // options: the access is the one asked for, not the source's.
        let done = unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                lent.handle.as_raw_handle() as HANDLE,
                child.as_raw_handle() as HANDLE,
                &mut copy,
                lent.access,
                0,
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
        let dir = std::env::temp_dir().join(format!("rox-plugins-env-{}", std::process::id()));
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

    /// The names and values `env` prints in a child started from `parent`
    /// with `escape`, ROX_RENDER_API set on the command as a renderer's is.
    #[cfg(unix)]
    fn child_env(tag: &str, parent: &[(&str, &str)], escape: &[&str]) -> Vec<(String, String)> {
        let dir = std::env::temp_dir().join(format!("rox-plugins-{tag}-{}", std::process::id()));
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

    /// What rox's own environment might hold beside the allowed names.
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

    /// Runs `script` under `sh` with `file` lent, and answers its stdout.
    #[cfg(unix)]
    fn lend_to(tag: &str, file: &std::fs::File, script: &str) -> String {
        use std::os::fd::AsFd;

        lend_with(tag, Extra::Handle(file.as_fd()), script)
    }

    #[cfg(unix)]
    fn lend_with(tag: &str, extra: Extra, script: &str) -> String {
        let dir =
            std::env::temp_dir().join(format!("rox-plugins-lend-{tag}-{}", std::process::id()));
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
    fn scratch_file(tag: &str, text: &str) -> (std::path::PathBuf, std::fs::File) {
        let path = std::env::temp_dir().join(format!("rox-plugins-{tag}-{}", std::process::id()));
        std::fs::write(&path, text).unwrap();
        let file = std::fs::File::open(&path).unwrap();

        (path, file)
    }

    #[cfg(unix)]
    #[test]
    fn the_extra_handle_arrives_as_fd_three() {
        let (path, file) = scratch_file("fd-three", "the frames\n");

        let out = lend_to("fd-three", &file, "cat <&3");
        let _ = std::fs::remove_file(&path);
        assert_eq!(out, "the frames\n");

        // Lent, not given: rox's own fd still reads.
        use std::io::{Seek, SeekFrom};
        let mut file = file;
        file.seek(SeekFrom::Start(0)).unwrap();
        let mut again = String::new();
        file.read_to_string(&mut again).unwrap();
        assert_eq!(again, "the frames\n");
    }

    /// An fd without close-on-exec, as a C dependency's open(2) leaves it,
    /// numbered well above 3 where a lent handle's dup2 can't hide it.
    #[cfg(unix)]
    fn careless_fd(tag: &str) -> (std::path::PathBuf, std::os::fd::OwnedFd) {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

        let (path, file) = scratch_file(tag, "secret\n");
        // SAFETY: F_DUPFD makes a fresh fd, close-on-exec clear, owned here.
        let held = unsafe {
            let raw = libc::fcntl(file.as_raw_fd(), libc::F_DUPFD, 64);
            assert!(raw >= 64);
            OwnedFd::from_raw_fd(raw)
        };

        (path, held)
    }

    /// A script listing the child's open fds up to `top`.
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
        let (lent_path, lent) = scratch_file("no-leak-lent", "frames\n");

        let top = raw.max(lent.as_raw_fd()) + 16;
        let out = lend_to("no-leak", &lent, &fd_probe(top));
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&lent_path);

        let open: Vec<i32> = out.split_whitespace().map(|n| n.parse().unwrap()).collect();
        // Seeing 3 is what shows the probe finds an open fd at all.
        assert_eq!(open, [0, 1, 2, 3], "the child holds {out:?}; {raw} leaked");

        drop(held);
    }

    #[cfg(unix)]
    #[test]
    fn two_handles_arrive_as_fd_three_and_four_and_nothing_else_does() {
        use std::os::fd::{AsFd, AsRawFd};

        let (path, held) = careless_fd("two-leak");
        let raw = held.as_raw_fd();
        let (frames_path, frames) = scratch_file("two-frames", "frames\n");
        let (cover_path, cover) = scratch_file("two-cover", "cover\n");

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

        let dir = std::env::temp_dir().join(format!("rox-plugins-plain-{}", std::process::id()));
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
