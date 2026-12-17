//! `send.json` in the data folder: what each sending key sends, and the senders of other
//! programs the user agreed to show. It's this computer's, never part of a workspace, layout,
//! preset or package, so nothing that arrives from elsewhere can start sending or open a texture.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use rox_panel_api::share::{self, SendConfig};
use rox_share::SenderId;
use serde::{Deserialize, Serialize};

/// A hand-edited file can't grow these without bound.
const PANELS_MAX: usize = 256;
const AGREED_MAX: usize = 256;

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    panels: BTreeMap<String, SendConfig>,
    /// Senders the user picked from the list or agreed to show, by program and name.
    #[serde(default)]
    agreed: Vec<Agreed>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Agreed {
    #[serde(default)]
    app: String,
    name: String,
}

static STORED: Mutex<Option<Stored>> = Mutex::new(None);

fn path() -> PathBuf {
    rox_core::settings::data_dir().join("send.json")
}

pub(super) fn load() {
    let stored = std::fs::read(path())
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Stored>(&bytes).ok())
        .map(sanitized)
        .unwrap_or_default();
    *STORED.lock().unwrap_or_else(|e| e.into_inner()) = Some(stored);
}

fn sanitized(mut stored: Stored) -> Stored {
    stored.panels.retain(|key, _| share::valid_key(key));
    while stored.panels.len() > PANELS_MAX {
        stored.panels.pop_last();
    }
    for config in stored.panels.values_mut() {
        *config = clamped(config.clone());
    }

    stored.agreed.retain(|agreed| {
        let named = !agreed.name.is_empty() || !agreed.app.is_empty();
        named && agreed.name.len() < 256 && agreed.app.len() < 256
    });
    stored.agreed.truncate(AGREED_MAX);
    stored
}

fn clamped(mut config: SendConfig) -> SendConfig {
    config.name = config.name.chars().take(share::NAME_MAX).collect();
    config.scale = config
        .scale
        .clamp(*share::SCALES.start(), *share::SCALES.end());
    config
}

fn with<R>(f: impl FnOnce(&mut Stored) -> R) -> R {
    let mut stored = STORED.lock().unwrap_or_else(|e| e.into_inner());
    f(stored.get_or_insert_with(Stored::default))
}

fn save() {
    let bytes = with(|stored| serde_json::to_vec_pretty(stored).unwrap_or_default());
    let path = path();
    let tmp = path.with_extension("json.tmp");

    let written = std::fs::write(&tmp, &bytes).and_then(|()| std::fs::rename(&tmp, &path));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        log::warn!("send settings: {}: {e}", path.display());
    }
}

pub(super) fn config(key: &str) -> Option<SendConfig> {
    with(|stored| stored.panels.get(key).cloned())
}

pub(super) fn any_on() -> bool {
    with(|stored| stored.panels.values().any(|config| config.on))
}

pub(super) fn set(key: &str, config: SendConfig) {
    if !share::valid_key(key) {
        return;
    }

    let changed = with(|stored| {
        let config = clamped(config);
        if stored.panels.get(key) == Some(&config) {
            return false;
        }
        if !stored.panels.contains_key(key) && stored.panels.len() >= PANELS_MAX {
            return false;
        }
        stored.panels.insert(key.to_string(), config);
        true
    });
    if changed {
        save();
    }
}

pub(super) fn agreed(id: &SenderId) -> bool {
    with(|stored| {
        stored
            .agreed
            .iter()
            .any(|agreed| agreed.name == id.name && agreed.app == id.app)
    })
}

pub(super) fn agree(id: &SenderId) {
    let added = with(|stored| {
        let agreed = Agreed {
            app: id.app.clone(),
            name: id.name.clone(),
        };
        if stored.agreed.contains(&agreed) || stored.agreed.len() >= AGREED_MAX {
            return false;
        }
        stored.agreed.push(agreed);
        true
    });
    if added {
        save();
    }
}
