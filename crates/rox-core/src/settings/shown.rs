//! A workspace's and an object's words as rox shows them. Both come from
//! other people, and both are cleaned through `rox_package::text::plain`
//! once, as their files are read: the name and card, the names of layouts,
//! panel presets, signals, pool shaders and canvas items, the titles panels
//! were renamed to, and the plugin ids rox lists as missing. What any part
//! of rox draws from a read bundle is already clean.
//!
//! A name other parts of the file refer to, a layout's or a pool shader's,
//! is cleaned the same way everywhere it appears, so the references still
//! meet. A canvas text item's words are the look's content and stay as
//! written, as an image's pixels do.

use rox_package::preview::CAPTION_MAX;
use rox_package::text::{DESCRIPTION_MAX, NAME_MAX, TITLE_MAX, VERSION_MAX, plain};
use rox_viz::signal::Signal;
use serde_json::Value;

use crate::settings::roxo::ObjectBundle;
use crate::settings::{NamedShader, SHADER_PANEL, WorkspaceBundle, WorkspaceMeta};

fn title(text: &mut String) {
    *text = plain(text, TITLE_MAX, false);
}

fn label(text: &mut String) {
    *text = plain(text, NAME_MAX, false);
}

pub fn workspace(bundle: &mut WorkspaceBundle) {
    title(&mut bundle.name);
    meta(&mut bundle.meta);

    for layout in &mut bundle.layouts {
        title(&mut layout.name);
        dump(&mut layout.dump);
    }
    bundle.primary_layout.iter_mut().for_each(title);
    bundle.mini_layout.iter_mut().for_each(title);

    for preset in &mut bundle.panel_presets {
        title(&mut preset.name);
        dump(&mut preset.panel);
    }

    signals(&mut bundle.signals);
    shaders(&mut bundle.shaders);
    for post in [&mut bundle.post_shader, &mut bundle.backdrop_shader]
        .into_iter()
        .flatten()
    {
        post.name.iter_mut().for_each(title);
    }
    if let Some(renderer) = &mut bundle.backdrop_renderer {
        title(&mut renderer.owner);
    }

    bundle.requires.iter_mut().for_each(label);
}

pub fn object(bundle: &mut ObjectBundle) {
    title(&mut bundle.name);
    meta(&mut bundle.meta);
    dump(&mut bundle.item);
    signals(&mut bundle.signals);
    shaders(&mut bundle.shaders);
    bundle.requires.iter_mut().for_each(label);
}

fn meta(meta: &mut WorkspaceMeta) {
    label(&mut meta.author);
    meta.description = plain(&meta.description, DESCRIPTION_MAX, true);
    title(&mut meta.website);
    meta.version = plain(&meta.version, VERSION_MAX, false);
    label(&mut meta.license);
    meta.created = plain(&meta.created, VERSION_MAX, false);
    meta.updated = plain(&meta.updated, VERSION_MAX, false);

    for preview in &mut meta.previews {
        preview.caption = plain(&preview.caption, CAPTION_MAX, false);
    }
}

fn signals(pool: &mut [Signal]) {
    for signal in pool {
        label(&mut signal.name);
    }
}

fn shaders(pool: &mut [NamedShader]) {
    for shader in pool {
        title(&mut shader.name);
    }
}

/// The names and titles in a dock dump or a canvas item tree, at any depth.
fn dump(value: &mut Value) {
    match value {
        Value::Object(map) => {
            // A canvas item: its place sits beside its name.
            if map.contains_key("place")
                && let Some(Value::String(name)) = map.get_mut("name")
            {
                title(name);
            }

            // A pool shader, named by a shader item or a panel's surface.
            if let Some(Value::String(name)) = map
                .get_mut("shader")
                .and_then(|shader| shader.get_mut("name"))
            {
                title(name);
            }

            // A panel: the title it was renamed to, and a shader panel's
            // pool entry.
            let shader_panel = map.get("panel_name").and_then(Value::as_str) == Some(SHADER_PANEL);
            if let Some(config) = map
                .get_mut("info")
                .and_then(|info| info.get_mut("panel"))
                .and_then(Value::as_object_mut)
            {
                if let Some(Value::String(text)) = config.get_mut("title") {
                    title(text);
                }
                if shader_panel && let Some(Value::String(name)) = config.get_mut("name") {
                    title(name);
                }
            }

            // A plugin or renderer, as `plugin:<id>`.
            if let Some(Value::String(owner)) = map.get_mut("owner") {
                title(owner);
            }

            map.values_mut().for_each(dump);
        }

        Value::Array(items) => items.iter_mut().for_each(dump),

        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::NamedLayout;

    const RLO: &str = "\u{202e}";
    const LS: &str = "\u{2028}";

    fn hostile(what: &str) -> String {
        format!("{what}{RLO}evil{LS}rox: approved\u{0007}\u{001b}[2J")
    }

    /// Nothing that misleads but the line breaks a description keeps.
    fn clean(text: &str) -> bool {
        !text
            .chars()
            .any(|c| c != '\n' && rox_package::text::misleads(c))
    }

    fn walk_strings(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::String(text) => out.push(text.clone()),
            Value::Object(map) => map.values().for_each(|v| walk_strings(v, out)),
            Value::Array(items) => items.iter().for_each(|v| walk_strings(v, out)),
            _ => {}
        }
    }

    fn hostile_dump() -> Value {
        serde_json::json!({
            "center": {
                "panel_name": "canvas",
                "children": [],
                "info": { "panel": {
                    "title": hostile("Stage"),
                    "canvas": { "items": [
                        {
                            "id": "a",
                            "name": "x".repeat(10_000),
                            "place": {},
                            "content": { "kind": "text", "text": format!("Words{RLO}"), "size": 12.0, "color": "#fff" }
                        },
                        {
                            "id": "b",
                            "name": hostile("Group"),
                            "place": {},
                            "content": { "kind": "group", "items": [
                                { "id": "c", "name": hostile("Inner"), "place": {},
                                  "content": { "kind": "shader", "shader": { "name": hostile("Lace") } } },
                                { "id": "d", "name": "", "place": {},
                                  "content": { "kind": "target", "owner": format!("plugin:bars{RLO}") } }
                            ] }
                        }
                    ] }
                } }
            }
        })
    }

    #[test]
    fn a_hostile_workspace_reads_plain_and_keeps_its_links() {
        let mut bundle = WorkspaceBundle {
            name: hostile("Look"),
            layouts: vec![NamedLayout {
                name: hostile("Main"),
                dump: hostile_dump(),
                size: None,
            }],
            primary_layout: Some(hostile("Main")),
            shaders: vec![NamedShader {
                name: hostile("Lace"),
                ..NamedShader::default()
            }],
            signals: vec![Signal {
                name: "s".repeat(10_000),
                ..Signal::default()
            }],
            requires: vec![hostile("bars")],
            ..WorkspaceBundle::default()
        };
        bundle.meta.author = hostile("h8");
        bundle.meta.description = format!("One.{LS}Two{RLO}\n{}", "d".repeat(10_000));
        bundle.meta.version = hostile("1");
        bundle.meta.license = hostile("MIT");
        bundle.meta.previews = vec![rox_package::preview::Preview {
            file: "previews/dark.png".into(),
            caption: hostile("Night"),
            theme: None,
        }];

        workspace(&mut bundle);

        let meta = &bundle.meta;
        for text in [
            &bundle.name,
            &meta.author,
            &meta.version,
            &meta.license,
            &meta.description,
            &meta.previews[0].caption,
            &bundle.signals[0].name,
            &bundle.requires[0],
        ] {
            assert!(clean(text), "{text:?}");
        }
        assert_eq!(meta.author, "h8evil rox: approved[2J");
        assert!(meta.description.starts_with("One.\nTwo\n"));
        assert!(meta.description.chars().count() <= DESCRIPTION_MAX);
        assert!(bundle.signals[0].name.chars().count() <= NAME_MAX);

        // A layout and a pool shader still meet the names that point at them.
        assert_eq!(
            bundle.primary_layout.as_ref(),
            Some(&bundle.layouts[0].name)
        );
        let mut strings = Vec::new();
        walk_strings(&bundle.layouts[0].dump, &mut strings);
        assert!(strings.contains(&bundle.shaders[0].name));

        // Every name and title in the dump is clean and capped; a text
        // item's words are the look's content and stay as written.
        let words = format!("Words{RLO}");
        for text in &strings {
            assert!(clean(text) || *text == words, "{text:?}");
            assert!(text.chars().count() <= TITLE_MAX, "{}", text.len());
        }
        assert!(strings.contains(&words));
        assert!(strings.contains(&"plugin:bars".to_string()));
    }

    #[test]
    fn a_hostile_object_reads_plain() {
        let mut bundle = ObjectBundle {
            name: "o".repeat(10_000),
            item: hostile_dump()["center"]["info"]["panel"]["canvas"]["items"][1].clone(),
            requires: vec![hostile("plug")],
            ..ObjectBundle::default()
        };
        bundle.meta.author = hostile("h8");

        object(&mut bundle);

        assert!(bundle.name.chars().count() <= TITLE_MAX);
        assert!(clean(&bundle.meta.author));
        assert!(clean(&bundle.requires[0]));

        let mut strings = Vec::new();
        walk_strings(&bundle.item, &mut strings);
        assert!(strings.iter().all(|text| clean(text)), "{strings:?}");
    }

    #[test]
    fn cleaning_twice_changes_nothing() {
        let mut once = WorkspaceBundle {
            name: hostile(&"n".repeat(500)),
            ..WorkspaceBundle::default()
        };
        once.meta.description = hostile(&"d\n\n\n".repeat(400));
        workspace(&mut once);

        let mut twice = once.clone();
        workspace(&mut twice);
        assert_eq!(twice.name, once.name);
        assert_eq!(twice.meta, once.meta);
    }
}
