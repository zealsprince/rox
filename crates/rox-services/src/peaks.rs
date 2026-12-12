use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use rox_core::settings;

pub use rox_library::peaks::{PeakBin, PeakLanes, identity};

/// What names the track a set of peaks belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Held {
    File(PathBuf),
    Remote { source: String, key: String },
}

static HELD: Mutex<Option<(Held, Arc<PeakLanes>)>> = Mutex::new(None);

/// Keeps the finished peaks of one track in memory, replacing the track held before.
pub fn hold(track: Held, lanes: Arc<PeakLanes>) {
    *HELD.lock().unwrap_or_else(PoisonError::into_inner) = Some((track, lanes));
}

/// The finished peaks of `track` when it's the one held. A waveform made while its track
/// plays draws these on its first frame, ahead of the read from disk.
pub fn held(track: &Held) -> Option<Arc<PeakLanes>> {
    let held = HELD.lock().unwrap_or_else(PoisonError::into_inner);

    held.as_ref()
        .filter(|(of, _)| of == track)
        .map(|(_, lanes)| Arc::clone(lanes))
}

pub fn cache_dir() -> PathBuf {
    settings::data_dir().join("waveforms")
}

pub fn clear() {
    *HELD.lock().unwrap_or_else(PoisonError::into_inner) = None;
    rox_library::peaks::clear(&cache_dir());
}

pub fn load(track: &Path) -> Option<PeakLanes> {
    rox_library::peaks::load(&cache_dir(), track)
}

pub fn store(track: &Path, stamped: Option<(u64, u64)>, lanes: &[Vec<PeakBin>]) {
    rox_library::peaks::store(&cache_dir(), track, stamped, lanes);
}

pub fn load_remote(source: &str, key: &str) -> Option<PeakLanes> {
    rox_library::peaks::load_remote(&cache_dir(), source, key)
}

pub fn store_remote(source: &str, key: &str, lanes: &[Vec<PeakBin>]) {
    rox_library::peaks::store_remote(&cache_dir(), source, key, lanes);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_track_is_held_at_a_time() {
        let file = Held::File(PathBuf::from("/music/a.flac"));
        let remote = Held::Remote {
            source: "plugin".into(),
            key: "track/1".into(),
        };
        let lanes = Arc::new(vec![vec![PeakBin::default(); 4]]);

        hold(file.clone(), Arc::clone(&lanes));
        assert!(held(&file).is_some_and(|got| Arc::ptr_eq(&got, &lanes)));
        assert!(held(&remote).is_none());

        hold(remote.clone(), Arc::clone(&lanes));
        assert!(held(&remote).is_some());
        assert!(held(&file).is_none());
    }
}
