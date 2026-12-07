use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{guard, snapshot};

pub fn write_json<T: Serialize>(path: &Path, value: &T, what: &str) -> bool {
    matches!(
        write_json_noted(path, value, what, |_| {}),
        snapshot::Wrote::Done { .. }
    )
}

fn write_json_noted<T: Serialize>(
    path: &Path,
    value: &T,
    what: &str,
    note: impl FnOnce(&str),
) -> snapshot::Wrote {
    use snapshot::Wrote;

    // Held because it wouldn't open: whatever is in it stays.
    if guard::held(path) {
        log::debug!("{what}: {} is held, not writing", path.display());
        return Wrote::Failed;
    }

    // Someone's save in progress: the change waits for the file to read again.
    if guard::stale(path) {
        log::info!(
            "{what}: {} doesn't parse yet, holding the change",
            path.display()
        );
        return Wrote::Held;
    }

    let text = match serde_json::to_string_pretty(value) {
        Ok(text) => text,
        // A non-finite f32 fails here. Keep the old file rather than panic.
        Err(e) => {
            log::warn!("{what}: serializing: {e}");
            return Wrote::Failed;
        }
    };
    if let Some(dir) = path.parent()
        && let Err(e) = std::fs::create_dir_all(dir)
    {
        log::warn!("{what}: creating {}: {e}", dir.display());
        guard::save_failed(path, &e);
        return Wrote::Failed;
    }
    note(&text);

    // A full disk leaves part of the text behind, so the temp file goes either way. The folder
    // isn't synced: a crash then keeps either file whole and can only lose the newest change, and
    // the folder sync doubled the write on btrfs (5 ms to 10 ms).
    let tmp = path.with_extension("json.tmp");
    if let Err(e) = rox_package::fresh::write_synced(&tmp, &text) {
        log::warn!("{what}: writing {}: {e}", tmp.display());
        let _ = std::fs::remove_file(&tmp);
        guard::save_failed(path, &e);
        return Wrote::Failed;
    }

    let ours = std::fs::metadata(&tmp).ok();
    if let Err(e) = std::fs::rename(&tmp, path) {
        log::warn!("{what}: replacing {}: {e}", path.display());
        let _ = std::fs::remove_file(&tmp);
        guard::save_failed(path, &e);
        return Wrote::Failed;
    }
    let stamp = snapshot::own_stamp(ours.as_ref(), path);

    // Our own write is the newest good text, or a bad read before the next load would fall back
    // to the text from before it.
    guard::note_parsed(path, &text);
    Wrote::Done { text, stamp }
}

/// The new text goes into a temp file first, so a failed write leaves the unparsable file where it
/// was. Returns where that file moved.
pub(crate) fn restore_beside(path: &Path, text: &str) -> std::io::Result<PathBuf> {
    let tmp = path.with_extension("json.tmp");
    if let Err(e) = rox_package::fresh::write_synced(&tmp, text) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    let copy = match guard::set_aside_now(path) {
        Ok(copy) => copy,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    };
    std::fs::rename(&tmp, path)?;

    guard::note_parsed(path, text);
    Ok(copy)
}

/// Never falls through to the legacy read, which would resurrect stale contents.
pub(super) fn load_shard<T, F>(
    path: &Path,
    what: &str,
    legacy: &serde_json::Value,
    from_legacy: F,
) -> T
where
    T: Default + serde::de::DeserializeOwned,
    F: FnOnce(&serde_json::Value) -> T,
{
    match guard::load(path, what) {
        guard::Loaded::Parsed((value, _)) => value,
        guard::Loaded::Missing => from_legacy(legacy),
        guard::Loaded::Reset => T::default(),
    }
}

pub(super) fn from_legacy<T: Default + serde::de::DeserializeOwned>(
    value: &serde_json::Value,
) -> T {
    if value.is_null() {
        return T::default();
    }
    serde_json::from_value(value.clone()).unwrap_or_else(|e| {
        log::warn!("settings: reading the old file's contents: {e}");
        T::default()
    })
}

pub(super) fn write_shard<T: Serialize>(
    path: PathBuf,
    what: &str,
    before: &Option<String>,
    after: &Option<String>,
    forced: bool,
    value: &T,
) -> snapshot::Wrote {
    write_shard_noted(path, what, before, after, forced, value, |_| {})
}

pub(super) fn write_shard_noted<T: Serialize>(
    path: PathBuf,
    what: &str,
    before: &Option<String>,
    after: &Option<String>,
    forced: bool,
    value: &T,
    note: impl FnOnce(&str),
) -> snapshot::Wrote {
    if forced || before != after || !path.exists() {
        write_json_noted(&path, value, what, note)
    } else {
        snapshot::Wrote::Skipped
    }
}
