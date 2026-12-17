//! Starting a package in its AppContainer. The standard library can't give a child a container or
//! a desktop, so rox starts its own binary as a launcher in the package's job, hands it the pipes
//! and the lent handles, and the launcher starts the package with them. The launcher waits for it
//! and exits with its code, so rox watches one process either way.

use std::ffi::{OsStr, OsString, c_void};
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation,
};
use windows_sys::Win32::Security::Isolation::DeriveAppContainerSidFromAppContainerName;
use windows_sys::Win32::Security::{FreeSid, PSID, SECURITY_CAPABILITIES, SID_AND_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::Diagnostics::Debug::{
    SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
    DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE,
    InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
    PROCESS_INFORMATION, ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess,
    UpdateProcThreadAttribute, WaitForSingleObject,
};

use crate::sandbox::windows::{self as sandbox, Desktop, Granted, Profile, Relay};

/// Starts every line the launcher and the forwarder say to rox.
pub const MARK: &str = "rox-sandbox";

/// Set on the launcher's environment, and never passed on to the package.
pub const HELPER_ENV: &str = "ROX_SANDBOX_HELPER";

/// internetClient, and privateNetworkClientServer for the user's own network.
const NETWORK: &[&str] = &["S-1-15-3-1", "S-1-15-3-3"];

static HELPER: OnceLock<(PathBuf, Vec<OsString>)> = OnceLock::new();

/// The program that runs as the launcher and the forwarder: rox's own binary, or a test binary
/// that runs [`helper_main`] when started with these arguments.
pub fn set_helper(program: PathBuf, args: Vec<OsString>) {
    let _ = HELPER.set((program, args));
}

fn helper() -> Result<(PathBuf, Vec<OsString>), String> {
    if let Some(set) = HELPER.get() {
        return Ok(set.clone());
    }

    let program = std::env::current_exe().map_err(|e| format!("rox's own program: {e}"))?;
    Ok((program, Vec::new()))
}

/// What a confined process holds on to until it ends.
pub(crate) struct Held {
    pub(crate) pid: u32,
    _desktop: Desktop,
    _relay: Option<Relay>,
    _granted: Granted,
}

/// The parts of a start that have to be in place before the launcher runs.
pub(crate) struct Launch {
    profile: Profile,
    sid: String,
    desktop: Desktop,
    relay: Option<Relay>,
    granted: Granted,
    program: PathBuf,
    args: Vec<OsString>,
}

#[derive(serde::Deserialize, serde::Serialize)]
struct Spec {
    program: PathBuf,
    line: String,
    dir: PathBuf,
    container: String,
    network: bool,
    desktop: String,
    handles: Vec<u64>,
    forward: Option<Forward>,
}

#[derive(serde::Deserialize, serde::Serialize)]
struct Forward {
    pipe: String,
    program: PathBuf,
    line: String,
}

impl Launch {
    /// Grants first: a file that lands in the package's folders after this keeps the permissions
    /// it came with.
    pub(crate) fn prepare(
        profile: &Profile,
        command: &mut Command,
        proxy: Option<std::net::SocketAddr>,
        tag: &str,
    ) -> Result<Launch, String> {
        let (helper, helper_args) = helper()?;
        let sid = sandbox::container(&profile.name)?;

        let mut profile = profile.clone();
        if !profile.hosts.is_empty() && !sandbox::system(&helper) {
            profile.run.push(helper.clone());
        }

        let granted = sandbox::grant(&profile, &sid)?;
        let desktop = Desktop::new(&sid)?;
        let relay = match (proxy, profile.hosts.is_empty()) {
            (Some(at), false) => Some(Relay::start(&sid, at, tag)?),
            _ => None,
        };

        let program = PathBuf::from(command.get_program());
        let args: Vec<OsString> = command.get_args().map(OsStr::to_os_string).collect();

        let envs: Vec<(OsString, Option<OsString>)> = command
            .get_envs()
            .map(|(name, value)| (name.to_os_string(), value.map(OsStr::to_os_string)))
            .collect();
        let mut launcher = Command::new(&helper);
        launcher.args(&helper_args).env_clear();
        for (name, value) in envs {
            if let Some(value) = value {
                launcher.env(name, value);
            }
        }
        launcher.env(HELPER_ENV, "launch");
        *command = launcher;

        Ok(Launch {
            profile,
            sid,
            desktop,
            relay,
            granted,
            program,
            args,
        })
    }

    /// Sends the launcher what to start and waits for it to say it's running.
    pub(crate) fn finish(
        self,
        dir: &Path,
        handles: &[u64],
        stdin: &mut ChildStdin,
        stdout: &mut ChildStdout,
    ) -> Result<Held, String> {
        let forward = match &self.relay {
            Some(relay) => {
                let (program, args) = helper()?;
                Some(Forward {
                    pipe: relay.name.clone(),
                    line: command_line(&program, &args),
                    program,
                })
            }
            None => None,
        };

        let spec = Spec {
            line: command_line(&self.program, &self.args),
            program: self.program.clone(),
            dir: dir.to_path_buf(),
            container: self.profile.name.clone(),
            network: self.profile.network,
            desktop: self.desktop.path(),
            handles: handles.to_vec(),
            forward,
        };
        let mut line = serde_json::to_vec(&spec).map_err(|e| e.to_string())?;
        line.push(b'\n');
        stdin
            .write_all(&line)
            .and_then(|()| stdin.flush())
            .map_err(|e| format!("the launcher: {e}"))?;

        let said = marked(stdout).map_err(|e| format!("the launcher: {e}"))?;
        let pid = match said.split_once(' ') {
            Some(("ok", pid)) => pid.trim().parse().unwrap_or_default(),
            Some(("failed", why)) => return Err(why.to_string()),
            _ => return Err(format!("the launcher said {said:?}")),
        };

        log::info!(
            "sandbox: {} runs in its container as {}, {}",
            self.profile.name,
            self.sid,
            self.profile
                .grants()
                .iter()
                .map(|(path, rights)| format!("{rights:?} {}", path.display()))
                .collect::<Vec<_>>()
                .join(", ")
        );

        Ok(Held {
            pid,
            _desktop: self.desktop,
            _relay: self.relay,
            _granted: self.granted,
        })
    }
}

/// The first line that starts with the mark, past whatever the helper printed before it. Read a
/// byte at a time, so nothing of the package's own output is taken.
fn marked(from: &mut impl Read) -> io::Result<String> {
    let prefix = format!("{MARK} ");
    let mut line = Vec::new();
    let mut byte = [0u8; 1];

    loop {
        if from.read(&mut byte)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if byte[0] != b'\n' {
            if line.len() < 4096 {
                line.push(byte[0]);
            }
            continue;
        }

        let text = String::from_utf8_lossy(&line).trim_end().to_string();
        line.clear();
        if let Some(rest) = text.strip_prefix(&prefix) {
            return Ok(rest.to_string());
        }
    }
}

/// The quoting the C runtime and `CommandLineToArgvW` read back as the same arguments.
fn command_line(program: &Path, args: &[OsString]) -> String {
    let mut line = quote(&program.to_string_lossy());
    for arg in args {
        line.push(' ');
        line.push_str(&quote(&arg.to_string_lossy()));
    }
    line
}

fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return arg.to_string();
    }

    let mut out = String::from('"');
    let mut slashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                out.push('"');
                slashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', slashes));
                out.push(c);
                slashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

// ── The helper's side ──

/// rox's binary checks this before anything else. `None` when it wasn't started as a helper.
pub fn helper_main() -> Option<i32> {
    let role = std::env::var(HELPER_ENV).ok()?;

    Some(match role.split_once(':') {
        Some(("forward", pipe)) => sandbox::forward(pipe, &mut io::stdout()),
        _ if role == "launch" => launch(),
        _ => 2,
    })
}

fn say(text: &str) {
    let line = format!("{MARK} {text}\n");

    // SAFETY: the std handle is the launcher's own; the buffer outlives the call.
    unsafe {
        let mut written = 0u32;
        WriteFile(
            GetStdHandle(STD_OUTPUT_HANDLE),
            line.as_ptr(),
            line.len() as u32,
            &mut written,
            std::ptr::null_mut(),
        );
    }
}

/// Unbuffered, so nothing past the spec's line is taken from what's meant for the package.
fn spec_line() -> Result<Spec, String> {
    let mut line = Vec::new();
    let mut byte = 0u8;

    loop {
        let mut read = 0u32;

        // SAFETY: one byte into a live buffer from the launcher's own stdin.
        let ok = unsafe {
            ReadFile(
                GetStdHandle(STD_INPUT_HANDLE),
                &mut byte,
                1,
                &mut read,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 || read == 0 {
            return Err("no spec".into());
        }
        if byte == b'\n' {
            break;
        }
        line.push(byte);
    }

    serde_json::from_slice(&line).map_err(|e| format!("spec: {e}"))
}

fn launch() -> i32 {
    // Inherited by the package: a crash or a missing disk shows no dialog on the user's desktop.
    // SAFETY: plain flag setters.
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    }

    let spec = match spec_line() {
        Ok(spec) => spec,
        Err(why) => {
            say(&format!("failed {why}"));
            return 1;
        }
    };

    match run(&spec) {
        Ok(code) => code,
        Err(why) => {
            say(&format!("failed {why}"));
            1
        }
    }
}

fn run(spec: &Spec) -> Result<i32, String> {
    let sid = ContainerSid::of(&spec.container)?;
    let capabilities: Vec<Capability> = match spec.network {
        true => NETWORK
            .iter()
            .map(|sid| Capability::parse(sid))
            .collect::<Result<_, _>>()?,
        false => Vec::new(),
    };

    let mut env: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(name, _)| !name.eq_ignore_ascii_case(HELPER_ENV))
        .collect();

    let forwarder = match &spec.forward {
        Some(forward) => {
            let (process, port) = start_forwarder(forward, &spec.dir, &sid, &spec.desktop)?;
            let url = format!("http://127.0.0.1:{port}");
            env.retain(|(name, _)| {
                !["NO_PROXY", "no_proxy"]
                    .iter()
                    .any(|drop| name.eq_ignore_ascii_case(drop))
            });
            for name in [
                "HTTPS_PROXY",
                "https_proxy",
                "HTTP_PROXY",
                "http_proxy",
                "ALL_PROXY",
                "all_proxy",
                "ROX_PROXY",
            ] {
                env.push((name.into(), url.clone().into()));
            }
            env.push(("NODE_USE_ENV_PROXY".into(), "1".into()));
            Some(process)
        }
        None => None,
    };

    // SAFETY: the launcher's own std handles.
    let std = unsafe {
        [
            GetStdHandle(STD_INPUT_HANDLE),
            GetStdHandle(STD_OUTPUT_HANDLE),
            GetStdHandle(STD_ERROR_HANDLE),
        ]
    };
    let mut inherit: Vec<HANDLE> = std.to_vec();
    inherit.extend(spec.handles.iter().map(|value| *value as usize as HANDLE));

    let child = create(
        &spec.program,
        &spec.line,
        &spec.dir,
        Some(&env),
        &sid,
        &capabilities,
        &spec.desktop,
        std,
        &inherit,
    )?;

    say(&format!("ok {}", child.pid));

    // SAFETY: the thread and process handles are the ones CreateProcessW returned, owned by
    // `child`; the std handles are closed once, after the package has its own.
    unsafe {
        ResumeThread(child.thread.as_raw_handle() as HANDLE);
        for handle in std {
            CloseHandle(handle);
        }

        WaitForSingleObject(child.process.as_raw_handle() as HANDLE, INFINITE);
        let mut code = 1u32;
        GetExitCodeProcess(child.process.as_raw_handle() as HANDLE, &mut code);

        if let Some(forwarder) = forwarder {
            TerminateProcess(forwarder.process.as_raw_handle() as HANDLE, 0);
        }

        Ok(code as i32)
    }
}

/// The forwarder runs in the same container, which is the only place its listener is reachable
/// from. It says the port it took on a pipe of its own.
fn start_forwarder(
    forward: &Forward,
    dir: &Path,
    sid: &ContainerSid,
    desktop: &str,
) -> Result<(Started, u16), String> {
    let mut read: HANDLE = std::ptr::null_mut();
    let mut write: HANDLE = std::ptr::null_mut();

    // SAFETY: both ends are owned below.
    let made = unsafe { CreatePipe(&mut read, &mut write, std::ptr::null(), 0) };
    if made == 0 {
        return Err(format!(
            "the forwarder's pipe: {}",
            io::Error::last_os_error()
        ));
    }
    // SAFETY: just made, owned nowhere else.
    let (read, write) = unsafe {
        (
            OwnedHandle::from_raw_handle(read.cast()),
            OwnedHandle::from_raw_handle(write.cast()),
        )
    };

    let mut env: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(name, _)| !name.eq_ignore_ascii_case(HELPER_ENV))
        .collect();
    env.push((
        HELPER_ENV.into(),
        format!("forward:{}", forward.pipe).into(),
    ));

    let out = write.as_raw_handle() as HANDLE;
    let started = create(
        &forward.program,
        &forward.line,
        dir,
        Some(&env),
        sid,
        &[],
        desktop,
        [std::ptr::null_mut(), out, std::ptr::null_mut()],
        &[out],
    )?;
    drop(write);

    // SAFETY: the forwarder was made suspended and this is its thread.
    unsafe {
        ResumeThread(started.thread.as_raw_handle() as HANDLE);
    }

    let mut said = std::fs::File::from(read);
    let port = marked(&mut said)
        .map_err(|e| format!("the forwarder: {e}"))
        .and_then(|line| match line.split_once(' ') {
            Some(("port", port)) => port.trim().parse::<u16>().map_err(|e| e.to_string()),
            _ => Err(format!("the forwarder said {line:?}")),
        });
    let port = match port {
        Ok(port) => port,
        Err(why) => {
            // SAFETY: the forwarder's own handle.
            unsafe {
                TerminateProcess(started.process.as_raw_handle() as HANDLE, 1);
            }
            return Err(why);
        }
    };

    Ok((started, port))
}

struct Started {
    pid: u32,
    process: OwnedHandle,
    thread: OwnedHandle,
}

struct ContainerSid(PSID);

impl ContainerSid {
    fn of(name: &str) -> Result<ContainerSid, String> {
        let mut sid: PSID = std::ptr::null_mut();

        // SAFETY: the name is NUL-terminated; the SID is freed on drop.
        let derived = unsafe {
            DeriveAppContainerSidFromAppContainerName(sandbox::wide(name).as_ptr(), &mut sid)
        };
        if derived != 0 {
            return Err(format!("its container: {derived:#x}"));
        }

        Ok(ContainerSid(sid))
    }
}

impl Drop for ContainerSid {
    fn drop(&mut self) {
        // SAFETY: the SID came from DeriveAppContainerSidFromAppContainerName, freed once.
        unsafe {
            FreeSid(self.0);
        }
    }
}

struct Capability(sandbox::Sid);

impl Capability {
    fn parse(text: &str) -> Result<Capability, String> {
        sandbox::Sid::parse(text).map(Capability)
    }
}

/// CreateProcessW in the container, suspended, with only `inherit` passed down.
#[allow(clippy::too_many_arguments)]
fn create(
    program: &Path,
    line: &str,
    dir: &Path,
    env: Option<&[(OsString, OsString)]>,
    sid: &ContainerSid,
    capabilities: &[Capability],
    desktop: &str,
    std: [HANDLE; 3],
    inherit: &[HANDLE],
) -> Result<Started, String> {
    let mut list: Vec<HANDLE> = Vec::new();
    for handle in inherit {
        if handle.is_null() || list.contains(handle) {
            continue;
        }

        // SAFETY: a handle this process holds; only its inherit flag changes.
        unsafe {
            SetHandleInformation(*handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
        }
        list.push(*handle);
    }

    let mut caps: Vec<SID_AND_ATTRIBUTES> = capabilities
        .iter()
        .map(|cap| SID_AND_ATTRIBUTES {
            Sid: cap.0.raw(),
            Attributes: 4,
        })
        .collect();
    let security = SECURITY_CAPABILITIES {
        AppContainerSid: sid.0,
        Capabilities: if caps.is_empty() {
            std::ptr::null_mut()
        } else {
            caps.as_mut_ptr()
        },
        CapabilityCount: caps.len() as u32,
        Reserved: 0,
    };

    let mut block: Vec<u16> = Vec::new();
    if let Some(env) = env {
        for (name, value) in env {
            block.extend(name.encode_wide());
            block.push(b'=' as u16);
            block.extend(value.encode_wide());
            block.push(0);
        }
        block.push(0);
    }

    let program = sandbox::wide(program);
    let mut line = sandbox::wide(line);
    let dir = sandbox::wide(dir);
    let mut desktop = sandbox::wide(desktop);

    // SAFETY: the attribute list is sized by the first call and freed below; every pointer it
    // holds (the handle list, the capabilities) lives until CreateProcessW returns.
    unsafe {
        let mut size = 0usize;
        InitializeProcThreadAttributeList(std::ptr::null_mut(), 2, 0, &mut size);
        let mut storage = vec![0u8; size];
        let attributes = storage.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
        if InitializeProcThreadAttributeList(attributes, 2, 0, &mut size) == 0 {
            return Err(format!("its attributes: {}", io::Error::last_os_error()));
        }

        let set = UpdateProcThreadAttribute(
            attributes,
            0,
            PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
            &security as *const _ as *const c_void,
            std::mem::size_of::<SECURITY_CAPABILITIES>(),
            std::ptr::null_mut(),
            std::ptr::null(),
        ) != 0
            && UpdateProcThreadAttribute(
                attributes,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                list.as_ptr() as *const c_void,
                std::mem::size_of_val(list.as_slice()),
                std::ptr::null_mut(),
                std::ptr::null(),
            ) != 0;
        if !set {
            let error = io::Error::last_os_error();
            DeleteProcThreadAttributeList(attributes);
            return Err(format!("its attributes: {error}"));
        }

        let mut startup: STARTUPINFOEXW = std::mem::zeroed();
        startup.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        startup.StartupInfo.lpDesktop = desktop.as_mut_ptr();
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.StartupInfo.hStdInput = std[0];
        startup.StartupInfo.hStdOutput = std[1];
        startup.StartupInfo.hStdError = std[2];
        startup.lpAttributeList = attributes;

        let mut info: PROCESS_INFORMATION = std::mem::zeroed();
        let made = CreateProcessW(
            program.as_ptr(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
            EXTENDED_STARTUPINFO_PRESENT
                | CREATE_SUSPENDED
                | CREATE_NO_WINDOW
                | CREATE_UNICODE_ENVIRONMENT,
            if block.is_empty() {
                std::ptr::null()
            } else {
                block.as_ptr() as *const c_void
            },
            dir.as_ptr(),
            &startup.StartupInfo,
            &mut info,
        );
        let error = GetLastError();
        DeleteProcThreadAttributeList(attributes);
        drop(storage);

        if made == 0 {
            return Err(format!(
                "could not start {}: {}",
                String::from_utf16_lossy(&program[..program.len() - 1]),
                io::Error::from_raw_os_error(error as i32)
            ));
        }

        Ok(Started {
            pid: info.dwProcessId,
            process: OwnedHandle::from_raw_handle(info.hProcess.cast()),
            thread: OwnedHandle::from_raw_handle(info.hThread.cast()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_survive_the_command_line() {
        assert_eq!(quote("plain"), "plain");
        assert_eq!(quote("two words"), "\"two words\"");
        assert_eq!(quote(r"C:\a b\"), r#""C:\a b\\""#);
        assert_eq!(quote(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quote(""), "\"\"");
    }

    #[test]
    fn the_mark_is_found_past_what_came_before_it() {
        let mut said: &[u8] = b"running 1 test\nrox-sandbox ok 42\nafter";
        assert_eq!(marked(&mut said).unwrap(), "ok 42");
        assert_eq!(said, b"after");
    }
}
