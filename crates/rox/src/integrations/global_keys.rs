//! Shortcuts that work while another program has the focus. Windows and macOS take them from rox
//! itself. On Linux the desktop holds them and asks the user first, through its GlobalShortcuts
//! portal.

use std::collections::BTreeMap;

use gpui::{App, Global, Keystroke};
use rox_core::settings::Settings;
use rox_panel_api::panel::AppState;

use crate::keymap;
use crate::workspace::with_front_workspace;

#[cfg(target_os = "linux")]
#[path = "global_keys/portal.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "global_keys/macos.rs"]
mod platform;
#[cfg(target_os = "windows")]
#[path = "global_keys/windows.rs"]
mod platform;

/// The commands that open something in the main window, which comes to the front for them.
const OPENS_IN_WINDOW: &[&str] = &[
    "go_to_time",
    "bookmark_named",
    "open_command_palette",
    "open_quick_play",
    "focus_search",
    "rename_track",
    "trash_selection",
    "pick_order",
];

/// The commands that open a window of their own. macOS opens one behind the app in use unless rox
/// comes forward too.
#[cfg(target_os = "macos")]
const OPENS_A_WINDOW: &[&str] = &[
    "browse_workspaces",
    "edit_tags",
    "find_duplicates",
    "import_workspace",
    "new_empty_window",
    "new_window",
    "open_about",
    "open_addons",
    "open_composition",
    "open_console",
    "open_equalizer",
    "open_health",
    "open_power_search",
    "open_preset_picker",
    "open_recap",
    "open_settings",
    "open_signals",
    "open_stats",
    "open_tasks",
    "open_welcome",
];

#[derive(Clone, Debug, PartialEq, Eq)]
struct Wanted {
    id: String,
    chord: String,
    label: String,
    repeats: bool,
}

/// What came of asking for one key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Held {
    /// Working, with the desktop's own wording where it chose the key.
    Yes(Option<String>),
    No,
}

#[cfg_attr(
    not(any(target_os = "linux", target_os = "macos", target_os = "windows")),
    allow(dead_code)
)]
enum Event {
    Pressed(String),
    Settled(BTreeMap<String, Held>),
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Unavailable,
}

#[derive(Default)]
struct GlobalKeys {
    wanted: Vec<Wanted>,
    held: BTreeMap<String, Held>,
    unavailable: bool,
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    keeper: Option<platform::Keeper>,
}

impl Global for GlobalKeys {}

pub(crate) fn supported() -> bool {
    cfg!(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "windows"
    ))
}

/// Whether the desktop turned out to have no way to hold a key for an app.
pub(crate) fn unavailable(cx: &App) -> bool {
    cx.try_global::<GlobalKeys>()
        .is_some_and(|keys| keys.unavailable)
}

/// What came of a command's key, or None while the answer is out.
pub(crate) fn held(id: &str, cx: &App) -> Option<Held> {
    cx.try_global::<GlobalKeys>()?.held.get(id).cloned()
}

/// Whether a key can be taken from every other program: with a modifier other programs don't
/// type with, or one of the F keys. Option types characters on a Mac, and macOS turns down a
/// hotkey with nothing else held.
pub(crate) fn usable(chord: &str) -> bool {
    let mut strokes = chord.split_whitespace();
    let (Some(stroke), None) = (strokes.next(), strokes.next()) else {
        return false;
    };
    let Ok(key) = Keystroke::parse(stroke) else {
        return false;
    };

    let m = key.modifiers;
    let alt = m.alt && !cfg!(target_os = "macos");

    m.control || alt || m.platform || function_key(&key.key).is_some()
}

fn function_key(key: &str) -> Option<u16> {
    let number = key.strip_prefix('f')?.parse().ok()?;
    (1..=24).contains(&number).then_some(number)
}

pub(crate) fn set(id: &str, chord: Option<String>, cx: &mut App) {
    let id = id.to_string();
    Settings::update(move |settings| {
        match chord {
            Some(chord) => settings.global_keys.insert(id, chord),
            None => settings.global_keys.remove(&id),
        };
    });
    sync(cx);
}

/// Asks for the keys in the settings, and gives back the ones that left them.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub(crate) fn sync(cx: &mut App) {
    let wanted = wanted(&Settings::load().global_keys);
    let keys = cx.default_global::<GlobalKeys>();
    if keys.wanted == wanted {
        return;
    }

    keys.wanted = wanted.clone();
    keys.held.clear();

    if keys.keeper.is_none() {
        let (events, inbox) = async_channel::unbounded();
        let keeper = platform::start(events, cx);
        cx.default_global::<GlobalKeys>().keeper = keeper;
        listen(inbox, cx);
    }

    if let Some(keeper) = &cx.default_global::<GlobalKeys>().keeper {
        keeper.ask(wanted);
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub(crate) fn sync(_cx: &mut App) {}

#[cfg_attr(
    not(any(target_os = "linux", target_os = "macos", target_os = "windows")),
    allow(dead_code)
)]
fn wanted(saved: &BTreeMap<String, String>) -> Vec<Wanted> {
    saved
        .iter()
        .filter(|(id, chord)| keymap::dispatches(id) && usable(chord))
        .map(|(id, chord)| Wanted {
            id: id.clone(),
            chord: chord.clone(),
            label: keymap::action_label(id).to_string(),
            repeats: keymap::repeats(id),
        })
        .collect()
}

#[cfg_attr(
    not(any(target_os = "linux", target_os = "macos", target_os = "windows")),
    allow(dead_code)
)]
fn listen(inbox: async_channel::Receiver<Event>, cx: &mut App) {
    cx.spawn(async move |cx| {
        while let Ok(event) = inbox.recv().await {
            if cx.update(|cx| handle(event, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
}

fn handle(event: Event, cx: &mut App) {
    match event {
        Event::Pressed(id) => press(&id, cx),

        Event::Settled(held) => {
            let keys = cx.default_global::<GlobalKeys>();
            keys.held = held;
            keys.unavailable = false;
            cx.refresh_windows();
        }

        Event::Unavailable => {
            cx.default_global::<GlobalKeys>().unavailable = true;
            cx.refresh_windows();
        }
    }
}

fn press(id: &str, cx: &mut App) {
    // A key can still be on its way when the settings drop it.
    let keys = cx.default_global::<GlobalKeys>();
    if !keys.wanted.iter().any(|want| want.id == id) {
        return;
    }

    if let Some(state) = super::tray::held_state(cx) {
        run_in_tray(id, &state, cx);
        return;
    }

    #[cfg(target_os = "macos")]
    if OPENS_A_WINDOW.contains(&id) || OPENS_IN_WINDOW.contains(&id) {
        cx.activate(true);
    }

    let id = id.to_string();
    with_front_workspace(cx, move |_, window, cx| {
        if OPENS_IN_WINDOW.contains(&id.as_str()) {
            window.activate_window();
        }
        window.defer(cx, move |window, cx| {
            keymap::dispatch(&id, window, cx);
        });
    });
}

/// The transport, for when rox is closed to the tray and no window can run a command.
fn run_in_tray(id: &str, state: &AppState, cx: &mut App) {
    state.player.update(cx, |player, cx| match id {
        "toggle_playback" => player.toggle_pause(),
        "stop_playback" => player.stop(cx),
        "next_track" => player.next(cx),
        "previous_track" => player.prev(cx),
        "seek_backward" => player.seek_by(-5.0),
        "seek_forward" => player.seek_by(5.0),
        "step_backward" => player.step_by(true),
        "step_forward" => player.step_by(false),
        "toggle_mute" => player.toggle_mute(cx),
        "volume_up" => player.nudge_volume(crate::workspace::VOLUME_STEP, cx),
        "volume_down" => player.nudge_volume(-crate::workspace::VOLUME_STEP, cx),
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_global_key_never_takes_plain_typing() {
        for chord in ["ctrl-alt-p", "super-left", "f9", "shift-f13"] {
            assert!(usable(chord), "{chord}");
        }

        for chord in ["p", "shift-p", "space", "left", "ctrl-k ctrl-p", "f25", ""] {
            assert!(!usable(chord), "{chord}");
        }

        assert_eq!(usable("alt-space"), !cfg!(target_os = "macos"));
    }

    #[test]
    fn only_commands_that_can_run_are_asked_for() {
        let saved = [
            ("toggle_playback", "ctrl-alt-p"),
            ("set_speed:1.5", "ctrl-alt-s"),
            ("volume_up", "ctrl-alt-up"),
            ("next_track", "n"),
            ("gone_command", "ctrl-alt-g"),
        ]
        .map(|(id, chord)| (id.to_string(), chord.to_string()));

        let wanted = wanted(&saved.into());
        let ids: Vec<_> = wanted.iter().map(|w| (w.id.as_str(), w.repeats)).collect();
        assert_eq!(
            ids,
            [
                ("set_speed:1.5", false),
                ("toggle_playback", false),
                ("volume_up", true)
            ]
        );
    }

    #[test]
    fn every_command_that_opens_in_the_window_exists() {
        for id in OPENS_IN_WINDOW {
            assert!(keymap::dispatches(id), "{id}");
        }

        #[cfg(target_os = "macos")]
        for id in OPENS_A_WINDOW {
            assert!(keymap::dispatches(id), "{id}");
        }
    }
}
