use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use serde_json::Value;

use crate::settings::{LayoutEdit, LayoutSize, LookState, Settings};

pub struct Preset {
    pub name: String,
    pub dump: Value,
    pub size: Option<LayoutSize>,
}

pub fn all(settings: &Settings) -> Vec<Preset> {
    settings
        .look
        .bundle
        .layouts
        .iter()
        .map(|saved| Preset {
            name: saved.name.clone(),
            dump: saved.dump.clone(),
            size: saved.size,
        })
        .collect()
}

pub fn resolve(settings: &Settings, name: &str) -> Option<Preset> {
    settings
        .look
        .bundle
        .layouts
        .iter()
        .find(|l| l.name == name)
        .map(|saved| Preset {
            name: saved.name.clone(),
            dump: saved.dump.clone(),
            size: saved.size,
        })
}

pub fn carries_size(look: &LookState, name: &str) -> bool {
    look.bundle
        .layouts
        .iter()
        .any(|l| l.name == name && l.size.is_some())
}

/// The size the working copy keeps for a layout being left. A layout with no size never gains
/// one. A maximized or fullscreen window keeps none either, since some platforms report the
/// screen there and others the size it restores to.
pub fn left_size(
    look: &LookState,
    name: &str,
    window: LayoutSize,
    maximized: bool,
) -> Option<LayoutSize> {
    (carries_size(look, name) && !maximized).then_some(window)
}

/// Hands the primary layout the window's size as `left`, a layout that carries none, is left.
/// Such a layout shows in the window it's given, so a resize made there has no layout to keep
/// it, and the primary is where the window goes back to. `given` is the size the window had
/// when `left` took it, and a window still at that size hands nothing on. With no `given` the
/// window's size is all there is to go by.
pub fn hand_on_size(
    look: &mut LookState,
    left: &str,
    given: Option<LayoutSize>,
    window: LayoutSize,
) {
    if carries_size(look, left) {
        return;
    }
    if given.is_some_and(|given| given.width == window.width && given.height == window.height) {
        return;
    }

    let Some(primary) = look.bundle.primary_layout.clone() else {
        return;
    };
    let Some(saved) = look
        .bundle
        .layouts
        .iter()
        .find(|l| l.name == primary && l.size.is_some())
    else {
        return;
    };

    match look.layout_edits.get_mut(&primary) {
        Some(edit) => edit.size = Some(window),

        None => {
            let dump = saved.dump.clone();
            look.layout_edits.insert(
                primary,
                LayoutEdit {
                    dump,
                    size: Some(window),
                },
            );
        }
    }
}

/// The size a switch to `name` resizes the window to, or None to leave it alone. The working
/// copy's size wins over the saved one, but only for a layout that carries a size. Leaving the
/// mini for a layout with no size goes back through the primary's, so the mini's small window
/// never holds a full layout.
pub fn arrival_size(look: &LookState, name: &str, from_mini: bool) -> Option<LayoutSize> {
    let own = |name: &str| {
        let saved = look.bundle.layouts.iter().find(|l| l.name == name)?.size?;
        let edited = look.layout_edits.get(name).and_then(|edit| edit.size);

        Some(edited.unwrap_or(saved))
    };

    if let Some(size) = own(name) {
        return Some(size);
    }

    let primary = look.bundle.primary_layout.as_deref()?;
    from_mini.then(|| own(primary)).flatten()
}

/// The size a save writes over a layout that already exists: none for one that carries none.
pub fn saved_size(look: &LookState, name: &str, window: LayoutSize) -> Option<LayoutSize> {
    let existing = look.bundle.layouts.iter().find(|l| l.name == name);

    match existing {
        Some(layout) if layout.size.is_none() => None,
        _ => Some(window),
    }
}

/// Turns a layout's window size on at `window`, or off, dropping its working copy's size too.
pub fn set_restores_size(look: &mut LookState, name: &str, window: Option<LayoutSize>) {
    let Some(layout) = look.bundle.layouts.iter_mut().find(|l| l.name == name) else {
        return;
    };
    layout.size = window;

    if window.is_none()
        && let Some(edit) = look.layout_edits.get_mut(name)
    {
        edit.size = None;
    }
}

type Stamp = Option<(u64, SystemTime)>;

static NAMES: Mutex<Option<(Stamp, Arc<[String]>)>> = Mutex::new(None);

static LOOK: LazyLock<std::path::PathBuf> = LazyLock::new(super::look_path);

/// The live look's layout names, read again only when its file changes, so a render can ask
/// without loading settings.
pub fn names() -> Arc<[String]> {
    let stamp = std::fs::metadata(&*LOOK)
        .ok()
        .and_then(|meta| Some((meta.len(), meta.modified().ok()?)));

    let mut held = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((at, names)) = held.as_ref()
        && *at == stamp
        && stamp.is_some()
    {
        return names.clone();
    }

    let names: Arc<[String]> = all(&Settings::load())
        .into_iter()
        .map(|preset| preset.name)
        .collect();
    *held = Some((stamp, names.clone()));
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::NamedLayout;

    fn settings_with_presets() -> Settings {
        let mut s = Settings::default();
        s.look.bundle.layouts.push(NamedLayout {
            name: "Compact".into(),
            dump: serde_json::json!({ "dock": "compact" }),
            size: Some(LayoutSize {
                width: 800.0,
                height: 600.0,
                ..Default::default()
            }),
        });
        s.look.bundle.layouts.push(NamedLayout {
            name: "Wide".into(),
            dump: serde_json::json!({ "dock": "wide" }),
            size: None,
        });
        s
    }

    #[test]
    fn all_lists_presets_in_order() {
        let s = settings_with_presets();
        let presets = all(&s);
        assert_eq!(presets.len(), 2);
        assert_eq!(presets[0].name, "Compact");
        assert_eq!(presets[1].name, "Wide");
        assert_eq!(presets[0].size.map(|z| z.width), Some(800.0));
        assert!(presets[1].size.is_none());
    }

    #[test]
    fn resolve_finds_known_and_misses_unknown() {
        let s = settings_with_presets();
        let hit = resolve(&s, "Compact").expect("Compact resolves");
        assert_eq!(hit.dump, serde_json::json!({ "dock": "compact" }));
        assert_eq!(hit.size.map(|z| z.height), Some(600.0));

        assert!(resolve(&s, "Wide").unwrap().size.is_none());
        assert!(resolve(&s, "Nope").is_none());
    }

    const WINDOW: LayoutSize = LayoutSize {
        width: 1500.0,
        height: 900.0,
        without_shadow: false,
    };

    fn edit(size: Option<LayoutSize>) -> crate::settings::LayoutEdit {
        crate::settings::LayoutEdit {
            dump: serde_json::json!({}),
            size,
        }
    }

    #[test]
    fn a_layout_with_no_size_never_gains_one() {
        let s = settings_with_presets();

        assert!(left_size(&s.look, "Wide", WINDOW, false).is_none());
        assert!(saved_size(&s.look, "Wide", WINDOW).is_none());

        let mut look = s.look.clone();
        look.layout_edits.insert("Wide".into(), edit(Some(WINDOW)));
        assert!(arrival_size(&look, "Wide", false).is_none());
    }

    #[test]
    fn a_sized_layout_keeps_where_it_was_left() {
        let mut s = settings_with_presets();

        let left = left_size(&s.look, "Compact", WINDOW, false);
        assert_eq!(left.map(|z| z.width), Some(1500.0));
        s.look.layout_edits.insert("Compact".into(), edit(left));
        assert_eq!(
            arrival_size(&s.look, "Compact", false).map(|z| z.width),
            Some(1500.0)
        );

        assert!(left_size(&s.look, "Compact", WINDOW, true).is_none());
        s.look.layout_edits.insert("Compact".into(), edit(None));
        assert_eq!(
            arrival_size(&s.look, "Compact", false).map(|z| z.width),
            Some(800.0)
        );

        assert_eq!(
            saved_size(&s.look, "Compact", WINDOW).map(|z| z.width),
            Some(1500.0)
        );
        assert_eq!(
            saved_size(&s.look, "New", WINDOW).map(|z| z.width),
            Some(1500.0)
        );
    }

    #[test]
    fn leaving_the_mini_for_an_unsized_layout_goes_through_the_primary() {
        let mut s = settings_with_presets();
        s.look.bundle.primary_layout = Some("Compact".into());

        assert!(arrival_size(&s.look, "Wide", false).is_none());
        assert_eq!(
            arrival_size(&s.look, "Wide", true).map(|z| z.width),
            Some(800.0)
        );

        s.look.bundle.primary_layout = None;
        assert!(arrival_size(&s.look, "Wide", true).is_none());
    }

    #[test]
    fn a_resize_in_a_layout_with_no_size_goes_to_the_primary() {
        let mut s = settings_with_presets();
        s.look.bundle.primary_layout = Some("Compact".into());
        let given = LayoutSize {
            width: 800.0,
            height: 600.0,
            ..Default::default()
        };

        // The window is as it was given: the primary keeps its size.
        hand_on_size(&mut s.look, "Wide", Some(given), given);
        assert!(s.look.layout_edits.is_empty());

        hand_on_size(&mut s.look, "Wide", Some(given), WINDOW);
        assert_eq!(
            arrival_size(&s.look, "Compact", false).map(|z| z.width),
            Some(1500.0)
        );
        assert_eq!(
            s.look.layout_edits["Compact"].dump,
            serde_json::json!({ "dock": "compact" })
        );

        // A working copy the primary has keeps its dock and takes the size.
        s.look.layout_edits.insert("Compact".into(), edit(None));
        hand_on_size(&mut s.look, "Wide", None, WINDOW);
        assert_eq!(s.look.layout_edits["Compact"].dump, serde_json::json!({}));
        assert_eq!(
            s.look.layout_edits["Compact"].size.map(|z| z.height),
            Some(900.0)
        );
    }

    #[test]
    fn a_layout_with_a_size_hands_none_on() {
        let mut s = settings_with_presets();
        s.look.bundle.primary_layout = Some("Compact".into());
        hand_on_size(&mut s.look, "Compact", None, WINDOW);
        assert!(s.look.layout_edits.is_empty());

        // A primary with no size has none to replace.
        s.look.bundle.primary_layout = Some("Wide".into());
        hand_on_size(&mut s.look, "Wide", None, WINDOW);
        assert!(s.look.layout_edits.is_empty());
    }

    #[test]
    fn the_size_switch_sets_and_drops_a_size() {
        let mut s = settings_with_presets();
        s.look
            .layout_edits
            .insert("Compact".into(), edit(Some(WINDOW)));

        set_restores_size(&mut s.look, "Compact", None);
        assert!(s.look.bundle.layouts[0].size.is_none());
        assert!(s.look.layout_edits["Compact"].size.is_none());
        assert!(arrival_size(&s.look, "Compact", false).is_none());

        set_restores_size(&mut s.look, "Wide", Some(WINDOW));
        assert_eq!(s.look.bundle.layouts[1].size.map(|z| z.height), Some(900.0));

        set_restores_size(&mut s.look, "Nope", Some(WINDOW));
        assert_eq!(s.look.bundle.layouts.len(), 2);
    }
}
