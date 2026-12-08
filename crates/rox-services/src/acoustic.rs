use std::sync::{Arc, RwLock};

use gpui::App;

use rox_acoustic::{Local, Source, models};
use rox_core::settings::{LocalModel, Settings, file_stamp};

static ACOUSTIC_MODEL: RwLock<Option<Source>> = RwLock::new(None);

/// A local file is stamped: a checkpoint retrained in place is a different
/// vector space under the same path.
pub fn resolve_acoustic(id: &str) -> Option<Source> {
    if let Some(model) = models::find(id).filter(|model| model.installed()) {
        return Some(Source::Catalog(model));
    }
    let local = Settings::load()
        .acoustic_local_model
        .filter(|local| local.id == id)?;
    let stamp = file_stamp(&local.path)?;
    if stamp != (local.bytes, local.mtime) && !rehashes_to_its_id(&local, stamp) {
        return None;
    }
    Some(Source::Local(Arc::new(Local {
        path: local.path,
        id: local.id,
    })))
}

fn rehashes_to_its_id(local: &LocalModel, stamp: (u64, i64)) -> bool {
    let Ok(digest) = models::hash_file(&local.path) else {
        return false;
    };
    if rox_acoustic::local_id(&digest) != local.id {
        log::warn!(
            "settings: {} is no longer the checkpoint {} was named after",
            local.path.display(),
            local.id
        );
        return false;
    }
    let path = local.path.clone();
    Settings::update(move |s| {
        if let Some(stored) = s.acoustic_local_model.as_mut()
            && stored.path == path
        {
            stored.bytes = stamp.0;
            stored.mtime = stamp.1;
        }
    });
    true
}

pub fn acoustic_source() -> Source {
    ACOUSTIC_MODEL
        .read()
        .unwrap()
        .clone()
        .unwrap_or_else(|| Source::Catalog(models::fallback()))
}

pub fn acoustic_ml_source() -> Source {
    let id = Settings::load().acoustic_ml_model;
    resolve_acoustic(&id)
        .filter(|source| !source.is_builtin())
        .or_else(|| {
            models::find(&id)
                .filter(|model| model.weights.is_some())
                .map(Source::Catalog)
        })
        .or_else(|| models::find(models::PANNS_CNN10).map(Source::Catalog))
        .unwrap_or_else(|| Source::Catalog(models::fallback()))
}

/// False when the id resolves to the extractor already running.
pub fn set_acoustic_model(id: &str, cx: &mut App) -> bool {
    let was = acoustic_source().id().to_string();
    *ACOUSTIC_MODEL.write().unwrap() = resolve_acoustic(id);
    if acoustic_source().id() == was {
        return false;
    }

    cx.refresh_windows();
    true
}
