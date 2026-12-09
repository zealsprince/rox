//! A local file read at byte offsets, so the download thread in [`crate::download`] can pull a
//! track into memory ahead of the decoder. Positional reads leave no shared cursor to fight over.

use std::fs::File;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::download::{Buffered, Download, Hold, Wait};
use crate::plugin::{PluginSource, ReadAt};

/// Which local files are read into memory as they open.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum ReadAhead {
    #[default]
    Never,
    Network,
    Always,
}

impl ReadAhead {
    pub fn applies(self, path: &Path) -> bool {
        match self {
            ReadAhead::Never => false,
            ReadAhead::Always => true,
            ReadAhead::Network => on_network_mount(path),
        }
    }
}

fn on_network_mount(_path: &Path) -> bool {
    false
}

/// Opens a local file for reading at offsets, with its length. Tests swap in a reader that stalls.
pub type LocalReader = Arc<dyn Fn(&Path) -> io::Result<(Box<dyn ReadAt>, u64)> + Send + Sync>;

pub fn local_reader() -> LocalReader {
    Arc::new(|path| {
        let (local, length) = LocalAt::open(path)?;
        Ok((Box::new(local) as Box<dyn ReadAt>, length))
    })
}

/// What the engine keeps of a read-ahead track besides its decoder.
pub struct Ahead {
    pub buffered: Arc<dyn Buffered>,
    pub length: u64,
    /// Where the decoder's next read lands.
    pub cursor: Arc<AtomicU64>,
    /// Set around a seek, the one read the engine lets a command call off.
    pub armed: Arc<AtomicBool>,
    pub called_off: Arc<AtomicBool>,
}

pub struct Loaded {
    pub source: PluginSource,
    pub ahead: Ahead,
}

/// None for an empty file or one over `budget`, which read straight from disk as before.
pub fn load(
    path: &Path,
    budget: u64,
    reader: &LocalReader,
    interrupt: Arc<AtomicBool>,
    on_wait: Arc<dyn Fn(bool) + Send + Sync>,
) -> io::Result<Option<Loaded>> {
    let (reader, length) = reader(path)?;
    if length == 0 || length > budget {
        return Ok(None);
    }

    let armed = Arc::new(AtomicBool::new(false));
    let called_off = Arc::new(AtomicBool::new(false));

    let hold = Hold {
        abort: {
            let (armed, called_off) = (Arc::clone(&armed), Arc::clone(&called_off));

            Arc::new(move || {
                let off = armed.load(Ordering::Relaxed) && interrupt.load(Ordering::Relaxed);
                if off {
                    called_off.store(true, Ordering::Relaxed);
                }

                off
            })
        },
        on_wait,
    };

    let hint = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    let (download, buffered) =
        Download::start_with(reader, length, hint, Wait::Held(hold)).map_err(io::Error::other)?;

    let cursor = Arc::new(AtomicU64::new(0));
    let source =
        PluginSource::new(Box::new(download), Some(length), true).with_cursor(Arc::clone(&cursor));

    Ok(Some(Loaded {
        source,
        ahead: Ahead {
            buffered,
            length,
            cursor,
            armed,
            called_off,
        },
    }))
}

pub struct LocalAt {
    file: File,
}

impl LocalAt {
    /// The file and its length. Both are a round trip on a network mount, so call this off the
    /// decode thread when it can wait.
    pub fn open(path: &Path) -> io::Result<(LocalAt, u64)> {
        let file = File::open(path)?;
        let length = file.metadata()?.len();

        Ok((LocalAt { file }, length))
    }
}

impl ReadAt for LocalAt {
    fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
        let mut buf = vec![0; len];
        let mut filled = 0;

        while filled < len {
            match read_at(&self.file, &mut buf[filled..], offset + filled as u64) {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e.to_string()),
            }
        }

        buf.truncate(filled);
        Ok(buf)
    }
}

#[cfg(unix)]
fn read_at(file: &File, buf: &mut [u8], at: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, buf, at)
}

/// `seek_read` moves the handle's cursor as well, which nothing here reads.
#[cfg(windows)]
fn read_at(file: &File, buf: &mut [u8], at: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, buf, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(std::path::PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("rox-local-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        Scratch(dir)
    }

    #[test]
    fn reads_at_any_offset_match_the_whole_file() {
        let dir = scratch("offsets");
        let path = dir.0.join("bytes.bin");
        let bytes: Vec<u8> = (0..300_007u32).map(|i| (i * 31 % 251) as u8).collect();
        std::fs::write(&path, &bytes).unwrap();

        let (local, length) = LocalAt::open(&path).unwrap();
        assert_eq!(length, bytes.len() as u64);
        let whole = std::fs::read(&path).unwrap();

        // A fixed LCG, so a failure names the same offsets on every run.
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        for _ in 0..500 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let offset = (seed >> 33) % (length + 10);
            let len = ((seed >> 13) % 70_000) as usize;

            let start = (offset as usize).min(whole.len());
            let end = (start + len).min(whole.len());
            assert_eq!(
                local.read_at(offset, len).unwrap(),
                whole[start..end],
                "{len} bytes at {offset}"
            );
        }

        assert!(
            local.read_at(length, 10).unwrap().is_empty(),
            "nothing past the end"
        );
        assert!(local.read_at(0, 0).unwrap().is_empty());
    }

    #[test]
    fn a_missing_file_says_so_the_way_a_plain_open_does() {
        let dir = scratch("missing");
        let path = dir.0.join("gone.flac");

        let plain = File::open(&path).unwrap_err().to_string();
        let local = LocalAt::open(&path).err().unwrap().to_string();
        assert_eq!(local, plain);
    }
}
