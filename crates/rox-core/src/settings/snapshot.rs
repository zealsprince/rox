//! The six settings files as last read. A load with nothing changed on disk costs one stat per
//! file and a clone. A stamp that moved, or a file that appeared or vanished, rereads all six
//! through the full load, guard and all, since a load reads across files (`migrated`).

use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::SystemTime;

use serde_json::Value;

use super::pending::{self, Patch};
use super::{Settings, Shards, files, guard, live_look};

#[derive(Clone)]
pub(crate) struct Paths {
    pub dir: PathBuf,
    pub core: PathBuf,
    pub look: PathBuf,
    pub windows: PathBuf,
    pub session: PathBuf,
    pub accounts: PathBuf,
    pub presets: PathBuf,
}

impl Paths {
    pub fn in_dir(dir: PathBuf) -> Paths {
        Paths {
            core: dir.join("settings.json"),
            look: dir.join("workspace.json"),
            windows: dir.join("windows.json"),
            session: dir.join("session.json"),
            accounts: dir.join("accounts.json"),
            presets: dir.join("presets.json"),
            dir,
        }
    }

    /// In `Shards` order.
    fn all(&self) -> [&Path; 6] {
        [
            &self.core,
            &self.look,
            &self.windows,
            &self.session,
            &self.accounts,
            &self.presets,
        ]
    }
}

/// The core's and the look's places in `Shards` order. The watch follows these two.
const CORE: usize = 0;
const LOOK: usize = 1;

/// What a write to one shard came to, in `Shards` order.
pub(crate) enum Wrote {
    Skipped,
    Failed,
    /// The file doesn't parse: the change waits in `pending`.
    Held,
    /// `stamp` is None when the file may not be ours by the time it was stat'ed.
    Done {
        text: String,
        stamp: Option<Stamp>,
    },
}

/// Size and seconds alone miss a save in the same second. On unix the change time can't be set
/// from outside and a save by rename brings a new inode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    dir: bool,
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    changed: (i64, i64),
    #[cfg(unix)]
    inode: (u64, u64),
}

impl Stamp {
    fn of(meta: &Metadata) -> Stamp {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;

        Stamp {
            dir: meta.is_dir(),
            len: meta.len(),
            modified: meta.modified().ok(),
            #[cfg(unix)]
            changed: (meta.ctime(), meta.ctime_nsec()),
            #[cfg(unix)]
            inode: (meta.dev(), meta.ino()),
        }
    }
}

pub(crate) fn stamp(path: &Path) -> Option<Stamp> {
    std::fs::metadata(path).ok().map(|meta| Stamp::of(&meta))
}

/// Taken after our rename. Another program can replace or rewrite the file between the rename
/// and the stat, so the stamp only counts when the inode, length and write time are still the
/// temp file's. Elsewhere it can't be told.
pub(crate) fn own_stamp(tmp: Option<&Metadata>, path: &Path) -> Option<Stamp> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;

        let tmp = tmp?;
        let after = std::fs::metadata(path).ok()?;
        let same = tmp.dev() == after.dev()
            && tmp.ino() == after.ino()
            && tmp.len() == after.len()
            && tmp.modified().ok() == after.modified().ok();

        same.then(|| Stamp::of(&after))
    }

    #[cfg(not(unix))]
    {
        let _ = (tmp, path);
        None
    }
}

struct Snapshot {
    paths: Paths,
    stamps: [Option<Stamp>; 6],
    bytes: [Option<Vec<u8>>; 6],
    settings: Settings,
    /// The compact print of `settings`, so an update serializes once.
    prints: Option<Shards>,
}

impl Snapshot {
    /// Every stamp is taken before its file is read, so a write landing mid-read leaves an old
    /// stamp and the next load reads again.
    fn read(paths: Paths) -> Snapshot {
        let stamps = paths.all().map(stamp);
        let bytes = paths.all().map(|path| std::fs::read(path).ok());
        let settings = Settings::read_in(&paths);

        Snapshot {
            paths,
            stamps,
            bytes,
            settings,
            prints: None,
        }
    }

    fn stamps_match(&self) -> bool {
        self.paths
            .all()
            .iter()
            .zip(&self.stamps)
            .all(|(path, was)| stamp(path) == *was)
    }

    /// For an update, which writes: a stamp can miss two same-size saves in one clock tick, the
    /// bytes can't.
    fn bytes_match(&self) -> bool {
        self.stamps_match()
            && self
                .paths
                .all()
                .iter()
                .zip(&self.bytes)
                .all(|(path, was)| std::fs::read(path).ok() == *was)
    }

    #[cfg(test)]
    fn cross_check(&self, held: &Held) {
        let mut fresh = Settings::read_in(&self.paths);
        held.overlay(&mut fresh);
        assert!(
            fresh.prints() == self.settings.prints(),
            "the snapshot after an update differs from a fresh read of {}",
            self.paths.dir.display()
        );
    }
}

/// What a watched file holds against what the app has taken in of it. Only that file's part of
/// the settings is filled in.
pub enum FileEdit {
    /// The file is missing or can't be read.
    Unread,
    /// It doesn't parse, which may be a save caught halfway, or this build refuses it.
    Refused(String),
    Read {
        before: Box<Settings>,
        after: Box<Settings>,
    },
}

/// settings.json and workspace.json as the app has taken them in: what it first read, every
/// change it made itself, and every hand edit handed out. What a file holds beyond that came from
/// outside, including an edit rox's next save merged and wrote back as its own text.
struct Seen {
    dir: Option<PathBuf>,
    /// By `CORE` and `LOOK`.
    files: [Value; 2],
}

impl Seen {
    fn note_own(&mut self, dir: &Path, index: usize, before: &Shards, after: &Shards) {
        if before.all()[index] == after.all()[index] || self.dir.as_deref() != Some(dir) {
            return;
        }

        if let Some(change) = pending::diff(&value_of(before, index), &value_of(after, index)) {
            pending::apply(&mut self.files[index], &change);
        }
    }
}

fn value_of(prints: &Shards, index: usize) -> Value {
    prints.all()[index]
        .as_deref()
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default()
}

fn restored_text(good: &str, patch: Option<&Patch>) -> Option<String> {
    let mut value: Value = serde_json::from_str(good).ok()?;
    if let Some(patch) = patch {
        pending::apply(&mut value, patch);
    }

    serde_json::to_string_pretty(&value).ok()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Held changes for one folder, in `Shards` order.
struct Held {
    dir: Option<PathBuf>,
    patches: [Option<Patch>; 6],
}

impl Held {
    fn overlay(&self, settings: &mut Settings) {
        for (index, patch) in self.patches.iter().enumerate() {
            if let Some(patch) = patch {
                pending::overlay(settings, index, patch);
            }
        }
    }
}

/// Lock order: `update`, then `rebuild`, then `cell`, `held` or `seen`. A load never takes `update`, so it doesn't
/// wait behind an update's writes, and a load inside an update's closure can't deadlock.
pub(crate) struct Store {
    cell: Mutex<Option<Arc<Snapshot>>>,
    rebuild: Mutex<()>,
    update: Mutex<()>,
    held: Mutex<Held>,
    seen: Mutex<Seen>,
    #[cfg(test)]
    rereads: std::sync::atomic::AtomicUsize,
}

pub(crate) static STORE: Store = Store::new();

impl Store {
    pub const fn new() -> Store {
        Store {
            cell: Mutex::new(None),
            rebuild: Mutex::new(()),
            update: Mutex::new(()),
            held: Mutex::new(Held {
                dir: None,
                patches: [const { None }; 6],
            }),
            seen: Mutex::new(Seen {
                dir: None,
                files: [const { Value::Null }; 2],
            }),
            #[cfg(test)]
            rereads: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    /// Keyed by folder, so a snapshot never answers for another one.
    fn current(&self, dir: &Path) -> Option<Arc<Snapshot>> {
        lock(&self.cell)
            .as_ref()
            .filter(|snapshot| snapshot.paths.dir == dir)
            .cloned()
    }

    fn publish(&self, snapshot: Option<Arc<Snapshot>>) {
        *lock(&self.cell) = snapshot;
    }

    /// Read from beside the files the first time a folder is seen, so a change held when rox
    /// quit lands at the next launch.
    fn held(&self, paths: &Paths) -> MutexGuard<'_, Held> {
        let mut held = lock(&self.held);

        if held.dir.as_deref() != Some(paths.dir.as_path()) {
            held.dir = Some(paths.dir.clone());
            held.patches = paths.all().map(pending::read_sidecar);
        }

        held
    }

    /// A poisoned lock counts as free, since `lock` recovers it for the update that follows.
    fn update_free(&self) -> bool {
        !matches!(self.update.try_lock(), Err(TryLockError::WouldBlock))
    }

    /// Held shards whose file reads again, which the next update writes whether it changed them
    /// or not.
    fn landing(&self, paths: &Paths) -> [bool; 6] {
        let held = self.held(paths);
        let files = paths.all();

        std::array::from_fn(|index| {
            held.patches[index].is_some()
                && !guard::stale(files[index])
                && !guard::held(files[index])
        })
    }

    fn overlay_one(&self, paths: &Paths, index: usize, settings: &mut Settings) {
        let held = self.held(paths);

        if let Some(patch) = &held.patches[index] {
            pending::overlay(settings, index, patch);
        }
    }

    /// `make` resolves and makes the folder, which only a reread needs.
    pub fn load(&self, dir: &Path, make: impl FnOnce() -> PathBuf) -> Settings {
        if let Some(snapshot) = self.current(dir)
            && snapshot.stamps_match()
        {
            return snapshot.settings.clone();
        }

        let snapshot = self.reread(dir, make, Snapshot::stamps_match);

        // The file a change was held for reads again. Skipped inside an update's closure, which
        // holds the lock, and whose own write lands it.
        if self.landing(&snapshot.paths).contains(&true) && self.update_free() {
            let dir = snapshot.paths.dir.clone();
            self.update(&dir, || dir.clone(), |_| {});
        }

        snapshot.settings.clone()
    }

    fn reread(
        &self,
        dir: &Path,
        make: impl FnOnce() -> PathBuf,
        fresh: fn(&Snapshot) -> bool,
    ) -> Arc<Snapshot> {
        let _rebuild = lock(&self.rebuild);

        // Another thread may have read while this one waited.
        if let Some(snapshot) = self.current(dir)
            && fresh(&snapshot)
        {
            return snapshot;
        }

        #[cfg(test)]
        self.rereads
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);

        let mut snapshot = Snapshot::read(Paths::in_dir(make()));
        self.held(&snapshot.paths).overlay(&mut snapshot.settings);
        self.first_seen(&snapshot);
        let snapshot = Arc::new(snapshot);

        // A migrating load reads again every time, as it always has: its forced writes and the
        // workspace move depend on it.
        let keep = !snapshot.settings.migrated;
        self.publish(keep.then(|| snapshot.clone()));

        snapshot
    }

    fn first_seen(&self, snapshot: &Snapshot) {
        let mut seen = lock(&self.seen);
        if seen.dir.as_deref() == Some(snapshot.paths.dir.as_path()) {
            return;
        }

        seen.dir = Some(snapshot.paths.dir.clone());
        let prints = snapshot.settings.prints();
        seen.files = [CORE, LOOK].map(|index| value_of(&prints, index));
    }

    pub fn take_core_edit(&self, dir: &Path) -> FileEdit {
        self.take_edit(dir, CORE, |text, _| {
            Settings::from_edit(text).ok_or_else(|| "it doesn't parse yet".to_string())
        })
    }

    pub fn take_look_edit(&self, dir: &Path) -> FileEdit {
        self.take_edit(dir, LOOK, Settings::from_look_edit)
    }

    /// One file before and after whatever changed it from outside since the last call. The two
    /// agree on everything rox changed itself, however far the app has moved past that save.
    fn take_edit(
        &self,
        dir: &Path,
        index: usize,
        read: impl Fn(&str, &Paths) -> Result<Settings, String>,
    ) -> FileEdit {
        // Lands a change held while the file didn't parse, so the text below already has it.
        self.load(dir, || dir.to_path_buf());

        // A save between the read and the note would pass for an edit.
        let _update = lock(&self.update);
        let paths = Paths::in_dir(dir.to_path_buf());
        let Ok(text) = std::fs::read_to_string(paths.all()[index]) else {
            return FileEdit::Unread;
        };
        let mut after = match read(&text, &paths) {
            Ok(after) => after,
            Err(e) => return FileEdit::Refused(e),
        };
        // A change rox holds isn't in the user's text yet, and runs all the same.
        self.overlay_one(&paths, index, &mut after);

        let now = value_of(&after.prints(), index);
        let was = std::mem::replace(&mut lock(&self.seen).files[index], now);
        let before = read(&was.to_string(), &paths).unwrap_or_else(|_| after.clone());

        FileEdit::Read {
            before: Box::new(before),
            after: Box::new(after),
        }
    }

    pub fn update(
        &self,
        dir: &Path,
        make: impl FnOnce() -> PathBuf,
        f: impl FnOnce(&mut Settings),
    ) {
        // Serialize the read-modify-write, or a background writer and the UI thread could drop
        // each other's change.
        let _update = lock(&self.update);

        let snapshot = match self.current(dir) {
            Some(snapshot) if snapshot.bytes_match() => snapshot,
            _ => self.reread(dir, make, Snapshot::bytes_match),
        };

        let mut settings = snapshot.settings.clone();
        let before = match &snapshot.prints {
            Some(prints) => prints.clone(),
            None => settings.prints(),
        };

        let landing = self.landing(&snapshot.paths);
        f(&mut settings);
        let after = settings.prints();
        let wrote = settings.save_changed_in(&snapshot.paths, &before, &after, landing);

        // A held change runs already. A failed one leaves the file as it was, and nothing to take in.
        for index in [CORE, LOOK] {
            if matches!(wrote[index], Wrote::Done { .. } | Wrote::Held) {
                lock(&self.seen).note_own(&snapshot.paths.dir, index, &before, &after);
            }
        }

        self.settle(&snapshot, settings, &before, after, wrote);
    }

    /// Anything unsure leaves no snapshot, so the next load reads the disk: a failed or held
    /// write (whose change is gone at that read), a stamp that may not be ours, a migration.
    fn settle(
        &self,
        snapshot: &Snapshot,
        mut settings: Settings,
        before: &Shards,
        after: Shards,
        wrote: [Wrote; 6],
    ) {
        let mut stamps = snapshot.stamps;
        let mut bytes = snapshot.bytes.clone();
        let mut sure = !settings.migrated;
        let files = snapshot.paths.all();

        for (index, wrote) in wrote.into_iter().enumerate() {
            match wrote {
                Wrote::Skipped => {}

                Wrote::Failed => sure = false,

                // The file and its stamp stay as they were, and the snapshot carries the change.
                Wrote::Held => self.hold(files[index], index, before, &after),

                Wrote::Done { text, stamp } => {
                    if index == LOOK {
                        live_look::note_own_look();
                    }

                    let mut held = self.held(&snapshot.paths);
                    if held.patches[index].take().is_some() {
                        pending::remove_sidecar(files[index]);
                        log::info!(
                            "settings: {} reads again, wrote the held change",
                            files[index].display()
                        );
                    }
                    drop(held);

                    sure &= stamp.is_some();
                    stamps[index] = stamp;
                    bytes[index] = Some(text.into_bytes());
                }
            }
        }

        if !sure {
            self.publish(None);
            return;
        }

        // A load brings out-of-range values back in, and the files keep what the closure wrote,
        // as they always have.
        let changed = settings.normalize();
        let next = Snapshot {
            paths: snapshot.paths.clone(),
            stamps,
            bytes,
            settings,
            prints: (!changed).then_some(after),
        };

        #[cfg(test)]
        next.cross_check(&self.held(&next.paths));

        self.publish(Some(Arc::new(next)));
    }

    /// At quit, for each file that still doesn't parse: the text it last parsed with goes back,
    /// with the held change on top, and the unparsable text moves aside as a launch would move
    /// it. Left alone, the next launch would reset that file to the defaults.
    pub fn restore_stale(&self, dir: &Path) {
        // A file that parses again lands its change the usual way, with nothing moved aside.
        self.load(dir, || dir.to_path_buf());

        let _update = lock(&self.update);
        let paths = Paths::in_dir(dir.to_path_buf());
        let mut held = self.held(&paths);
        let mut restored = false;

        for (index, file) in paths.all().into_iter().enumerate() {
            if !guard::stale(file) {
                continue;
            }
            let Some(text) = guard::good_text(file)
                .and_then(|good| restored_text(&good, held.patches[index].as_ref()))
            else {
                continue;
            };

            match files::restore_beside(file, &text) {
                Ok(copy) => {
                    log::info!(
                        "settings: {} still didn't parse at quit, put back its last good text and \
                         moved it to {}",
                        file.display(),
                        copy.display()
                    );
                    if held.patches[index].take().is_some() {
                        pending::remove_sidecar(file);
                    }
                    restored = true;
                }

                Err(e) => log::warn!("settings: restoring {}: {e}", file.display()),
            }
        }

        drop(held);
        if restored {
            self.publish(None);
        }
    }

    fn hold(&self, file: &Path, index: usize, before: &Shards, after: &Shards) {
        let print = |shards: &Shards| {
            shards.all()[index]
                .as_deref()
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or_default()
        };
        let Some(change) = pending::diff(&print(before), &print(after)) else {
            return;
        };

        let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
        let mut held = self.held(&Paths::in_dir(dir));
        let merged = match held.patches[index].take() {
            Some(older) => pending::merge(older, change),
            None => change,
        };

        pending::write_sidecar(file, &merged);
        held.patches[index] = Some(merged);
    }
}

// Named for the numbered contract the snapshot keeps (cNN), so a test maps to the item it holds.
#[cfg(test)]
mod tests {
    use super::*;

    use crate::settings::{LookState, SessionState, WindowState, guard, live_look};

    // The live look's record is one per process, so tests that read a look file take turns.
    static LOOK: Mutex<()> = Mutex::new(());

    fn look_turn() -> MutexGuard<'static, ()> {
        lock(&LOOK)
    }

    struct Folder {
        _tmp: tempfile::TempDir,
        dir: PathBuf,
        store: Store,
    }

    impl Folder {
        fn new() -> Folder {
            let tmp = tempfile::tempdir().unwrap();
            let dir = tmp.path().join("rox");
            std::fs::create_dir_all(&dir).unwrap();
            Folder {
                _tmp: tmp,
                dir,
                store: Store::new(),
            }
        }

        /// Every shard on disk, as after a first session.
        fn seeded() -> Folder {
            let folder = Folder::new();
            folder.update(|s| {
                s.session.volume = 0.5;
                s.look.active_layout = Some("Main".into());
            });
            for name in FILES {
                assert!(folder.dir.join(name).exists(), "{name} written");
            }
            folder
        }

        fn load(&self) -> Settings {
            load_with(&self.store, &self.dir)
        }

        fn update(&self, f: impl FnOnce(&mut Settings)) {
            update_with(&self.store, &self.dir, f);
        }

        fn path(&self, name: &str) -> PathBuf {
            self.dir.join(name)
        }

        fn read(&self, name: &str) -> String {
            std::fs::read_to_string(self.path(name)).unwrap()
        }

        /// In place, as a program that saves without a rename does.
        fn write(&self, name: &str, text: &str) {
            std::fs::write(self.path(name), text).unwrap();
        }

        fn rereads(&self) -> usize {
            self.store
                .rereads
                .load(std::sync::atomic::Ordering::Relaxed)
        }

        fn copies(&self, name: &str) -> usize {
            let stem = name.trim_end_matches(".json");
            guard::copies_in(&self.dir, &format!("{stem}.damaged-")).len()
        }
    }

    const FILES: [&str; 6] = [
        "settings.json",
        "workspace.json",
        "windows.json",
        "session.json",
        "accounts.json",
        "presets.json",
    ];

    fn load_with(store: &Store, dir: &Path) -> Settings {
        store.load(dir, || dir.to_path_buf())
    }

    fn update_with(store: &Store, dir: &Path, f: impl FnOnce(&mut Settings)) {
        store.update(dir, || dir.to_path_buf(), f);
    }

    fn json(text: &str) -> serde_json::Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn an_unchanged_folder_is_read_once() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let first = folder.rereads();

        for _ in 0..5 {
            assert_eq!(folder.load().session.volume, 0.5);
        }
        assert_eq!(folder.rereads(), first);
    }

    // Off unix `own_stamp` can't tell our write from another program's, so the next load reads.
    #[cfg(unix)]
    #[test]
    fn an_update_leaves_a_snapshot_the_next_load_uses() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let first = folder.rereads();

        folder.update(|s| s.watch_library = false);
        assert!(!folder.load().watch_library);
        assert_eq!(folder.rereads(), first);
    }

    #[test]
    fn c01_a_load_sees_an_edit_made_in_place() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        assert!(folder.load().watch_library);

        let mut core = json(&folder.read("settings.json"));
        core["watch_library"] = false.into();
        folder.write("settings.json", &core.to_string());

        assert!(!folder.load().watch_library);
    }

    #[test]
    fn c01_a_load_sees_an_edit_saved_by_rename() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        let mut session = json(&folder.read("session.json"));
        session["volume"] = 0.75.into();

        let tmp = folder.path("session.json.edit");
        std::fs::write(&tmp, session.to_string()).unwrap();
        std::fs::rename(&tmp, folder.path("session.json")).unwrap();

        assert_eq!(folder.load().session.volume, 0.75);
    }

    #[test]
    fn c01_c21_two_snapshots_on_one_folder_see_each_others_writes() {
        let _turn = look_turn();
        let one = Folder::seeded();
        let two = Store::new();
        assert_eq!(load_with(&two, &one.dir).session.volume, 0.5);

        one.update(|s| s.watch_library = false);
        assert!(!load_with(&two, &one.dir).watch_library);

        // Each writes only what it changed, so neither drops the other's change.
        update_with(&two, &one.dir, |s| s.session.volume = 0.25);
        one.update(|s| s.look.active_layout = Some("Other".into()));

        let seen = one.load();
        assert!(!seen.watch_library);
        assert_eq!(seen.session.volume, 0.25);
        assert_eq!(seen.look.active_layout.as_deref(), Some("Other"));
        assert_eq!(
            load_with(&two, &one.dir).look.active_layout.as_deref(),
            Some("Other")
        );
    }

    const CHILD: &str = "ROX_SNAPSHOT_TEST_CHILD";

    #[test]
    fn c21_a_second_process_on_the_same_folder() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        assert_eq!(folder.load().session.volume, 0.5);

        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "settings::snapshot::tests::c21_second_process_writer",
                "--exact",
                "--ignored",
                "--test-threads=1",
            ])
            .env(CHILD, &folder.dir)
            .status()
            .unwrap();
        assert!(status.success());

        // The other process changed the session. This one's update of the core keeps it.
        assert_eq!(folder.load().session.volume, 0.125);
        folder.update(|s| s.watch_library = false);
        assert_eq!(json(&folder.read("session.json"))["volume"], 0.125);
    }

    #[test]
    #[ignore = "run by c21_a_second_process_on_the_same_folder"]
    fn c21_second_process_writer() {
        let _turn = look_turn();
        let Some(dir) = std::env::var_os(CHILD) else {
            return;
        };
        let dir = PathBuf::from(dir);

        update_with(&Store::new(), &dir, |s| s.session.volume = 0.125);
    }

    #[test]
    fn a_snapshot_is_keyed_by_its_folder() {
        let _turn = look_turn();
        let one = Folder::seeded();
        let two = Folder::new();
        update_with(&two.store, &two.dir, |s| s.session.volume = 0.9);

        // One store asked for both folders in turn never answers one with the other.
        let store = Store::new();
        for _ in 0..3 {
            assert_eq!(load_with(&store, &one.dir).session.volume, 0.5);
            assert_eq!(load_with(&store, &two.dir).session.volume, 0.9);
        }
    }

    #[test]
    fn c02_an_empty_folder_reads_the_defaults() {
        let _turn = look_turn();
        let folder = Folder::new();
        let settings = folder.load();

        assert!(!settings.migrated);
        assert_eq!(settings.session.volume, 1.0);
        assert!(settings.watch_library);
    }

    #[test]
    fn c03_a_missing_shard_reads_its_defaults_whatever_settings_json_holds() {
        let _turn = look_turn();
        let folder = Folder::new();
        folder.write(
            "settings.json",
            r#"{ "volume": 0.3, "panel_presets": [{ "name": "x", "kind": "y", "config": {} }] }"#,
        );

        for _ in 0..2 {
            let settings = folder.load();
            assert!(!settings.migrated);
            assert_eq!(settings.session.volume, 1.0);
            assert!(settings.presets.panel_presets.is_empty());
        }
        assert!(!folder.path("settings.json.bak-presplit").exists());
    }

    #[test]
    fn c04_c10_a_reset_shard_reads_its_defaults() {
        let _turn = look_turn();
        let folder = Folder::new();
        folder.write("settings.json", r#"{ "volume": 0.3 }"#);
        folder.write("session.json", r#"{ "volume": "#);

        assert_eq!(folder.load().session.volume, 1.0);
        assert!(!folder.path("session.json").exists());
        assert_eq!(folder.copies("session.json"), 1);

        // Gone, and still the default.
        assert_eq!(folder.load().session.volume, 1.0);
    }

    #[test]
    fn c05_a_load_brings_values_back_in_range() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.write("session.json", r#"{ "volume": 5.0 }"#);
        folder.write(
            "windows.json",
            r#"{ "main": { "x": -20.0, "y": 0.0, "width": 1.0, "height": 1.0 } }"#,
        );
        let mut core = json(&folder.read("settings.json"));
        core["scrobble_threshold"] = 7.0.into();
        folder.write("settings.json", &core.to_string());

        let settings = folder.load();
        assert_eq!(settings.session.volume, 2.0);
        let main = settings.windows.main.unwrap();
        assert_eq!(main.x, -20.0);
        assert!(main.width > 1.0 && main.height > 1.0);
        assert_eq!(settings.scrobble_threshold, 1.0);
    }

    /// Keys only a 1.x older than 1.36.4 wrote: a file still holding them is read for the rest,
    /// the old values read as the defaults, and nothing is set aside or rewritten.
    #[test]
    fn keys_from_before_1_36_4_read_as_the_defaults_and_nothing_moves() {
        let _turn = look_turn();
        let folder = Folder::new();
        let core = r#"{ "library_root": "/old/music", "watch_library": false }"#;
        let accounts = r#"{
            "lastfm": { "session_key": "sk-old", "username": "andrew",
                        "scrobbling": false, "threshold": 0.8 },
            "subsonic": { "enabled": true, "url": "https://music.example.com" }
        }"#;
        folder.write("settings.json", core);
        folder.write("accounts.json", accounts);

        let settings = folder.load();
        let stock = Settings::default();

        assert!(!settings.watch_library, "the rest of the file is read");
        assert!(settings.library_roots.is_empty());
        assert!(settings.accounts.lastfm.sessions.is_empty());
        assert_eq!(settings.scrobbling, stock.scrobbling);
        assert_eq!(settings.scrobble_threshold, stock.scrobble_threshold);
        assert!(settings.accounts.subsonic_servers.is_empty());
        assert!(!settings.migrated);

        assert_eq!(folder.copies("settings.json"), 0);
        assert_eq!(folder.copies("accounts.json"), 0);
        assert_eq!(folder.read("settings.json"), core);
        assert_eq!(folder.read("accounts.json"), accounts);
    }

    #[test]
    fn c05_an_unnamed_capture_folder_is_resolved_and_saved_and_a_named_one_kept() {
        let _turn = look_turn();
        assert!(Settings::default().capture.folder.as_os_str().is_empty());

        let folder = Folder::new();
        folder.write("settings.json", "{}");
        let default = crate::settings::default_capture_folder();
        assert_eq!(folder.load().capture.folder, default);

        // Pinned by the next write of the file, so a moved music folder doesn't move captures.
        folder.update(|s| s.watch_library = !s.watch_library);
        let saved = json(&folder.read("settings.json"));
        assert_eq!(
            saved["capture"]["folder"],
            default.to_string_lossy().as_ref()
        );

        let named = Folder::new();
        named.write(
            "settings.json",
            r#"{ "capture": { "folder": "/srv/caps" } }"#,
        );
        assert_eq!(named.load().capture.folder, PathBuf::from("/srv/caps"));
    }

    #[test]
    fn c05_an_update_writes_what_it_was_given_and_loads_it_in_range() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.update(|s| {
            s.session.volume = 5.0;
            s.windows.main = Some(WindowState {
                width: 1.0,
                height: 1.0,
                ..WindowState::default()
            });
        });

        assert_eq!(json(&folder.read("session.json"))["volume"], 5.0);
        let settings = folder.load();
        assert_eq!(settings.session.volume, 2.0);
        assert!(settings.windows.main.unwrap().width > 1.0);

        // The next update starts from the in-range value, as a fresh read would.
        folder.update(|s| s.watch_library = false);
        assert_eq!(folder.load().session.volume, 2.0);
    }

    #[test]
    fn c06_a_migrating_load_reads_every_time_and_its_update_writes_every_shard() {
        let _turn = look_turn();
        let folder = Folder::new();
        folder.write("settings.json", r#"{ "watch_library": true }"#);
        // A look with its images still inline is the one migration a load still makes.
        folder.write(
            "workspace.json",
            r#"{ "bundle": { "version": 1, "shaders": [{ "name": "S",
                "source": "// @asset plate: plate.png",
                "assets": [{ "file": "plate.png", "data": "cGxhdGU=" }] }] } }"#,
        );

        let first = folder.rereads();
        assert!(folder.load().migrated);
        assert!(folder.load().migrated);
        assert_eq!(folder.rereads(), first + 2);

        folder.update(|s| s.watch_library = false);
        for name in FILES {
            assert!(folder.path(name).exists(), "{name} written");
        }

        let settings = folder.load();
        assert!(!settings.migrated);
        let after = folder.rereads();
        folder.load();
        assert_eq!(folder.rereads(), after);
    }

    #[test]
    fn c08_a_first_look_written_by_an_update_counts_as_read_from_its_file() {
        let _turn = look_turn();
        let folder = Folder::new();

        folder.load();
        assert!(!live_look::loaded_from_file());

        folder.update(|s| s.look.active_layout = Some("Main".into()));
        folder.load();
        assert!(live_look::loaded_from_file());
    }

    #[test]
    fn c08_c11_a_broken_look_keeps_the_last_look_that_parsed() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        assert_eq!(folder.load().look.active_layout.as_deref(), Some("Main"));

        folder.write("workspace.json", r#"{ "active_layout": "#);
        assert_eq!(folder.load().look.active_layout.as_deref(), Some("Main"));
        assert_eq!(folder.copies("workspace.json"), 0);
        assert!(!live_look::loaded_from_file());

        folder.write("workspace.json", r#"{ "active_layout": "Fixed" }"#);
        assert_eq!(folder.load().look.active_layout.as_deref(), Some("Fixed"));
    }

    /// A program saving settings.json in place, truncated mid-save.
    fn truncated(folder: &Folder) -> (String, String) {
        let good = folder.read("settings.json");
        let mut done = json(&good);
        done["watch_library"] = false.into();
        let done = serde_json::to_string_pretty(&done).unwrap();

        let half = done[..done.len() / 3].to_string();
        folder.write("settings.json", &half);
        (half, done)
    }

    #[test]
    fn c09_c11_a_file_truncated_mid_save_keeps_its_last_value_until_the_save_lands() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        assert!(folder.load().watch_library);
        let (half, done) = truncated(&folder);

        assert!(folder.load().watch_library, "the last good value");
        assert_eq!(
            folder.read("settings.json"),
            half,
            "nothing moved or written"
        );
        assert_eq!(folder.copies("settings.json"), 0);

        folder.write("settings.json", &done);
        assert!(!folder.load().watch_library, "the finished save");
    }

    #[test]
    fn c11_c16_an_update_of_another_file_leaves_a_half_saved_one_alone() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let (half, done) = truncated(&folder);

        folder.update(|s| s.session.volume = 0.25);
        assert_eq!(folder.read("settings.json"), half);
        assert_eq!(folder.copies("settings.json"), 0);

        folder.write("settings.json", &done);
        let settings = folder.load();
        assert!(!settings.watch_library);
        assert_eq!(settings.session.volume, 0.25);
    }

    #[test]
    fn c11_a_change_to_a_half_saved_file_is_held_and_lands_on_the_finished_save() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let (half, done) = truncated(&folder);

        folder.update(|s| s.fold_case = true);
        assert_eq!(folder.read("settings.json"), half, "never written over");
        assert_eq!(folder.copies("settings.json"), 0, "never moved aside");
        assert!(folder.path("settings.held.json").exists());
        assert!(folder.load().fold_case, "the load carries the held change");

        folder.write("settings.json", &done);
        let settings = folder.load();
        assert!(settings.fold_case);
        assert!(!settings.watch_library, "the user's edit");

        let written = json(&folder.read("settings.json"));
        assert_eq!(written["fold_case"], true);
        assert_eq!(written["watch_library"], false);
        assert!(!folder.path("settings.held.json").exists());
    }

    #[test]
    fn c11_two_held_changes_both_land() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let (_, done) = truncated(&folder);

        folder.update(|s| s.fold_case = true);
        folder.update(|s| s.show_readings = !s.show_readings);
        folder.write("settings.json", &done);
        folder.load();

        let written = json(&folder.read("settings.json"));
        assert_eq!(written["fold_case"], true);
        assert_eq!(written["show_readings"], !Settings::default().show_readings);
        assert_eq!(written["watch_library"], false);
    }

    #[test]
    fn c11_a_held_change_waits_through_a_quit_and_lands_at_the_next_launch() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let (_, done) = truncated(&folder);
        folder.update(|s| s.fold_case = true);

        // The next launch: a fresh store, and the user's save finished while rox was closed.
        folder.write("settings.json", &done);
        let next = Store::new();
        let settings = load_with(&next, &folder.dir);

        assert!(settings.fold_case);
        assert!(!settings.watch_library);
        assert_eq!(json(&folder.read("settings.json"))["fold_case"], true);
        assert!(!folder.path("settings.held.json").exists());
    }

    #[test]
    fn c11_a_load_inside_an_update_leaves_the_landing_to_that_update() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let (_, done) = truncated(&folder);
        folder.update(|s| s.fold_case = true);
        folder.write("settings.json", &done);

        folder.update(|s| {
            assert!(load_with(&folder.store, &folder.dir).fold_case);
            s.leading_zero = !s.leading_zero;
        });

        let written = json(&folder.read("settings.json"));
        assert_eq!(written["fold_case"], true);
        assert_eq!(written["watch_library"], false);
    }

    #[test]
    fn c11_a_save_lands_on_the_repair_not_the_last_good_text() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let (_, done) = truncated(&folder);
        folder.load();

        folder.write("settings.json", &done);
        folder.update(|s| s.fold_case = true);

        let written = json(&folder.read("settings.json"));
        assert_eq!(written["watch_library"], false);
        assert_eq!(written["fold_case"], true);
        assert_eq!(folder.copies("settings.json"), 0);
    }

    #[test]
    fn c12_c19_a_held_shard_is_never_written_and_its_change_is_gone_at_the_next_load() {
        let _turn = look_turn();
        // Never parsed or written in this process, or a failed read keeps the last good text.
        let folder = Folder::new();
        folder.write("settings.json", "{}");
        std::fs::create_dir(folder.path("session.json")).unwrap();
        std::fs::write(folder.path("session.json").join("inside"), "keep").unwrap();

        assert_eq!(folder.load().session.volume, 1.0);
        assert!(guard::held(&folder.path("session.json")));

        folder.update(|s| s.session.volume = 0.25);
        assert!(folder.path("session.json").join("inside").exists());
        assert_eq!(folder.load().session.volume, 1.0);
    }

    #[test]
    fn c13_a_reset_accounts_file_reads_every_lookup_off() {
        let _turn = look_turn();
        let folder = Folder::new();
        folder.write("settings.json", "{}");
        folder.write("accounts.json", r#"{ "providers": "#);

        assert!(!folder.load().accounts.providers.musicbrainz);
        assert_eq!(folder.copies("accounts.json"), 1);

        // Still off with the file gone, where a first run would read them as on.
        folder.update(|s| s.watch_library = false);
        assert!(!folder.load().accounts.providers.musicbrainz);
    }

    #[test]
    fn c11_a_file_that_parsed_keeps_its_last_text_through_a_failed_read() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.write("accounts.json", r#"{ "providers": "#);

        assert!(folder.load().accounts.providers.musicbrainz);
        assert_eq!(folder.copies("accounts.json"), 0);
    }

    #[test]
    fn c16_an_update_writes_only_what_changed_and_a_missing_shard() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let before: Vec<_> = FILES.iter().map(|name| stamp(&folder.path(name))).collect();

        folder.update(|s| s.watch_library = false);
        let after: Vec<_> = FILES.iter().map(|name| stamp(&folder.path(name))).collect();
        for (index, name) in FILES.iter().enumerate() {
            assert_eq!(
                before[index] != after[index],
                *name == "settings.json",
                "{name}"
            );
        }

        std::fs::remove_file(folder.path("presets.json")).unwrap();
        folder.update(|s| s.fold_case = true);
        assert!(folder.path("presets.json").exists());
    }

    #[test]
    fn c18_a_failed_write_keeps_the_file_and_its_change_is_gone_at_the_next_load() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let tmp = folder.path("settings.json.tmp");
        std::fs::create_dir(&tmp).unwrap();
        std::fs::write(tmp.join("inside"), "keeps the folder full").unwrap();

        folder.update(|s| s.watch_library = false);

        assert_eq!(json(&folder.read("settings.json"))["watch_library"], true);
        assert!(folder.load().watch_library);
    }

    #[test]
    fn c20_our_own_write_is_the_last_good_text() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.update(|s| s.session.volume = 0.25);

        folder.write("session.json", r#"{ "volu"#);
        assert_eq!(folder.load().session.volume, 0.25);
    }

    #[test]
    fn c20_our_own_look_write_is_the_last_good_look() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.update(|s| s.look.active_layout = Some("Ours".into()));

        folder.write("workspace.json", r#"{ "active_layout": "#);
        assert_eq!(folder.load().look.active_layout.as_deref(), Some("Ours"));
    }

    fn edit(folder: &Folder, change: impl FnOnce(&mut serde_json::Value)) {
        edit_file(folder, "settings.json", change);
    }

    fn edit_look(folder: &Folder, change: impl FnOnce(&mut serde_json::Value)) {
        edit_file(folder, "workspace.json", change);
    }

    fn edit_file(folder: &Folder, name: &str, change: impl FnOnce(&mut serde_json::Value)) {
        let mut value = json(&folder.read(name));
        change(&mut value);
        folder.write(name, &serde_json::to_string_pretty(&value).unwrap());
    }

    fn look_taken(folder: &Folder) -> (LookState, LookState) {
        match folder.store.take_look_edit(&folder.dir) {
            FileEdit::Read { before, after } => (before.look, after.look),
            FileEdit::Refused(e) => panic!("refused: {e}"),
            FileEdit::Unread => panic!("the file reads"),
        }
    }

    fn look_value(look: &LookState) -> Value {
        serde_json::to_value(look).unwrap()
    }

    fn taken(folder: &Folder) -> (Settings, Settings) {
        match folder.store.take_core_edit(&folder.dir) {
            FileEdit::Read { before, after } => (*before, *after),
            _ => panic!("the file reads"),
        }
    }

    #[test]
    fn c23_our_own_save_is_no_edit() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.update(|s| s.crossfade_secs = 4.0);
        folder.update(|s| s.speed = 1.05);

        let (before, after) = taken(&folder);
        assert_eq!((before.crossfade_secs, before.speed), (4.0, 1.05));
        assert_eq!((after.crossfade_secs, after.speed), (4.0, 1.05));
    }

    #[test]
    fn c23_our_own_look_save_is_no_edit_down_to_the_last_digit() {
        let _turn = look_turn();
        let folder = Folder::seeded();

        // A dock dump widens its f32 sizes, so they print at full length.
        for step in 0..200 {
            let sizes: Vec<f64> = (1..20)
                .map(|n| f64::from(n as f32 * 37.31 / (step as f32 + 3.7)))
                .collect();
            folder.update(|s| {
                s.look.layout = Some(serde_json::json!({ "sizes": sizes }));
                s.look.bundle.appearance.surface_opacity = 1.0 / (step as f32 + 1.0);
            });

            let (before, after) = look_taken(&folder);
            assert_eq!(look_value(&before), look_value(&after), "step {step}");
        }
    }

    #[test]
    fn c23_a_look_edit_and_the_edit_back_are_each_taken_once() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.update(|s| s.look.bundle.appearance.surface_opacity = 0.5);
        let ours = folder.read("workspace.json");
        folder.update(|s| s.look.bundle.appearance.surface_opacity = 0.75);

        // The exact text rox itself saved a moment ago.
        folder.write("workspace.json", &ours);
        let (before, after) = look_taken(&folder);
        assert_eq!(before.bundle.appearance.surface_opacity, 0.75);
        assert_eq!(after.bundle.appearance.surface_opacity, 0.5);

        let (before, after) = look_taken(&folder);
        assert_eq!(look_value(&before), look_value(&after));
    }

    #[test]
    fn c23_a_look_edit_our_next_save_merged_is_still_an_edit() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();

        edit_look(&folder, |look| {
            look["bundle"]["palette_light"] = serde_json::json!({ "accent": "#112233" });
        });
        folder.update(|s| s.look.bundle.appearance.surface_opacity = 0.5);

        let (before, after) = look_taken(&folder);
        assert!(before.bundle.palette_light.is_empty());
        assert_eq!(after.bundle.palette_light["accent"], "#112233");
        assert_eq!(before.bundle.appearance.surface_opacity, 0.5, "ours");
        assert_eq!(after.bundle.appearance.surface_opacity, 0.5);
        assert_eq!(before.layout, after.layout);
    }

    #[test]
    fn c23_a_look_that_is_half_saved_or_newer_is_taken_once_it_reads() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let refused = || {
            matches!(
                folder.store.take_look_edit(&folder.dir),
                FileEdit::Refused(_)
            )
        };

        folder.write("workspace.json", r#"{ "active_layout": "#);
        assert!(refused());

        let newer = super::super::WORKSPACE_VERSION + 1;
        folder.write(
            "workspace.json",
            &format!(r#"{{"active_layout":"Mine","bundle":{{"version":{newer}}}}}"#),
        );
        assert!(refused());

        folder.write("workspace.json", r#"{ "active_layout": "Mine" }"#);
        let (before, after) = look_taken(&folder);
        assert_eq!(before.active_layout.as_deref(), Some("Main"));
        assert_eq!(after.active_layout.as_deref(), Some("Mine"));
    }

    #[test]
    fn c23_an_edit_and_the_edit_back_are_each_taken_once() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.update(|s| s.speed = 1.5);

        for (was, now) in [(1.5, 0.75), (0.75, 1.5), (1.5, 1.5)] {
            edit(&folder, |s| s["speed"] = now.into());
            let (before, after) = taken(&folder);
            assert_eq!((before.speed, after.speed), (was as f32, now as f32));
        }
    }

    #[test]
    fn c23_an_edit_our_next_save_merged_is_still_an_edit() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();

        edit(&folder, |s| s["crossfade_secs"] = 7.0.into());
        folder.update(|s| s.speed = 1.25);
        assert_eq!(folder.load().crossfade_secs, 7.0, "the save kept it");

        let (before, after) = taken(&folder);
        assert_eq!((before.crossfade_secs, after.crossfade_secs), (0.0, 7.0));
        assert_eq!((before.speed, after.speed), (1.25, 1.25), "ours");
    }

    #[test]
    fn c23_a_half_saved_edit_is_taken_once_it_is_whole() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let (_, done) = truncated(&folder);
        assert!(matches!(
            folder.store.take_core_edit(&folder.dir),
            FileEdit::Refused(_)
        ));

        folder.update(|s| s.speed = 1.25);
        folder.write("settings.json", &done);
        let (before, after) = taken(&folder);
        assert_eq!((before.watch_library, after.watch_library), (true, false));
        assert_eq!((before.speed, after.speed), (1.25, 1.25), "held, and ours");
    }

    #[test]
    fn c22_a_panicking_update_writes_nothing_and_changes_nothing() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let before: Vec<_> = FILES.iter().map(|name| folder.read(name)).collect();

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            folder.update(|s| {
                s.watch_library = false;
                panic!("a closure that fails");
            });
        }));
        assert!(result.is_err());

        let after: Vec<_> = FILES.iter().map(|name| folder.read(name)).collect();
        assert_eq!(before, after);
        assert!(folder.load().watch_library);
        folder.update(|s| s.fold_case = true);
        assert!(folder.load().fold_case);
    }

    #[test]
    fn c22_a_load_inside_an_update_sees_the_state_before_it() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.update(|s| {
            s.session.volume = 0.125;
            assert_eq!(load_with(&folder.store, &folder.dir).session.volume, 0.5);
        });
        assert_eq!(folder.load().session.volume, 0.125);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_replaced_after_our_rename_leaves_no_stamp() {
        let _turn = look_turn();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let ours = tmp.path().join("settings.json.tmp");
        std::fs::write(&ours, "ours").unwrap();
        let meta = std::fs::metadata(&ours).unwrap();
        std::fs::rename(&ours, &path).unwrap();
        assert!(own_stamp(Some(&meta), &path).is_some());

        // Another rox replaces it before the stat.
        let theirs = tmp.path().join("theirs");
        std::fs::write(&theirs, "theirs").unwrap();
        std::fs::rename(&theirs, &path).unwrap();
        assert!(own_stamp(Some(&meta), &path).is_none());
        assert!(own_stamp(None, &path).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_file_rewritten_in_place_after_our_rename_leaves_no_stamp() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let ours = tmp.path().join("settings.json.tmp");
        std::fs::write(&ours, "ours").unwrap();
        let meta = std::fs::metadata(&ours).unwrap();
        std::fs::rename(&ours, &path).unwrap();

        // The same inode, so only the length gives it away.
        std::fs::write(&path, "theirs, longer").unwrap();
        assert!(own_stamp(Some(&meta), &path).is_none());
    }

    #[test]
    fn a_session_written_by_hand_outside_an_update_is_read() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let session = SessionState {
            volume: 0.375,
            ..SessionState::default()
        };
        assert!(crate::settings::write_json(
            &folder.path("session.json"),
            &session,
            "session"
        ));

        assert_eq!(folder.load().session.volume, 0.375);
    }

    #[test]
    fn a_save_after_a_delete_puts_back_what_ran_with_the_change() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.update(|s| s.fold_case = true);
        std::fs::remove_file(folder.path("settings.json")).unwrap();

        assert!(folder.load().fold_case, "a delete changes nothing");
        folder.update(|s| s.show_readings = !s.show_readings);

        let written = json(&folder.read("settings.json"));
        assert_eq!(written["fold_case"], true, "not the defaults");
        assert_eq!(written["show_readings"], !Settings::default().show_readings);
    }

    #[test]
    fn a_shard_deleted_mid_session_is_no_reason_to_migrate() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        std::fs::remove_file(folder.path("session.json")).unwrap();

        let settings = folder.load();
        assert!(!settings.migrated);
        assert_eq!(settings.session.volume, 0.5);
    }

    #[test]
    fn a_file_that_breaks_after_its_first_read_is_never_moved_aside() {
        let _turn = look_turn();
        let folder = Folder::new();
        folder.load();

        folder.write("settings.json", "{");
        folder.load();
        assert_eq!(folder.read("settings.json"), "{");
        assert_eq!(folder.copies("settings.json"), 0);
    }

    #[test]
    fn c11_a_held_change_lands_on_a_load_after_an_update_panicked() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let (_, done) = truncated(&folder);
        folder.update(|s| s.fold_case = true);

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            folder.update(|_| panic!("poisons the update lock"));
        }));
        assert!(result.is_err());
        assert!(folder.store.update.is_poisoned());

        folder.write("settings.json", &done);
        folder.load();
        assert_eq!(json(&folder.read("settings.json"))["fold_case"], true);
    }

    fn copy_text(folder: &Folder, name: &str) -> String {
        let stem = name.trim_end_matches(".json");
        let copies = guard::copies_in(&folder.dir, &format!("{stem}.damaged-"));
        std::fs::read_to_string(&copies[0]).unwrap()
    }

    #[test]
    fn c11_a_file_still_broken_at_quit_gets_its_last_good_text_and_the_change() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let (half, _) = truncated(&folder);
        folder.update(|s| s.fold_case = true);
        let sidecar = pending::sidecar(&folder.path("settings.json"));
        assert!(sidecar.exists());

        folder.store.restore_stale(&folder.dir);

        let restored = json(&folder.read("settings.json"));
        assert_eq!(restored["fold_case"], true, "the held change");
        assert_eq!(restored["watch_library"], true, "the last good text");
        assert_eq!(folder.copies("settings.json"), 1);
        assert_eq!(copy_text(&folder, "settings.json"), half);
        assert!(!sidecar.exists());
        assert!(folder.load().fold_case);
    }

    #[test]
    fn c11_a_file_that_parses_again_before_quit_lands_without_a_copy() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let (_, done) = truncated(&folder);
        folder.update(|s| s.fold_case = true);
        folder.write("settings.json", &done);

        folder.store.restore_stale(&folder.dir);

        let landed = json(&folder.read("settings.json"));
        assert_eq!(landed["fold_case"], true);
        assert_eq!(landed["watch_library"], false, "the hand edit");
        assert_eq!(folder.copies("settings.json"), 0);
        assert!(!pending::sidecar(&folder.path("settings.json")).exists());
    }

    #[test]
    fn c11_a_folder_with_nothing_broken_is_left_alone_at_quit() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let before = folder.read("settings.json");

        folder.store.restore_stale(&folder.dir);

        assert_eq!(folder.read("settings.json"), before);
        assert_eq!(folder.copies("settings.json"), 0);
    }

    /// Every key path in `old` whose value the loaded `new` doesn't carry, as `path: old -> new`.
    fn drift(old: &serde_json::Value, new: &serde_json::Value, path: &str, out: &mut Vec<String>) {
        use serde_json::Value;

        match (old, new) {
            (Value::Object(old), Value::Object(new)) => {
                for (key, value) in old {
                    let at = format!("{path}/{key}");
                    match new.get(key) {
                        Some(carried) => drift(value, carried, &at, out),
                        None => out.push(format!("{at}: {value} -> (gone)")),
                    }
                }
            }

            (Value::Array(old), Value::Array(new)) if old.len() == new.len() => {
                for (n, (value, carried)) in old.iter().zip(new).enumerate() {
                    drift(value, carried, &format!("{path}/{n}"), out);
                }
            }

            // f32 fields widen to f64 on the way into a Value, so compare at the width stored.
            (Value::Number(old), Value::Number(new))
                if old.as_f64().map(|n| n as f32) == new.as_f64().map(|n| n as f32) => {}

            _ if old == new => {}
            _ => out.push(format!("{path}: {old} -> {new}")),
        }
    }

    /// The fixture is what 1.36.5's own types wrote, through its own `write_json`.
    #[test]
    fn a_folder_1_36_5_wrote_loads_field_by_field_and_nothing_is_set_aside() {
        let _turn = look_turn();
        let folder = Folder::new();
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../rox/tests/fixtures/data-1.36.5");
        for name in FILES {
            std::fs::copy(fixture.join(name), folder.path(name)).unwrap();
        }

        let settings = folder.load();

        for name in FILES {
            assert_eq!(folder.copies(name), 0, "{name} set aside");
            assert_eq!(
                folder.read(name),
                std::fs::read_to_string(fixture.join(name)).unwrap(),
                "{name} changed by a load"
            );
        }

        let loaded = [
            ("settings.json", serde_json::to_value(&settings).unwrap()),
            (
                "workspace.json",
                serde_json::to_value(&settings.look).unwrap(),
            ),
            (
                "windows.json",
                serde_json::to_value(&settings.windows).unwrap(),
            ),
            (
                "session.json",
                serde_json::to_value(&settings.session).unwrap(),
            ),
            (
                "accounts.json",
                serde_json::to_value(&settings.accounts).unwrap(),
            ),
            (
                "presets.json",
                serde_json::to_value(&settings.presets).unwrap(),
            ),
        ];
        let mut found = Vec::new();
        for (name, carried) in &loaded {
            let written = json(&std::fs::read_to_string(fixture.join(name)).unwrap());
            drift(&written, carried, name, &mut found);
        }

        assert_eq!(found, ADOPTION_DRIFT, "{found:#?}");
    }

    /// What doesn't carry over from 1.36.5 as it was written. Each line is a decision, not noise.
    const ADOPTION_DRIFT: &[&str] = &[
        // The Development page and its switch went in rox 2 (89902d68).
        "settings.json/experimental: false -> (gone)",
        // The look's images move to files, and the bundle becomes version 2.
        "workspace.json/bundle/version: 1 -> 2",
        "workspace.json/bundle/shaders/0/assets/0/data: \"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJ\
         AAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==\" -> (gone)",
        // Milkdrop's one colour setting splits into Colors and Ground, both read from it.
        "workspace.json/bundle/appearance/milkdrop/color: \"theme\" -> (gone)",
    ];
}
