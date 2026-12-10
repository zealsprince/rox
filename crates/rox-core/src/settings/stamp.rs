//! `format.json` names a data folder's format and the rox that last opened it. 1.36.5 writes it
//! as format 0, rox 2 as format 1, and adoption reads it to tell the two apart.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const FILE: &str = "format.json";

/// rox 2's data format. A build that changes a file so this one can't read it raises the number,
/// and a build older than the folder then refuses it whole.
pub const FORMAT: u32 = 1;

/// What 1.36.5 writes.
pub const V1_FORMAT: u32 = 0;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub format: u32,

    /// The rox that last opened the folder.
    #[serde(default)]
    pub written_by: String,
}

/// None when there's no stamp, or one that doesn't parse: a folder rox 2 never finished adopting
/// reads the same either way.
pub fn read(data: &Path) -> Option<Stamp> {
    let text = std::fs::read_to_string(data.join(FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Rewritten whenever the running version differs from the one on file, and over a 1.x stamp.
/// Leaves a stamp from a newer format alone.
pub fn write(data: &Path) -> io::Result<()> {
    write_as(data, env!("CARGO_PKG_VERSION"))
}

fn write_as(data: &Path, version: &str) -> io::Result<()> {
    if let Some(stamp) = read(data)
        && (stamp.format > FORMAT || (stamp.format == FORMAT && stamp.written_by == version))
    {
        return Ok(());
    }

    let stamp = Stamp {
        format: FORMAT,
        written_by: version.to_string(),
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

    fn stamp(format: u32, written_by: &str) -> Option<Stamp> {
        Some(Stamp {
            format,
            written_by: written_by.to_string(),
        })
    }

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

    #[test]
    fn another_version_is_rewritten() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        std::fs::write(data.join(FILE), r#"{"format": 1, "written_by": "2.0.0"}"#).unwrap();

        write_as(data, "2.0.1").unwrap();
        assert_eq!(read(data), stamp(1, "2.0.1"));
    }

    #[test]
    fn the_same_version_is_left_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();

        // Spacing the writer wouldn't produce, so a rewrite shows in the bytes.
        let written = r#"{ "format": 1, "written_by": "2.0.0" }"#;
        std::fs::write(data.join(FILE), written).unwrap();

        write_as(data, "2.0.0").unwrap();
        assert_eq!(std::fs::read_to_string(data.join(FILE)).unwrap(), written);
    }

    #[test]
    fn a_v1_stamp_is_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        std::fs::write(data.join(FILE), r#"{"format": 0, "written_by": "2.0.0"}"#).unwrap();

        write_as(data, "2.0.0").unwrap();
        assert_eq!(read(data), stamp(1, "2.0.0"));
    }

    #[test]
    fn a_stamp_without_a_writer_still_reads() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        std::fs::write(data.join(FILE), r#"{"format": 0}"#).unwrap();

        assert_eq!(read(data), stamp(0, ""));
    }
}
