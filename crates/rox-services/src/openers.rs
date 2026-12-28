use std::sync::LazyLock;
use std::sync::RwLock;

use rox_playback::plugin::Opener;

static SLOT: LazyLock<RwLock<Option<Opener>>> = LazyLock::new(|| RwLock::new(None));

pub fn install(opener: Opener) {
    if let Ok(mut slot) = SLOT.write() {
        *slot = Some(opener);
    }
}

pub fn clear() {
    if let Ok(mut slot) = SLOT.write() {
        *slot = None;
    }
}

pub fn current() -> Option<Opener> {
    SLOT.read().ok().and_then(|slot| slot.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use rox_library::locator::PluginStream;

    #[test]
    fn the_slot_hands_back_what_was_installed_until_cleared() {
        install(Arc::new(|stream: &PluginStream| {
            Err(format!("asked for {}", stream.key).into())
        }));

        let stream = PluginStream {
            source: "plugin:demo".into(),
            key: "a.flac".into(),
            live: false,
            duration_ms: None,
        };
        let opener = current().expect("installed");
        assert_eq!(opener(&stream).err(), Some("asked for a.flac".into()));

        clear();
        assert!(current().is_none());
    }
}
