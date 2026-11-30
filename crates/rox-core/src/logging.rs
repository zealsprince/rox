use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use log::{Level, LevelFilter, Log, Metadata, Record};

use crate::settings::data_dir;

const RING_CAP: usize = 4000;

const FILE_CAP: u64 = 2 * 1024 * 1024;

static LOGGER: OnceLock<Logger> = OnceLock::new();

#[derive(Clone)]
pub struct Line {
    pub time: String,
    pub level: Level,
    pub message: String,
}

struct Sink {
    ring: VecDeque<Line>,
    file: Option<File>,
    bytes: u64,
    path: PathBuf,
}

struct Logger {
    sink: Mutex<Sink>,
    seq: AtomicU64,
}

impl Logger {
    fn new() -> Logger {
        let path = data_dir().join("logs").join("rox.log");
        let (file, bytes) = open_file(&path);
        Logger {
            sink: Mutex::new(Sink {
                ring: VecDeque::with_capacity(RING_CAP),
                file,
                bytes,
                path,
            }),
            seq: AtomicU64::new(0),
        }
    }
}

/// blade-graphics logs every buffer, texture and swapchain change at info. Its Vulkan backend is
/// `hal`.
const QUIET_INFO: &[&str] = &[
    "blade_graphics::hal::resource",
    "blade_graphics::hal::surface",
];

fn passes(level: Level, target: &str) -> bool {
    match level {
        Level::Info => !QUIET_INFO.iter().any(|quiet| target.starts_with(quiet)),
        level => level < Level::Info,
    }
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        passes(metadata.level(), metadata.target())
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = Line {
            time: chrono::Local::now().format("%H:%M:%S").to_string(),
            level: record.level(),
            message: record.args().to_string(),
        };
        eprintln!("{} {:>5} {}", line.time, line.level, line.message);

        let mut sink = self.sink.lock().unwrap_or_else(|e| e.into_inner());
        let formatted = format!("{} {:>5} {}\n", line.time, line.level, line.message);
        let mut wrote = 0u64;
        if let Some(file) = sink.file.as_mut()
            && file.write_all(formatted.as_bytes()).is_ok()
        {
            wrote = formatted.len() as u64;
        }
        sink.bytes += wrote;
        if sink.bytes >= FILE_CAP {
            roll(&mut sink);
        }
        if sink.ring.len() == RING_CAP {
            sink.ring.pop_front();
        }
        sink.ring.push_back(line);
        self.seq.fetch_add(1, Ordering::Relaxed);
    }

    fn flush(&self) {
        let mut sink = self.sink.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(file) = sink.file.as_mut() {
            let _ = file.flush();
        }
    }
}

pub fn init() {
    let logger = LOGGER.get_or_init(Logger::new);
    if log::set_logger(logger).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}

pub fn snapshot() -> Vec<Line> {
    LOGGER
        .get()
        .map(|logger| {
            logger
                .sink
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .ring
                .iter()
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

pub fn seq() -> u64 {
    LOGGER
        .get()
        .map(|logger| logger.seq.load(Ordering::Relaxed))
        .unwrap_or(0)
}

pub fn clear() {
    if let Some(logger) = LOGGER.get() {
        logger
            .sink
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .ring
            .clear();
        logger.seq.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn log_path() -> PathBuf {
    LOGGER
        .get()
        .map(|logger| {
            logger
                .sink
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .path
                .clone()
        })
        .unwrap_or_else(|| data_dir().join("logs").join("rox.log"))
}

fn open_file(path: &Path) -> (Option<File>, u64) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match OpenOptions::new().create(true).append(true).open(path) {
        Ok(file) => {
            let bytes = file.metadata().map(|m| m.len()).unwrap_or(0);
            (Some(file), bytes)
        }
        Err(_) => (None, 0),
    }
}

fn roll(sink: &mut Sink) {
    sink.file = None;
    let back = sink.path.with_extension("log.1");
    let _ = std::fs::remove_file(&back);
    let _ = std::fs::rename(&sink.path, &back);
    let (file, bytes) = open_file(&sink.path);
    sink.file = file;
    sink.bytes = bytes;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resize_writes_nothing_and_a_gpu_warning_still_does() {
        let resize = [
            "blade_graphics::hal::resource",
            "blade_graphics::hal::surface",
        ];
        for target in resize {
            assert!(!passes(Level::Info, target), "{target}");
            assert!(passes(Level::Warn, target), "{target}");
        }

        assert!(
            passes(Level::Info, "blade_graphics::hal::init"),
            "the adapter, once"
        );
        assert!(passes(Level::Info, "rox::canvas::target"));
        assert!(!passes(Level::Debug, "rox::canvas::target"));
    }
}
