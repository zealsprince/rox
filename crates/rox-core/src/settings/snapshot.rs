//! The six settings files as last read. A load with nothing changed on disk costs one stat per
//! file and a clone. A stamp that moved, or a file that appeared or vanished, rereads all six
//! through the same path as before, guard and all, since a load reads across files (the legacy
//! map, the seeds, `migrated`).

use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::SystemTime;

use super::Settings;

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

struct Snapshot {
    paths: Paths,
    stamps: [Option<Stamp>; 6],
    settings: Settings,
}

impl Snapshot {
    /// Every stamp is taken before its file is read, so a write landing mid-read leaves an old
    /// stamp and the next load reads again.
    fn read(paths: Paths) -> Snapshot {
        let stamps = paths.all().map(stamp);
        let settings = Settings::read_in(&paths);

        Snapshot {
            paths,
            stamps,
            settings,
        }
    }

    fn stamps_match(&self) -> bool {
        self.paths
            .all()
            .iter()
            .zip(&self.stamps)
            .all(|(path, was)| stamp(path) == *was)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lock order: `rebuild`, then `cell`.
pub(crate) struct Store {
    cell: Mutex<Option<Arc<Snapshot>>>,
    rebuild: Mutex<()>,
    #[cfg(test)]
    rereads: std::sync::atomic::AtomicUsize,
}

pub(crate) static STORE: Store = Store::new();

impl Store {
    pub const fn new() -> Store {
        Store {
            cell: Mutex::new(None),
            rebuild: Mutex::new(()),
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

    /// `make` resolves and makes the folder, which only a reread needs.
    pub fn load(&self, dir: &Path, make: impl FnOnce() -> PathBuf) -> Settings {
        if let Some(snapshot) = self.current(dir)
            && snapshot.stamps_match()
        {
            return snapshot.settings.clone();
        }

        self.reread(dir, make).settings.clone()
    }

    fn reread(&self, dir: &Path, make: impl FnOnce() -> PathBuf) -> Arc<Snapshot> {
        let _rebuild = lock(&self.rebuild);

        // Another thread may have read while this one waited.
        if let Some(snapshot) = self.current(dir)
            && snapshot.stamps_match()
        {
            return snapshot;
        }

        #[cfg(test)]
        self.rereads
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);

        let snapshot = Arc::new(Snapshot::read(Paths::in_dir(make())));

        // A migrating load reads again every time, as it always has: the forced writes of the
        // update after it and the workspace move depend on it.
        let keep = !snapshot.settings.migrated;
        self.publish(keep.then(|| snapshot.clone()));

        snapshot
    }
}

// Named for the numbered contract the snapshot keeps (cNN), so a test maps to the item it holds.
#[cfg(test)]
mod tests {
    use super::*;

    use crate::settings::{SessionState, WindowState, guard, live_look};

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

    fn update_with(_store: &Store, dir: &Path, f: impl FnOnce(&mut Settings)) {
        Settings::update_in(&Paths::in_dir(dir.to_path_buf()), f);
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
    fn c03_a_missing_shard_reads_the_legacy_keys_and_presets_never_do() {
        let _turn = look_turn();
        let folder = Folder::new();
        folder.write(
            "settings.json",
            r#"{ "volume": 0.3, "panel_presets": [{ "name": "x", "kind": "y", "config": {} }] }"#,
        );

        for _ in 0..2 {
            let settings = folder.load();
            assert_eq!(settings.session.volume, 0.3);
            assert!(settings.presets.panel_presets.is_empty());
        }
    }

    #[test]
    fn c04_c10_a_reset_shard_never_falls_back_to_the_legacy_keys() {
        let _turn = look_turn();
        let folder = Folder::new();
        folder.write("settings.json", r#"{ "volume": 0.3 }"#);
        folder.write("session.json", r#"{ "volume": "#);

        assert_eq!(folder.load().session.volume, 1.0);
        assert!(!folder.path("session.json").exists());
        assert_eq!(folder.copies("session.json"), 1);

        // Gone, and still not the legacy value.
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
        core["library_roots"] = serde_json::json!([]);
        core["library_root"] = "/music".into();
        folder.write("settings.json", &core.to_string());

        let settings = folder.load();
        assert_eq!(settings.session.volume, 2.0);
        let main = settings.windows.main.unwrap();
        assert_eq!(main.x, -20.0);
        assert!(main.width > 1.0 && main.height > 1.0);
        assert_eq!(settings.scrobble_threshold, 1.0);
        assert_eq!(settings.library_roots, [PathBuf::from("/music")]);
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
        folder.write("settings.json", r#"{ "volume": 0.3 }"#);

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
        assert_eq!(settings.session.volume, 0.3);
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

    // Today's behaviour, kept: an update that changes the half-saved file copies the half text
    // aside, then writes the last good text with the change over the file the other program is
    // still saving.
    #[test]
    fn c11_an_update_of_the_half_saved_file_copies_it_aside_and_writes_over_it() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.load();
        let (half, _) = truncated(&folder);

        folder.update(|s| s.fold_case = true);

        let copies = guard::copies_in(&folder.dir, "settings.damaged-");
        assert_eq!(copies.len(), 1);
        assert_eq!(std::fs::read_to_string(&copies[0]).unwrap(), half);
        let written = json(&folder.read("settings.json"));
        assert_eq!(written["fold_case"], true);
        assert_eq!(written["watch_library"], true);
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
    fn c20_a_look_write_is_known_as_our_own() {
        let _turn = look_turn();
        let folder = Folder::seeded();
        folder.update(|s| s.look.active_layout = Some("Ours".into()));

        assert!(live_look::is_own_write(&folder.read("workspace.json")));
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
}
