use std::path::{Path, PathBuf};

use rox_core::settings;

pub use rox_library::peaks::{PeakBin, PeakLanes, identity};

pub fn cache_dir() -> PathBuf {
    settings::data_dir().join("waveforms")
}

pub fn clear() {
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
