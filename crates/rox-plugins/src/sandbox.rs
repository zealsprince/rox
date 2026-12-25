//! Everything is built in the parent; the child makes the three syscalls `pre_exec` allows.

use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Folder {
    Library,
    Music,
    Pictures,
    Videos,
    Documents,
    Downloads,
}

impl Folder {
    pub const ALL: [Folder; 6] = [
        Folder::Library,
        Folder::Music,
        Folder::Pictures,
        Folder::Videos,
        Folder::Documents,
        Folder::Downloads,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Folder::Library => "library",
            Folder::Music => "music",
            Folder::Pictures => "pictures",
            Folder::Videos => "videos",
            Folder::Documents => "documents",
            Folder::Downloads => "downloads",
        }
    }

    pub fn from_key(key: &str) -> Option<Folder> {
        Folder::ALL.into_iter().find(|folder| folder.key() == key)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Access {
    /// Never a unix socket, so never the session bus or the display server.
    pub network: bool,
    pub hosts: Option<Vec<String>>,
    pub read: Vec<String>,
}

pub const PICKED: &str = "config:";

impl<'de> Deserialize<'de> for Access {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Access, D::Error> {
        use serde::de::Error;

        #[derive(Deserialize, Default)]
        #[serde(default)]
        struct Raw {
            network: serde_json::Value,
            read: Vec<String>,
        }

        let raw = Raw::deserialize(d)?;
        let (network, hosts) = match raw.network {
            serde_json::Value::Null => (false, None),
            serde_json::Value::Bool(any) => (any, None),
            serde_json::Value::Array(list) => {
                let hosts = list
                    .into_iter()
                    .map(|host| match host {
                        serde_json::Value::String(host) => Ok(host),
                        _ => Err(D::Error::custom("network lists hosts as strings")),
                    })
                    .collect::<Result<Vec<String>, D::Error>>()?;
                (false, Some(hosts))
            }
            _ => {
                return Err(D::Error::custom(
                    "network is true, false or a list of hosts",
                ));
            }
        };

        Ok(Access {
            network,
            hosts,
            read: raw.read,
        })
    }
}

impl Access {
    pub fn picked(&self) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        for key in self
            .read
            .iter()
            .filter_map(|name| name.strip_prefix(PICKED))
        {
            if !keys.iter().any(|seen| seen == key) {
                keys.push(key.to_string());
            }
        }
        keys
    }

    pub fn host_list(&self) -> &[String] {
        self.hosts.as_deref().unwrap_or_default()
    }

    pub fn folders(&self) -> Vec<Folder> {
        Folder::ALL
            .into_iter()
            .filter(|folder| self.read.iter().any(|name| name == folder.key()))
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gaps {
    /// Landlock before ABI 6 doesn't scope signals: a renderer can signal rox and the user's other
    /// programs.
    pub signals: bool,
    /// Landlock before ABI 3 doesn't handle truncate(2): a renderer can empty any file the user can
    /// write.
    pub truncate: bool,
    pub hosts: bool,
    /// An AppContainer reads HKCU and HKLM, `HKCU\Environment` included.
    pub registry: bool,
    /// FAT and exFAT hold no permissions, so an AppContainer reads and changes every file on them.
    pub drives: bool,
    /// Nix couldn't say which store paths installed programs are made of, so all of /nix/store is
    /// open, the dotfiles Home Manager keeps there included.
    pub store: bool,
}

impl Gaps {
    pub fn any(self) -> bool {
        self.signals || self.truncate || self.registry || self.drives || self.store
    }

    /// Network and unix sockets aren't here: the seccomp filter holds those on every ABI.
    pub fn of_abi(abi: u32) -> Gaps {
        Gaps {
            signals: abi < 6,
            truncate: abi < 3,
            hosts: false,
            ..Gaps::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Support {
    Sandbox { abi: u32, gaps: Gaps },
    Unavailable(Unavailable),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unavailable {
    Platform,
    NoLandlock,
    LandlockOff,
    NoSeccomp,
    Failed(String),
    /// rox's data folder is on a volume that holds no permissions, such as FAT or exFAT.
    NoPermissions,
    /// rox's data folder is on a network share, which an AppContainer can't reach.
    NetworkDrive,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tier {
    Sandboxed {
        network: bool,
        hosts: Vec<String>,
        folders: Vec<Folder>,
        picked: Vec<String>,
        interpreter: Vec<PathBuf>,
        gaps: Gaps,
    },
    Unconfined,
    Permissions(Unavailable),
}

impl Tier {
    pub fn of(
        unconfined: bool,
        access: &Access,
        support: &Support,
        interpreter: impl FnOnce() -> Vec<PathBuf>,
    ) -> Tier {
        if unconfined {
            return Tier::Unconfined;
        }

        match support {
            Support::Sandbox { gaps, .. } => {
                let hosts = access.host_list().to_vec();
                let gaps = Gaps {
                    hosts: gaps.hosts && !hosts.is_empty(),
                    ..*gaps
                };

                Tier::Sandboxed {
                    network: access.network,
                    hosts,
                    folders: access.folders(),
                    picked: access.picked(),
                    interpreter: interpreter(),
                    gaps,
                }
            }
            Support::Unavailable(why) => Tier::Permissions(why.clone()),
        }
    }

    /// Every grant and every gap is in it, so an approval stands for exactly what the card said.
    pub fn key(&self) -> String {
        match self {
            Tier::Sandboxed {
                network,
                hosts,
                folders,
                picked,
                interpreter,
                gaps,
            } => {
                let mut key = String::from("sandboxed");
                if *network {
                    key.push_str(" network");
                }
                if !hosts.is_empty() {
                    key.push_str(&format!(" hosts:{}", hosts.join(",")));
                }
                if !folders.is_empty() {
                    let names: Vec<&str> = folders.iter().map(|folder| folder.key()).collect();
                    key.push_str(&format!(" read:{}", names.join(",")));
                }
                if !picked.is_empty() {
                    key.push_str(&format!(" pick:{}", picked.join(",")));
                }
                for path in interpreter {
                    key.push_str(&format!(" run:{}", path.display()));
                }
                if gaps.signals {
                    key.push_str(" gap:signals");
                }
                if gaps.truncate {
                    key.push_str(" gap:truncate");
                }
                if gaps.hosts {
                    key.push_str(" gap:hosts");
                }
                if gaps.registry {
                    key.push_str(" gap:registry");
                }
                if gaps.drives {
                    key.push_str(" gap:drives");
                }
                // Last, where `covered_by` looks for it.
                if gaps.store {
                    key.push_str(STORE_GAP);
                }
                key
            }
            Tier::Unconfined => "unconfined".into(),
            Tier::Permissions(_) => "permissions".into(),
        }
    }

    pub fn sandboxed(&self) -> bool {
        matches!(self, Tier::Sandboxed { .. })
    }

    /// Whether an approval's key stands for this tier. One given with the whole Nix store open
    /// also stands for the same tier without it, since asking Nix can fail for one run only.
    pub fn covered_by(&self, approved: &str) -> bool {
        let key = self.key();
        approved == key || approved.strip_suffix(STORE_GAP) == Some(key.as_str())
    }
}

const STORE_GAP: &str = " gap:store";

pub const PLUGINS_SANDBOXED_BY_DEFAULT: bool = true;

pub fn plugin_asks(caps: &crate::manifest::Capabilities) -> Option<(bool, Access)> {
    if caps.renderer.is_some() {
        return None;
    }

    match (&caps.sandbox, caps.unconfined) {
        (_, true) => Some((true, Access::default())),
        (Some(access), false) => Some((false, access.clone())),
        (None, false) => PLUGINS_SANDBOXED_BY_DEFAULT.then(|| (false, Access::default())),
    }
}

pub fn support() -> Support {
    if let Some(why) = failure() {
        return Support::Unavailable(Unavailable::Failed(why));
    }

    #[cfg(target_os = "linux")]
    {
        static PROBED: std::sync::OnceLock<Support> = std::sync::OnceLock::new();
        let mut support = PROBED.get_or_init(linux::probe).clone();
        if let Support::Sandbox { gaps, .. } = &mut support {
            gaps.hosts |= NETWORK_FAILED.load(std::sync::atomic::Ordering::Relaxed);
            gaps.store = nix::failure().is_some();
        }
        support
    }

    #[cfg(windows)]
    {
        windows::probe()
    }

    #[cfg(target_os = "macos")]
    {
        static PROBED: std::sync::OnceLock<Support> = std::sync::OnceLock::new();
        PROBED.get_or_init(macos::probe).clone()
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        Support::Unavailable(Unavailable::Platform)
    }
}

/// None for home or above it, and for anything holding or inside rox's data folder.
pub fn grantable(path: &Path, home: Option<&Path>, data: Option<&Path>) -> Option<PathBuf> {
    let path = path.canonicalize().ok()?;

    let holds_home = home.is_some_and(|home| home.starts_with(&path));
    let near_data = data.is_some_and(|data| data.starts_with(&path) || path.starts_with(data));
    if holds_home || near_data {
        return None;
    }

    Some(path)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotGranted {
    Unset,
    NotAbsolute,
    NotAFolder,
    TooWide,
}

/// No step may lead into rox's data folder, where a link the plugin planted could redirect the
/// grant.
pub fn chosen_folder(
    written: &str,
    home: Option<&Path>,
    data: Option<&Path>,
) -> Result<PathBuf, NotGranted> {
    let written = written.trim();
    if written.is_empty() {
        return Err(NotGranted::Unset);
    }

    let path = Path::new(written);
    if !path.is_absolute() {
        return Err(NotGranted::NotAbsolute);
    }
    if !path.is_dir() {
        return Err(NotGranted::NotAFolder);
    }

    if let Some(data) = data {
        let mut step = PathBuf::new();
        for part in path.components() {
            step.push(part);
            if step.canonicalize().is_ok_and(|at| at.starts_with(data)) {
                return Err(NotGranted::TooWide);
            }
        }
    }

    grantable(path, home, data).ok_or(NotGranted::TooWide)
}

static FAILED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// A renderer approved as sandboxed is never started unconfined in its place.
pub fn note_failure(why: &str) {
    log::warn!("sandbox: couldn't be applied, renderers stay off until approved again: {why}");
    *FAILED.lock().unwrap_or_else(|e| e.into_inner()) = Some(why.to_string());
}

fn failure() -> Option<String> {
    FAILED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

static NETWORK_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn note_network_failure(why: &str) {
    log::warn!(
        "sandbox: a plugin's network namespace couldn't be made, host lists aren't held: {why}"
    );
    NETWORK_FAILED.store(true, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(target_os = "linux")]
pub use linux::{
    Prepared, Profile, Store, interpreter_install, prepare, program_installs, warm_store,
};

#[cfg(target_os = "linux")]
mod elf;
#[cfg(target_os = "linux")]
mod nix;

#[cfg(windows)]
pub mod windows;
#[cfg(windows)]
pub use windows::{Profile, interpreter_install, program_installs};

#[cfg(target_os = "macos")]
pub use macos::{Profile, interpreter_install, program_installs, user_cache_of};

#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "linux")]
mod linux {
    use std::ffi::CString;
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use super::{Gaps, Support, Unavailable, grantable, nix};

    // ── Landlock's uapi (linux/landlock.h) ──

    const CREATE_RULESET_VERSION: u32 = 1 << 0;
    const RULE_PATH_BENEATH: libc::c_int = 1;

    const EXECUTE: u64 = 1 << 0;
    const WRITE_FILE: u64 = 1 << 1;
    const READ_FILE: u64 = 1 << 2;
    const READ_DIR: u64 = 1 << 3;
    const REMOVE_DIR: u64 = 1 << 4;
    const REMOVE_FILE: u64 = 1 << 5;
    const MAKE_CHAR: u64 = 1 << 6;
    const MAKE_DIR: u64 = 1 << 7;
    const MAKE_REG: u64 = 1 << 8;
    const MAKE_SOCK: u64 = 1 << 9;
    const MAKE_FIFO: u64 = 1 << 10;
    const MAKE_BLOCK: u64 = 1 << 11;
    const MAKE_SYM: u64 = 1 << 12;
    /// ABI 2: linking or renaming a file into another directory.
    const REFER: u64 = 1 << 13;
    /// ABI 3: truncate(2) and O_TRUNC.
    const TRUNCATE: u64 = 1 << 14;
    /// ABI 5: ioctl(2) on a device file.
    const IOCTL_DEV: u64 = 1 << 15;

    /// ABI 4.
    const NET_BIND_TCP: u64 = 1 << 0;
    const NET_CONNECT_TCP: u64 = 1 << 1;

    const RULE_NET_PORT: libc::c_int = 2;

    /// ABI 6: no connecting to an abstract unix socket made outside the sandbox, and no signal to a
    /// process outside it.
    const SCOPE_ABSTRACT_UNIX: u64 = 1 << 0;
    const SCOPE_SIGNAL: u64 = 1 << 1;

    const FILE_RIGHTS: u64 = EXECUTE | WRITE_FILE | READ_FILE | TRUNCATE | IOCTL_DEV;

    #[repr(C)]
    struct RulesetAttr {
        handled_access_fs: u64,
        handled_access_net: u64,
        scoped: u64,
    }

    #[repr(C, packed)]
    struct PathBeneath {
        allowed_access: u64,
        parent_fd: i32,
    }

    #[repr(C)]
    struct NetPort {
        allowed_access: u64,
        port: u64,
    }

    /// A right Landlock at `abi` doesn't know can't be handled, so it stays allowed.
    fn handled_fs(abi: u32) -> u64 {
        let mut fs = (1 << 13) - 1;
        if abi >= 2 {
            fs |= REFER;
        }
        if abi >= 3 {
            fs |= TRUNCATE;
        }
        if abi >= 5 {
            fs |= IOCTL_DEV;
        }
        fs
    }

    fn landlock_abi() -> Result<u32, Unavailable> {
        // SAFETY: the version query takes no pointer and makes no fd.
        let abi = unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                std::ptr::null::<RulesetAttr>(),
                0usize,
                CREATE_RULESET_VERSION,
            )
        };
        if abi >= 1 {
            return Ok(abi as u32);
        }

        match io::Error::last_os_error().raw_os_error() {
            Some(libc::EOPNOTSUPP) => Err(Unavailable::LandlockOff),
            _ => Err(Unavailable::NoLandlock),
        }
    }

    fn seccomp_works() -> bool {
        let action: u32 = libc::SECCOMP_RET_ERRNO;

        // SAFETY: the query reads the u32 it's pointed at and nothing else.
        let answer = unsafe {
            libc::syscall(
                libc::SYS_seccomp,
                libc::SECCOMP_GET_ACTION_AVAIL,
                0u32,
                &action as *const u32,
            )
        };
        answer == 0
    }

    pub(super) fn probe() -> Support {
        if ARCH.is_none() {
            return Support::Unavailable(Unavailable::Platform);
        }
        if let Some(simulated) = simulated() {
            return simulated;
        }

        let abi = match landlock_abi() {
            Ok(abi) => abi,
            Err(why) => return Support::Unavailable(why),
        };
        if !seccomp_works() {
            return Support::Unavailable(Unavailable::NoSeccomp);
        }

        let private = private_network_works();
        log::info!(
            "sandbox: Landlock ABI {abi}, seccomp filters available, {}",
            match private {
                true => "a plugin's network namespace can be made",
                false => "no network namespace for a plugin: host lists aren't held",
            }
        );
        Support::Sandbox {
            abi,
            gaps: Gaps {
                hosts: !private,
                ..Gaps::of_abi(abi)
            },
        }
    }

    struct IdMaps {
        uid: Vec<u8>,
        gid: Vec<u8>,
    }

    impl IdMaps {
        fn new() -> IdMaps {
            // SAFETY: neither call can fail or touches memory.
            let (uid, gid) = unsafe { (libc::geteuid(), libc::getegid()) };
            IdMaps {
                uid: format!("{uid} {uid} 1\n").into_bytes(),
                gid: format!("{gid} {gid} 1\n").into_bytes(),
            }
        }
    }

    fn private_network_works() -> bool {
        let maps = IdMaps::new();

        // SAFETY: raw syscalls on memory made before the fork, then _exit, so rox's locks never
        // matter.
        unsafe {
            match libc::fork() {
                -1 => false,
                0 => {
                    let made = enter_private_network(&maps).is_ok();
                    libc::_exit(if made { 0 } else { 1 })
                }
                pid => {
                    let mut status = 0;
                    libc::waitpid(pid, &mut status, 0) == pid
                        && libc::WIFEXITED(status)
                        && libc::WEXITSTATUS(status) == 0
                }
            }
        }
    }

    /// SAFETY: for a forked child before exec. Async-signal-safe raw syscalls on `maps` made before
    /// the fork.
    unsafe fn enter_private_network(maps: &IdMaps) -> Result<RawFd, ()> {
        // SAFETY: see the function's contract.
        unsafe {
            if libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNET) != 0 {
                return Err(());
            }

            let write = |path: &[u8], text: &[u8]| -> Result<(), ()> {
                let fd = libc::open(path.as_ptr().cast(), libc::O_WRONLY | libc::O_CLOEXEC);
                if fd < 0 {
                    return Err(());
                }
                let wrote = libc::write(fd, text.as_ptr().cast(), text.len());
                libc::close(fd);
                match wrote == text.len() as isize {
                    true => Ok(()),
                    false => Err(()),
                }
            };
            // A process may map only its own ids, and its gid only once setgroups is denied.
            write(b"/proc/self/setgroups\0", b"deny")?;
            write(b"/proc/self/uid_map\0", &maps.uid)?;
            write(b"/proc/self/gid_map\0", &maps.gid)?;

            // A new namespace's loopback starts down.
            let probe = libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0);
            if probe < 0 {
                return Err(());
            }
            let mut request: libc::ifreq = std::mem::zeroed();
            request.ifr_name[0] = b'l' as libc::c_char;
            request.ifr_name[1] = b'o' as libc::c_char;
            let up = libc::ioctl(probe, libc::SIOCGIFFLAGS, &mut request) == 0 && {
                request.ifr_ifru.ifru_flags |= libc::IFF_UP as libc::c_short;
                libc::ioctl(probe, libc::SIOCSIFFLAGS, &request) == 0
            };
            libc::close(probe);
            if !up {
                return Err(());
            }

            let listener = libc::socket(libc::AF_INET, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0);
            if listener < 0 {
                return Err(());
            }
            let mut at: libc::sockaddr_in = std::mem::zeroed();
            at.sin_family = libc::AF_INET as libc::sa_family_t;
            at.sin_port = crate::proxy::PORT.to_be();
            at.sin_addr.s_addr = u32::from(std::net::Ipv4Addr::LOCALHOST).to_be();
            let bound = libc::bind(
                listener,
                (&at as *const libc::sockaddr_in).cast(),
                std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
            ) == 0
                && libc::listen(listener, 64) == 0;
            if !bound {
                libc::close(listener);
                return Err(());
            }

            Ok(listener)
        }
    }

    #[repr(C, align(8))]
    struct FdMessage([u8; 32]);

    /// SAFETY: async-signal-safe: sendmsg on a stack buffer.
    unsafe fn send_fd(channel: RawFd, fd: RawFd) -> bool {
        // SAFETY: see the function's contract; the buffer outlives the call.
        unsafe {
            let mut byte = [0u8; 1];
            let mut iov = libc::iovec {
                iov_base: byte.as_mut_ptr().cast(),
                iov_len: 1,
            };
            let mut room = FdMessage([0; 32]);
            let mut message: libc::msghdr = std::mem::zeroed();
            message.msg_iov = &mut iov;
            message.msg_iovlen = 1;
            message.msg_control = room.0.as_mut_ptr().cast();
            message.msg_controllen = libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as u32) as _;

            let header = libc::CMSG_FIRSTHDR(&message);
            if header.is_null() {
                return false;
            }
            (*header).cmsg_level = libc::SOL_SOCKET;
            (*header).cmsg_type = libc::SCM_RIGHTS;
            (*header).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<RawFd>() as u32) as _;
            std::ptr::copy_nonoverlapping(
                (&fd as *const RawFd).cast::<u8>(),
                libc::CMSG_DATA(header),
                std::mem::size_of::<RawFd>(),
            );

            libc::sendmsg(channel, &message, libc::MSG_NOSIGNAL) == 1
        }
    }

    fn receive_fd(channel: &OwnedFd) -> Option<OwnedFd> {
        let mut byte = [0u8; 1];
        let mut iov = libc::iovec {
            iov_base: byte.as_mut_ptr().cast(),
            iov_len: 1,
        };
        let mut room = FdMessage([0; 32]);

        // SAFETY: recvmsg into stack buffers that outlive the call; the fd it hands back is owned
        // here.
        unsafe {
            let mut message: libc::msghdr = std::mem::zeroed();
            message.msg_iov = &mut iov;
            message.msg_iovlen = 1;
            message.msg_control = room.0.as_mut_ptr().cast();
            message.msg_controllen = room.0.len() as _;

            let got = libc::recvmsg(
                channel.as_raw_fd(),
                &mut message,
                libc::MSG_DONTWAIT | libc::MSG_CMSG_CLOEXEC,
            );
            if got != 1 {
                return None;
            }

            let header = libc::CMSG_FIRSTHDR(&message);
            if header.is_null()
                || (*header).cmsg_level != libc::SOL_SOCKET
                || (*header).cmsg_type != libc::SCM_RIGHTS
            {
                return None;
            }

            let mut fd: RawFd = -1;
            std::ptr::copy_nonoverlapping(
                libc::CMSG_DATA(header),
                (&mut fd as *mut RawFd).cast::<u8>(),
                std::mem::size_of::<RawFd>(),
            );
            (fd >= 0).then(|| OwnedFd::from_raw_fd(fd))
        }
    }

    /// A release build never reads it, so nothing outside the code can loosen the sandbox.
    #[cfg(debug_assertions)]
    fn simulated() -> Option<Support> {
        let value = std::env::var("ROX_SANDBOX_SIMULATE").ok()?;
        log::warn!("sandbox: ROX_SANDBOX_SIMULATE={value}");

        let real = landlock_abi().unwrap_or(0);
        match value.as_str() {
            "no-landlock" => Some(Support::Unavailable(Unavailable::NoLandlock)),
            "landlock-off" => Some(Support::Unavailable(Unavailable::LandlockOff)),
            "no-seccomp" => Some(Support::Unavailable(Unavailable::NoSeccomp)),
            "no-netns" => Some(Support::Sandbox {
                abi: real.max(1),
                gaps: Gaps {
                    hosts: true,
                    ..Gaps::of_abi(real.max(1))
                },
            }),
            // Never above what the kernel has: that would claim rules it can't hold.
            other => {
                let abi = other.strip_prefix("abi=")?.parse::<u32>().ok()?;
                let abi = abi.clamp(1, real.max(1));
                Some(Support::Sandbox {
                    abi,
                    gaps: Gaps::of_abi(abi),
                })
            }
        }
    }

    #[cfg(not(debug_assertions))]
    fn simulated() -> Option<Support> {
        None
    }

    #[cfg(debug_assertions)]
    fn simulate_apply_failure() -> bool {
        std::env::var("ROX_SANDBOX_SIMULATE").as_deref() == Ok("apply-fails")
    }

    #[cfg(not(debug_assertions))]
    fn simulate_apply_failure() -> bool {
        false
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Profile {
        pub run: Vec<PathBuf>,
        pub read: Vec<PathBuf>,
        pub list: Vec<PathBuf>,
        pub write: Vec<PathBuf>,
        pub devices: Vec<PathBuf>,
        pub network: bool,
        pub hosts: Vec<crate::hosts::Target>,
        pub cache: PathBuf,
        pub store: Store,
    }

    /// How much of /nix/store a package sees.
    #[derive(Clone, Debug, PartialEq)]
    pub enum Store {
        /// What installed programs are made of, and these programs the manifest declares.
        Programs(Vec<PathBuf>),
        /// All of it, where the approval says so.
        Whole,
    }

    impl Default for Store {
        fn default() -> Store {
            Store::Programs(Vec::new())
        }
    }

    /// Learns the store paths behind installed programs ahead of the first start, keeping them in
    /// `dir`. It can take seconds, so never on the UI thread.
    pub fn warm_store(dir: &Path) {
        nix::warm(dir, &granted_etc().collect::<Vec<_>>());
    }

    /// Links on NixOS, so what they lead to in the store is given with them.
    fn granted_etc() -> impl Iterator<Item = &'static str> {
        SYSTEM_READ
            .iter()
            .chain(NETWORK_READ)
            .copied()
            .filter(|path| path.starts_with("/etc/"))
    }

    const SYSTEM_RUN: &[&str] = &[
        "/nix/store",
        "/run/opengl-driver",
        "/run/opengl-driver-32",
        "/usr",
        "/lib",
        "/lib64",
        "/lib32",
        "/libx32",
        "/bin",
        "/sbin",
        "/opt",
        "/app",
    ];

    /// Nothing that names the user or their machine: no passwd, no machine-id, no hostname.
    const SYSTEM_READ: &[&str] = &[
        "/etc/ld.so.cache",
        "/etc/ld.so.preload",
        "/etc/ld.so.conf",
        "/etc/ld.so.conf.d",
        "/etc/localtime",
        "/etc/vulkan",
        "/etc/glvnd",
        "/etc/egl",
        "/etc/drirc",
        "/etc/OpenCL",
        "/etc/fonts",
        "/sys/devices/system/cpu",
        "/dev/urandom",
        "/dev/random",
    ];

    const NETWORK_READ: &[&str] = &[
        "/etc/resolv.conf",
        "/etc/hosts",
        "/etc/nsswitch.conf",
        "/etc/host.conf",
        "/etc/gai.conf",
        "/etc/services",
        "/etc/protocols",
        "/etc/ssl",
        "/etc/pki",
        "/etc/ca-certificates",
        "/etc/crypto-policies",
    ];

    const NULL_DEVICES: &[&str] = &["/dev/null", "/dev/zero", "/dev/full"];

    const LINKS_MAX: usize = 16;

    /// A Program Folder as a whole is never granted: it can be any folder the user has, home
    /// included.
    pub fn interpreter_install(
        program: &Path,
        package: &Path,
        home: Option<&Path>,
        data: Option<&Path>,
    ) -> Vec<PathBuf> {
        let package = package
            .canonicalize()
            .unwrap_or_else(|_| package.to_path_buf());
        let system: Vec<PathBuf> = SYSTEM_RUN
            .iter()
            .filter_map(|root| Path::new(root).canonicalize().ok())
            .collect();

        let reached = |path: &Path| {
            path.starts_with(&package) || system.iter().any(|root| path.starts_with(root))
        };

        let mut grants: Vec<PathBuf> = Vec::new();
        for link in chain(program) {
            let Some(install) = install_of(&link).and_then(|dir| dir.canonicalize().ok()) else {
                continue;
            };
            if reached(&install) {
                continue;
            }
            if grantable(&install, home, data).is_none() {
                log::warn!(
                    "sandbox: not granting the install {} for {}: it holds the home, or holds or is inside rox's data folder",
                    install.display(),
                    program.display()
                );
                continue;
            }

            for part in ["bin", "lib", "pyvenv.cfg"] {
                let Some(path) = grantable(&install.join(part), home, data) else {
                    continue;
                };
                // A part that's a link out of the install grants nothing.
                if path.starts_with(&install) && !reached(&path) && !grants.contains(&path) {
                    grants.push(path);
                }
            }
        }

        let Ok(file) = program.canonicalize() else {
            return grants;
        };
        if reached(&file) || grants.iter().any(|granted| file.starts_with(granted)) {
            return grants;
        }
        match grantable(&file, home, data) {
            Some(file) => grants.push(file),
            None => log::warn!(
                "sandbox: not granting {}: it's inside rox's data folder",
                file.display()
            ),
        }

        grants
    }

    /// A program the entry runs and doesn't declare gets nothing.
    pub fn program_installs(
        programs: &[PathBuf],
        package: &Path,
        home: Option<&Path>,
        data: Option<&Path>,
    ) -> Vec<PathBuf> {
        let mut grants: Vec<PathBuf> = Vec::new();
        for program in programs {
            for path in interpreter_install(program, package, home, data) {
                if !grants.contains(&path) {
                    grants.push(path);
                }
            }
        }

        grants
    }

    fn chain(program: &Path) -> Vec<PathBuf> {
        let mut links = Vec::new();
        let Ok(mut at) = std::path::absolute(program) else {
            return links;
        };

        for _ in 0..LINKS_MAX {
            links.push(at.clone());
            let Ok(target) = std::fs::read_link(&at) else {
                break;
            };

            at = match at.parent() {
                Some(dir) => dir.join(target),
                None => target,
            };
        }

        links
    }

    fn install_of(link: &Path) -> Option<PathBuf> {
        let bin = link.parent()?;
        if bin.file_name()? != "bin" {
            return None;
        }

        let install = bin.parent()?;
        let name = link.file_name()?.to_str()?;
        let stem = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        if stem.is_empty() {
            return None;
        }

        let named = std::fs::read_dir(install.join("lib"))
            .ok()?
            .flatten()
            .any(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|entry| entry.starts_with(stem))
            });
        named.then(|| install.to_path_buf())
    }

    impl Profile {
        pub fn renderer(
            package: &Path,
            interpreter: &[PathBuf],
            cache: &Path,
            reads: &[PathBuf],
            network: bool,
        ) -> Profile {
            let paths = |list: &[&str]| list.iter().map(PathBuf::from).collect::<Vec<_>>();

            let mut run = vec![package.to_path_buf()];
            run.extend(interpreter.iter().cloned());
            run.extend(paths(SYSTEM_RUN));

            let mut read = paths(SYSTEM_READ);
            if network {
                read.extend(paths(NETWORK_READ));
            }

            let gpu = Gpu::find();
            read.extend(gpu.sysfs);
            read.extend(reads.iter().cloned());

            let mut devices = paths(NULL_DEVICES);
            devices.extend(gpu.nodes);

            Profile {
                run,
                read,
                list: gpu.list,
                write: vec![cache.to_path_buf()],
                devices,
                network,
                hosts: Vec::new(),
                cache: cache.to_path_buf(),
                store: Store::default(),
            }
        }

        pub fn plugin(
            package: &Path,
            interpreter: &[PathBuf],
            home: &Path,
            data: &Path,
            reads: &[PathBuf],
            network: bool,
        ) -> Profile {
            let paths = |list: &[&str]| list.iter().map(PathBuf::from).collect::<Vec<_>>();

            let mut run = vec![package.to_path_buf()];
            run.extend(interpreter.iter().cloned());
            run.extend(paths(SYSTEM_RUN));

            let mut read = paths(SYSTEM_READ);
            if network {
                read.extend(paths(NETWORK_READ));
            }
            read.extend(reads.iter().cloned());

            Profile {
                run,
                read,
                list: Vec::new(),
                write: vec![home.to_path_buf(), data.to_path_buf()],
                devices: paths(NULL_DEVICES),
                network,
                hosts: Vec::new(),
                cache: home.to_path_buf(),
                store: Store::default(),
            }
        }

        pub fn through_proxy(mut self, hosts: Vec<crate::hosts::Target>) -> Profile {
            if !self.network {
                self.read.extend(NETWORK_READ.iter().map(PathBuf::from));
            }
            self.network = true;
            self.hosts = hosts;
            self
        }

        pub fn with_store(mut self, store: Store) -> Profile {
            self.store = store;
            self
        }

        /// The rules for this start's part of the store, in place of one for all of it, and what
        /// the program needs of it and doesn't get. `command` has its environment by then.
        pub(crate) fn narrow(
            &self,
            command: &Command,
            package: &Path,
        ) -> Result<(Profile, Option<String>), String> {
            let mut profile = self.clone();
            let Store::Programs(declared) = &self.store else {
                return Ok((profile, None));
            };
            if !nix::present() {
                return Ok((profile, None));
            }

            let mut programs = vec![PathBuf::from(command.get_program())];
            programs.extend(declared.iter().cloned());
            let etc: Vec<&str> = granted_etc()
                .filter(|path| self.read.iter().any(|read| read == Path::new(path)))
                .collect();

            let package = package
                .canonicalize()
                .unwrap_or_else(|_| package.to_path_buf());
            let seen = nix::give(&package, &programs, Some(command), &etc)?;
            profile.run.retain(|path| path != Path::new(nix::STORE));
            profile.run.extend(seen.paths());

            Ok((profile, seen.note()))
        }

        pub fn environment(&self, command: &mut Command) -> Result<(), String> {
            let cache = &self.cache;
            let tmp = cache.join("tmp");
            let _ = std::fs::remove_dir_all(&tmp);
            for dir in [cache.clone(), tmp.clone()] {
                std::fs::create_dir_all(&dir)
                    .map_err(|e| format!("cache folder {}: {e}", dir.display()))?;
            }

            command
                .env("ROX_CACHE_DIR", cache)
                .env("HOME", cache)
                .env("XDG_CACHE_HOME", cache.join("cache"))
                .env("XDG_CONFIG_HOME", cache.join("config"))
                .env("XDG_DATA_HOME", cache.join("data"))
                .env("XDG_STATE_HOME", cache.join("state"))
                .env("TMPDIR", &tmp)
                .env(
                    "MESA_SHADER_CACHE_DIR",
                    cache.join("cache/mesa_shader_cache"),
                )
                .env("__GL_SHADER_DISK_CACHE_PATH", cache.join("cache/nvidia"))
                .env("DENO_DIR", cache.join("cache/deno"));

            for name in [
                "WAYLAND_DISPLAY",
                "DISPLAY",
                "XAUTHORITY",
                "DBUS_SESSION_BUS_ADDRESS",
                "XDG_RUNTIME_DIR",
                "TEMP",
                "TMP",
            ] {
                command.env_remove(name);
            }

            if !self.hosts.is_empty() {
                let url = crate::proxy::url();
                for name in [
                    "HTTPS_PROXY",
                    "https_proxy",
                    "HTTP_PROXY",
                    "http_proxy",
                    "ALL_PROXY",
                    "all_proxy",
                    "ROX_PROXY",
                ] {
                    command.env(name, &url);
                }
                command
                    .env("NODE_USE_ENV_PROXY", "1")
                    .env_remove("NO_PROXY")
                    .env_remove("no_proxy");
            }

            Ok(())
        }
    }

    struct Gpu {
        nodes: Vec<PathBuf>,
        sysfs: Vec<PathBuf>,
        list: Vec<PathBuf>,
    }

    impl Gpu {
        /// Without the ioctl right on the render node or its sysfs folder, a Vulkan driver falls
        /// back to software.
        fn find() -> Gpu {
            let mut gpu = Gpu {
                nodes: Vec::new(),
                sysfs: Vec::new(),
                list: vec![PathBuf::from("/dev/dri")],
            };

            let mut names: Vec<String> = std::fs::read_dir("/dev/dri")
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|name| name.starts_with("renderD"))
                .collect();
            names.sort();

            for name in names {
                gpu.nodes.push(Path::new("/dev/dri").join(&name));

                let class = Path::new("/sys/class/drm").join(&name);
                let device = class
                    .canonicalize()
                    .ok()
                    .and_then(|node| Some(node.parent()?.parent()?.to_path_buf()));
                if let Some(device) = device {
                    gpu.sysfs.push(device);
                }
            }

            let nvidia: Vec<PathBuf> = std::fs::read_dir("/dev")
                .into_iter()
                .flatten()
                .flatten()
                .filter(|entry| entry.file_name().to_string_lossy().starts_with("nvidia"))
                .map(|entry| entry.path())
                .collect();
            if !nvidia.is_empty() {
                gpu.nodes.extend(nvidia);
                gpu.sysfs.push(PathBuf::from("/proc/driver/nvidia"));
            }

            gpu
        }
    }

    #[derive(Clone, Copy, Debug)]
    enum Rights {
        Run,
        Read,
        List,
        Write,
        Device,
    }

    impl Rights {
        const fn bits(self) -> u64 {
            match self {
                Rights::Run => READ_FILE | READ_DIR | EXECUTE,
                Rights::Read => READ_FILE | READ_DIR,
                Rights::List => READ_DIR,
                Rights::Write => {
                    READ_FILE
                        | READ_DIR
                        | WRITE_FILE
                        | REMOVE_DIR
                        | REMOVE_FILE
                        | MAKE_DIR
                        | MAKE_REG
                        | MAKE_SOCK
                        | MAKE_FIFO
                        | MAKE_SYM
                        | REFER
                        | TRUNCATE
                }
                Rights::Device => READ_FILE | WRITE_FILE | IOCTL_DEV,
            }
        }
    }

    const _: () = assert!(Rights::Write.bits() & (EXECUTE | MAKE_CHAR | MAKE_BLOCK) == 0);

    pub struct Prepared {
        ruleset: OwnedFd,
        filter: Vec<libc::sock_filter>,
        report: OwnedFd,
        report_write: OwnedFd,
        private: Option<(OwnedFd, OwnedFd, IdMaps)>,
        pub granted: Vec<String>,
        abi: u32,
    }

    /// Every fd it keeps open is numbered `above` or higher, past where a lent handle's dup2 lands.
    pub fn prepare(profile: &Profile, abi: u32, above: RawFd) -> Result<Prepared, String> {
        let fs = handled_fs(abi);
        // A renderer granted the network gets TCP unhandled; the filter still keeps it off unix
        // sockets.
        let proxied = !profile.hosts.is_empty();
        let net = match (abi >= 4, profile.network, proxied) {
            (true, false, _) | (true, true, true) => NET_BIND_TCP | NET_CONNECT_TCP,
            _ => 0,
        };
        let scoped = match abi >= 6 {
            true => SCOPE_ABSTRACT_UNIX | SCOPE_SIGNAL,
            false => 0,
        };
        let attr = RulesetAttr {
            handled_access_fs: fs,
            handled_access_net: net,
            scoped,
        };

        // SAFETY: `attr` is a live struct of the size passed, with any field an older kernel lacks
        // zeroed.
        let raw = unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                &attr as *const RulesetAttr,
                std::mem::size_of::<RulesetAttr>(),
                0u32,
            )
        };
        if raw < 0 {
            return Err(format!("landlock ruleset: {}", io::Error::last_os_error()));
        }
        // SAFETY: just made, owned nowhere else.
        let made = unsafe { OwnedFd::from_raw_fd(raw as RawFd) };
        let ruleset = above_fd(made, above)?;

        let groups = [
            (Rights::Run, &profile.run),
            (Rights::Read, &profile.read),
            (Rights::List, &profile.list),
            (Rights::Write, &profile.write),
            (Rights::Device, &profile.devices),
        ];

        let mut granted = Vec::new();
        let mut stored = 0;
        for (rights, paths) in groups {
            for path in paths {
                if !add_rule(&ruleset, rights, path, fs)? {
                    continue;
                }

                // Thousands of them would bury the rest of the line.
                if path != Path::new(nix::STORE) && path.starts_with(nix::STORE) {
                    stored += 1;
                } else {
                    granted.push(format!("{rights:?} {}", path.display()));
                }
            }
        }

        if stored > 0 {
            granted.push(format!("Run {stored} paths in {}", nix::STORE));
        }

        if proxied && net != 0 {
            let rule = NetPort {
                allowed_access: NET_CONNECT_TCP,
                port: u64::from(crate::proxy::PORT),
            };
            // SAFETY: `rule` is a live struct of the kernel's layout, and the ruleset fd is open.
            let added = unsafe {
                libc::syscall(
                    libc::SYS_landlock_add_rule,
                    ruleset.as_raw_fd(),
                    RULE_NET_PORT,
                    &rule as *const NetPort,
                    0u32,
                )
            };
            if added < 0 {
                return Err(format!(
                    "landlock port rule: {}",
                    io::Error::last_os_error()
                ));
            }
            granted.push(format!("Connect 127.0.0.1:{}", crate::proxy::PORT));
        }

        let private = match proxied {
            true => {
                let mut ends = [0 as RawFd; 2];
                // SAFETY: socketpair writes two fresh fds into the array.
                let made = unsafe {
                    libc::socketpair(
                        libc::AF_UNIX,
                        libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC,
                        0,
                        ends.as_mut_ptr(),
                    )
                };
                if made != 0 {
                    return Err(format!("proxy channel: {}", io::Error::last_os_error()));
                }
                // SAFETY: both just made, owned nowhere else.
                let (ours, theirs) =
                    unsafe { (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1])) };
                Some((ours, above_fd(theirs, above)?, IdMaps::new()))
            }
            false => None,
        };

        let mut ends = [0 as RawFd; 2];
        // SAFETY: pipe2 writes two fresh fds into the array it's handed.
        if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
            return Err(format!("sandbox report: {}", io::Error::last_os_error()));
        }
        // SAFETY: both just made, owned nowhere else.
        let (read, write) =
            unsafe { (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1])) };
        let report_write = above_fd(write, above)?;

        Ok(Prepared {
            ruleset,
            filter: socket_filter(profile.network),
            report: read,
            report_write,
            private,
            granted,
            abi,
        })
    }

    fn above_fd(fd: OwnedFd, above: RawFd) -> Result<OwnedFd, String> {
        // SAFETY: fcntl on an fd `fd` holds open; the answer is a fresh fd.
        let moved = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_DUPFD_CLOEXEC, above) };
        if moved < 0 {
            return Err(format!("sandbox fd: {}", io::Error::last_os_error()));
        }

        // SAFETY: just made, owned nowhere else.
        Ok(unsafe { OwnedFd::from_raw_fd(moved) })
    }

    fn add_rule(ruleset: &OwnedFd, rights: Rights, path: &Path, fs: u64) -> Result<bool, String> {
        let Ok(name) = CString::new(path.as_os_str().as_bytes()) else {
            return Ok(false);
        };

        // SAFETY: `name` is NUL-terminated; the fd is owned below. O_PATH follows a symlink.
        let fd = unsafe { libc::open(name.as_ptr(), libc::O_PATH | libc::O_CLOEXEC) };
        if fd < 0 {
            return Ok(false);
        }
        // SAFETY: just opened, owned nowhere else.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };

        // SAFETY: fstat fills the struct it's handed from an open fd.
        let dir = unsafe {
            let mut stat: libc::stat = std::mem::zeroed();
            libc::fstat(fd.as_raw_fd(), &mut stat) == 0
                && stat.st_mode & libc::S_IFMT == libc::S_IFDIR
        };

        let mut allowed = rights.bits() & fs;
        if !dir {
            allowed &= FILE_RIGHTS;
        }

        if allowed == 0 {
            return Ok(false);
        }

        let rule = PathBeneath {
            allowed_access: allowed,
            parent_fd: fd.as_raw_fd(),
        };

        // SAFETY: `rule` is a live packed struct and both fds are open; the rule holds its own
        // reference.
        let added = unsafe {
            libc::syscall(
                libc::SYS_landlock_add_rule,
                ruleset.as_raw_fd(),
                RULE_PATH_BENEATH,
                &rule as *const PathBeneath,
                0u32,
            )
        };
        if added < 0 {
            return Err(format!(
                "landlock rule {}: {}",
                path.display(),
                io::Error::last_os_error()
            ));
        }

        Ok(true)
    }

    const STEP_NO_NEW_PRIVS: u32 = 1;
    const STEP_SECCOMP: u32 = 2;
    const STEP_LANDLOCK: u32 = 3;
    const STEP_NETWORK: u32 = 4;

    impl Prepared {
        /// Register it after the lend closure, which has to dup the lent handles into place first.
        pub fn install(&self, command: &mut Command) {
            let filter = self.filter.clone();
            let report = self.report_write.as_raw_fd();
            let private = self.private.as_ref().map(|(_, theirs, maps)| {
                (
                    theirs.as_raw_fd(),
                    IdMaps {
                        uid: maps.uid.clone(),
                        gid: maps.gid.clone(),
                    },
                )
            });

            let ruleset = match simulate_apply_failure() {
                true => -1,
                false => self.ruleset.as_raw_fd(),
            };

            // SAFETY: the forked child makes only async-signal-safe raw syscalls on what was made
            // before the fork.
            unsafe {
                command.pre_exec(move || {
                    let failed = |step: u32| {
                        let errno = io::Error::last_os_error().raw_os_error().unwrap_or(0);
                        let mut note = [0u8; 8];
                        note[..4].copy_from_slice(&step.to_ne_bytes());
                        note[4..].copy_from_slice(&errno.to_ne_bytes());
                        libc::write(report, note.as_ptr().cast(), note.len());
                        Err(io::Error::from_raw_os_error(errno))
                    };

                    // First, while nothing restricts it.
                    if let Some((channel, maps)) = &private {
                        let Ok(listener) = enter_private_network(maps) else {
                            return failed(STEP_NETWORK);
                        };
                        let sent = send_fd(*channel, listener);
                        libc::close(listener);
                        if !sent {
                            return failed(STEP_NETWORK);
                        }
                    }

                    // It keeps a setuid program from running with more.
                    if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                        return failed(STEP_NO_NEW_PRIVS);
                    }

                    let program = libc::sock_fprog {
                        len: filter.len() as libc::c_ushort,
                        filter: filter.as_ptr() as *mut libc::sock_filter,
                    };
                    let installed = libc::syscall(
                        libc::SYS_seccomp,
                        libc::SECCOMP_SET_MODE_FILTER,
                        0u32,
                        &program as *const libc::sock_fprog,
                    );
                    if installed != 0 {
                        return failed(STEP_SECCOMP);
                    }

                    if libc::syscall(libc::SYS_landlock_restrict_self, ruleset, 0u32) != 0 {
                        return failed(STEP_LANDLOCK);
                    }

                    Ok(())
                });
            }
        }

        pub fn failure(&self) -> Option<String> {
            let mut note = [0u8; 8];

            // SAFETY: a non-blocking read into a local buffer of its size.
            let read = unsafe {
                libc::read(
                    self.report.as_raw_fd(),
                    note.as_mut_ptr().cast(),
                    note.len(),
                )
            };
            if read != note.len() as isize {
                return None;
            }

            let step = u32::from_ne_bytes(note[..4].try_into().ok()?);
            let errno = i32::from_ne_bytes(note[4..].try_into().ok()?);
            let step = match step {
                STEP_NO_NEW_PRIVS => "no_new_privs",
                STEP_SECCOMP => "the seccomp filter",
                STEP_LANDLOCK => "Landlock",
                STEP_NETWORK => "the plugin's network namespace",
                _ => "the sandbox",
            };

            Some(format!(
                "{step} wasn't applied: {}",
                io::Error::from_raw_os_error(errno)
            ))
        }

        pub fn abi(&self) -> u32 {
            self.abi
        }

        pub fn listener(&self) -> Option<OwnedFd> {
            receive_fd(&self.private.as_ref()?.0)
        }

        pub fn failed_network(why: &str) -> bool {
            why.starts_with("the plugin's network namespace")
        }
    }

    // ── The seccomp filter ──

    const LD_W_ABS: u16 = 0x20;
    const JEQ_K: u16 = 0x15;
    const JSET_K: u16 = 0x45;
    const RET_K: u16 = 0x06;

    const DATA_NR: u32 = 0;
    const DATA_ARCH: u32 = 4;
    const DATA_ARG0: u32 = 16;

    /// The filter is written for these two, so another architecture has no sandbox.
    #[cfg(target_arch = "x86_64")]
    const ARCH: Option<u32> = Some(0xc000_003e);
    #[cfg(target_arch = "aarch64")]
    const ARCH: Option<u32> = Some(0xc000_00b7);
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    const ARCH: Option<u32> = None;

    /// The x32 ABI's syscalls carry this bit and reach the same handlers under other numbers.
    #[cfg(target_arch = "x86_64")]
    const X32_BIT: u32 = 0x4000_0000;

    fn errno(code: libc::c_int) -> u32 {
        libc::SECCOMP_RET_ERRNO | code as u32
    }

    /// io_uring makes sockets past this filter, and Landlock doesn't cover the session keyring.
    pub(super) fn socket_filter(network: bool) -> Vec<libc::sock_filter> {
        let op = |code, jt, jf, k| libc::sock_filter { code, jt, jf, k };
        let deny_socket = errno(libc::EACCES);

        let mut filter = vec![
            op(LD_W_ABS, 0, 0, DATA_ARCH),
            op(JEQ_K, 1, 0, ARCH.unwrap_or(0)),
            op(RET_K, 0, 0, libc::SECCOMP_RET_KILL_PROCESS),
            op(LD_W_ABS, 0, 0, DATA_NR),
        ];

        #[cfg(target_arch = "x86_64")]
        filter.extend([
            op(JSET_K, 0, 1, X32_BIT),
            op(RET_K, 0, 0, libc::SECCOMP_RET_KILL_PROCESS),
        ]);
        #[cfg(not(target_arch = "x86_64"))]
        let _ = JSET_K;

        for nr in [
            libc::SYS_io_uring_setup,
            libc::SYS_keyctl,
            libc::SYS_add_key,
            libc::SYS_request_key,
        ] {
            filter.extend([
                op(JEQ_K, 0, 1, nr as u32),
                op(RET_K, 0, 0, errno(libc::EPERM)),
            ]);
        }

        match network {
            false => filter.extend([
                op(JEQ_K, 0, 1, libc::SYS_socket as u32),
                op(RET_K, 0, 0, deny_socket),
                op(RET_K, 0, 0, libc::SECCOMP_RET_ALLOW),
            ]),

            true => filter.extend([
                op(JEQ_K, 1, 0, libc::SYS_socket as u32),
                op(RET_K, 0, 0, libc::SECCOMP_RET_ALLOW),
                op(LD_W_ABS, 0, 0, DATA_ARG0),
                op(JEQ_K, 2, 0, libc::AF_INET as u32),
                op(JEQ_K, 1, 0, libc::AF_INET6 as u32),
                op(RET_K, 0, 0, deny_socket),
                op(RET_K, 0, 0, libc::SECCOMP_RET_ALLOW),
            ]),
        }

        filter
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_come_known_once_and_in_order() {
        let access = Access {
            network: false,
            hosts: None,
            read: vec![
                "videos".into(),
                "library".into(),
                "sparkles".into(),
                "videos".into(),
            ],
        };

        assert_eq!(access.folders(), [Folder::Library, Folder::Videos]);
        for folder in Folder::ALL {
            assert_eq!(Folder::from_key(folder.key()), Some(folder));
        }
    }

    #[test]
    fn the_key_names_every_grant_and_gap() {
        let full = Support::Sandbox {
            abi: 7,
            gaps: Gaps::of_abi(7),
        };
        let old = Support::Sandbox {
            abi: 2,
            gaps: Gaps::of_abi(2),
        };
        let asks = Access {
            network: true,
            hosts: None,
            read: vec!["pictures".into(), "library".into()],
        };

        assert_eq!(
            Tier::of(false, &Access::default(), &full, Vec::new).key(),
            "sandboxed"
        );
        assert_eq!(
            Tier::of(false, &asks, &full, Vec::new).key(),
            "sandboxed network read:library,pictures"
        );
        assert_eq!(
            Tier::of(false, &Access::default(), &old, Vec::new).key(),
            "sandboxed gap:signals gap:truncate"
        );
        assert_eq!(
            Tier::of(
                false,
                &Access::default(),
                &Support::Sandbox {
                    abi: 4,
                    gaps: Gaps::of_abi(4)
                },
                Vec::new
            )
            .key(),
            "sandboxed gap:signals"
        );

        let mut unasked = Gaps::of_abi(4);
        unasked.store = true;
        let whole = Tier::of(
            false,
            &Access::default(),
            &Support::Sandbox {
                abi: 4,
                gaps: unasked,
            },
            Vec::new,
        );
        assert_eq!(whole.key(), "sandboxed gap:signals gap:store");
        assert!(!whole.covered_by("sandboxed gap:signals"));

        assert_eq!(Tier::of(true, &asks, &full, Vec::new), Tier::Unconfined);
        assert_eq!(Tier::of(true, &asks, &full, Vec::new).key(), "unconfined");

        let deno = || vec![PathBuf::from("/home/u/.deno/bin/deno")];
        assert_eq!(
            Tier::of(false, &Access::default(), &full, deno).key(),
            "sandboxed run:/home/u/.deno/bin/deno"
        );

        for why in [Unavailable::NoLandlock, Unavailable::Failed("x".into())] {
            let tier = Tier::of(false, &asks, &Support::Unavailable(why.clone()), || {
                panic!("no install is looked for outside the sandbox")
            });
            assert_eq!(tier, Tier::Permissions(why));
            assert_eq!(tier.key(), "permissions");
            assert!(!tier.sandboxed());
        }
    }

    #[test]
    fn a_failure_is_answered_until_restart() {
        let before = support();
        assert!(!matches!(
            before,
            Support::Unavailable(Unavailable::Failed(_))
        ));

        note_failure("the test said so");
        assert_eq!(
            support(),
            Support::Unavailable(Unavailable::Failed("the test said so".into()))
        );

        *FAILED.lock().unwrap() = None;
        assert_eq!(support(), before);
    }

    #[test]
    fn a_grant_never_holds_home_or_the_data_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp
            .path()
            .join(format!("rox-sandbox-grant-{}", std::process::id()));
        let home = root.join("home");
        let data = home.join(".local/share/rox");
        let music = home.join("Music");
        for dir in [&data, &music] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let (home, data, music) = (
            home.canonicalize().unwrap(),
            data.canonicalize().unwrap(),
            music.canonicalize().unwrap(),
        );

        let grant = |path: &Path| grantable(path, Some(&home), Some(&data));
        assert_eq!(grant(&music), Some(music.clone()));
        assert_eq!(grant(&home), None, "home itself, as xdg-user-dirs can set");
        assert_eq!(grant(&root), None, "above home");
        assert_eq!(grant(Path::new("/")), None);
        assert_eq!(grant(&data.join("..")), None, "around the data folder");
        assert_eq!(grant(&data), None);
        assert_eq!(grant(&root.join("missing")), None, "not there");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_plugins_key_names_its_hosts_and_picked_fields_and_a_renderers_never_does() {
        let full = Support::Sandbox {
            abi: 7,
            gaps: Gaps::of_abi(7),
        };
        let no_namespace = Support::Sandbox {
            abi: 7,
            gaps: Gaps {
                hosts: true,
                ..Gaps::of_abi(7)
            },
        };
        let listed = Access {
            network: false,
            hosts: Some(vec!["api.example.org".into(), "*.cdn.example.org".into()]),
            read: vec!["config:folder".into(), "music".into()],
        };

        assert_eq!(
            Tier::of(false, &listed, &full, Vec::new).key(),
            "sandboxed hosts:api.example.org,*.cdn.example.org read:music pick:folder"
        );
        assert_eq!(
            Tier::of(false, &listed, &no_namespace, Vec::new).key(),
            "sandboxed hosts:api.example.org,*.cdn.example.org read:music pick:folder gap:hosts"
        );

        let renderer = Access {
            network: true,
            hosts: None,
            read: vec!["pictures".into()],
        };
        assert_eq!(
            Tier::of(false, &renderer, &no_namespace, Vec::new).key(),
            "sandboxed network read:pictures"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_picked_folder_is_granted_unless_a_step_to_it_leads_into_roxs_data() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp
            .path()
            .join(format!("rox-sandbox-picked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = |rel: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(&path).unwrap();
            path
        };

        let home = dir("home");
        let data = dir("home/.local/share/rox");
        let own = dir("home/.local/share/rox/plugin-data/lyrics");
        let lyrics = dir("home/lyrics");
        let secrets = dir("home/.ssh");

        symlink(&secrets, own.join("lrc")).unwrap();
        symlink(&own, home.join("from-plugin")).unwrap();

        let (home, data) = (home.canonicalize().unwrap(), data.canonicalize().unwrap());
        let chosen = |path: &Path| chosen_folder(&path.to_string_lossy(), Some(&home), Some(&data));

        assert_eq!(chosen(&lyrics), Ok(lyrics.canonicalize().unwrap()));
        assert_eq!(
            chosen_folder("", Some(&home), Some(&data)),
            Err(NotGranted::Unset)
        );
        assert_eq!(
            chosen_folder("lyrics", Some(&home), Some(&data)),
            Err(NotGranted::NotAbsolute)
        );
        assert_eq!(chosen(&root.join("nowhere")), Err(NotGranted::NotAFolder));
        assert_eq!(chosen(&home), Err(NotGranted::TooWide));
        assert_eq!(
            chosen(&own.join("lrc")),
            Err(NotGranted::TooWide),
            "through the plugin's link"
        );
        assert_eq!(
            chosen(&home.join("from-plugin/lrc")),
            Err(NotGranted::TooWide),
            "through the plugin's folder by another name"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_interpreter_gets_its_install_and_nothing_around_it() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp
            .path()
            .join(format!("rox-sandbox-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = |rel: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(&path).unwrap();
            path
        };
        let file = |rel: &str| {
            let path = root.join(rel);
            std::fs::write(&path, "").unwrap();
            path
        };

        let home = dir("home");
        let data = dir("home/.local/share/rox");
        let package = dir("home/.local/share/rox/plugins/bars");
        let deno = {
            dir("home/.deno/bin");
            file("home/.deno/bin/deno")
        };
        let pyenv = dir("home/.pyenv/versions/3.12.1");
        dir("home/.pyenv/versions/3.12.1/bin");
        dir("home/.pyenv/versions/3.12.1/lib/python3.12");
        let python = file("home/.pyenv/versions/3.12.1/bin/python3.12");
        symlink("python3.12", pyenv.join("bin/python3")).unwrap();
        let venv = dir("home/project/.venv");
        dir("home/project/.venv/bin");
        dir("home/project/.venv/lib/python3.12/site-packages");
        file("home/project/.venv/pyvenv.cfg");
        symlink(pyenv.join("bin/python3"), venv.join("bin/python")).unwrap();
        dir("home/.local/bin");
        dir("home/.local/lib/python3.12");
        symlink(&python, home.join(".local/bin/python3")).unwrap();
        dir("home/bin");
        dir("home/lib/python3.12");
        let loose = file("home/bin/python3");

        let canon = |path: &Path| path.canonicalize().unwrap();
        let (home, data) = (canon(&home), canon(&data));
        let install = |program: &Path| {
            linux::interpreter_install(program, &package, Some(&home), Some(&data))
        };

        assert_eq!(install(&deno), [canon(&deno)], "a single binary, alone");

        let pyenv = canon(&pyenv);
        let pyenv_grants = [pyenv.join("bin"), pyenv.join("lib")];
        assert_eq!(install(&pyenv.join("bin/python3")), pyenv_grants);

        let venv = canon(&venv);
        let mut venv_grants = vec![venv.join("bin"), venv.join("lib"), venv.join("pyvenv.cfg")];
        venv_grants.extend(pyenv_grants.clone());
        assert_eq!(
            install(&venv.join("bin/python")),
            venv_grants,
            "the venv and what it's over"
        );

        assert_eq!(install(&home.join(".local/bin/python3")), pyenv_grants);

        assert_eq!(install(&loose), [canon(&loose)]);

        assert!(install(Path::new("/bin/sh")).is_empty());
        let own = package.join("run");
        std::fs::write(&own, "").unwrap();
        assert!(install(&own).is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_filter_keeps_its_jumps_inside_itself() {
        for network in [false, true] {
            let filter = linux::socket_filter(network);
            for (at, op) in filter.iter().enumerate().filter(|(_, op)| op.code != 0x06) {
                let past = at + 1 + usize::from(op.jt.max(op.jf));
                assert!(past < filter.len(), "{network}: op {at} jumps out");
            }
            assert_eq!(filter.last().unwrap().code, 0x06, "ends on a return");
        }
    }
}
