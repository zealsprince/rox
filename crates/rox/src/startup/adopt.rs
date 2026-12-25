//! Which rox last used a data folder, read before anything opens or writes in it. rox 2 adopts
//! only a folder 1.36.5 stamped, and refuses older and newer folders whole.

use std::path::{Path, PathBuf};

use rox_core::release::LAST_V1;
use rox_core::settings::{WORKSPACE_VERSION, backup, stamp};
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

    /// rox 2's own, by its stamp.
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

    // A 1.x stamp means a 1.x opened the folder last, whatever rox 2 left in it: going back to
    // 1.36.5 restores its stamp and leaves rox 2's workspaces where they are.
    let ours = stamped
        .as_ref()
        .is_some_and(|stamp| stamp.format > stamp::V1_FORMAT);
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

/// Stamps a fresh folder, or one already rox 2's, before the launch writes anything else in it.
/// A write that fails here is tried again, and logged, by `finish`.
pub fn mark(shape: &Shape, folder: &Path) {
    // A refused folder is never written in, and 1.36.5's is stamped by `take_over`, after its
    // backup.
    if matches!(shape, Shape::Fresh | Shape::Adopted) {
        let _ = stamp::write(folder);
    }
}

/// Keeps what 1.36.5 left, then stamps the folder before anything converts. A launch cut short
/// after this resumes as rox 2's, so a backup is never made of rox 2's own conversions.
pub fn take_over(folder: &Path) -> Result<(), TakeOverFailed> {
    back_up(folder).map_err(TakeOverFailed::Backup)?;
    stamp::write(folder).map_err(TakeOverFailed::Stamp)
}

/// Keeps what an earlier release of rox 2 left, in `backup/<that release>`, before this one steps
/// its library: that release can't open the library afterwards. Returns the set it made or
/// found. Runs before `mark`, while the stamp still names the release.
pub fn keep_release(shape: &Shape, folder: &Path) -> Result<Option<PathBuf>, KeepFailed> {
    if *shape != Shape::Adopted {
        return Ok(None);
    }

    let Some(stamp) = stamp::read(folder) else {
        return Ok(None);
    };

    // This release's own stamp over an older library is a launch cut short after its copy.
    if stamp.written_by == env!("CARGO_PKG_VERSION") {
        return Ok(None);
    }

    // At the last 1.x step the library is the one `backup/1.36.5` holds.
    let library = store::peek::peek(&folder.join(backup::LIBRARY));
    let behind = matches!(
        library,
        Ok(Peek::Version { version, .. })
            if version > store::LAST_V1_VERSION && version < store::latest_version()
    );
    if !behind {
        return Ok(None);
    }

    let Some(set) = backup::release_set(&stamp.written_by) else {
        return Ok(None);
    };

    match backup::keep_release(folder, &set) {
        Ok(()) => Ok(Some(set)),
        Err(error) => Err(KeepFailed {
            release: stamp.written_by,
            error,
        }),
    }
}

/// A release's files couldn't be copied, so its library is left as that release reads it.
#[derive(Debug)]
pub struct KeepFailed {
    pub release: String,
    pub error: std::io::Error,
}

/// The step of `take_over` that failed. A failed stamp comes after a whole backup.
#[derive(Debug)]
pub enum TakeOverFailed {
    Backup(std::io::Error),
    Stamp(std::io::Error),
}

/// Copies what 1.36.5 left into `backup/1.36.5` before rox 2 opens any of it. The library is copied
/// only while it's still at the last 1.x step: past it, a launch cut short before the stamp
/// already stepped it, and that launch made the copy before its open.
///
/// A set from an earlier adoption that 1.36.5 has changed since moves aside for a fresh one.
pub fn back_up(folder: &Path) -> std::io::Result<()> {
    // Under rox 2's own stamp, files that differ from the set are its conversions, never
    // originals. Only 1.36.5's stamp says it opened the folder since.
    if stamp::read(folder).is_some_and(|stamp| stamp.format == stamp::V1_FORMAT)
        && changed_since_kept(folder)?
    {
        backup::set_aside(folder)?;
    }

    backup::keep_settings(folder)?;

    // 1.36.5 leaves a stamp from a higher format alone. Without its own stamp in the backup,
    // copying the backup over the folder would leave rox 2's there and the folder would read
    // as adopted.
    if folder.join(stamp::FILE).is_file() {
        backup::keep(folder, Path::new(stamp::FILE))?;
    }

    if library_at_last_v1_step(folder) {
        backup::keep_library(folder)?;
    }

    Ok(())
}

/// Whether anything `back_up` keeps, or a workspace file rox 2 moves into the set, differs from
/// its copy there.
fn changed_since_kept(folder: &Path) -> std::io::Result<bool> {
    let mut kept: Vec<PathBuf> = backup::SETTINGS.iter().map(PathBuf::from).collect();
    kept.push(PathBuf::from(stamp::FILE));

    if let Ok(entries) = std::fs::read_dir(folder.join("workspaces")) {
        kept.extend(
            entries
                .flatten()
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
                .map(|entry| PathBuf::from("workspaces").join(entry.file_name()))
                .filter(|rel| {
                    rel.extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
                }),
        );
    }

    for rel in &kept {
        if backup::differs(folder, rel)? {
            return Ok(true);
        }
    }

    Ok(library_at_last_v1_step(folder) && backup::library_differs(folder)?)
}

fn library_at_last_v1_step(folder: &Path) -> bool {
    let library = store::peek::peek(&folder.join(backup::LIBRARY));
    matches!(library, Ok(Peek::Version { version, .. }) if version == store::LAST_V1_VERSION)
}

/// The folder was stamped before anything wrote in it, by `mark` or `take_over`, so the write
/// here only repeats one that failed.
pub fn finish(shape: &Shape) {
    if shape.refused() {
        return;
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
        std::fs::create_dir_all(dir.join("workspaces")).unwrap();
        let workspace = "workspaces/Etching.json";
        std::fs::copy(from.join(workspace), dir.join(workspace)).unwrap();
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
        let kept = dir.join("backup/1.36.5/library.db");

        back_up(&dir).unwrap();
        let original = std::fs::read(dir.join("library.db")).unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), original);
        assert!(dir.join("backup/1.36.5/settings.json").is_file());
        assert_eq!(
            std::fs::read(dir.join("backup/1.36.5").join(stamp::FILE)).unwrap(),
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

        assert!(!dir.join("backup/1.36.5/library.db").exists());
        assert!(dir.join("backup/1.36.5/settings.json").is_file());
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
    fn a_fresh_folder_is_stamped_before_its_library_opens() {
        let (_tmp, dir) = folder();
        let shape = classify(&dir);
        assert_eq!(shape, Shape::Fresh);

        mark(&shape, &dir);

        // The first launch dies after the library's open made its file.
        database(&dir, 32, 41);
        assert_eq!(classify(&dir), Shape::Adopted);
    }

    #[test]
    fn a_refused_or_unkept_folder_is_never_marked() {
        let (_tmp, dir) = folder();
        split(&dir);
        database(&dir, 31, 41);

        let shape = classify(&dir);
        assert_eq!(shape, Shape::Older(Older::Unstamped));
        mark(&shape, &dir);
        assert!(stamp::read(&dir).is_none());

        v1_stamp(&dir, LAST_V1);
        let shape = classify(&dir);
        assert_eq!(shape, Shape::LastV1);
        mark(&shape, &dir);
        assert_eq!(stamp::read(&dir).unwrap().format, stamp::V1_FORMAT);
    }

    #[test]
    fn an_adoption_cut_short_after_its_backup_stays_adopted() {
        let (_tmp, dir) = fixture();
        assert_eq!(classify(&dir), Shape::LastV1);

        take_over(&dir).unwrap();

        assert_eq!(stamp::read(&dir).unwrap().format, stamp::FORMAT);
        assert!(
            dir.join("workspaces/Etching.json").is_file(),
            "nothing converted"
        );
        assert_eq!(classify(&dir), Shape::Adopted);
    }

    #[test]
    fn a_stamp_that_cant_be_written_refuses_after_a_whole_backup() {
        use crate::startup::refusal::Refusal;

        let (_tmp, dir) = fixture();
        let v1_stamp = std::fs::read(dir.join(stamp::FILE)).unwrap();

        // A folder at the stamp's staging name fails its write and nothing the backup touches.
        std::fs::create_dir(dir.join(format!("{}.tmp", stamp::FILE))).unwrap();

        let refusal = Refusal::from(take_over(&dir).unwrap_err());

        assert!(matches!(refusal, Refusal::Stamp(_)), "{refusal:?}");
        assert!(dir.join(backup::V1).join("settings.json").is_file());
        assert!(dir.join(backup::V1).join("library.db").is_file());
        assert_eq!(std::fs::read(dir.join(stamp::FILE)).unwrap(), v1_stamp);
        assert_eq!(classify(&dir), Shape::LastV1, "nothing converted");
    }

    /// Going back: the kept set copied over the folder, rox 2's workspaces left where they are.
    fn go_back(dir: &Path) {
        std::fs::write(dir.join("workspaces/Etching.roxw"), "").unwrap();
        let v1 = dir.join(backup::V1);
        for rel in kept_files(&v1) {
            std::fs::copy(v1.join(&rel), dir.join(&rel)).unwrap();
        }
    }

    fn kept_files(root: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut pending = vec![PathBuf::new()];
        while let Some(rel) = pending.pop() {
            for entry in std::fs::read_dir(root.join(&rel)).unwrap().flatten() {
                let rel = rel.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    pending.push(rel);
                } else {
                    found.push(rel);
                }
            }
        }
        found.sort();
        found
    }

    fn contents(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        kept_files(root)
            .into_iter()
            .map(|rel| {
                let bytes = std::fs::read(root.join(&rel)).unwrap();
                (rel, bytes)
            })
            .collect()
    }

    /// The first adoption as main runs it, with the workspace's move done by hand.
    fn adopt(dir: &Path) {
        take_over(dir).unwrap();
        backup::take(dir, Path::new("workspaces/Etching.json")).unwrap();
        std::fs::write(dir.join("settings.json"), "{\"rox\":2}").unwrap();
    }

    #[test]
    fn a_folder_that_went_back_to_1_36_5_is_the_last_v1_again() {
        let (_tmp, dir) = fixture();
        adopt(&dir);
        assert_eq!(classify(&dir), Shape::Adopted);

        go_back(&dir);

        assert_eq!(classify(&dir), Shape::LastV1);
    }

    #[test]
    fn a_second_adoption_after_changes_in_1_36_5_keeps_a_second_set() {
        let (_tmp, dir) = fixture();
        adopt(&dir);
        let first = contents(&dir.join(backup::V1));
        go_back(&dir);
        std::fs::write(dir.join("settings.json"), "{\"language\":\"de\"}").unwrap();

        back_up(&dir).unwrap();

        assert_eq!(contents(&dir.join("backup/1.36.5 (2)")), first);
        let kept = dir.join(backup::V1);
        for rel in ["settings.json", "accounts.json", stamp::FILE, "library.db"] {
            assert_eq!(
                std::fs::read(kept.join(rel)).unwrap(),
                std::fs::read(dir.join(rel)).unwrap(),
                "{rel}"
            );
        }
        assert!(
            !kept.join("workspaces").exists(),
            "the workspace moves in with its conversion"
        );
    }

    #[test]
    fn a_workspace_changed_in_1_36_5_keeps_a_second_set() {
        let (_tmp, dir) = fixture();
        adopt(&dir);
        go_back(&dir);
        std::fs::write(dir.join("workspaces/Etching.json"), "{}").unwrap();

        back_up(&dir).unwrap();

        assert!(
            dir.join("backup/1.36.5 (2)/workspaces/Etching.json")
                .is_file()
        );
    }

    #[test]
    fn a_second_adoption_with_nothing_changed_keeps_one_set() {
        let (_tmp, dir) = fixture();
        adopt(&dir);
        let first = contents(&dir.join(backup::V1));
        go_back(&dir);

        back_up(&dir).unwrap();

        assert_eq!(contents(&dir.join(backup::V1)), first);
        assert!(!dir.join("backup/1.36.5 (2)").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_at_the_kept_set_stops_a_second_adoption() {
        let (tmp, dir) = fixture();
        adopt(&dir);
        go_back(&dir);
        std::fs::write(dir.join("settings.json"), "{\"language\":\"de\"}").unwrap();

        let elsewhere = tmp.path().join("elsewhere");
        std::fs::rename(dir.join(backup::V1), &elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, dir.join(backup::V1)).unwrap();
        let before = contents(&elsewhere);

        assert!(back_up(&dir).is_err());

        assert_eq!(contents(&elsewhere), before);
        assert!(!dir.join("backup/1.36.5 (2)").exists());
        let link = dir.join(backup::V1).symlink_metadata().unwrap();
        assert!(link.is_symlink());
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

        let latest = store::latest_version() as i32;
        database(&dir, latest, 40);
        assert_eq!(classify(&dir), Shape::Adopted);

        database(&dir, latest + 1, 40);
        assert_eq!(
            classify(&dir),
            Shape::Newer(Newer::Database(i64::from(latest + 1)))
        );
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
    fn what_rox_2_left_makes_a_folder_its_own_only_with_its_stamp() {
        let traces: [fn(&Path); 2] = [
            |dir| std::fs::write(dir.join("workspaces/Lace.roxw"), "").unwrap(),
            |dir| std::fs::create_dir_all(dir.join("assets")).unwrap(),
        ];
        for (n, trace) in traces.iter().enumerate() {
            let (_tmp, dir) = folder();
            split(&dir);
            database(&dir, 31, 40);
            std::fs::create_dir_all(dir.join("workspaces")).unwrap();
            assert_eq!(classify(&dir), Shape::Older(Older::Unstamped), "{n}");

            trace(&dir);
            assert_eq!(
                classify(&dir),
                Shape::Older(Older::Unstamped),
                "{n} unstamped"
            );

            // 1.36.5's stamp says it opened the folder last, whatever rox 2 left.
            let (_tmp, dir) = folder();
            split(&dir);
            database(&dir, 31, 40);
            std::fs::create_dir_all(dir.join("workspaces")).unwrap();
            trace(&dir);
            v1_stamp(&dir, LAST_V1);
            assert_eq!(classify(&dir), Shape::LastV1, "{n}");

            v1_stamp(&dir, "1.36.4");
            assert_eq!(
                classify(&dir),
                Shape::Older(Older::Stamped("1.36.4".to_string())),
                "{n}"
            );

            stamp::write(&dir).unwrap();
            assert_eq!(classify(&dir), Shape::Adopted, "{n} stamped by rox 2");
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

    /// The stamp rox 2 writes, naming the release that wrote it.
    fn v2_stamp(dir: &Path, written_by: &str) {
        let text = format!("{{\n  \"format\": 1,\n  \"written_by\": \"{written_by}\"\n}}");
        std::fs::write(dir.join(stamp::FILE), text).unwrap();
    }

    fn one_step_behind() -> i32 {
        (store::latest_version() - 1) as i32
    }

    #[test]
    fn an_earlier_releases_files_are_kept_before_the_library_steps() {
        let (_tmp, dir) = folder();
        split(&dir);
        v2_stamp(&dir, "2.1.0");
        database(&dir, one_step_behind(), 2);
        let library = std::fs::read(dir.join("library.db")).unwrap();

        let shape = classify(&dir);
        assert_eq!(shape, Shape::Adopted);
        assert_eq!(
            keep_release(&shape, &dir).unwrap(),
            Some(PathBuf::from("backup/2.1.0"))
        );

        let kept = dir.join("backup/2.1.0");
        assert_eq!(std::fs::read(kept.join("library.db")).unwrap(), library);
        assert!(kept.join("settings.json").is_file());
        assert!(kept.join("accounts.json").is_file());
        assert_eq!(stamp::read(&kept).unwrap().written_by, "2.1.0");

        // The launch that follows stamps the folder as this release's, and a launch cut short
        // there finds the copy made.
        mark(&shape, &dir);
        assert_eq!(keep_release(&classify(&dir), &dir).unwrap(), None);
        assert!(!dir.join("backup/2.1.0 (2)").exists());
    }

    #[test]
    fn nothing_is_kept_when_no_earlier_release_stands_to_lose_the_library() {
        let latest = store::latest_version() as i32;
        let last_v1 = store::LAST_V1_VERSION as i32;

        for (written_by, version) in [
            ("2.1.0", latest),
            ("2.1.0", last_v1),
            (env!("CARGO_PKG_VERSION"), one_step_behind()),
            ("../2.1.0", one_step_behind()),
            ("", one_step_behind()),
        ] {
            let (_tmp, dir) = folder();
            split(&dir);
            v2_stamp(&dir, written_by);
            database(&dir, version, 2);

            let shape = classify(&dir);
            assert_eq!(shape, Shape::Adopted, "{written_by} at {version}");
            assert_eq!(keep_release(&shape, &dir).unwrap(), None);
            assert!(!dir.join("backup").exists(), "{written_by} at {version}");
        }

        let (_tmp, dir) = folder();
        assert_eq!(keep_release(&Shape::Fresh, &dir).unwrap(), None);

        let (_tmp, dir) = fixture();
        assert_eq!(keep_release(&Shape::LastV1, &dir).unwrap(), None);
        assert!(!dir.join("backup").exists());
    }

    #[test]
    fn a_copy_that_fails_names_the_release() {
        let (_tmp, dir) = folder();
        split(&dir);
        v2_stamp(&dir, "2.1.0");
        database(&dir, one_step_behind(), 2);
        std::fs::write(dir.join("backup"), "in the way").unwrap();

        let failed = keep_release(&classify(&dir), &dir).unwrap_err();
        assert_eq!(failed.release, "2.1.0");
        assert_eq!(
            std::fs::read(dir.join("library.db")).unwrap().len(),
            PAGE * 2
        );
    }
}
