//! A plugin's action as a command: `run_plugin_action:<plugin>/<action>` on a custom button, a
//! canvas item or a key. An action offered on the source runs as it does from the source's
//! menu, and one offered on tracks runs on the track that's playing.

use gpui::{App, SharedString, Window};
use rox_library::cue::PLUGIN_PREFIX;
use rox_panel_api::panel::{AppState, Tone, plugin_item};
use rox_panel_api::toast::Toast;
use rox_services::plugin_actions::{self, ActionDecl};
use rox_services::plugins;

const SEP: char = '/';

pub(crate) fn name(plugin: &str, action: &str) -> String {
    format!("{plugin}{SEP}{action}")
}

/// The plugin's id and the action's. A plugin id never holds the separator, so the first one
/// ends it.
pub(crate) fn split(name: &str) -> Option<(&str, &str)> {
    name.split_once(SEP)
        .filter(|(plugin, action)| !plugin.is_empty() && !action.is_empty())
}

fn source_of(plugin: &str) -> String {
    format!("{PLUGIN_PREFIX}{plugin}")
}

fn runs_from_a_button(action: &ActionDecl) -> bool {
    action.offered_on("source") || action.offered_on("track")
}

fn declared(name: &str) -> Option<(String, ActionDecl)> {
    let (plugin, id) = split(name)?;
    let source = source_of(plugin);

    let action = plugin_actions::shown_actions(&source)
        .into_iter()
        .find(|action| action.id == id && runs_from_a_button(action))?;

    Some((source, action))
}

fn shown(plugin: &str, action: &str) -> SharedString {
    rox_i18n::t!(
        "plugin-button-label",
        plugin = plugin.to_string(),
        action = action.to_string()
    )
}

/// What a button holding `name` runs, in words: the plugin's name and the action's label.
/// `None` while the plugin isn't running or doesn't declare the action.
pub(crate) fn label(name: &str) -> Option<SharedString> {
    let (plugin, _) = split(name)?;
    let (_, action) = declared(name)?;

    let plugin = plugins::running_plugins()
        .into_iter()
        .find(|running| running.id == plugin)?;

    Some(shown(&plugin.name, &action.label))
}

/// The actions a button can name: every running plugin's that take the source or a track. One
/// that's gone stays listed, marked missing, so the picker still shows what the button holds.
pub(crate) fn options(current: Option<&str>) -> Vec<(String, SharedString)> {
    let mut options = vec![(
        String::new(),
        rox_i18n::t!("button-editor-plugin-action-none"),
    )];

    let offered: Vec<(String, SharedString)> = plugins::running_plugins()
        .into_iter()
        .flat_map(|plugin| {
            plugin_actions::shown_actions(&source_of(&plugin.id))
                .into_iter()
                .filter(runs_from_a_button)
                .map(move |action| {
                    (
                        name(&plugin.id, &action.id),
                        shown(&plugin.name, &action.label),
                    )
                })
        })
        .collect();

    if let Some(current) = current
        && !offered.iter().any(|(name, _)| name == current)
    {
        options.push((current.to_string(), missing(current)));
    }
    options.extend(offered);

    options
}

pub(crate) fn missing(name: &str) -> SharedString {
    rox_i18n::t!("plugin-button-missing", name = name.to_string())
}

pub(crate) fn run(name: &str, state: &AppState, window: &mut Window, cx: &mut App) {
    // This runs inside the window's own update, where posting to it by handle is refused.
    let Some((source, action)) = declared(name) else {
        Toast::new(Tone::Warn, missing(name)).show(window, cx);
        return;
    };

    if action.offered_on("source") {
        rox_panel_api::plugin_actions::pick(source, action, Vec::new(), window, cx);
        return;
    }

    let playing = state
        .player
        .read(cx)
        .now_playing()
        .and_then(|playing| plugin_item(&playing.key))
        .filter(|(playing, _)| *playing == source);

    match playing {
        Some((_, key)) => {
            rox_panel_api::plugin_actions::pick(source, action, vec![key], window, cx);
        }

        None => {
            let line = rox_i18n::t!("plugin-button-needs-track", action = action.label.clone());
            Toast::new(Tone::Warn, line).show(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_the_plugins_id_then_the_actions() {
        assert_eq!(name("tones", "export"), "tones/export");
        assert_eq!(split("tones/export"), Some(("tones", "export")));
        assert_eq!(split("tones/a/b"), Some(("tones", "a/b")));

        for broken in ["", "tones", "tones/", "/export"] {
            assert_eq!(split(broken), None, "{broken:?}");
        }
    }

    // The manifest check that keeps a plugin's panel to its own actions reads the command by
    // this name and shape.
    #[test]
    fn the_manifest_check_reads_the_command_the_keymap_runs() {
        use rox_plugins::manifest::RUN_PLUGIN_ACTION;

        assert!(crate::keymap::command(RUN_PLUGIN_ACTION).is_some());

        let stored = crate::keymap::with_arg(RUN_PLUGIN_ACTION, &name("tones", "export"));
        assert_eq!(stored, "run_plugin_action:tones/export");
        assert!(crate::keymap::dispatches(&stored));
    }

    #[test]
    fn a_plugin_that_isnt_running_leaves_the_held_action_listed_as_missing() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        assert_eq!(label("gone/export"), None);

        let listed = options(Some("gone/export"));
        assert_eq!(listed[0].0, "");
        assert_eq!(listed[1].0, "gone/export");
        assert!(listed[1].1.contains("gone/export"), "{}", listed[1].1);

        assert_eq!(options(None).len(), 1, "nothing runs in a test");
    }
}
