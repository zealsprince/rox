use std::path::PathBuf;
use std::sync::Arc;

use gpui::{App, EntityId, SharedString};

use super::{ProgramCtx, approve};

pub type Write = Arc<dyn Fn(String, &mut App)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditKey {
    Pool(String),
    Panel(EntityId),
    Screen,
    Backdrop,
}

pub struct ShaderEditTarget {
    pub key: EditKey,
    pub title: SharedString,
    pub source: String,
    pub ctx: ProgramCtx,
    pub path: Option<PathBuf>,
    pub write: Write,
}

impl ShaderEditTarget {
    pub fn pool(name: &str) -> Option<ShaderEditTarget> {
        let entry = rox_core::settings::shader_pool_get(name)?;
        let name = name.to_string();
        let ctx = ProgramCtx::named(&name);
        Some(ShaderEditTarget {
            key: EditKey::Pool(name.clone()),
            title: name.clone().into(),
            source: entry.source,
            ctx,
            path: entry.path,
            write: Arc::new(move |source, _| {
                let mut pool = rox_core::settings::shader_pool();
                if let Some(entry) = pool.iter_mut().find(|entry| entry.name == name) {
                    entry.source = source;
                }
                rox_core::settings::set_shader_pool(pool);
            }),
        })
    }

    pub fn apply(&self, source: String, cx: &mut App) -> Option<String> {
        approve(&source);
        let warning = self.path.as_ref().and_then(|path| {
            std::fs::write(path, &source)
                .err()
                .map(|error| format!("writing {}: {error}", path.display()))
        });
        (self.write)(source, cx);
        warning
    }
}
