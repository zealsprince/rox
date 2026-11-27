//! A package's words as rox shows them. A manifest can be 256 KiB of the
//! package's own text, and none of it may hide, reorder or crowd out the
//! words rox puts around it. The scan passes every name, label and line a
//! manifest gives the user through [`plain`] once, so whatever rox draws
//! from a [`Loaded`](crate::Loaded) is already clean. Text that reaches rox
//! by another way, a raw manifest document or a record from an older
//! approval, goes through [`plain`] where it's shown.

use serde_json::Value;

use crate::manifest::{Manifest, misleads};

/// How long a name, a label or an author can run.
pub const NAME_MAX: usize = 64;
pub const VERSION_MAX: usize = 32;
pub const DESCRIPTION_MAX: usize = 1000;

/// `text` with no control or direction characters and at most `max`
/// characters, ending in "..." when it was cut. With `lines` its line
/// breaks stay; otherwise each is a space.
pub fn plain(text: &str, max: usize, lines: bool) -> String {
    let mut out = String::new();

    for (count, c) in text.trim().chars().filter(|c| *c != '\r').enumerate() {
        if count == max {
            out.truncate(out.trim_end().len());
            out.push_str("...");
            break;
        }

        let c = match c {
            '\n' | '\u{2028}' | '\u{2029}' if lines => '\n',
            '\n' | '\t' | '\u{2028}' | '\u{2029}' => ' ',
            c if misleads(c) => continue,
            c => c,
        };
        out.push(c);
    }

    out
}

/// The manifest with everything it shows the user made [`plain`]. Ids,
/// paths, keys and program names are left as written, since rox looks
/// them up.
pub fn manifest(mut manifest: Manifest) -> Manifest {
    let name = |text: &mut String| *text = plain(text, NAME_MAX, false);

    name(&mut manifest.name);
    manifest.version = plain(&manifest.version, VERSION_MAX, false);

    let meta = &mut manifest.meta;
    name(&mut meta.author);
    meta.description = plain(&meta.description, DESCRIPTION_MAX, true);
    meta.version = plain(&meta.version, VERSION_MAX, false);
    name(&mut meta.license);

    let caps = &mut manifest.capabilities;
    if let Some(source) = &mut caps.source {
        name(&mut source.label);
        for action in &mut source.actions {
            name(&mut action.label);
            schema(&mut action.params);
        }
    }
    for panel in &mut caps.panels {
        name(&mut panel.name);
    }
    if let Some(renderer) = &mut caps.renderer {
        name(&mut renderer.label);
    }

    schema(&mut manifest.config_schema);

    manifest
}

/// A settings schema's titles and descriptions, at any depth. Values,
/// defaults and choices are data, and stay as written.
fn schema(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, value) in map.iter_mut() {
                match (key.as_str(), value) {
                    ("title", Value::String(text)) => *text = plain(text, NAME_MAX, false),
                    ("description", Value::String(text)) => {
                        *text = plain(text, DESCRIPTION_MAX, false)
                    }
                    (_, value) => schema(value),
                }
            }
        }

        Value::Array(items) => items.iter_mut().for_each(schema),

        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_cant_hide_or_reorder_what_is_around_it() {
        assert_eq!(
            plain(
                "First.\r\nRuns\u{202e} in\u{0007} a box\u{2028}line",
                100,
                true
            ),
            "First.\nRuns in a box\nline"
        );
        assert_eq!(plain("a\u{2029}b\u{2028}c\td", 100, false), "a b c d");
        assert_eq!(plain("  short  ", NAME_MAX, false), "short");
        assert_eq!(
            plain(&"x".repeat(80), NAME_MAX, false).chars().count(),
            NAME_MAX + 3
        );
    }

    #[test]
    fn a_manifest_is_shown_plain_and_keeps_its_ids() {
        let document = serde_json::json!({
            "id": "bars", "name": "Ba\u{202e}rs", "version": "1\u{2066}", "api": 1,
            "meta": { "author": "a\nb", "description": "One.\nTwo\u{200f}" },
            "entry": { "script": { "path": "draw.py", "interpreter": "python3" } },
            "config_schema": { "type": "object", "properties": {
                "x": { "type": "string", "title": "X\u{202e}", "default": "k\u{202e}" } } },
        });
        let manifest = crate::manifest::parse(&document.to_string()).unwrap();
        let shown = super::manifest(manifest);

        assert_eq!(shown.id, "bars");
        assert_eq!(shown.name, "Bars");
        assert_eq!(shown.version, "1");
        assert_eq!(shown.meta.author, "a b");
        assert_eq!(shown.meta.description, "One.\nTwo");

        let x = &shown.config_schema["properties"]["x"];
        assert_eq!(x["title"], "X");
        assert_eq!(x["default"], "k\u{202e}", "a value is data");
    }
}
