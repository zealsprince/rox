//! `format.json` names a data folder's format and the rox that last opened
//! it. rox 2 writes the same file, and adopts a 1.x folder only when the
//! stamp says 1.36.5 opened it last.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::write_json;

pub const FILE: &str = "format.json";

/// 1.x is format 0. rox 2 is format 1.
pub const FORMAT: u32 = 0;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub format: u32,

    /// The rox that last opened the folder.
    #[serde(default)]
    pub written_by: String,
}

/// None when there's no stamp, or one that doesn't parse.
pub fn read(data: &Path) -> Option<Stamp> {
    let text = std::fs::read_to_string(data.join(FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Rewritten whenever the running version differs from the one on file.
/// Leaves a stamp from a newer format alone: that folder is rox 2's now.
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

    // write_json logs the reason itself.
    if write_json(&data.join(FILE), &stamp, "format stamp") {
        Ok(())
    } else {
        Err(io::Error::other("the format stamp wasn't written"))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rox-stamp-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn stamp(format: u32, written_by: &str) -> Option<Stamp> {
        Some(Stamp {
            format,
            written_by: written_by.to_string(),
        })
    }

    #[test]
    fn an_absent_stamp_is_written() {
        let data = scratch("absent");
        assert_eq!(read(&data), None);

        write_as(&data, "1.36.5").unwrap();
        assert_eq!(read(&data), stamp(0, "1.36.5"));

        let text = std::fs::read_to_string(data.join(FILE)).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            value,
            serde_json::json!({ "format": 0, "written_by": "1.36.5" })
        );
        assert!(!data.join(format!("{FILE}.tmp")).exists());

        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn another_version_is_rewritten() {
        let data = scratch("other");
        std::fs::write(data.join(FILE), r#"{"format": 0, "written_by": "1.36.4"}"#).unwrap();

        write_as(&data, "1.36.5").unwrap();
        assert_eq!(read(&data), stamp(0, "1.36.5"));

        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn the_same_version_is_left_untouched() {
        let data = scratch("same");
        // Spacing write_json wouldn't produce, so a rewrite shows in the bytes.
        let written = r#"{ "format": 0, "written_by": "1.36.5" }"#;
        std::fs::write(data.join(FILE), written).unwrap();

        write_as(&data, "1.36.5").unwrap();
        assert_eq!(std::fs::read_to_string(data.join(FILE)).unwrap(), written);

        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn an_unreadable_stamp_reads_as_none_and_is_rewritten() {
        let data = scratch("junk");

        for junk in [
            "",
            "not json",
            r#"{"format": "zero"}"#,
            r#"{"version": "1.36.5"}"#,
        ] {
            std::fs::write(data.join(FILE), junk).unwrap();
            assert_eq!(read(&data), None, "{junk:?}");
        }

        write_as(&data, "1.36.5").unwrap();
        assert_eq!(read(&data), stamp(0, "1.36.5"));

        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_stamp_without_a_writer_still_reads() {
        let data = scratch("bare");
        std::fs::write(data.join(FILE), r#"{"format": 1}"#).unwrap();

        assert_eq!(read(&data), stamp(1, ""));

        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_higher_format_is_left_alone() {
        let data = scratch("newer");
        let newer = r#"{"format": 1, "written_by": "2.0.0"}"#;
        std::fs::write(data.join(FILE), newer).unwrap();

        write_as(&data, "1.36.5").unwrap();
        assert_eq!(std::fs::read_to_string(data.join(FILE)).unwrap(), newer);

        let _ = std::fs::remove_dir_all(&data);
    }
}
