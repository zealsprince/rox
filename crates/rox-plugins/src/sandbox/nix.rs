//! Which of /nix/store a sandboxed package sees on Linux: the store paths installed programs are
//! made of, as Nix records them, and never the store as a whole. Home Manager writes the user's
//! dotfiles there, and a dotfile under home is a link to its store path, which a rule for the
//! store would open.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::elf;

pub(super) const STORE: &str = "/nix/store";

/// A NixOS desktop's profiles come to about 5,000 paths.
const PATHS_MAX: usize = 32 * 1024;
/// Its graph is about 5 MB.
const GRAPH_MAX: u64 = 128 * 1024 * 1024;
/// Under a second from a warm disk. Giving up turns every package off, so a cold one gets its time.
const QUERY_TIMEOUT: Duration = Duration::from_secs(30);

const CACHE_FILE: &str = "nix-closures.json";
const CACHE_VERSION: u32 = 1;
const CACHE_MAX: u64 = 32 * 1024 * 1024;
/// Closures kept, those of older profiles among them.
const CACHE_ROOTS: usize = 64;

const WALK_DEPTH: usize = 4;

/// Profiles of installed programs. A Home Manager generation is never one of them: it's the
/// dotfiles. What it installs is in the user's profile as home-manager-path.
const PROFILES: &[&str] = &[
    "/run/current-system/sw",
    "/nix/var/nix/profiles/default",
    "/run/opengl-driver",
    "/run/opengl-driver-32",
];

const HOME_PROFILES: &[&str] = &[".nix-profile", ".local/state/nix/profile"];

/// The few programs NixOS keeps outside the store, each a link into it.
const LINKED: &[&str] = &[
    "/bin/sh",
    "/usr/bin/env",
    "/lib64/ld-linux-x86-64.so.2",
    "/lib/ld-linux-aarch64.so.1",
    "/lib/ld-linux.so.2",
];

/// The system's own come first, and none is looked up on PATH.
const QUERIES: &[&str] = &[
    "/run/current-system/sw/bin/nix-store",
    "/nix/var/nix/profiles/default/bin/nix-store",
    "/usr/bin/nix-store",
];

// ── Names ──

/// `<hash>-<name>`, the one shape a rule is ever made from.
fn valid(name: &str) -> bool {
    let Some((hash, rest)) = name.split_once('-') else {
        return false;
    };

    hash.len() == 32
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
        && !rest.is_empty()
        && rest.len() <= 211
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+-._?=".contains(&b))
}

/// The name of the store path `path` is or is inside.
fn name_of(path: &Path) -> Option<&str> {
    let name = path
        .strip_prefix(STORE)
        .ok()?
        .components()
        .next()?
        .as_os_str()
        .to_str()?;

    valid(name).then_some(name)
}

/// What's written from the user's configuration rather than installed: Home Manager's files, its
/// generation, its session variables, and NixOS's /etc, whose units lead to a generation. Nothing
/// past one of these is followed either, since the variables can name the flake the dotfiles are
/// in. A flake's own source counts too: Nix copies the whole repository for one file of it.
fn personal(name: &str) -> bool {
    let own = name.split_once('-').map_or(name, |(_, rest)| rest);

    matches!(
        own,
        "home-manager-files" | "home-manager-generation" | "etc"
    ) || own.starts_with("hm_")
        || own.starts_with("hm-session-vars.")
        || (own == "source" && Path::new(STORE).join(name).join("flake.nix").exists())
}

// ── Asking Nix ──

pub(super) trait Nix {
    /// `nix-store --query --graph`: a line for each path, and one for each reference.
    fn graph(&self, roots: &[&str]) -> Result<String, String>;
    /// Which of these Nix doesn't know.
    fn unknown(&self, names: &[&str]) -> Result<String, String>;
}

struct Installed {
    program: PathBuf,
}

impl Installed {
    fn find(home: Option<&Path>) -> Option<Installed> {
        let homes = HOME_PROFILES
            .iter()
            .filter_map(|profile| Some(home?.join(profile).join("bin/nix-store")));

        QUERIES
            .iter()
            .map(PathBuf::from)
            .chain(homes)
            .find(|program| {
                program.canonicalize().is_ok_and(|real| {
                    real.is_file() && (real.starts_with(STORE) || real.starts_with("/usr"))
                })
            })
            .map(|program| Installed { program })
    }

    fn run(&self, args: &[&str], names: &[&str]) -> Result<String, String> {
        let mut command = Command::new(&self.program);
        command
            .args(args)
            .args(names.iter().map(|name| Path::new(STORE).join(name)))
            .env_clear()
            .envs(["HOME", "USER"].iter().filter_map(|name| {
                let value = std::env::var_os(name)?;
                Some((name, value))
            }));

        ask(command, QUERY_TIMEOUT, GRAPH_MAX)
    }
}

impl Nix for Installed {
    fn graph(&self, roots: &[&str]) -> Result<String, String> {
        self.run(&["--query", "--graph"], roots)
    }

    fn unknown(&self, names: &[&str]) -> Result<String, String> {
        self.run(&["--check-validity", "--print-invalid"], names)
    }
}

/// What the program prints, when it exits cleanly inside the time and the size.
fn ask(mut command: Command, within: Duration, cap: u64) -> Result<String, String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    let stdout = child.stdout.take();

    let (sent, answer) = std::sync::mpsc::channel();
    let reading = std::thread::Builder::new()
        .name("nix-store".into())
        .spawn(move || {
            let mut out = Vec::new();
            let read = stdout.map(|stdout| stdout.take(cap + 1).read_to_end(&mut out));
            let _ = sent.send(matches!(read, Some(Ok(_))).then_some(out));
        });

    let deadline = Instant::now() + within;
    let out = match reading {
        Ok(_) => answer.recv_timeout(within).ok().flatten(),
        Err(_) => None,
    };
    let out = out.filter(|out| out.len() as u64 <= cap);

    let mut status = None;
    while out.is_some() && status.is_none() && Instant::now() < deadline {
        status = child.try_wait().map_err(|e| format!("{program}: {e}"))?;
        if status.is_none() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    if status.is_none() {
        // SAFETY: the group is the child's own, and it isn't reaped yet.
        unsafe { libc::killpg(child.id() as libc::pid_t, libc::SIGKILL) };
        let _ = child.wait();
        return Err(format!("{program} didn't answer in time, or said too much"));
    }
    if !status.is_some_and(|status| status.success()) {
        return Err(format!("{program} failed"));
    }

    String::from_utf8(out.unwrap_or_default()).map_err(|_| format!("{program} didn't answer text"))
}

// ── Closures ──

#[derive(Default)]
struct Graph<'a> {
    known: HashSet<&'a str>,
    refs: HashMap<&'a str, Vec<&'a str>>,
}

impl<'a> Graph<'a> {
    /// A line is `"<path>" [...];`, or `"<path>" -> "<what refers to it>" [...];`.
    fn read(text: &'a str) -> Graph<'a> {
        let mut graph = Graph::default();

        for line in text.lines() {
            let mut quoted = line.split('"');
            let (Some(""), Some(name), Some(between)) =
                (quoted.next(), quoted.next(), quoted.next())
            else {
                continue;
            };
            if !valid(name) {
                continue;
            }
            graph.known.insert(name);

            if between.trim() == "->"
                && let Some(by) = quoted.next().filter(|by| valid(by))
            {
                graph.known.insert(by);
                graph.refs.entry(by).or_default().push(name);
            }
        }

        graph
    }

    /// Everything `root` needs, with nothing personal and nothing only reached through it.
    fn closure(&self, root: &str) -> Option<BTreeSet<String>> {
        let root = *self.known.get(root)?;
        let mut seen: HashSet<&str> = HashSet::new();
        let mut next = vec![root];

        while let Some(name) = next.pop() {
            if personal(name) || !seen.insert(name) {
                continue;
            }
            next.extend(self.refs.get(name).into_iter().flatten());
        }

        Some(seen.into_iter().map(str::to_string).collect())
    }
}

#[derive(Default)]
struct Closures {
    known: BTreeMap<String, BTreeSet<String>>,
    /// Looked up in this run, so a save drops an old system's first.
    used: HashSet<String>,
    /// Paths Nix has no record of.
    strangers: HashSet<String>,
}

impl Closures {
    /// Asks once for all the roots that aren't known yet. True when it had to ask.
    fn learn(&mut self, roots: &BTreeSet<String>, nix: &dyn Nix) -> Result<bool, String> {
        self.used.extend(roots.iter().cloned());

        let mut missing: Vec<&str> = roots
            .iter()
            .filter(|root| !self.known.contains_key(*root) && !self.strangers.contains(*root))
            .map(String::as_str)
            .collect();
        if missing.is_empty() {
            return Ok(false);
        }

        let text = match nix.graph(&missing) {
            Ok(text) => text,

            // One path Nix doesn't know fails the whole query.
            Err(why) => {
                let unknown = nix.unknown(&missing)?;
                let unknown: HashSet<&str> = unknown
                    .lines()
                    .filter_map(|line| name_of(Path::new(line)))
                    .collect();

                let asked = missing.len();
                missing.retain(|root| !unknown.contains(root));
                if missing.len() == asked {
                    return Err(why);
                }

                self.strangers.extend(unknown.into_iter().map(String::from));
                match missing.is_empty() {
                    true => return Ok(false),
                    false => nix.graph(&missing)?,
                }
            }
        };

        let graph = Graph::read(&text);
        for root in missing {
            let closure = graph
                .closure(root)
                .ok_or_else(|| format!("nix-store left {root} out of its answer"))?;
            if closure.len() > PATHS_MAX {
                return Err(format!("{root} needs more than {PATHS_MAX} store paths"));
            }
            self.known.insert(root.to_string(), closure);
        }

        Ok(true)
    }

    fn of<'a>(&'a self, root: &str) -> impl Iterator<Item = &'a String> {
        self.known.get(root).into_iter().flatten()
    }

    fn load(dir: &Path) -> Option<Closures> {
        let mut text = String::new();
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(dir.join(CACHE_FILE))
            .ok()?;

        let meta = file.metadata().ok()?;
        // SAFETY: it can't fail and touches no memory.
        let ours = meta.uid() == unsafe { libc::geteuid() };
        if !meta.is_file() || !ours || meta.mode() & 0o022 != 0 || meta.len() > CACHE_MAX {
            log::warn!("sandbox: {CACHE_FILE} isn't rox's own file, so it's not read");
            return None;
        }
        file.take(CACHE_MAX).read_to_string(&mut text).ok()?;

        let read = Closures::parse(&text);
        if read.is_none() {
            log::warn!("sandbox: {CACHE_FILE} can't be read, so Nix is asked again");
        }
        read
    }

    /// Every name becomes a rule, so one that isn't a plain store path spoils the whole file.
    fn parse(text: &str) -> Option<Closures> {
        let saved: Saved = serde_json::from_str(text).ok()?;
        let sound = saved.version == CACHE_VERSION
            && saved
                .paths
                .iter()
                .all(|name| valid(name) && !personal(name));
        if !sound {
            return None;
        }

        let mut known = BTreeMap::new();
        for (root, at) in saved.closures {
            let closure = at
                .iter()
                .map(|at| saved.paths.get(*at).cloned())
                .collect::<Option<BTreeSet<String>>>()?;
            if !closure.contains(&root) || closure.len() > PATHS_MAX {
                return None;
            }
            known.insert(root, closure);
        }

        Some(Closures {
            known,
            ..Closures::default()
        })
    }

    fn text(&self) -> Option<String> {
        let (used, old): (Vec<_>, Vec<_>) = self
            .known
            .iter()
            .filter(|(root, _)| !personal(root))
            .partition(|(root, _)| self.used.contains(*root));

        let mut saved = Saved {
            version: CACHE_VERSION,
            ..Saved::default()
        };
        let mut places: HashMap<&str, usize> = HashMap::new();
        for (root, closure) in used.into_iter().chain(old).take(CACHE_ROOTS) {
            let at = closure
                .iter()
                .map(|name| {
                    *places.entry(name).or_insert_with(|| {
                        saved.paths.push(name.clone());
                        saved.paths.len() - 1
                    })
                })
                .collect();
            saved.closures.insert(root.clone(), at);
        }

        serde_json::to_string(&saved).ok()
    }

    fn save(&self, dir: &Path) {
        let Some(text) = self.text() else {
            return;
        };

        let fresh = dir.join(format!("{CACHE_FILE}.{}", std::process::id()));
        let _ = std::fs::remove_file(&fresh);
        let wrote = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&fresh)
            .and_then(|mut file| file.write_all(text.as_bytes()))
            .and_then(|()| std::fs::rename(&fresh, dir.join(CACHE_FILE)));

        if let Err(e) = wrote {
            log::warn!("sandbox: couldn't keep {CACHE_FILE}: {e}");
            let _ = std::fs::remove_file(&fresh);
        }
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Saved {
    version: u32,
    paths: Vec<String>,
    closures: BTreeMap<String, Vec<usize>>,
}

// ── Roots ──

/// Links are followed at every start, so a new system or profile is seen without a restart.
fn system_roots(user: Option<&str>, home: Option<&Path>, etc: &[&str]) -> BTreeSet<String> {
    let mut at: Vec<PathBuf> = PROFILES.iter().chain(LINKED).map(PathBuf::from).collect();
    if let Some(user) = user.filter(|user| !user.is_empty() && !user.contains(['/', '\0'])) {
        at.push(Path::new("/etc/profiles/per-user").join(user));
        at.push(
            Path::new("/nix/var/nix/profiles/per-user")
                .join(user)
                .join("profile"),
        );
    }
    at.extend(
        home.into_iter()
            .flat_map(|home| HOME_PROFILES.iter().map(|profile| home.join(profile))),
    );

    let mut roots: BTreeSet<String> = at.iter().filter_map(|path| resolved(path)).collect();
    for path in etc {
        behind(Path::new(path), WALK_DEPTH, &mut roots);
    }

    roots.retain(|root| !personal(root));
    roots
}

fn resolved(path: &Path) -> Option<String> {
    name_of(&path.canonicalize().ok()?).map(str::to_string)
}

/// The store paths a granted /etc file or folder leads to. NixOS's /etc is a folder of links in
/// the store, and its own path is personal, so what it holds is looked at one by one.
fn behind(path: &Path, depth: usize, roots: &mut BTreeSet<String>) {
    let Ok(real) = path.canonicalize() else {
        return;
    };
    if let Some(name) = name_of(&real)
        && !personal(name)
    {
        roots.insert(name.to_string());
        return;
    }

    if depth == 0 || !real.is_dir() {
        return;
    }
    for entry in std::fs::read_dir(&real).into_iter().flatten().flatten() {
        behind(&entry.path(), depth - 1, roots);
    }
}

/// rox's own packaging can put programs, libraries and drivers no profile has in the variables a
/// package inherits. A flake's source is never a program.
fn named_in<'a>(values: impl Iterator<Item = &'a OsStr>) -> BTreeSet<String> {
    values
        .flat_map(std::env::split_paths)
        .filter_map(|path| name_of(&path).map(str::to_string))
        .filter(|name| !personal(name) && !name.ends_with("-source"))
        .collect()
}

// ── A start ──

/// What one start is given of the store.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Seen {
    /// Store paths, by name.
    whole: BTreeSet<String>,
    /// Folders and files inside others.
    parts: BTreeSet<PathBuf>,
    /// Store paths the program names and doesn't get, with why.
    refused: Vec<String>,
}

impl Seen {
    pub(super) fn paths(&self) -> Vec<PathBuf> {
        self.whole
            .iter()
            .map(|name| Path::new(STORE).join(name))
            .chain(self.parts.iter().cloned())
            .collect()
    }

    pub(super) fn note(&self) -> Option<String> {
        (!self.refused.is_empty()).then(|| {
            format!(
                "its program needs store paths the sandbox doesn't give it: {}",
                self.refused.join("; ")
            )
        })
    }
}

struct Start<'a> {
    package: &'a Path,
    programs: &'a [PathBuf],
    system: BTreeSet<String>,
}

fn seen(start: &Start, closures: &mut Closures, nix: &dyn Nix) -> Result<(Seen, bool), String> {
    let mut seen = Seen::default();
    let mut roots = start.system.clone();
    let mut linked: BTreeSet<String> = BTreeSet::new();

    for program in start.programs {
        let Ok(file) = program.canonicalize() else {
            continue;
        };
        // What a package's own file or link says is the package's word.
        let own = program.starts_with(start.package) || file.starts_with(start.package);

        match name_of(&file) {
            Some(name) if personal(name) && own => seen.refused.push(configured(name)),

            // A script Home Manager put on PATH is a dotfile itself: it's given alone.
            Some(name) if personal(name) => {
                seen.parts.insert(file);
            }

            Some(name) => {
                roots.insert(name.to_string());
            }

            None => {
                let named = elf::named(&file);
                let named = named.iter().filter_map(|path| name_of(path));
                match own {
                    true => linked.extend(named.map(str::to_string)),
                    false => roots.extend(named.filter(|name| !personal(name)).map(str::to_string)),
                }
            }
        }
    }

    let mut asked = closures.learn(&roots, nix)?;
    for root in &roots {
        if closures.strangers.contains(root) {
            log::warn!(
                "sandbox: Nix has no record of {STORE}/{root}, so only that path is given, and \
                 nothing it needs"
            );
            seen.whole.insert(root.clone());
        }
        seen.whole.extend(closures.of(root).cloned());
    }

    // A program in the package can name any store path as a library, so it's never given a whole
    // one for it: the `lib` folders, where no dotfile is.
    linked.retain(|name| !seen.whole.contains(name));
    let (barred, linked): (BTreeSet<String>, BTreeSet<String>) =
        linked.into_iter().partition(|name| personal(name));
    seen.refused
        .extend(barred.iter().map(|name| configured(name)));

    // Never the store's own failure: the package chose these names.
    match closures.learn(&linked, nix) {
        Ok(more) => asked |= more,
        Err(why) => {
            seen.refused.push(why);
            return Ok((seen, asked));
        }
    }
    for name in linked {
        if closures.strangers.contains(&name) {
            seen.refused.push(format!(
                "{STORE}/{name} isn't on this system, or Nix has no record of it"
            ));
        }
        for needed in closures.of(&name) {
            if !seen.whole.contains(needed) {
                seen.parts.extend(library_folder(needed));
            }
        }
    }

    Ok((seen, asked))
}

fn configured(name: &str) -> String {
    format!("{STORE}/{name} is part of your own configuration")
}

fn library_folder(name: &str) -> Option<PathBuf> {
    let own = Path::new(STORE).join(name);
    let lib = own.join("lib").canonicalize().ok()?;

    (lib.is_dir() && lib.starts_with(&own)).then_some(lib)
}

struct State {
    closures: Closures,
    dir: Option<PathBuf>,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();

    STATE.get_or_init(|| {
        Mutex::new(State {
            closures: Closures::default(),
            dir: None,
        })
    })
}

static FAILED: Mutex<Option<String>> = Mutex::new(None);

/// Why Nix couldn't be asked, until rox quits.
pub(super) fn failure() -> Option<String> {
    FAILED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub(super) fn present() -> bool {
    Path::new(STORE).is_dir()
}

/// Reads what an earlier run learned from `dir`, where no sandboxed package writes, and asks Nix
/// for the rest.
pub(super) fn warm(dir: &Path, etc: &[&str]) {
    if !present() || failure().is_some() {
        return;
    }

    {
        let mut state = state().lock().unwrap_or_else(|e| e.into_inner());
        if state.dir.is_none() {
            state.dir = Some(dir.to_path_buf());
            if let Some(saved) = Closures::load(dir) {
                state.closures = saved;
            }
        }
    }

    // What fails is logged and kept for the card.
    let _ = give(Path::new(""), &[], None, etc);
}

/// `programs` is the entry's program and each one the manifest declares.
pub(super) fn give(
    package: &Path,
    programs: &[PathBuf],
    command: Option<&Command>,
    etc: &[&str],
) -> Result<Seen, String> {
    if let Some(why) = failure() {
        return Err(why);
    }

    let home = std::env::home_dir();
    let user = std::env::var("USER").ok();
    let mut system = system_roots(user.as_deref(), home.as_deref(), etc);
    if let Some(command) = command {
        system.extend(named_in(command.get_envs().filter_map(|(_, value)| value)));
    }
    let start = Start {
        package,
        programs,
        system,
    };

    // Held through the query, so starts at the same moment ask once.
    let mut state = state().lock().unwrap_or_else(|e| e.into_inner());
    let began = Instant::now();
    let found = match installed(home.as_deref()) {
        Some(nix) => seen(&start, &mut state.closures, nix.as_ref()),
        None => Err("no nix-store in the system's profile or yours".to_string()),
    };

    match found {
        Ok((seen, asked)) => {
            if asked {
                log::info!(
                    "sandbox: asked Nix what installed programs are made of, {} store paths in {:.0} ms",
                    seen.whole.len(),
                    began.elapsed().as_secs_f64() * 1000.0
                );
                if let Some(dir) = &state.dir {
                    state.closures.save(dir);
                }
            }
            Ok(seen)
        }

        Err(why) => {
            log::warn!(
                "sandbox: couldn't ask Nix what installed programs are made of, so packages stay \
                 off until approved with the whole store: {why}"
            );
            *FAILED.lock().unwrap_or_else(|e| e.into_inner()) = Some(why.clone());
            Err(why)
        }
    }
}

fn installed(home: Option<&Path>) -> Option<Box<dyn Nix>> {
    #[cfg(debug_assertions)]
    if std::env::var("ROX_SANDBOX_SIMULATE").as_deref() == Ok("no-nix") {
        return None;
    }

    Some(Box::new(Installed::find(home)?))
}

#[cfg(test)]
mod tests;
