//! Evicted covers leave gpui's asset cache explicitly: it never evicts on its
//! own.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{App, Context, Entity, Image, ImageFormat, Subscription, Task};

use crate::catalog::{Library, LibraryEvent};

const CAP: usize = 512;

const POOL: usize = 16;

const SWEEP_WORKERS: usize = 4;

const SWEEP_SETTLE: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub enum Thumb {
    Ready(Arc<Image>),
    Pending,
    Missing,
}

struct Entry {
    image: Option<Arc<Image>>,
    touch: u64,
    fresh: bool,
}

pub struct Thumbs {
    conn: Option<Arc<Mutex<rox_library::rusqlite::Connection>>>,
    entries: HashMap<PathBuf, Entry>,
    pending: HashSet<PathBuf>,
    clock: u64,
    generation: u64,
    sweep_cancel: Arc<AtomicBool>,
    sweep_settle: Option<Task<()>>,
    stats: Stats,
    _library_changed: Subscription,
}

#[derive(Clone, Copy, Default, serde::Serialize)]
pub struct Stats {
    pub requests: u64,
    pub starts: u64,
    pub lands: u64,
    pub refused: u64,
    pub pending: usize,
    pub entries: usize,
}

impl Thumbs {
    pub fn new(library: &Entity<Library>, cx: &mut Context<Self>) -> Self {
        let _library_changed = cx.subscribe(
            library,
            |this: &mut Self, library, event: &LibraryEvent, cx| {
                if !matches!(event, LibraryEvent::Updated) {
                    return;
                }
                this.stale();
                this.queue_sweep(library, cx);
            },
        );
        let conn = rox_library::thumbs::open(&rox_core::settings::data_dir().join("thumbs.db"))
            .ok()
            .map(|conn| Arc::new(Mutex::new(conn)));
        Thumbs {
            conn,
            entries: HashMap::new(),
            pending: HashSet::new(),
            clock: 0,
            generation: 0,
            sweep_cancel: Arc::new(AtomicBool::new(false)),
            sweep_settle: None,
            stats: Stats::default(),
            _library_changed,
        }
    }

    pub fn forget(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get_mut(path) else {
            return;
        };

        entry.fresh = false;
        cx.notify();
    }

    pub fn stats(&self) -> Stats {
        Stats {
            pending: self.pending.len(),
            entries: self.entries.len(),
            ..self.stats
        }
    }

    pub fn get(&mut self, path: &Path, cx: &mut Context<Self>) -> Thumb {
        self.get_from(path, None, cx)
    }

    pub fn get_plugin(&mut self, source: &str, key: &str, cx: &mut Context<Self>) -> Thumb {
        let path = PathBuf::from(crate::sources::plugin_thumb_key(source, key));
        let plugin = Some((source.to_string(), key.to_string()));

        self.get_from(&path, plugin, cx)
    }

    fn get_from(
        &mut self,
        path: &Path,
        plugin: Option<(String, String)>,
        cx: &mut Context<Self>,
    ) -> Thumb {
        self.clock += 1;
        self.stats.requests += 1;
        if let Some(entry) = self.entries.get_mut(path) {
            entry.touch = self.clock;
            let answer = match &entry.image {
                Some(image) => Thumb::Ready(image.clone()),
                None => Thumb::Missing,
            };
            if !entry.fresh {
                self.load(path, plugin, cx);
            }
            return answer;
        }
        if self.conn.is_none() {
            return Thumb::Missing;
        }
        self.load(path, plugin, cx);
        Thumb::Pending
    }

    fn load(&mut self, path: &Path, plugin: Option<(String, String)>, cx: &mut Context<Self>) {
        let Some(conn) = &self.conn else {
            return;
        };
        if self.pending.contains(path) || self.pending.len() >= POOL {
            self.stats.refused += 1;
            return;
        }
        self.stats.starts += 1;
        self.pending.insert(path.to_path_buf());
        let generation = self.generation;
        let conn = conn.clone();
        let path = path.to_path_buf();
        cx.spawn(async move |this, cx| {
            let bytes = cx
                .background_executor()
                .spawn({
                    let path = path.clone();
                    // A server row fetches its cover here. The sweep never does, or it
                    // would download art for the whole wall.
                    async move {
                        match plugin {
                            Some((source, key)) => {
                                crate::sources::plugin_cover(&conn, &source, &key)
                            }

                            None => rox_library::thumbs::thumbnail(&conn, &path)
                                .or_else(|| crate::sources::cover(&conn, &path.to_string_lossy())),
                        }
                    }
                })
                .await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.pending.remove(&path);
                this.land(path, bytes, cx);
                this.evict(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// gpui keys an image by its bytes' hash, so only release the old handle when
    /// the cover changed, or a bitmap still on screen drops.
    fn land(&mut self, path: PathBuf, bytes: Option<Vec<u8>>, cx: &mut App) {
        self.stats.lands += 1;
        let image = bytes.map(|b| Arc::new(Image::from_bytes(ImageFormat::Jpeg, b)));
        let retired = self
            .entries
            .get(&path)
            .and_then(|entry| entry.image.clone())
            .filter(|old| image.as_ref().is_none_or(|new| new.id() != old.id()));
        let touch = self.clock;
        self.entries.insert(
            path,
            Entry {
                image,
                touch,
                fresh: true,
            },
        );
        if let Some(old) = retired {
            old.remove_asset(cx);
        }
    }

    fn queue_sweep(&mut self, library: Entity<Library>, cx: &mut Context<Self>) {
        self.sweep_settle = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SWEEP_SETTLE).await;
            this.update(cx, |this, cx| this.sweep(&library, cx)).ok();
        }));
    }

    fn sweep(&mut self, library: &Entity<Library>, cx: &mut Context<Self>) {
        self.sweep_cancel.store(true, Ordering::Relaxed);
        let Some(conn) = self.conn.clone() else {
            return;
        };
        let ids = {
            let library = library.read(cx);

            if library.busy().is_some() {
                return;
            }
            let Some(projection) = library.projection() else {
                return;
            };
            let mut ids = Vec::new();
            let mut last = None;
            for &row in library.order().iter() {
                let key = (
                    projection.album_artist[row as usize],
                    projection.album[row as usize],
                );
                if last != Some(key) {
                    ids.push(projection.db_id[row as usize]);
                    last = Some(key);
                }
            }
            ids
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.sweep_cancel = cancel.clone();
        let db_path = rox_core::settings::data_dir().join("library.db");
        for chunk in ids.chunks(ids.len().div_ceil(SWEEP_WORKERS).max(1)) {
            let chunk = chunk.to_vec();
            let cancel = cancel.clone();
            let conn = conn.clone();
            let db_path = db_path.clone();
            cx.background_executor()
                .spawn(async move {
                    let Ok(lib) = rox_library::store::open(&db_path) else {
                        return;
                    };
                    for id in chunk {
                        if cancel.load(Ordering::Relaxed) {
                            return;
                        }
                        let Ok(Some((path, mtime, size))) =
                            rox_library::store::local_file(&lib, id)
                        else {
                            continue;
                        };

                        // The sweep runs after every load, so an album it has covered costs no
                        // look at the disk.
                        if !rox_library::thumbs::is_stored(&conn, &path, mtime, size) {
                            rox_library::thumbs::thumbnail(&conn, Path::new(&path));
                        }
                    }
                })
                .detach();
        }
    }

    pub fn store_conn(&self) -> Option<Arc<Mutex<rox_library::rusqlite::Connection>>> {
        self.conn.clone()
    }

    fn evict(&mut self, cx: &mut App) {
        while self.entries.len() > CAP {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.touch)
                .map(|(path, _)| path.clone())
            else {
                break;
            };
            if let Some(Entry {
                image: Some(image), ..
            }) = self.entries.remove(&oldest)
            {
                image.remove_asset(cx);
            }
        }
    }

    fn stale(&mut self) {
        for entry in self.entries.values_mut() {
            entry.fresh = false;
        }
        self.generation += 1;
        self.pending.clear();
    }
}
