//! `img` keeps every decode in gpui's process-wide asset cache and never evicts, so retire the
//! previous decode on swap and on drop, or each album viewed pins a full-size bitmap.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{App, Context, Image};

#[derive(Default)]
pub struct TrackedImage {
    art: Option<(PathBuf, Option<Arc<Image>>)>,
    pending: Option<PathBuf>,
    generation: u64,
    stale: bool,
}

impl TrackedImage {
    pub fn get(&self, path: &Path) -> Option<Arc<Image>> {
        self.art
            .as_ref()
            .filter(|(cached, _)| cached.as_path() == path)
            .and_then(|(_, art)| art.clone())
    }

    pub fn ensure<T, S, F>(&mut self, path: &Path, slot: S, decode: F, cx: &mut Context<T>)
    where
        T: 'static,
        S: Fn(&mut T) -> &mut TrackedImage + 'static,
        F: FnOnce() -> Option<Arc<Image>> + Send + 'static,
    {
        if self.pending.as_deref() == Some(path)
            || (!self.stale && self.art.as_ref().map(|(p, _)| p.as_path()) == Some(path))
        {
            return;
        }
        self.pending = Some(path.to_path_buf());
        self.generation += 1;
        let generation = self.generation;
        let path = path.to_path_buf();
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move { decode() })
                .await;
            this.update(cx, |this, cx| {
                let tracked = slot(this);
                if tracked.generation != generation {
                    return;
                }
                tracked.pending = None;
                tracked.stale = false;
                let old = tracked.art.take().and_then(|(_, art)| art);
                tracked.art = Some((path, loaded));
                tracked.retire(old, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn refresh(&mut self) {
        self.stale = true;
        self.pending = None;
        self.generation += 1;
    }

    pub fn invalidate(&mut self, cx: &mut App) {
        let old = self.art.take().and_then(|(_, art)| art);
        self.retire(old, cx);
    }

    fn retire(&self, old: Option<Arc<Image>>, cx: &mut App) {
        let Some(old) = old else { return };
        if let Some((_, Some(current))) = &self.art
            && current.id() == old.id()
        {
            return;
        }
        old.remove_asset(cx);
    }
}
