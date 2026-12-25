//! The macOS sandbox: a Seatbelt profile, put on the child by `/usr/bin/sandbox-exec`.
//!
//! The profile denies everything and allows back what a package needs. It's applied by running
//! the package's program through sandbox-exec, which calls `sandbox_init` on itself and then
//! execs the program. rox never calls `sandbox_init` after its own fork: that call allocates and
//! takes locks, and rox has other threads running.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

use super::{Gaps, Support, Unavailable, grantable};

const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// Where software is installed for every user. A Homebrew prefix is never granted whole: its
/// `etc` and `var` hold the user's service configs and data, a database's files among them.
const SYSTEM_RUN: &[&str] = &[
    "/usr/bin",
    "/usr/lib",
    "/usr/libexec",
    "/usr/sbin",
    "/usr/share",
    "/bin",
    "/sbin",
    "/Library/Frameworks",
    "/Library/Developer/CommandLineTools",
    "/opt/homebrew/bin",
    "/opt/homebrew/sbin",
    "/opt/homebrew/lib",
    "/opt/homebrew/libexec",
    "/opt/homebrew/opt",
    "/opt/homebrew/Cellar",
    "/opt/homebrew/Frameworks",
    "/opt/homebrew/share",
    "/usr/local/bin",
    "/usr/local/sbin",
    "/usr/local/lib",
    "/usr/local/libexec",
    "/usr/local/opt",
    "/usr/local/Cellar",
    "/usr/local/Frameworks",
    "/usr/local/share",
];

/// The certificates and settings Homebrew's OpenSSL reads, the only files under a prefix's `etc`
/// a package is given. They go with the network.
const HOMEBREW_TLS: &[&str] = &[
    "/opt/homebrew/etc/ca-certificates/cert.pem",
    "/opt/homebrew/etc/openssl@3/cert.pem",
    "/opt/homebrew/etc/openssl@3/openssl.cnf",
    "/usr/local/etc/ca-certificates/cert.pem",
    "/usr/local/etc/openssl@3/cert.pem",
    "/usr/local/etc/openssl@3/openssl.cnf",
];

/// macOS adds this to the per-user cache and temp folders it hands a program, when the program
/// was started with it set. Metal keeps its compiled shaders under the cache folder.
const USER_DIR_SUFFIX: &str = "DIRHELPER_USER_DIR_SUFFIX";

/// Where xcrun keeps its cache of tool paths, when set. The name is lowercase.
const XCRUN_DB: &str = "xcrun_db";

/// The Nix store as a whole is never granted. On a Home Manager machine the user's dotfiles are
/// links into it, so a rule for the store would read `~/.zshrc` and `~/.gitconfig` through them.
const NIX_STORE: &str = "/nix/store";

const NIX_QUERY: &str = "/nix/var/nix/profiles/default/bin/nix-store";

/// `/usr/bin/python3` and its kind are shims that find the real program in here.
const DEVELOPER_LINK: &str = "/var/db/xcode_select_link";

const LINKS_MAX: usize = 16;

/// A store path's closure can run to hundreds of paths. Past this the program gets its own
/// store path and nothing else, and fails loudly on what it's missing.
const CLOSURE_MAX: usize = 512;

pub fn probe() -> Support {
    match applies() {
        Ok(()) => {
            log::info!("sandbox: Seatbelt through {SANDBOX_EXEC}");

            Support::Sandbox {
                abi: 0,
                gaps: Gaps {
                    signals: false,
                    truncate: false,
                    hosts: false,
                    registry: false,
                    drives: false,
                    store: false,
                },
            }
        }

        Err(why) => {
            log::warn!("sandbox: {why}");
            Support::Unavailable(Unavailable::Failed(why))
        }
    }
}

/// A rox that is itself sandboxed can't put a second profile on a child, so the probe applies one
/// for real.
fn applies() -> Result<(), String> {
    if !Path::new(SANDBOX_EXEC).is_file() {
        return Err(format!("{SANDBOX_EXEC} isn't on this system"));
    }

    let status = Command::new(SANDBOX_EXEC)
        .args(["-p", "(version 1)(allow default)", "/usr/bin/true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("{SANDBOX_EXEC} didn't start: {e}"))?;

    match status.success() {
        true => Ok(()),
        false => Err(format!("{SANDBOX_EXEC} couldn't apply a profile: {status}")),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub package: PathBuf,
    pub run: Vec<PathBuf>,
    pub read: Vec<PathBuf>,
    pub write: Vec<PathBuf>,
    pub network: bool,
    /// With hosts listed the only way out is rox's proxy on `proxy`, a port on this machine.
    pub hosts: Vec<crate::hosts::Target>,
    pub proxy: Option<u16>,
    pub graphics: bool,
    pub cache: PathBuf,
}

impl Profile {
    pub fn renderer(
        package: &Path,
        interpreter: &[PathBuf],
        cache: &Path,
        reads: &[PathBuf],
        network: bool,
    ) -> Profile {
        Profile {
            package: package.to_path_buf(),
            run: interpreter.to_vec(),
            read: reads.to_vec(),
            write: vec![cache.to_path_buf()],
            network,
            hosts: Vec::new(),
            proxy: None,
            graphics: true,
            cache: cache.to_path_buf(),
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
        Profile {
            package: package.to_path_buf(),
            run: interpreter.to_vec(),
            read: reads.to_vec(),
            write: vec![home.to_path_buf(), data.to_path_buf()],
            network,
            hosts: Vec::new(),
            proxy: None,
            graphics: false,
            cache: home.to_path_buf(),
        }
    }

    pub fn through_proxy(mut self, hosts: Vec<crate::hosts::Target>) -> Profile {
        self.network = true;
        self.hosts = hosts;
        self
    }

    /// The port rox's proxy listens on for this start.
    pub fn listening(mut self, port: u16) -> Profile {
        self.proxy = Some(port);
        self
    }

    /// The folder of its own a renderer gets under the user's cache folder, named for its cache
    /// path. Metal's shader caches land in it, apart from every other program's.
    pub fn user_dir_suffix(&self) -> Option<String> {
        self.graphics.then(|| suffix_of(&self.cache))
    }

    fn user_dirs(&self) -> Option<PathBuf> {
        Some(user_cache_dir()?.join(self.user_dir_suffix()?))
    }

    pub fn environment(&self, command: &mut Command) -> Result<(), String> {
        let cache = &self.cache;
        let tmp = cache.join("tmp");
        let _ = std::fs::remove_dir_all(&tmp);
        let own = self.user_dirs();
        for dir in self.write.iter().chain([&tmp]).chain(&own) {
            std::fs::create_dir_all(dir)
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
            .env("DENO_DIR", cache.join("cache/deno"))
            // The shared cache in the user's temp folder is what every `/usr/bin` shim outside
            // the sandbox trusts for where `git` and `python3` are. A package never writes it.
            .env(XCRUN_DB, cache.join("xcrun_db"));

        for name in ["TEMP", "TMP", "XDG_RUNTIME_DIR", USER_DIR_SUFFIX] {
            command.env_remove(name);
        }
        if let Some(suffix) = self.user_dir_suffix() {
            command.env(USER_DIR_SUFFIX, suffix);
        }

        if !self.hosts.is_empty() {
            for name in ["NO_PROXY", "no_proxy"] {
                command.env_remove(name);
            }

            if let Some(port) = self.proxy {
                let url = format!("http://127.0.0.1:{port}");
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
                command.env("NODE_USE_ENV_PROXY", "1");
            }
        }

        Ok(())
    }

    /// The profile's text and the paths it names. Paths go in as parameters, so no path is ever
    /// quoted into the profile's own language.
    pub fn text(&self, certificates: Option<&Path>) -> (String, Vec<(String, PathBuf)>) {
        let mut params: Vec<(String, PathBuf)> = Vec::new();
        let mut named = |kind: &str, path: &Path| {
            let name = format!("{kind}{}", params.len());
            // Seatbelt matches the path a file really has. `/var` and `/tmp` are links.
            let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
            params.push((name.clone(), real));

            format!("(subpath (param \"{name}\"))")
        };

        let mut text = String::from(BASE);

        let mut run = vec![named("PACKAGE", &self.package)];
        run.extend(self.run.iter().map(|path| named("RUN", path)));
        run.extend(
            SYSTEM_RUN
                .iter()
                .map(|root| format!("(subpath \"{root}\")")),
        );
        text.push_str(&format!(
            "(allow file-read* file-map-executable process-exec\n  {})\n",
            run.join("\n  ")
        ));

        if !self.read.is_empty() {
            let read: Vec<String> = self.read.iter().map(|path| named("READ", path)).collect();
            text.push_str(&format!("(allow file-read*\n  {})\n", read.join("\n  ")));
        }

        // Nothing a package wrote is ever run or mapped as code.
        let write: Vec<String> = self.write.iter().map(|path| named("WRITE", path)).collect();
        text.push_str(&format!(
            "(allow file-read* file-write*\n  {0})\n(deny file-map-executable process-exec\n  {0})\n",
            write.join("\n  ")
        ));

        if developer_dir().is_some_and(|dir| self.run.iter().any(|path| dir.starts_with(path))) {
            text.push_str(DEVELOPER);
        }

        if self.graphics {
            text.push_str(GRAPHICS);

            // Without a shader cache every start compiles its Metal pipelines again: Ember took
            // over 6 s to build its scene with none and 66 ms with one. The shared caches in the
            // user's cache folder hold every program's compiled shaders, so it gets its own.
            if let Some(own) = self.user_dirs() {
                text.push_str(&format!(
                    "(allow file-read* file-write*\n  {})\n",
                    named("USER", &own)
                ));
            }
        }

        if self.network {
            match (self.hosts.is_empty(), self.proxy) {
                (true, _) => text.push_str(NETWORK),

                // Names aren't looked up in here: the proxy does that, and checks the answer.
                (false, Some(port)) => text.push_str(&format!(
                    "(allow network-outbound (remote tcp \"localhost:{port}\"))\n"
                )),

                // A host list with no proxy to hold it reaches nothing.
                (false, None) => {}
            }
            text.push_str(TLS);
            text.push_str(&format!(
                "(allow file-read*\n  {})\n",
                HOMEBREW_TLS
                    .iter()
                    .map(|file| format!("(literal \"{file}\")"))
                    .collect::<Vec<_>>()
                    .join("\n  ")
            ));

            if let Some(file) = certificates {
                let name = format!("CERTIFICATES{}", params.len());
                let real = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
                params.push((name.clone(), real));
                text.push_str(&format!(
                    "(allow file-read* (literal (param \"{name}\")))\n"
                ));
            }
        }

        (text, params)
    }

    /// The same command, run through sandbox-exec under this profile. It has to be called before
    /// anything is hung on the command that can't be read back off it, a `pre_exec` above all.
    pub fn wrap(&self, command: &Command) -> Command {
        let certificates = command
            .get_envs()
            .find(|(name, _)| *name == "NIX_SSL_CERT_FILE" || *name == "SSL_CERT_FILE")
            .and_then(|(_, value)| value.map(PathBuf::from));
        let (text, params) = self.text(certificates.as_deref());

        let mut wrapped = Command::new(SANDBOX_EXEC);
        wrapped.arg("-p").arg(text);
        for (name, path) in params {
            let mut define = std::ffi::OsString::from(format!("{name}="));
            define.push(path);
            wrapped.arg("-D").arg(define);
        }
        wrapped.arg(command.get_program()).args(command.get_args());

        // The command's environment was cleared and built from the allowed list, so what it
        // lists is the whole of it.
        wrapped.env_clear();
        for (name, value) in command.get_envs() {
            if let Some(value) = value {
                wrapped.env(name, value);
            }
        }
        if let Some(dir) = command.get_current_dir() {
            wrapped.current_dir(dir);
        }

        wrapped
    }

    /// Whether Seatbelt takes the profile. A profile it refuses would otherwise show up as a
    /// child that exits at once, which reads like the package's own failure.
    pub fn check(&self) -> Result<(), String> {
        let mut probe = self.wrap(&Command::new("/usr/bin/true"));
        let out = probe
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("{SANDBOX_EXEC} didn't start: {e}"))?;

        match out.status.success() {
            true => Ok(()),
            false => Err(String::from_utf8_lossy(&out.stderr).trim().to_string()),
        }
    }

    /// What the log says a package was given.
    pub fn granted(&self) -> Vec<String> {
        let mut granted = vec![format!("run {}", self.package.display())];
        granted.extend(
            self.run
                .iter()
                .map(|path| format!("run {}", path.display())),
        );
        granted.extend(
            self.read
                .iter()
                .map(|path| format!("read {}", path.display())),
        );
        granted.extend(
            self.write
                .iter()
                .map(|path| format!("write {}", path.display())),
        );
        if self.graphics {
            granted.push("the graphics card".into());
        }
        match (self.network, self.hosts.is_empty(), self.proxy) {
            (false, ..) => {}
            (true, true, _) => granted.push("the network".into()),
            (true, false, Some(port)) => granted.push(format!("connect 127.0.0.1:{port}")),
            (true, false, None) => {}
        }

        granted
    }
}

/// `file-read-metadata` everywhere is what lets dyld and `realpath` walk to a granted path. It
/// tells a package that a file exists and how big it is, never what it holds, and no folder
/// outside its grants can be listed.
const BASE: &str = r#"(version 1)
(deny default)
(import "system.sb")
(allow file-read-metadata)
(allow process-fork)
(allow signal (target self))
(allow process-info* (target self))
"#;

/// `system-graphics` opens IOSurface's root client, and with it any process can look up a surface
/// another program made global by guessing its small id: that is how Syphon shares a picture. A
/// renderer draws into the frames rox lent and makes no surface, so the client stays shut.
const GRAPHICS: &str = r#"(system-graphics)
(deny iokit-open (iokit-user-client-class "IOSurfaceRootUserClient"))
"#;

/// Outbound anywhere, and listening on this machine alone.
const NETWORK: &str = r#"(system-network)
(allow network-outbound)
(allow network-bind network-inbound (local ip "localhost:*"))
"#;

/// What checking a server's certificate takes. The trust agents are what Apple's own TLS asks
/// whether a certificate is good: without them curl and the system Python refuse every HTTPS
/// connection.
const TLS: &str = r#"(allow file-read* (subpath "/private/etc/ssl"))
(allow mach-lookup
  (global-name "com.apple.TrustEvaluationAgent")
  (global-name "com.apple.trustd.agent"))
"#;

/// What the `/usr/bin` shims need to find the developer tools: whether the Xcode licence was
/// agreed to. xcrun's cache is moved into the package's own folder by `xcrun_db`.
const DEVELOPER: &str = r#"(allow file-read* (literal "/Library/Preferences/com.apple.dt.Xcode.plist"))
(allow user-preference-read (preference-domain "com.apple.dt.Xcode"))
"#;

/// The same cache path gives the same name at every start, so an update keeps its shaders.
fn suffix_of(cache: &Path) -> String {
    use sha2::{Digest, Sha256};

    let hash = Sha256::digest(cache.as_os_str().as_encoded_bytes());
    let hex: String = hash.iter().take(8).map(|b| format!("{b:02x}")).collect();

    format!("rox-{hex}")
}

/// The folder under the user's cache folder that a renderer with this cache path was given.
/// It's outside rox's data folder, so whoever removes the cache removes this too.
pub fn user_cache_of(cache: &Path) -> Option<PathBuf> {
    Some(user_cache_dir()?.join(suffix_of(cache)))
}

fn user_cache_dir() -> Option<PathBuf> {
    let mut buf = vec![0u8; libc::PATH_MAX as usize];
    // SAFETY: confstr writes at most `buf.len()` bytes into a buffer that long.
    let len = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_CACHE_DIR,
            buf.as_mut_ptr().cast(),
            buf.len(),
        )
    };
    if len == 0 || len > buf.len() {
        return None;
    }

    buf.truncate(len - 1);
    let path = PathBuf::from(String::from_utf8(buf).ok()?);

    path.canonicalize().ok()
}

/// The app that holds the developer tools, or the tools' own folder when they're not in an app.
/// The shims load frameworks from beside `Contents/Developer`, so that folder alone isn't enough.
fn developer_dir() -> Option<PathBuf> {
    let dir = std::fs::read_link(DEVELOPER_LINK).ok()?;

    match dir.ends_with("Contents/Developer") {
        true => dir.parent()?.parent().map(Path::to_path_buf),
        false => Some(dir),
    }
}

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
    let grant = |path: PathBuf, grants: &mut Vec<PathBuf>| {
        if !grants.contains(&path) {
            grants.push(path);
        }
    };

    let Ok(file) = program.canonicalize() else {
        return grants;
    };

    // A shim in /usr/bin runs the program of the same name in the developer tools.
    if file.starts_with("/usr/bin")
        && let Some(dir) = developer_dir()
        && !reached(&dir)
        && grantable(&dir, home, data).is_some()
    {
        grant(dir, &mut grants);
    }

    if let Some(own) = store_path(&file) {
        for path in closure(&own) {
            grant(path, &mut grants);
        }

        return grants;
    }

    // A program built in a Nix shell and kept in the package links libraries from the store.
    if file.starts_with(&package) {
        for lib in linked_store_libs(&file) {
            grant(lib, &mut grants);
        }

        return grants;
    }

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
            if path.starts_with(&install) && !reached(&path) {
                grant(path, &mut grants);
            }
        }
    }

    if reached(&file) || grants.iter().any(|granted| file.starts_with(granted)) {
        return grants;
    }
    match grantable(&file, home, data) {
        Some(file) => grant(file, &mut grants),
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

/// `/nix/store/<hash>-<name>` for a file inside one.
fn store_path(file: &Path) -> Option<PathBuf> {
    let inside = file.strip_prefix(NIX_STORE).ok()?;
    let name = inside.components().next()?;

    Some(Path::new(NIX_STORE).join(name))
}

/// The store paths a program needs to run: its own and everything that one refers to, as Nix
/// recorded it. The program's own store path alone when Nix can't be asked.
fn closure(own: &Path) -> Vec<PathBuf> {
    static KNOWN: OnceLock<Mutex<HashMap<PathBuf, Vec<PathBuf>>>> = OnceLock::new();

    let known = KNOWN.get_or_init(Default::default);
    if let Some(paths) = known.lock().unwrap_or_else(|e| e.into_inner()).get(own) {
        return paths.clone();
    }

    let paths = query(own).unwrap_or_else(|| vec![own.to_path_buf()]);
    known
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(own.to_path_buf(), paths.clone());

    paths
}

fn query(own: &Path) -> Option<Vec<PathBuf>> {
    let out = Command::new(NIX_QUERY)
        .arg("--query")
        .arg("--requisites")
        .arg(own)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }

    // Only what's in the store is taken from the answer: it becomes rules.
    let paths: Vec<PathBuf> = String::from_utf8(out.stdout)
        .ok()?
        .lines()
        .map(PathBuf::from)
        .filter(|path| store_path(path).as_deref() == Some(path.as_path()))
        .collect();

    (paths.iter().any(|path| path == own) && paths.len() <= CLOSURE_MAX).then_some(paths)
}

/// A package's program can name any store path as a library, and what it names becomes a rule.
/// So it gets the `lib` folder of each store path its libraries need and never a whole store
/// path: a Home Manager generation keeps the user's dotfiles in one, outside any `lib`.
fn linked_store_libs(file: &Path) -> Vec<PathBuf> {
    let mut libs: Vec<PathBuf> = Vec::new();

    for dylib in macho::dylibs(file) {
        let Some(own) = store_path(&dylib) else {
            continue;
        };

        for path in closure(&own) {
            let lib = path.join("lib");
            if lib.is_dir() && !libs.contains(&lib) {
                libs.push(lib);
            }
        }
    }

    libs
}

/// Just enough of the Mach-O format to list the libraries a program loads.
mod macho {
    use std::path::{Path, PathBuf};

    const MAGIC_64: u32 = 0xfeed_facf;
    const FAT_MAGIC: u32 = 0xcafe_babe;
    const HEADER_64: usize = 32;
    const FAT_ARCH: usize = 20;

    const LC_LOAD_DYLIB: u32 = 0xc;
    const LC_LOAD_WEAK_DYLIB: u32 = 0x8000_0018;
    const LC_REEXPORT_DYLIB: u32 = 0x8000_001f;
    const LC_LAZY_LOAD_DYLIB: u32 = 0x20;

    /// A renderer's binary is a few megabytes. Nothing this size is read to find its libraries.
    const FILE_MAX: u64 = 256 << 20;

    pub fn dylibs(file: &Path) -> Vec<PathBuf> {
        let small = std::fs::metadata(file).is_ok_and(|meta| meta.len() <= FILE_MAX);
        let Some(bytes) = small.then(|| std::fs::read(file).ok()).flatten() else {
            return Vec::new();
        };

        let mut names = Vec::new();
        match be(&bytes, 0) {
            // A universal binary: big-endian, one slice for each processor.
            Some(FAT_MAGIC) => {
                let count = be(&bytes, 4).unwrap_or(0).min(16) as usize;
                for arch in 0..count {
                    let at = 8 + arch * FAT_ARCH;
                    let (Some(offset), Some(size)) = (be(&bytes, at + 8), be(&bytes, at + 12))
                    else {
                        break;
                    };

                    let end = (offset as usize).saturating_add(size as usize);
                    if let Some(slice) = bytes.get(offset as usize..end) {
                        thin(slice, &mut names);
                    }
                }
            }

            _ => thin(&bytes, &mut names),
        }

        names
    }

    fn thin(bytes: &[u8], names: &mut Vec<PathBuf>) {
        if le(bytes, 0) != Some(MAGIC_64) {
            return;
        }
        let count = le(bytes, 16).unwrap_or(0);

        let mut at = HEADER_64;
        for _ in 0..count {
            let (Some(cmd), Some(size)) = (le(bytes, at), le(bytes, at + 4)) else {
                return;
            };
            // A size under the two fields it's read from would loop here for ever.
            if size < 8 {
                return;
            }

            let loads = matches!(
                cmd,
                LC_LOAD_DYLIB | LC_LOAD_WEAK_DYLIB | LC_REEXPORT_DYLIB | LC_LAZY_LOAD_DYLIB
            );
            if loads
                && let Some(offset) = le(bytes, at + 8)
                && let Some(command) = bytes.get(at..at.saturating_add(size as usize))
                && let Some(name) = command.get(offset as usize..)
            {
                let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
                if let Ok(name) = std::str::from_utf8(&name[..end]) {
                    names.push(PathBuf::from(name));
                }
            }

            at = at.saturating_add(size as usize);
        }
    }

    fn le(bytes: &[u8], at: usize) -> Option<u32> {
        let four = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(four.try_into().ok()?))
    }

    fn be(bytes: &[u8], at: usize) -> Option<u32> {
        let four = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_be_bytes(four.try_into().ok()?))
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn renderer() -> Profile {
        Profile::renderer(
            Path::new("/Applications/Thing/package"),
            &[PathBuf::from("/opt/tools/deno")],
            Path::new("/Users/someone/cache"),
            &[],
            false,
        )
    }

    #[test]
    fn everything_is_denied_before_anything_is_allowed() {
        let (text, _) = renderer().text(None);

        assert!(text.starts_with("(version 1)\n(deny default)\n"));
        assert!(!text.contains("(allow default)"));
    }

    #[test]
    fn a_renderer_gets_the_graphics_card_and_no_network() {
        let (text, _) = renderer().text(None);

        assert!(text.contains("(system-graphics)"));
        assert!(!text.contains("network"));
    }

    #[test]
    fn a_renderers_shader_cache_is_a_folder_of_its_own() {
        let profile = renderer();
        let suffix = profile.user_dir_suffix().expect("a renderer has one");
        let (text, params) = profile.text(None);

        assert!(!text.contains("com.apple.metal"));
        assert!(
            params
                .iter()
                .any(|(name, path)| name.starts_with("USER") && path.ends_with(&suffix)),
            "{params:?}"
        );
        assert!(
            !params
                .iter()
                .any(|(_, path)| path.to_string_lossy().contains("com.apple.metal"))
        );

        let mut other = renderer();
        other.cache = PathBuf::from("/Users/someone/other");
        assert_ne!(other.user_dir_suffix(), Some(suffix));
    }

    #[test]
    fn the_folder_to_remove_is_the_one_the_renderer_was_given() {
        let profile = renderer();
        let (_, params) = profile.text(None);
        let given = &params
            .iter()
            .find(|(name, _)| name.starts_with("USER"))
            .expect("a renderer has one")
            .1;

        assert_eq!(user_cache_of(&profile.cache).as_ref(), Some(given));
        assert_ne!(
            user_cache_of(Path::new("/Users/someone/other")).as_ref(),
            Some(given)
        );
    }

    #[test]
    fn no_homebrew_prefix_or_usr_is_granted_whole() {
        let mut profile = renderer();
        profile.network = true;
        let (text, _) = profile.text(None);

        for whole in ["/usr", "/usr/local", "/opt/homebrew"] {
            assert!(!text.contains(&format!("(subpath \"{whole}\")")), "{whole}");
        }
        for folder in ["etc", "var"] {
            for prefix in ["/opt/homebrew", "/usr/local"] {
                assert!(
                    !text.contains(&format!("(subpath \"{prefix}/{folder}")),
                    "{prefix}/{folder}"
                );
            }
        }
        assert!(text.contains("(literal \"/opt/homebrew/etc/openssl@3/cert.pem\")"));
    }

    #[test]
    fn xcruns_shared_cache_is_never_named() {
        let mut profile = renderer();
        if let Some(dir) = developer_dir() {
            profile.run.push(dir);
        }
        let (text, _) = profile.text(None);
        assert!(!text.contains("xcrun_db"));

        let mut command = Command::new("/usr/bin/true");
        let cache = std::env::temp_dir().join(format!("rox-xcrun-{}", std::process::id()));
        profile.cache = cache.clone();
        profile.write = vec![cache.clone()];
        profile.graphics = false;
        profile.environment(&mut command).unwrap();

        let moved = command
            .get_envs()
            .find(|(name, _)| *name == XCRUN_DB)
            .and_then(|(_, value)| value.map(PathBuf::from));
        assert_eq!(moved, Some(cache.join("xcrun_db")));
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn a_host_list_reaches_one_port_on_this_machine() {
        let hosts = crate::hosts::parse_all(&["api.example.org".to_string()]).unwrap();
        let profile = Profile::plugin(
            Path::new("/p"),
            &[],
            Path::new("/home"),
            Path::new("/data"),
            &[],
            false,
        )
        .through_proxy(hosts);

        let (text, _) = profile.text(None);
        assert!(!text.contains("network-outbound"), "no proxy, no way out");
        assert!(!text.contains("system-network"));

        let (text, _) = profile.clone().listening(49200).text(None);
        assert!(text.contains("(allow network-outbound (remote tcp \"localhost:49200\"))"));
        assert!(!text.contains("(allow network-outbound)"));
        assert!(!text.contains("system-network"));
        assert!(!text.contains("network-bind"));
    }

    #[test]
    fn a_plugin_gets_no_graphics_card() {
        let profile = Profile::plugin(
            Path::new("/p"),
            &[],
            Path::new("/home"),
            Path::new("/data"),
            &[],
            false,
        );
        let (text, params) = profile.text(None);

        assert!(!text.contains("system-graphics"));
        assert!(!params.iter().any(|(name, _)| name.starts_with("USER")));
        assert_eq!(
            params
                .iter()
                .filter(|(name, _)| name.starts_with("WRITE"))
                .count(),
            2
        );
    }

    #[test]
    fn the_network_is_there_only_when_granted() {
        let mut profile = renderer();
        profile.network = true;
        let (text, _) = profile.text(None);

        assert!(text.contains("(allow network-outbound)"));
        assert!(text.contains("(local ip \"localhost:*\")"));
    }

    #[test]
    fn a_read_folder_is_read_only() {
        let mut profile = renderer();
        profile.read = vec![PathBuf::from("/Users/someone/Music")];
        let (text, params) = profile.text(None);

        let name = &params
            .iter()
            .find(|(_, path)| path.ends_with("Music"))
            .expect("the folder is a parameter")
            .0;
        assert!(text.contains(&format!(
            "(allow file-read*\n  (subpath (param \"{name}\")))"
        )));
    }

    #[test]
    fn what_a_package_writes_is_never_run() {
        let (text, params) = renderer().text(None);

        let name = &params
            .iter()
            .find(|(name, _)| name.starts_with("WRITE"))
            .expect("the cache is a parameter")
            .0;
        assert!(text.contains(&format!(
            "(deny file-map-executable process-exec\n  (subpath (param \"{name}\")))"
        )));
    }

    #[test]
    fn no_path_is_written_into_the_profile() {
        let mut profile = renderer();
        profile.package = PathBuf::from("/tmp/a \"quoted\" (name)");
        let (text, params) = profile.text(None);

        assert!(!text.contains("quoted"));
        assert!(
            params
                .iter()
                .any(|(_, path)| path.ends_with("a \"quoted\" (name)"))
        );
    }

    #[test]
    fn the_store_is_granted_a_path_at_a_time() {
        let (text, _) = renderer().text(None);
        assert!(!text.contains("/nix/store"));

        assert_eq!(
            store_path(Path::new("/nix/store/abc-deno-2.8.3/bin/deno")),
            Some(PathBuf::from("/nix/store/abc-deno-2.8.3"))
        );
        assert_eq!(store_path(Path::new("/usr/bin/true")), None);
    }

    #[test]
    fn a_programs_libraries_are_read_from_its_load_commands() {
        // The test binary itself: every Mach-O on macOS loads libSystem.
        let own = std::env::current_exe().unwrap();
        let dylibs = macho::dylibs(&own);

        assert!(
            dylibs
                .iter()
                .any(|path| path == Path::new("/usr/lib/libSystem.B.dylib")),
            "{dylibs:?}"
        );
        assert!(macho::dylibs(Path::new("/etc/hosts")).is_empty());
    }

    #[test]
    fn the_wrapped_command_keeps_the_program_and_its_environment() {
        let mut command = Command::new("/bin/echo");
        command
            .arg("hello")
            .env("ROX_FRAMES_FD", "3")
            .current_dir("/");
        let wrapped = renderer().wrap(&command);

        assert_eq!(wrapped.get_program(), SANDBOX_EXEC);
        let args: Vec<_> = wrapped.get_args().collect();
        assert_eq!(args[0], "-p");
        assert_eq!(args[args.len() - 2], "/bin/echo");
        assert_eq!(args[args.len() - 1], "hello");
        assert!(
            wrapped
                .get_envs()
                .any(|(name, value)| name == "ROX_FRAMES_FD" && value == Some("3".as_ref()))
        );
    }
}
