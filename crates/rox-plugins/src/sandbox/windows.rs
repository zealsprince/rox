//! The Windows sandbox: a registered AppContainer profile per package. The container reads and
//! runs its package and its interpreter's install, changes its cache or data folder, and has no
//! network unless it asks. It runs on a desktop of its own, in a job that refuses it the user's
//! clipboard and windows. What an AppContainer can't be kept off is a gap the card names: the
//! registry, and drives that hold no permissions.
//!
//! A grant is an access entry for the container on a real folder. Each one is noted in a ledger
//! in rox's data folder before it's written and taken off when the package's last process ends,
//! so one a crash leaves behind is taken off at the next start. Nothing here writes an entry on
//! the user's library or standard folders.

use std::collections::HashMap;
use std::ffi::{OsStr, c_void};
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, ERROR_IO_PENDING, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL,
    INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    ConvertStringSidToSidW, EXPLICIT_ACCESS_W, GetNamedSecurityInfoW, NO_MULTIPLE_TRUSTEE,
    REVOKE_ACCESS, SE_FILE_OBJECT, SET_ACCESS, SetEntriesInAclW, SetNamedSecurityInfoW,
    TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
};
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, FreeSid, GetSecurityDescriptorControl, NO_INHERITANCE,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SE_DACL_PROTECTED,
    SECURITY_ATTRIBUTES, SUB_CONTAINERS_AND_OBJECTS_INHERIT, UNPROTECTED_DACL_SECURITY_INFORMATION,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FlushFileBuffers,
    GetDriveTypeW, GetVolumeInformationW, GetVolumePathNameW, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
    ReadFile, WriteFile,
};

const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const FILE_PERSISTENT_ACLS: u32 = 8;
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_WAIT, WaitNamedPipeW,
};
use windows_sys::Win32::System::Threading::CreateEventW;

use super::{Gaps, Support, Unavailable, grantable};

// ── Support ──

static DATA: OnceLock<(PathBuf, Option<Unavailable>)> = OnceLock::new();

/// Where the ledger lives, and whether the volume under it can hold a grant at all.
pub fn note_data_folder(dir: &Path) {
    let verdict = volume_verdict(dir);
    if let Some(why) = &verdict {
        log::warn!(
            "sandbox: {} can't hold the sandbox ({why:?}), packages run with the user's permissions",
            dir.display()
        );
    }

    let _ = DATA.set((dir.to_path_buf(), verdict));
}

pub(super) fn probe() -> Support {
    if let Some((_, Some(why))) = DATA.get() {
        return Support::Unavailable(why.clone());
    }

    Support::Sandbox {
        abi: 0,
        gaps: Gaps {
            registry: true,
            drives: true,
            ..Gaps::default()
        },
    }
}

fn volume_verdict(dir: &Path) -> Option<Unavailable> {
    let mut root = [0u16; 512];
    let path = wide(dir);

    // SAFETY: both buffers are live and the length passed is the root buffer's.
    unsafe {
        if GetVolumePathNameW(path.as_ptr(), root.as_mut_ptr(), root.len() as u32) == 0 {
            return None;
        }
        if GetDriveTypeW(root.as_ptr()) == DRIVE_REMOTE {
            return Some(Unavailable::NetworkDrive);
        }

        let mut flags = 0u32;
        let read = GetVolumeInformationW(
            root.as_ptr(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut flags,
            std::ptr::null_mut(),
            0,
        );
        if read != 0 && flags & FILE_PERSISTENT_ACLS == 0 {
            return Some(Unavailable::NoPermissions);
        }
    }

    None
}

// ── The profile ──

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    /// The AppContainer profile's name, one per package.
    pub name: String,
    pub run: Vec<PathBuf>,
    pub read: Vec<PathBuf>,
    pub write: Vec<PathBuf>,
    /// The internet and the user's own network. Never this machine: that takes an exemption
    /// only an administrator can make.
    pub network: bool,
    pub hosts: Vec<crate::hosts::Target>,
    pub cache: PathBuf,
}

impl Profile {
    pub fn renderer(
        name: &str,
        package: &Path,
        interpreter: &[PathBuf],
        cache: &Path,
        reads: &[PathBuf],
        network: bool,
    ) -> Profile {
        let mut run = vec![package.to_path_buf()];
        run.extend(interpreter.iter().cloned());

        Profile {
            name: name.to_string(),
            run,
            read: reads.to_vec(),
            write: vec![cache.to_path_buf()],
            network,
            hosts: Vec::new(),
            cache: cache.to_path_buf(),
        }
    }

    pub fn plugin(
        name: &str,
        package: &Path,
        interpreter: &[PathBuf],
        home: &Path,
        data: &Path,
        reads: &[PathBuf],
        network: bool,
    ) -> Profile {
        let mut run = vec![package.to_path_buf()];
        run.extend(interpreter.iter().cloned());

        Profile {
            name: name.to_string(),
            run,
            read: reads.to_vec(),
            write: vec![home.to_path_buf(), data.to_path_buf()],
            network,
            hosts: Vec::new(),
            cache: home.to_path_buf(),
        }
    }

    /// The forwarder in the plugin's container is its way out, so it gets no network capability.
    pub fn through_proxy(mut self, hosts: Vec<crate::hosts::Target>) -> Profile {
        self.hosts = hosts;
        self
    }

    /// Its home, its app data and its temp folder all point into its cache folder.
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
            .env("USERPROFILE", cache)
            .env("APPDATA", cache.join("roaming"))
            .env("LOCALAPPDATA", cache.join("local"))
            .env("TEMP", &tmp)
            .env("TMP", &tmp)
            .env("DENO_DIR", cache.join("deno"));

        for name in ["HOMEDRIVE", "HOMEPATH", "TMPDIR"] {
            command.env_remove(name);
        }

        Ok(())
    }

    pub(crate) fn grants(&self) -> Vec<(PathBuf, Rights)> {
        let mut grants = Vec::new();
        for (paths, rights) in [
            (&self.run, Rights::Run),
            (&self.read, Rights::Read),
            (&self.write, Rights::Write),
        ] {
            grants.extend(paths.iter().map(|path| (path.clone(), rights)));
        }

        grants
    }
}

/// `rox.<copy>.<kind>.<id>`, at most 64 characters, the limit on a profile's name. `<copy>`
/// names the data folder, so two copies of rox on one account, an installed one beside a
/// portable one, never share a container or remove each other's profiles.
pub fn profile_name(kind: crate::Kind, id: &str) -> String {
    let letter = match kind {
        crate::Kind::Plugin => "p",
        crate::Kind::Renderer => "r",
    };
    let name = format!("{}{letter}.{id}", own_prefix());
    if name.len() <= 64 {
        return name;
    }

    // An id is at most 64 bytes of ASCII, so the cut always lands on a character.
    let short = hex(id.as_bytes(), 6);
    format!("{}{letter}.{}.{short}", own_prefix(), &id[..36])
}

/// `rox.<copy>.`, from the data folder rox noted at its start.
fn own_prefix() -> String {
    let folder = DATA.get().map(|(dir, _)| dir.as_path());
    format!("rox.{}.", copy_tag(folder))
}

/// Case folded, since two spellings of one path on Windows are one folder.
fn copy_tag(folder: Option<&Path>) -> String {
    let path = folder
        .map(|dir| {
            dir.canonicalize()
                .map(|real| plain(&real))
                .unwrap_or(dir.to_path_buf())
        })
        .unwrap_or_default();

    hex(path.to_string_lossy().to_lowercase().as_bytes(), 4)
}

fn hex(bytes: &[u8], len: usize) -> String {
    use sha2::Digest;

    sha2::Sha256::digest(bytes)[..len]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

// ── Interpreters ──

/// The program file, and when it sits in a Python install or a venv, that install. Never a
/// folder of the system's, which every AppContainer reads already.
pub fn interpreter_install(
    program: &Path,
    package: &Path,
    home: Option<&Path>,
    data: Option<&Path>,
) -> Vec<PathBuf> {
    let Ok(file) = program.canonicalize().map(|path| plain(&path)) else {
        return Vec::new();
    };
    let package = package
        .canonicalize()
        .map(|path| plain(&path))
        .unwrap_or_else(|_| package.to_path_buf());

    let reached = |path: &Path| path.starts_with(&package) || system(path);
    if reached(&file) {
        return Vec::new();
    }

    let mut grants: Vec<PathBuf> = Vec::new();
    let mut add = |path: PathBuf| match grantable(&path, home, data) {
        Some(path) => {
            let path = plain(&path);
            if !reached(&path) && !grants.iter().any(|held| path.starts_with(held)) {
                grants.retain(|held| !held.starts_with(&path));
                grants.push(path);
            }
        }
        None => log::warn!(
            "sandbox: not granting {} for {}: it holds the home, or holds or is inside rox's data folder",
            path.display(),
            program.display()
        ),
    };

    for install in installs_of(&file) {
        add(install);
    }
    add(file);

    grants
}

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

/// A python.org install keeps `python.exe` beside `Lib` and `DLLs`. A venv keeps it in `Scripts`
/// under a folder with `pyvenv.cfg`, whose `home` names the install it runs on.
fn installs_of(file: &Path) -> Vec<PathBuf> {
    let Some(dir) = file.parent() else {
        return Vec::new();
    };

    let venv = [dir, dir.parent().unwrap_or(dir)]
        .into_iter()
        .find(|at| at.join("pyvenv.cfg").is_file());
    if let Some(venv) = venv {
        let mut found = vec![venv.to_path_buf()];
        let base = std::fs::read_to_string(venv.join("pyvenv.cfg"))
            .ok()
            .and_then(|text| {
                text.lines().find_map(|line| {
                    let (key, value) = line.split_once('=')?;
                    (key.trim() == "home").then(|| PathBuf::from(value.trim()))
                })
            });
        if let Some(base) = base.and_then(|base| base.canonicalize().ok()) {
            let base = plain(&base);
            if python_install(&base) {
                found.push(base);
            }
        }
        return found;
    }

    match python_install(dir) {
        true => vec![dir.to_path_buf()],
        false => Vec::new(),
    }
}

fn python_install(dir: &Path) -> bool {
    dir.join("Lib").is_dir() && dir.join("DLLs").is_dir()
}

/// Every AppContainer reads and runs these already, through ALL APPLICATION PACKAGES.
pub(crate) fn system(path: &Path) -> bool {
    ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
        .filter_map(|root| PathBuf::from(root).canonicalize().ok())
        .any(|root| path.starts_with(plain(&root)))
}

/// `canonicalize` answers with a `\\?\` path, which reads badly on the card.
pub(crate) fn plain(path: &Path) -> PathBuf {
    let text = path.as_os_str().to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}

// ── Profiles and SIDs ──

/// Registers the profile if it isn't yet and answers its SID as a string.
pub fn container(name: &str) -> Result<String, String> {
    let wide_name = wide(name);
    let mut sid: PSID = std::ptr::null_mut();

    // SAFETY: the name is NUL-terminated and the SID each call answers is freed below.
    unsafe {
        let made = CreateAppContainerProfile(
            wide_name.as_ptr(),
            wide_name.as_ptr(),
            wide_name.as_ptr(),
            std::ptr::null(),
            0,
            &mut sid,
        );
        if made == hresult(ERROR_ALREADY_EXISTS) {
            let derived = DeriveAppContainerSidFromAppContainerName(wide_name.as_ptr(), &mut sid);
            if derived != 0 {
                return Err(format!("its AppContainer profile: {derived:#x}"));
            }
        } else if made != 0 {
            return Err(format!("its AppContainer profile: {made:#x}"));
        }

        let text = sid_text(sid);
        FreeSid(sid);
        record_folder(name);
        text
    }
}

/// Windows keeps no description of a profile anywhere rox can read back, so the data folder that
/// made it is a value of rox's own key, named for the profile.
const FOLDERS: &str = r"Software\rox\Sandbox profiles";

fn record_folder(name: &str) {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};

    let Some((dir, _)) = DATA.get() else {
        return;
    };
    let folder = dir
        .canonicalize()
        .map(|real| plain(&real))
        .unwrap_or(dir.clone());
    let text = wide(&folder);

    // SAFETY: every string is NUL-terminated and the data length is the text's, in bytes.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(FOLDERS).as_ptr(),
            wide(name).as_ptr(),
            REG_SZ,
            text.as_ptr().cast(),
            (text.len() * 2) as u32,
        );
    }
}

fn recorded_folder(name: &str) -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};

    let mut text = [0u16; 1024];
    let mut bytes = (text.len() * 2) as u32;

    // SAFETY: the buffer is passed with its length in bytes.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(FOLDERS).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if read != 0 {
        return None;
    }

    let len = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    Some(PathBuf::from(String::from_utf16_lossy(&text[..len])))
}

fn drop_folder(name: &str) {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteKeyValueW};

    // SAFETY: both strings are NUL-terminated.
    unsafe {
        RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            wide(FOLDERS).as_ptr(),
            wide(name).as_ptr(),
        );
    }
}

fn hresult(code: u32) -> i32 {
    (0x8007_0000 | (code & 0xFFFF)) as i32
}

/// SAFETY: `sid` must be a valid SID.
unsafe fn sid_text(sid: PSID) -> Result<String, String> {
    let mut text: *mut u16 = std::ptr::null_mut();

    // SAFETY: see the function's contract; the string is freed with LocalFree.
    unsafe {
        if ConvertSidToStringSidW(sid, &mut text) == 0 {
            return Err(format!("its SID: {}", io::Error::last_os_error()));
        }
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        let out = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text as HLOCAL);
        Ok(out)
    }
}

pub(crate) struct Sid(PSID);

impl Sid {
    pub(crate) fn parse(text: &str) -> Result<Sid, String> {
        let mut sid: PSID = std::ptr::null_mut();

        // SAFETY: the string is NUL-terminated; the SID is freed on drop.
        let parsed = unsafe { ConvertStringSidToSidW(wide(text).as_ptr(), &mut sid) };
        if parsed == 0 {
            return Err(format!("SID {text}: {}", io::Error::last_os_error()));
        }

        Ok(Sid(sid))
    }

    pub(crate) fn raw(&self) -> PSID {
        self.0
    }
}

impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: ConvertStringSidToSidW's SID is freed with LocalFree, once.
        unsafe {
            LocalFree(self.0 as HLOCAL);
        }
    }
}

/// Unregisters a package's profile. Its grants are taken off first.
pub fn forget(name: &str) {
    revoke_profile(name);

    // SAFETY: the name is NUL-terminated.
    let deleted = unsafe { DeleteAppContainerProfile(wide(name).as_ptr()) };
    match deleted {
        0 => {
            drop_folder(name);
            log::info!("sandbox: removed the profile {name}")
        }
        code => log::warn!("sandbox: couldn't remove the profile {name}: {code:#x}"),
    }
}

const MAPPINGS: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Mappings";

/// Every profile rox registered on this account, by name.
pub fn profiles() -> Vec<String> {
    monikers()
}

/// Every profile rox registered on this account, with the data folder that made it.
fn registered() -> Vec<(String, Option<PathBuf>)> {
    monikers()
        .into_iter()
        .map(|name| {
            let folder = recorded_folder(&name);
            (name, folder)
        })
        .collect()
}

fn monikers() -> Vec<String> {
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW,
        RegOpenKeyExW,
    };

    let mut names = Vec::new();
    let mut key: HKEY = std::ptr::null_mut();

    // SAFETY: the key is opened and closed here, and every buffer is passed with its length.
    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(MAPPINGS).as_ptr(),
            0,
            KEY_READ,
            &mut key,
        ) != 0
        {
            return names;
        }

        for index in 0.. {
            let mut sub = [0u16; 256];
            let mut len = sub.len() as u32;
            let found = RegEnumKeyExW(
                key,
                index,
                sub.as_mut_ptr(),
                &mut len,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if found != 0 {
                break;
            }

            let mut value = [0u16; 256];
            let mut bytes = (value.len() * 2) as u32;
            let read = RegGetValueW(
                key,
                sub.as_ptr(),
                wide("Moniker").as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                value.as_mut_ptr().cast(),
                &mut bytes,
            );
            if read != 0 {
                continue;
            }

            let len = value.iter().position(|&c| c == 0).unwrap_or(value.len());
            let moniker = String::from_utf16_lossy(&value[..len]);
            if moniker.starts_with("rox.") {
                names.push(moniker);
            }
        }

        RegCloseKey(key);
    }

    names
}

/// At start, before any package runs: takes off every grant a crash left.
pub fn sweep_grants() {
    let left = Ledger::read();
    for entry in &left {
        if let Err(e) = set_access(&entry.path, &entry.sid, None) {
            log::warn!(
                "sandbox: couldn't take off {}'s grant on {}: {e}",
                entry.profile,
                entry.path.display()
            );
        }
    }
    if !left.is_empty() {
        log::info!(
            "sandbox: took off {} grants left by the last run",
            left.len()
        );
        Ledger::write(&[]);
    }
}

/// Removes this copy's profiles of packages that aren't installed, and another copy's once its
/// data folder is gone. A folder on a drive that isn't there now, unplugged or a network share
/// that's down, counts as there: its profiles stay.
pub fn sweep_profiles(installed: &[String]) {
    let own = own_prefix();

    for (name, folder) in registered() {
        let gone = match name.starts_with(&own) {
            true => !installed.contains(&name),
            false => folder.as_deref().is_some_and(folder_gone),
        };
        if gone {
            forget(&name);
        }
    }
}

/// Its volume answers and it isn't on it. A profile from before the folder was recorded names
/// none, and stays.
fn folder_gone(folder: &Path) -> bool {
    let mut root = [0u16; 512];
    let path = wide(folder);

    // SAFETY: the buffer is passed with its length.
    let found = unsafe { GetVolumePathNameW(path.as_ptr(), root.as_mut_ptr(), root.len() as u32) };
    if found == 0 {
        return false;
    }

    // DRIVE_FIXED, and only once it's mounted: an unplugged drive's root doesn't answer.
    // SAFETY: the root is NUL-terminated.
    let fixed = unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_FIXED;
    let len = root.iter().position(|&c| c == 0).unwrap_or(root.len());
    let root = PathBuf::from(String::from_utf16_lossy(&root[..len]));

    fixed && root.is_dir() && !folder.exists()
}

// ── Grants ──

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rights {
    Run,
    Read,
    Write,
}

impl Rights {
    /// FILE_GENERIC_READ, with FILE_GENERIC_EXECUTE to run, or the rights of Modify to write.
    /// Never WRITE_DAC or WRITE_OWNER.
    fn mask(self) -> u32 {
        match self {
            Rights::Run => 0x0012_00A9,
            Rights::Read => 0x0012_0089,
            Rights::Write => 0x0013_01BF,
        }
    }
}

/// Puts the container's entry on `path`, or takes every entry it has there off with `None`.
pub(crate) fn set_access(path: &Path, sid: &str, rights: Option<Rights>) -> Result<(), String> {
    let _held = AclLock::take()?;
    change_access(path, sid, rights)
}

/// One change to a folder's permissions at a time in this session: each is read, changed and
/// written whole, so two copies of rox granting on one Python install would lose one.
struct AclLock(OwnedHandle);

impl AclLock {
    fn take() -> Result<AclLock, String> {
        use windows_sys::Win32::Foundation::{WAIT_ABANDONED, WAIT_OBJECT_0};
        use windows_sys::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};

        // A package can't reach this: an AppContainer's Local names are a namespace of its own.
        let name = wide(r"Local\rox-sandbox-permissions");

        // SAFETY: the name is NUL-terminated and the handle is owned from here.
        unsafe {
            let mutex = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if mutex.is_null() {
                return Err(format!(
                    "can't wait for another rox changing permissions: {}",
                    io::Error::last_os_error()
                ));
            }
            let mutex = OwnedHandle::from_raw_handle(mutex.cast());

            // Abandoned means a rox died holding it. Each write is whole, so what it left reads.
            match WaitForSingleObject(mutex.as_raw_handle() as HANDLE, 10_000) {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(AclLock(mutex)),
                _ => Err("another rox has been changing permissions for 10 seconds".into()),
            }
        }
    }
}

impl Drop for AclLock {
    fn drop(&mut self) {
        // SAFETY: this thread took the mutex in `take`.
        unsafe {
            windows_sys::Win32::System::Threading::ReleaseMutex(self.0.as_raw_handle() as HANDLE);
        }
    }
}

fn change_access(path: &Path, sid: &str, rights: Option<Rights>) -> Result<(), String> {
    let name = wide(path);
    let sid = Sid::parse(sid)?;
    let dir = path.is_dir();

    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();

    // SAFETY: every pointer is live for the call; what the calls allocate is freed with
    // LocalFree before return.
    unsafe {
        let read = GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut dacl,
            std::ptr::null_mut(),
            &mut descriptor,
        );
        if read != 0 {
            return Err(format!(
                "can't read the permissions of {}: {}",
                path.display(),
                io::Error::from_raw_os_error(read as i32)
            ));
        }

        // No list at all lets everyone do anything. One built from nothing would hold only the
        // container's entry and lock the user out of their own folder.
        if dacl.is_null() {
            LocalFree(descriptor as HLOCAL);
            return match rights {
                Some(_) => Err(format!(
                    "{} has no permissions list, so anyone may change it: rox won't write one",
                    path.display()
                )),
                None => Ok(()),
            };
        }

        let mut control = 0u16;
        let mut revision = 0u32;
        GetSecurityDescriptorControl(descriptor, &mut control, &mut revision);
        let protection = match control & SE_DACL_PROTECTED != 0 {
            true => PROTECTED_DACL_SECURITY_INFORMATION,
            false => UNPROTECTED_DACL_SECURITY_INFORMATION,
        };

        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: rights.map(Rights::mask).unwrap_or(0),
            grfAccessMode: match rights {
                Some(_) => SET_ACCESS,
                None => REVOKE_ACCESS,
            },
            grfInheritance: match dir {
                true => SUB_CONTAINERS_AND_OBJECTS_INHERIT,
                false => NO_INHERITANCE,
            },
            Trustee: TRUSTEE_W {
                pMultipleTrustee: std::ptr::null_mut(),
                MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_UNKNOWN,
                ptstrName: sid.raw().cast(),
            },
        };

        let mut changed: *mut ACL = std::ptr::null_mut();
        let made = SetEntriesInAclW(1, &entry, dacl, &mut changed);
        if made != 0 {
            LocalFree(descriptor as HLOCAL);
            return Err(format!(
                "can't build the permissions of {}: {}",
                path.display(),
                io::Error::from_raw_os_error(made as i32)
            ));
        }

        let set = SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | protection,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            changed,
            std::ptr::null(),
        );
        LocalFree(changed as HLOCAL);
        LocalFree(descriptor as HLOCAL);

        if set != 0 {
            return Err(format!(
                "rox can't change the permissions of {}: {}",
                path.display(),
                io::Error::from_raw_os_error(set as i32)
            ));
        }
    }

    Ok(())
}

/// How many live processes hold each grant, so the last one to end takes it off.
static HELD: Mutex<Option<HashMap<(String, PathBuf), usize>>> = Mutex::new(None);

/// Taken off on drop, on a thread of its own: a large install takes seconds.
pub(crate) struct Granted {
    profile: String,
    sid: String,
    paths: Vec<PathBuf>,
}

/// Put on at every start, after the files are in place: a file moved into a granted folder keeps
/// its old permissions until the folder's are set again.
pub(crate) fn grant(profile: &Profile, sid: &str) -> Result<Granted, String> {
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    let counts = held.get_or_insert_with(HashMap::new);

    let mut granted = Granted {
        profile: profile.name.clone(),
        sid: sid.to_string(),
        paths: Vec::new(),
    };

    for (path, rights) in profile.grants() {
        if rights == Rights::Write {
            std::fs::create_dir_all(&path)
                .map_err(|e| format!("could not create {}: {e}", path.display()))?;
        }

        Ledger::add(&profile.name, sid, &path);
        if let Err(e) = set_access(&path, sid, Some(rights)) {
            drop(held);
            let _ = set_access(&path, sid, None);
            Ledger::remove(sid, &path);
            drop(granted);
            return Err(e);
        }

        *counts.entry((sid.to_string(), path.clone())).or_default() += 1;
        granted.paths.push(path);
    }

    Ok(granted)
}

impl Drop for Granted {
    fn drop(&mut self) {
        let (profile, sid, paths) = (
            std::mem::take(&mut self.profile),
            std::mem::take(&mut self.sid),
            std::mem::take(&mut self.paths),
        );
        if paths.is_empty() {
            return;
        }

        let release = move || release(&profile, &sid, &paths);
        if std::thread::Builder::new()
            .name("sandbox-revoke".into())
            .spawn(release.clone())
            .is_err()
        {
            release();
        }
    }
}

fn release(profile: &str, sid: &str, paths: &[PathBuf]) {
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    let counts = held.get_or_insert_with(HashMap::new);

    for path in paths {
        let key = (sid.to_string(), path.clone());

        // Taken off already, by an uninstall.
        let Some(held) = counts.get(&key).copied() else {
            continue;
        };
        let left = held.saturating_sub(1);
        if left > 0 {
            counts.insert(key, left);
            continue;
        }

        counts.remove(&key);
        match set_access(path, sid, None) {
            Ok(()) => Ledger::remove(sid, path),
            Err(e) => log::warn!(
                "sandbox: couldn't take off {profile}'s grant on {}, the next start will: {e}",
                path.display()
            ),
        }
    }
}

fn revoke_profile(name: &str) {
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    let counts = held.get_or_insert_with(HashMap::new);

    for entry in Ledger::read()
        .into_iter()
        .filter(|entry| entry.profile == name)
    {
        counts.remove(&(entry.sid.clone(), entry.path.clone()));
        match set_access(&entry.path, &entry.sid, None) {
            Ok(()) => Ledger::remove(&entry.sid, &entry.path),
            Err(e) => log::warn!(
                "sandbox: couldn't take off {name}'s grant on {}: {e}",
                entry.path.display()
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
struct Entry {
    profile: String,
    sid: String,
    path: PathBuf,
}

/// Each grant, written down before it's put on.
struct Ledger;

static LEDGER: Mutex<()> = Mutex::new(());

impl Ledger {
    fn path() -> Option<PathBuf> {
        DATA.get().map(|(dir, _)| dir.join("sandbox-grants.json"))
    }

    fn read() -> Vec<Entry> {
        let Some(path) = Ledger::path() else {
            return Vec::new();
        };

        std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn write(entries: &[Entry]) {
        let Some(path) = Ledger::path() else {
            return;
        };

        let partial = path.with_extension("json.tmp");
        let written = serde_json::to_vec_pretty(entries)
            .map_err(io::Error::other)
            .and_then(|bytes| std::fs::write(&partial, bytes))
            .and_then(|()| std::fs::rename(&partial, &path));
        if let Err(e) = written {
            log::warn!("sandbox: couldn't write {}: {e}", path.display());
        }
    }

    fn add(profile: &str, sid: &str, path: &Path) {
        let _held = LEDGER.lock().unwrap_or_else(|e| e.into_inner());
        let mut entries = Ledger::read();
        let entry = Entry {
            profile: profile.to_string(),
            sid: sid.to_string(),
            path: path.to_path_buf(),
        };
        if !entries.contains(&entry) {
            entries.push(entry);
            Ledger::write(&entries);
        }
    }

    fn remove(sid: &str, path: &Path) {
        let _held = LEDGER.lock().unwrap_or_else(|e| e.into_inner());
        let mut entries = Ledger::read();
        let before = entries.len();
        entries.retain(|entry| !(entry.sid == sid && entry.path == path));
        if entries.len() != before {
            Ledger::write(&entries);
        }
    }
}

/// What the ledger holds, for a test that checks a crash's leftovers are found.
pub fn ledger_paths() -> Vec<PathBuf> {
    Ledger::read().into_iter().map(|entry| entry.path).collect()
}

/// How many entries on `path`, its own or inherited, name the container.
pub fn entries(path: &Path, sid: &str) -> Result<usize, String> {
    use windows_sys::Win32::Security::{ACCESS_ALLOWED_ACE, ACE_HEADER, EqualSid, GetAce};

    let sid = Sid::parse(sid)?;
    let name = wide(path);
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();

    // SAFETY: the DACL points into the descriptor, which is freed once after the walk; each ACE
    // is read through its header before its body.
    unsafe {
        let read = GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut dacl,
            std::ptr::null_mut(),
            &mut descriptor,
        );
        if read != 0 {
            return Err(io::Error::from_raw_os_error(read as i32).to_string());
        }

        let mut found = 0;
        let count = if dacl.is_null() { 0 } else { (*dacl).AceCount };
        for index in 0..u32::from(count) {
            let mut ace: *mut c_void = std::ptr::null_mut();
            if GetAce(dacl, index, &mut ace) == 0 {
                continue;
            }

            // Allowed and denied entries keep the SID at the same place.
            let header = &*(ace as *const ACE_HEADER);
            if header.AceType > 1 {
                continue;
            }
            let body = ace as *const ACCESS_ALLOWED_ACE;
            let at = std::ptr::addr_of!((*body).SidStart) as PSID;
            if EqualSid(at, sid.raw()) != 0 {
                found += 1;
            }
        }

        LocalFree(descriptor as HLOCAL);
        Ok(found)
    }
}

// ── The desktop ──

/// Nothing of the user's is drawn on it, so a package can't capture the screen, find the user's
/// windows or message them.
pub(crate) struct Desktop {
    handle: *mut c_void,
    pub(crate) name: String,
}

// SAFETY: a desktop handle is a kernel object reference, usable from any thread.
unsafe impl Send for Desktop {}

static DESKTOPS: AtomicU32 = AtomicU32::new(0);

impl Desktop {
    pub(crate) fn new(sid: &str) -> Result<Desktop, String> {
        use windows_sys::Win32::System::StationsAndDesktops::CreateDesktopW;

        let name = format!(
            "rox-{}-{}",
            std::process::id(),
            DESKTOPS.fetch_add(1, Ordering::Relaxed)
        );
        let security = Descriptor::new(&format!(
            "D:P(A;;GA;;;OW)(A;;GA;;;SY)(A;;GA;;;{sid})S:(ML;;NW;;;LW)"
        ))?;

        // SAFETY: the name is NUL-terminated and the descriptor outlives the call.
        let handle = unsafe {
            CreateDesktopW(
                wide(&name).as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                0x1000_0000,
                &security.attributes(),
            )
        };
        if handle.is_null() {
            return Err(format!("its desktop: {}", io::Error::last_os_error()));
        }

        Ok(Desktop { handle, name })
    }

    pub(crate) fn path(&self) -> String {
        format!(r"WinSta0\{}", self.name)
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        use windows_sys::Win32::System::StationsAndDesktops::CloseDesktop;

        // SAFETY: the handle came from CreateDesktopW and is closed once.
        unsafe {
            CloseDesktop(self.handle);
        }
    }
}

pub(crate) struct Descriptor(PSECURITY_DESCRIPTOR);

// SAFETY: the descriptor is owned memory, read only after it's made.
unsafe impl Send for Descriptor {}

impl Descriptor {
    pub(crate) fn new(sddl: &str) -> Result<Descriptor, String> {
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();

        // SAFETY: the string is NUL-terminated; the descriptor is freed on drop.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(sddl).as_ptr(),
                1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        };
        if made == 0 {
            return Err(format!("{sddl}: {}", io::Error::last_os_error()));
        }

        Ok(Descriptor(descriptor))
    }

    pub(crate) fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        }
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion, freed once.
        unsafe {
            LocalFree(self.0 as HLOCAL);
        }
    }
}

// ── The host list: a forwarder in the container, a pipe to rox ──
//
// The container has no network capability. A forwarder started from rox's own binary in the
// plugin's container listens on its loopback, which nothing outside the container reaches, and
// carries each connection to rox over a named pipe only that container may open. rox hands it to
// the proxy, which checks the host and dials. On the pipe each direction is a run of frames, a
// four-byte length and that many bytes, and a frame of length 0 ends that direction.

const FRAME_MAX: usize = 32 * 1024;

/// Overlapped I/O waited on at once: a synchronous handle serialises a read and a write, so a
/// read waiting for the far end would hold up every write.
pub(crate) struct Pipe(OwnedHandle);

// SAFETY: a pipe handle is a kernel object reference, usable from any thread.
unsafe impl Sync for Pipe {}

impl Pipe {
    fn io(&self, buf: *mut u8, len: usize, write: bool) -> io::Result<usize> {
        let handle = self.0.as_raw_handle() as HANDLE;

        // SAFETY: the event and the OVERLAPPED live until the wait returns, and the buffer is
        // the caller's for that time.
        unsafe {
            let event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            if event.is_null() {
                return Err(io::Error::last_os_error());
            }
            let event = OwnedHandle::from_raw_handle(event.cast());

            let mut overlapped: OVERLAPPED = std::mem::zeroed();
            overlapped.hEvent = event.as_raw_handle() as HANDLE;
            let mut done = 0u32;

            let started = match write {
                true => WriteFile(
                    handle,
                    buf,
                    len as u32,
                    std::ptr::null_mut(),
                    &mut overlapped,
                ),
                false => ReadFile(
                    handle,
                    buf,
                    len as u32,
                    std::ptr::null_mut(),
                    &mut overlapped,
                ),
            };
            if started == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                    return Err(error);
                }
            }

            if GetOverlappedResult(handle, &overlapped, &mut done, 1) == 0 {
                return Err(io::Error::last_os_error());
            }

            Ok(done as usize)
        }
    }

    fn read_exact(&self, buf: &mut [u8]) -> io::Result<()> {
        let mut at = 0;
        while at < buf.len() {
            match self.io(buf[at..].as_mut_ptr(), buf.len() - at, false) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => at += n,
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn write_all(&self, buf: &[u8]) -> io::Result<()> {
        let mut at = 0;
        while at < buf.len() {
            match self.io(buf[at..].as_ptr().cast_mut(), buf.len() - at, true) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => at += n,
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn frame(&self, bytes: &[u8]) -> io::Result<()> {
        let mut out = Vec::with_capacity(bytes.len() + 4);
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(bytes);
        self.write_all(&out)
    }

    /// `None` at the end of the far end's direction, or when the pipe goes.
    fn next(&self, buf: &mut Vec<u8>) -> Option<()> {
        let mut len = [0u8; 4];
        self.read_exact(&mut len).ok()?;
        let len = u32::from_le_bytes(len) as usize;
        if len == 0 || len > FRAME_MAX {
            return None;
        }

        buf.resize(len, 0);
        self.read_exact(buf).ok()
    }

    fn raw(&self) -> HANDLE {
        self.0.as_raw_handle() as HANDLE
    }
}

/// Both directions of one connection, until each has ended.
fn splice(pipe: Pipe, tcp: TcpStream, server: bool) {
    let pipe = Arc::new(pipe);
    let (Ok(tcp_in), Ok(tcp_out)) = (tcp.try_clone(), tcp.try_clone()) else {
        return;
    };

    let up = {
        let pipe = Arc::clone(&pipe);
        std::thread::Builder::new()
            .name("sandbox-relay".into())
            .spawn(move || {
                let mut buf = Vec::new();
                let mut tcp = tcp_out;
                while pipe.next(&mut buf).is_some() {
                    if tcp.write_all(&buf).is_err() {
                        let _ = tcp.shutdown(Shutdown::Both);
                        return;
                    }
                }
                let _ = tcp.shutdown(Shutdown::Write);
            })
    };

    let mut tcp = tcp_in;
    let mut buf = vec![0u8; FRAME_MAX];
    loop {
        match tcp.read(&mut buf) {
            Ok(0) | Err(_) => {
                let _ = pipe.frame(&[]);
                break;
            }
            Ok(n) => {
                if pipe.frame(&buf[..n]).is_err() {
                    let _ = tcp.shutdown(Shutdown::Both);
                    break;
                }
            }
        }
    }

    if let Ok(up) = up {
        let _ = up.join();
    }

    if server {
        // SAFETY: the handle is the pipe's own, open until `pipe` drops.
        unsafe {
            FlushFileBuffers(pipe.raw());
            DisconnectNamedPipe(pipe.raw());
        }
    }
}

/// rox's end: a pipe server that hands each connection to the proxy listening at `proxy`.
pub(crate) struct Relay {
    pub(crate) name: String,
    stopped: Arc<AtomicBool>,
}

impl Relay {
    pub(crate) fn start(sid: &str, proxy: SocketAddr, tag: &str) -> Result<Relay, String> {
        let name = format!(
            r"\\.\pipe\rox-proxy-{}-{}-{:x}",
            std::process::id(),
            DESKTOPS.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        );
        // The container may read and write data and nothing else: no FILE_CREATE_PIPE_INSTANCE,
        // so it can't serve this name itself to a client that comes looking for rox.
        let security = Descriptor::new(&format!(
            "D:P(A;;GA;;;SY)(A;;GA;;;OW)(A;;{PIPE_CLIENT:#x};;;{sid})S:(ML;;NW;;;LW)"
        ))?;
        let first = instance(&name, &security, true)?;

        let stopped = Arc::new(AtomicBool::new(false));
        let accepting = Arc::clone(&stopped);
        let pipe_name = name.clone();
        let open = Arc::new(AtomicUsize::new(0));
        std::thread::Builder::new()
            .name(format!("{tag}-relay"))
            .spawn(move || {
                let mut waiting = first;
                loop {
                    let connected = accept(&waiting);
                    if accepting.load(Ordering::Acquire) {
                        return;
                    }

                    // No more connections than the proxy takes: the next one waits for a slot.
                    while open.load(Ordering::Acquire) >= RELAY_MAX {
                        if accepting.load(Ordering::Acquire) {
                            return;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(50));
                    }

                    let next = match instance(&pipe_name, &security, false) {
                        Ok(next) => next,
                        Err(e) => {
                            log::warn!("sandbox: the proxy's pipe stopped: {e}");
                            return;
                        }
                    };
                    let taken = std::mem::replace(&mut waiting, next);
                    if !connected {
                        continue;
                    }

                    open.fetch_add(1, Ordering::AcqRel);
                    let counted = Arc::clone(&open);
                    let spawned = std::thread::Builder::new()
                        .name("sandbox-relay".into())
                        .spawn(move || {
                            match TcpStream::connect(proxy) {
                                Ok(tcp) => splice(taken, tcp, true),
                                Err(e) => log::warn!("sandbox: the proxy didn't answer: {e}"),
                            }
                            counted.fetch_sub(1, Ordering::AcqRel);
                        });
                    if spawned.is_err() {
                        open.fetch_sub(1, Ordering::AcqRel);
                    }
                }
            })
            .map_err(|e| format!("the proxy's pipe: {e}"))?;

        Ok(Relay { name, stopped })
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);

        // Wakes the accept loop waiting on its instance.
        let _ = open_pipe(&self.name, 0);
    }
}

/// FILE_READ_DATA, FILE_WRITE_DATA, FILE_READ_ATTRIBUTES and SYNCHRONIZE: what a client
/// needs, without FILE_CREATE_PIPE_INSTANCE, which GENERIC_WRITE carries.
const PIPE_CLIENT: u32 = 0x0010_0083;

const SECURITY_SQOS_PRESENT: u32 = 0x0010_0000;
const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;

/// Connections the relay carries at once, the proxy's own limit.
const RELAY_MAX: usize = crate::proxy::MAX_CONNECTIONS;

/// Waits for a client on an instance opened for overlapped I/O, which needs an OVERLAPPED of
/// its own: without one the call can answer before anything connected.
fn accept(pipe: &Pipe) -> bool {
    // SAFETY: the event and the OVERLAPPED live until the wait returns.
    unsafe {
        let event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
        if event.is_null() {
            return false;
        }
        let event = OwnedHandle::from_raw_handle(event.cast());

        let mut overlapped: OVERLAPPED = std::mem::zeroed();
        overlapped.hEvent = event.as_raw_handle() as HANDLE;

        if ConnectNamedPipe(pipe.raw(), &mut overlapped) != 0 {
            return true;
        }
        match io::Error::last_os_error()
            .raw_os_error()
            .map(|code| code as u32)
        {
            Some(ERROR_PIPE_CONNECTED) => true,
            Some(ERROR_IO_PENDING) => {
                let mut done = 0u32;
                GetOverlappedResult(pipe.raw(), &overlapped, &mut done, 1) != 0
            }
            _ => false,
        }
    }
}

fn instance(name: &str, security: &Descriptor, first: bool) -> Result<Pipe, String> {
    let mut mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if first {
        mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }

    // SAFETY: the name is NUL-terminated and the attributes outlive the call.
    let handle = unsafe {
        CreateNamedPipeW(
            wide(name).as_ptr(),
            mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            RELAY_MAX as u32 + 1,
            FRAME_MAX as u32 + 4,
            FRAME_MAX as u32 + 4,
            0,
            &security.attributes(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(format!("{name}: {}", io::Error::last_os_error()));
    }

    // SAFETY: just made, owned nowhere else.
    Ok(Pipe(unsafe { OwnedHandle::from_raw_handle(handle.cast()) }))
}

fn open_pipe(name: &str, wait_ms: u32) -> io::Result<Pipe> {
    let name = wide(name);

    for _ in 0..50 {
        // SAFETY: the name is NUL-terminated; the handle is owned below.
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                PIPE_CLIENT,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                // Whoever serves the name learns who connected and can act as them no further.
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                std::ptr::null_mut(),
            )
        };
        if handle != INVALID_HANDLE_VALUE {
            // SAFETY: just opened, owned nowhere else.
            return Ok(Pipe(unsafe { OwnedHandle::from_raw_handle(handle.cast()) }));
        }

        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_PIPE_BUSY as i32) || wait_ms == 0 {
            return Err(error);
        }

        // SAFETY: the name is NUL-terminated.
        unsafe {
            WaitNamedPipeW(name.as_ptr(), wait_ms);
        }
    }

    Err(io::ErrorKind::TimedOut.into())
}

/// The forwarder, run from rox's own binary in the plugin's container. It answers the port it
/// listens on, then carries every connection to rox's pipe.
pub(crate) fn forward(pipe: &str, out: &mut dyn Write) -> i32 {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener,
        Err(e) => {
            let _ = writeln!(out, "{} failed listening: {e}", crate::process::MARK);
            return 1;
        }
    };
    let port = listener.local_addr().map(|at| at.port()).unwrap_or(0);
    let _ = writeln!(out, "{} port {port}", crate::process::MARK);
    let _ = out.flush();

    for plugin in listener.incoming() {
        let Ok(plugin) = plugin else {
            continue;
        };
        let pipe = pipe.to_string();
        let _ = std::thread::Builder::new()
            .name("forward".into())
            .spawn(move || match open_pipe(&pipe, 2000) {
                Ok(to_rox) => splice(to_rox, plugin, false),
                Err(_) => {
                    let _ = plugin.shutdown(Shutdown::Both);
                }
            });
    }

    0
}

pub(crate) fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain(Some(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_id_still_makes_a_short_name() {
        let long = "a".repeat(64);
        let name = profile_name(crate::Kind::Renderer, &long);
        assert!(name.len() <= 64, "{name}");
        assert_ne!(name, profile_name(crate::Kind::Renderer, &"b".repeat(64)));

        let tones = profile_name(crate::Kind::Plugin, "tones");
        assert!(
            tones.starts_with("rox.") && tones.ends_with(".p.tones"),
            "{tones}"
        );
        assert_eq!(tones.len(), "rox.12345678.p.tones".len());
    }

    #[test]
    fn two_data_folders_name_two_copies() {
        let one = copy_tag(Some(Path::new(r"C:\Users\me\AppData\Roaming\rox")));
        let other = copy_tag(Some(Path::new(r"D:\rox-portable\rox-data")));
        assert_ne!(one, other);
        assert_eq!(
            one,
            copy_tag(Some(Path::new(r"c:\users\ME\appdata\roaming\ROX"))),
            "one folder however it's spelled"
        );
    }

    #[test]
    fn a_python_install_is_found_beside_its_exe_and_a_venv_names_its_base() {
        let tmp = tempfile::tempdir().unwrap();
        let root = plain(&tmp.path().canonicalize().unwrap());
        let home = root.join("home");
        let data = root.join("home/AppData/Roaming/rox");
        let package = data.join("plugins/p");
        let python = home.join("Python313");
        for dir in [&package, &python.join("Lib"), &python.join("DLLs")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(python.join("python.exe"), "").unwrap();
        let venv = home.join("project/.venv");
        std::fs::create_dir_all(venv.join("Scripts")).unwrap();
        std::fs::write(venv.join("Scripts/python.exe"), "").unwrap();
        std::fs::write(
            venv.join("pyvenv.cfg"),
            format!("home = {}\n", python.display()),
        )
        .unwrap();
        let deno = home.join(".deno/bin/deno.exe");
        std::fs::create_dir_all(deno.parent().unwrap()).unwrap();
        std::fs::write(&deno, "").unwrap();

        let install =
            |program: &Path| interpreter_install(program, &package, Some(&home), Some(&data));
        assert_eq!(
            install(&python.join("python.exe")),
            std::slice::from_ref(&python)
        );
        assert_eq!(
            install(&venv.join("Scripts/python.exe")),
            [venv.clone(), python.clone()]
        );
        assert_eq!(install(&deno), std::slice::from_ref(&deno));

        let own = package.join("run.exe");
        std::fs::write(&own, "").unwrap();
        assert!(install(&own).is_empty());
    }

    fn open_to_everyone(dir: &Path) -> bool {
        let name = wide(dir);
        let mut dacl: *mut ACL = std::ptr::null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();

        // SAFETY: every pointer is live for the call and the descriptor is freed here.
        unsafe {
            let read = GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut dacl,
                std::ptr::null_mut(),
                &mut descriptor,
            );
            assert_eq!(read, 0);
            LocalFree(descriptor as HLOCAL);
        }

        dacl.is_null()
    }

    #[test]
    fn a_folder_open_to_everyone_is_refused_not_narrowed() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("open");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("song.lrc"), "x").unwrap();

        // SAFETY: the name is NUL-terminated; a null DACL is what's being made.
        let made = unsafe {
            SetNamedSecurityInfoW(
                wide(&dir).as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        assert_eq!(made, 0);
        assert!(open_to_everyone(&dir));

        let granted = set_access(&dir, "S-1-15-2-1-2-3-4-5-6-7", Some(Rights::Read));
        let still_open = open_to_everyone(&dir);
        let readable = std::fs::read_dir(&dir).is_ok();
        eprintln!("granted {granted:?}, open to everyone {still_open}, user reads it {readable}");

        assert!(granted.is_err(), "rox wrote a list holding only its entry");
        assert!(still_open && readable, "the user kept the folder");
    }

    #[test]
    fn grants_made_at_once_all_land() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("shared");
        std::fs::create_dir(&dir).unwrap();

        let threads: Vec<_> = (0..8)
            .map(|t| {
                let dir = dir.clone();
                std::thread::spawn(move || {
                    for i in 0..15 {
                        let sid = format!("S-1-15-2-9-{t}-{i}-1-1-1-1");
                        set_access(&dir, &sid, Some(Rights::Read)).unwrap();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }

        let landed = (0..8)
            .flat_map(|t| (0..15).map(move |i| format!("S-1-15-2-9-{t}-{i}-1-1-1-1")))
            .filter(|sid| entries(&dir, sid).unwrap_or(0) > 0)
            .count();
        eprintln!("{landed} of 120 grants landed");
        assert_eq!(landed, 120);
    }
}
