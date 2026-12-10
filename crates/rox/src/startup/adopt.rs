//! Which rox last used a data folder, read before anything opens or writes in it. rox 2 adopts
//! only a folder 1.36.5 stamped, and refuses older and newer folders whole.

use std::path::Path;

use rox_core::release::LAST_V1;
use rox_core::settings::{WORKSPACE_VERSION, stamp};
use rox_library::store::{self, peek::Peek};

/// The files the 1.9 split made. A settings.json without all of them is the single file from
/// before it.
const SHARDS: [&str; 4] = [
    "workspace.json",
    "windows.json",
    "session.json",
    "accounts.json",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Nothing rox keeps is there yet.
    Fresh,

    /// What 1.36.5 leaves, by its stamp.
    LastV1,

    /// rox 2's own: stamped by it, or carrying what only an earlier rox 2 writes.
    Adopted,

    Older(Older),
    Newer(Newer),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Older {
    /// 1.x data with no stamp: no 1.x before 1.36.5 writes one.
    Unstamped,

    /// A 1.x stamp naming another version, which it holds.
    Stamped(String),

    /// One settings.json, from before 1.9.
    PreSplit,

    /// A library below the step 1.36.4 adds. Zero is a file from before the ladder.
    Database(i64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Newer {
    Database(i64),
    Look(u64),
    Format(u32),
}

impl Shape {
    pub fn refused(&self) -> bool {
        matches!(self, Shape::Older(_) | Shape::Newer(_))
    }
}

/// Reads only. A file it can't read counts as absent: the open that follows reports it.
pub fn classify(dir: &Path) -> Shape {
    let database = store::peek::peek(&dir.join("library.db")).unwrap_or(Peek::Missing);
    let settings = dir.join("settings.json").is_file();
    let shards = SHARDS
        .iter()
        .filter(|name| dir.join(name).is_file())
        .count();

    if let Peek::Version { version, .. } = database
        && version > store::latest_version()
    {
        return Shape::Newer(Newer::Database(version));
    }

    if let Some(version) = look_version(dir)
        && version > u64::from(WORKSPACE_VERSION)
    {
        return Shape::Newer(Newer::Look(version));
    }

    let stamped = stamp::read(dir);
    if let Some(stamp) = &stamped
        && stamp.format > stamp::FORMAT
    {
        return Shape::Newer(Newer::Format(stamp.format));
    }

    // A 1.x stamp only names the 1.x that opened the folder last.
    let ours = stamped
        .as_ref()
        .is_some_and(|stamp| stamp.format > stamp::V1_FORMAT)
        || earlier_rox_2(dir);
    let library = matches!(database, Peek::Version { version, pages } if version > 0 || pages > 1);
    let v1_data = settings || shards > 0 || library;

    if v1_data && !ours {
        match stamped.map(|stamp| stamp.written_by) {
            None => return Shape::Older(Older::Unstamped),
            Some(by) if by != LAST_V1 => return Shape::Older(Older::Stamped(by)),
            Some(_) => {}
        }
    }

    // A folder rox 2 already holds can lose one of these: deleted by hand, or a first save cut
    // short. The next save writes it again, so only a folder rox 2 never held is pre-split.
    if settings && shards < SHARDS.len() && !ours {
        return Shape::Older(Older::PreSplit);
    }

    match database {
        Peek::Version { version, pages }
            if version < store::LAST_V1_VERSION && (version > 0 || pages > 1) =>
        {
            return Shape::Older(Older::Database(version));
        }

        _ => {}
    }

    if ours {
        return Shape::Adopted;
    }

    if v1_data { Shape::LastV1 } else { Shape::Fresh }
}

/// Builds from before the stamp left these, and 1.x writes none of them.
fn earlier_rox_2(dir: &Path) -> bool {
    let archives = std::fs::read_dir(dir.join("workspaces")).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(rox_core::settings::roxw::EXT))
        })
    });

    archives
        || dir.join("assets").is_dir()
        || dir.join("workspace.json.bak-v1").exists()
        || dir.join("workspaces").join("v1-backup").is_dir()
}

/// Copies what 1.36.5 left into `backup/v1` before rox 2 opens any of it. The library is copied
/// only while it's still at the last 1.x step: past it, a launch cut short before the stamp
/// already stepped it, and that launch made the copy before its open.
pub fn back_up(folder: &Path) -> std::io::Result<()> {
    rox_core::settings::backup::keep_settings(folder)?;

    // 1.36.5 leaves a stamp from a higher format alone. Without its own stamp in the backup,
    // copying the backup over the folder would leave rox 2's there and the folder would read
    // as adopted.
    if folder.join(stamp::FILE).is_file() {
        rox_core::settings::backup::keep(folder, Path::new(stamp::FILE))?;
    }

    let library = store::peek::peek(&folder.join(rox_core::settings::backup::LIBRARY));
    if let Ok(Peek::Version { version, .. }) = library
        && version == store::LAST_V1_VERSION
    {
        rox_core::settings::backup::keep_library(folder)?;
    }

    Ok(())
}

/// Marks the folder as rox 2's once the launch's conversions have run.
pub fn finish(shape: &Shape) {
    if shape.refused() {
        return;
    }

    if *shape == Shape::LastV1 {
        log::info!("data folder: adopted what rox {LAST_V1} left");
    }

    if let Err(e) = stamp::write(&rox_core::settings::data_dir()) {
        log::warn!("data folder: writing {}: {e}", stamp::FILE);
    }
}

/// The live look's bundle version. A file that doesn't parse says nothing here.
fn look_version(dir: &Path) -> Option<u64> {
    let text = std::fs::read_to_string(dir.join("workspace.json")).ok()?;
    let look: serde_json::Value = serde_json::from_str(&text).ok()?;
    look.get("bundle")?.get("version")?.as_u64()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const PAGE: usize = 4096;

    /// Only the header matters to the check, so a file with one is enough.
    fn database(dir: &Path, version: i32, pages: usize) {
        let mut bytes = vec![0u8; PAGE * pages.max(1)];
        bytes[..16].copy_from_slice(b"SQLite format 3\0");
        bytes[16..18].copy_from_slice(&(PAGE as u16).to_be_bytes());
        bytes[60..64].copy_from_slice(&version.to_be_bytes());
        std::fs::write(dir.join("library.db"), bytes).unwrap();
    }

    fn split(dir: &Path) {
        std::fs::write(dir.join("settings.json"), "{}").unwrap();
        for shard in SHARDS {
            std::fs::write(dir.join(shard), "{}").unwrap();
        }
    }

    fn folder() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox");
        std::fs::create_dir_all(&dir).unwrap();
        (tmp, dir)
    }

    /// The stamp a 1.x writes, as 1.36.5 spells it.
    fn v1_stamp(dir: &Path, written_by: &str) {
        let text = format!("{{\n  \"format\": 0,\n  \"written_by\": \"{written_by}\"\n}}");
        std::fs::write(dir.join(stamp::FILE), text).unwrap();
    }

    /// A copy of the folder 1.36.5's own code wrote, stamp included.
    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let (tmp, dir) = folder();
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/data-1.36.5");
        for entry in std::fs::read_dir(&from).unwrap().flatten() {
            if entry.file_type().unwrap().is_file() {
                std::fs::copy(entry.path(), dir.join(entry.file_name())).unwrap();
            }
        }
        database(&dir, 31, 40);
        (tmp, dir)
    }

    #[test]
    fn an_empty_or_missing_folder_is_fresh() {
        let (tmp, dir) = folder();
        assert_eq!(classify(&dir), Shape::Fresh);
        assert_eq!(classify(&tmp.path().join("nowhere")), Shape::Fresh);

        std::fs::create_dir_all(dir.join("logs")).unwrap();
        assert_eq!(classify(&dir), Shape::Fresh, "a log folder is no data");
    }

    #[test]
    fn the_backup_copies_a_library_at_the_last_v1_step_once() {
        let (_tmp, dir) = folder();
        split(&dir);
        v1_stamp(&dir, LAST_V1);
        database(&dir, 31, 40);
        let kept = dir.join("backup/v1/library.db");

        back_up(&dir).unwrap();
        let original = std::fs::read(dir.join("library.db")).unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), original);
        assert!(dir.join("backup/v1/settings.json").is_file());
        assert_eq!(
            std::fs::read(dir.join("backup/v1").join(stamp::FILE)).unwrap(),
            std::fs::read(dir.join(stamp::FILE)).unwrap(),
            "1.36.5's stamp is kept with its files"
        );

        // A launch cut short after its open: stepped, never stamped, so still 1.36.5's shape.
        database(&dir, 32, 41);
        assert_eq!(classify(&dir), Shape::LastV1);
        back_up(&dir).unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), original);
    }

    #[test]
    fn a_library_past_the_last_v1_step_is_never_kept_as_its_original() {
        let (_tmp, dir) = folder();
        split(&dir);
        database(&dir, 32, 41);

        back_up(&dir).unwrap();

        assert!(!dir.join("backup/v1/library.db").exists());
        assert!(dir.join("backup/v1/settings.json").is_file());
    }

    #[test]
    fn what_1_36_5_leaves_is_the_last_v1() {
        let (_tmp, dir) = folder();
        split(&dir);
        v1_stamp(&dir, LAST_V1);
        database(&dir, 31, 40);
        assert_eq!(classify(&dir), Shape::LastV1);
    }

    #[test]
    fn the_folder_1_36_5_wrote_is_the_last_v1() {
        let (_tmp, dir) = fixture();
        assert_eq!(
            stamp::read(&dir),
            Some(stamp::Stamp {
                format: stamp::V1_FORMAT,
                written_by: LAST_V1.to_string(),
            })
        );
        assert_eq!(classify(&dir), Shape::LastV1);
    }

    #[test]
    fn the_folder_1_36_5_wrote_without_its_stamp_is_older() {
        let (_tmp, dir) = fixture();
        std::fs::remove_file(dir.join(stamp::FILE)).unwrap();
        assert_eq!(classify(&dir), Shape::Older(Older::Unstamped));
    }

    #[test]
    fn the_folder_1_36_5_wrote_stamped_by_another_version_is_older() {
        let (_tmp, dir) = fixture();
        for other in ["1.36.4", "1.36.5-rc.1", "1.36.6", "2.0.0", ""] {
            v1_stamp(&dir, other);
            assert_eq!(
                classify(&dir),
                Shape::Older(Older::Stamped(other.to_string())),
                "{other:?}"
            );
        }
    }

    #[test]
    fn v1_data_without_a_stamp_is_older() {
        let (_tmp, dir) = folder();
        split(&dir);
        assert_eq!(classify(&dir), Shape::Older(Older::Unstamped));

        database(&dir, 31, 40);
        assert_eq!(classify(&dir), Shape::Older(Older::Unstamped));

        let (_tmp, dir) = folder();
        database(&dir, 31, 40);
        assert_eq!(
            classify(&dir),
            Shape::Older(Older::Unstamped),
            "a library alone"
        );
    }

    #[test]
    fn a_v1_stamp_alone_is_not_rox_2s() {
        let (_tmp, dir) = folder();
        std::fs::write(dir.join("settings.json"), "{}").unwrap();
        v1_stamp(&dir, LAST_V1);
        assert_eq!(classify(&dir), Shape::Older(Older::PreSplit));

        let (_tmp, dir) = folder();
        v1_stamp(&dir, LAST_V1);
        assert_eq!(classify(&dir), Shape::Fresh, "a stamp is no data");
    }

    #[test]
    fn an_adoption_cut_short_stays_adopted() {
        let (_tmp, dir) = folder();
        split(&dir);
        database(&dir, 32, 41);
        v1_stamp(&dir, LAST_V1);
        std::fs::write(dir.join("workspace.json.bak-v1"), "{}").unwrap();
        assert_eq!(classify(&dir), Shape::Adopted);
    }

    #[test]
    fn settings_without_a_library_are_the_last_v1() {
        let (_tmp, dir) = folder();
        split(&dir);
        v1_stamp(&dir, LAST_V1);
        assert_eq!(classify(&dir), Shape::LastV1);
    }

    /// 1.36.5 stamps the folder even when its library didn't open, so the stamp alone proves
    /// nothing about the library.
    #[test]
    fn a_stamped_library_below_step_31_is_older() {
        let (_tmp, dir) = folder();
        split(&dir);
        v1_stamp(&dir, LAST_V1);
        database(&dir, 30, 40);
        assert_eq!(classify(&dir), Shape::Older(Older::Database(30)));

        database(&dir, 1, 2);
        assert_eq!(classify(&dir), Shape::Older(Older::Database(1)));
    }

    #[test]
    fn a_library_from_before_the_ladder_is_older_and_a_blank_one_is_not() {
        let (_tmp, dir) = folder();
        split(&dir);
        v1_stamp(&dir, LAST_V1);
        database(&dir, 0, 12);
        assert_eq!(classify(&dir), Shape::Older(Older::Database(0)));

        // What an open leaves before its first step: one page and no tables.
        database(&dir, 0, 1);
        assert_eq!(classify(&dir), Shape::LastV1);
    }

    #[test]
    fn a_single_settings_file_is_older() {
        let (_tmp, dir) = folder();
        std::fs::write(dir.join("settings.json"), "{}").unwrap();
        assert_eq!(classify(&dir), Shape::Older(Older::Unstamped));

        v1_stamp(&dir, LAST_V1);
        assert_eq!(classify(&dir), Shape::Older(Older::PreSplit));

        database(&dir, 31, 40);
        assert_eq!(classify(&dir), Shape::Older(Older::PreSplit));
    }

    #[test]
    fn a_library_at_this_builds_step_is_taken_and_one_past_it_is_newer() {
        let (_tmp, dir) = folder();
        split(&dir);
        stamp::write(&dir).unwrap();

        database(&dir, 32, 40);
        assert_eq!(classify(&dir), Shape::Adopted);

        database(&dir, 33, 40);
        assert_eq!(classify(&dir), Shape::Newer(Newer::Database(33)));
    }

    #[test]
    fn a_library_past_this_build_is_newer() {
        let (_tmp, dir) = folder();
        split(&dir);
        let past = store::latest_version() as i32 + 1;
        database(&dir, past, 40);
        assert_eq!(
            classify(&dir),
            Shape::Newer(Newer::Database(i64::from(past)))
        );
    }

    #[test]
    fn a_look_past_this_build_is_newer() {
        let (_tmp, dir) = folder();
        split(&dir);
        database(&dir, 31, 40);
        let look = serde_json::json!({ "bundle": { "version": WORKSPACE_VERSION + 1 } });
        std::fs::write(dir.join("workspace.json"), look.to_string()).unwrap();
        assert_eq!(
            classify(&dir),
            Shape::Newer(Newer::Look(u64::from(WORKSPACE_VERSION) + 1))
        );
    }

    #[test]
    fn a_stamped_folder_is_adopted() {
        let (_tmp, dir) = folder();
        split(&dir);
        database(&dir, 31, 40);
        stamp::write(&dir).unwrap();
        assert_eq!(classify(&dir), Shape::Adopted);
    }

    #[test]
    fn a_stamp_from_a_newer_format_is_newer() {
        let (_tmp, dir) = folder();
        split(&dir);
        let format = stamp::FORMAT + 1;
        let text = format!("{{\"format\": {format}}}");
        std::fs::write(dir.join(stamp::FILE), text).unwrap();
        assert_eq!(classify(&dir), Shape::Newer(Newer::Format(format)));
    }

    #[test]
    fn a_stamped_folder_missing_a_shard_is_still_adopted() {
        let (_tmp, dir) = folder();
        split(&dir);
        database(&dir, 31, 40);
        stamp::write(&dir).unwrap();

        std::fs::remove_file(dir.join("accounts.json")).unwrap();
        assert_eq!(classify(&dir), Shape::Adopted);
    }

    #[test]
    fn a_stamp_never_excuses_an_older_library() {
        let (_tmp, dir) = folder();
        split(&dir);
        database(&dir, 30, 40);
        stamp::write(&dir).unwrap();
        assert_eq!(classify(&dir), Shape::Older(Older::Database(30)));
    }

    #[test]
    fn what_an_earlier_rox_2_left_is_adopted() {
        let traces: [fn(&Path); 4] = [
            |dir| std::fs::write(dir.join("workspaces/Lace.roxw"), "").unwrap(),
            |dir| std::fs::create_dir_all(dir.join("assets")).unwrap(),
            |dir| std::fs::write(dir.join("workspace.json.bak-v1"), "{}").unwrap(),
            |dir| std::fs::create_dir_all(dir.join("workspaces/v1-backup")).unwrap(),
        ];
        for (n, trace) in traces.iter().enumerate() {
            let (_tmp, dir) = folder();
            split(&dir);
            database(&dir, 31, 40);
            std::fs::create_dir_all(dir.join("workspaces")).unwrap();
            assert_eq!(classify(&dir), Shape::Older(Older::Unstamped), "{n}");

            trace(&dir);
            assert_eq!(classify(&dir), Shape::Adopted, "{n} unstamped");

            let (_tmp, dir) = folder();
            split(&dir);
            database(&dir, 31, 40);
            std::fs::create_dir_all(dir.join("workspaces")).unwrap();
            v1_stamp(&dir, LAST_V1);
            assert_eq!(classify(&dir), Shape::LastV1, "{n}");

            trace(&dir);
            assert_eq!(classify(&dir), Shape::Adopted, "{n}");
        }
    }

    #[test]
    fn a_damaged_library_is_left_to_the_library_open() {
        let (_tmp, dir) = folder();
        split(&dir);
        v1_stamp(&dir, LAST_V1);
        std::fs::write(dir.join("library.db"), vec![7u8; PAGE]).unwrap();
        assert_eq!(classify(&dir), Shape::LastV1);
    }

    #[cfg(unix)]
    #[test]
    fn the_check_writes_nothing() {
        let (_tmp, dir) = folder();
        split(&dir);
        database(&dir, 30, 40);
        let before = snapshot(&dir);

        assert!(classify(&dir).refused());
        assert_eq!(snapshot(&dir), before);
    }

    #[cfg(unix)]
    fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>, i64)> {
        use std::os::unix::fs::MetadataExt as _;

        let mut found: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|entry| {
                let meta = entry.metadata().unwrap();
                let name = entry.file_name().to_string_lossy().into_owned();
                (
                    name,
                    std::fs::read(entry.path()).unwrap(),
                    meta.mtime_nsec(),
                )
            })
            .collect();
        found.sort();
        found
    }
}
