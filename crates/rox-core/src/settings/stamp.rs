//! `format.json` marks a data folder rox 2 has adopted. 1.x never reads or removes it.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const FILE: &str = "format.json";

/// rox 2's data format. A build that changes a file so this one can't read it raises the number,
/// and a build older than the folder then refuses it whole.
pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub format: u32,

    /// The rox that wrote the stamp, for a person reading the folder.
    #[serde(default)]
    pub written_by: String,
}

/// None when there's no stamp, or one that doesn't parse: a folder rox 2 never finished adopting
/// reads the same either way.
pub fn read(data: &Path) -> Option<Stamp> {
    let text = std::fs::read_to_string(data.join(FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Leaves a stamp from a newer format alone.
pub fn write(data: &Path) -> io::Result<()> {
    if read(data).is_some_and(|stamp| stamp.format >= FORMAT) {
        return Ok(());
    }

    let stamp = Stamp {
        format: FORMAT,
        written_by: env!("CARGO_PKG_VERSION").to_string(),
    };
    let text = serde_json::to_string_pretty(&stamp).map_err(io::Error::other)?;

    std::fs::create_dir_all(data)?;
    let staged = data.join(format!("{FILE}.tmp"));
    rox_package::fresh::write_synced(&staged, text)?;
    std::fs::rename(&staged, data.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stamp_round_trips_and_a_newer_one_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("rox");
        assert_eq!(read(&data), None);

        write(&data).unwrap();
        let stamp = read(&data).unwrap();
        assert_eq!(stamp.format, FORMAT);
        assert_eq!(stamp.written_by, env!("CARGO_PKG_VERSION"));
        assert!(!data.join(format!("{FILE}.tmp")).exists());

        let newer = r#"{"format": 99, "written_by": "9.0.0"}"#;
        std::fs::write(data.join(FILE), newer).unwrap();
        write(&data).unwrap();
        assert_eq!(std::fs::read_to_string(data.join(FILE)).unwrap(), newer);
    }

    #[test]
    fn a_broken_stamp_reads_as_none_and_is_rewritten() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("rox");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join(FILE), "not json").unwrap();

        assert_eq!(read(&data), None);
        write(&data).unwrap();
        assert_eq!(read(&data).unwrap().format, FORMAT);
    }
}
