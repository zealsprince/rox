//! Tags, stream titles, plugin names and file names reach rox ctl's text output from outside, and
//! a terminal acts on what it's sent: an escape sequence in a tag could retitle the window,
//! recolour the screen or rewrite earlier lines. `--json` output is left alone: it promises the
//! answer as sent, and JSON escapes every C0 control.

use serde_json::Value;

/// What a line of text output may hold: no control character but the line break rox ctl's own
/// format puts there, and none of the invisible marks that reorder or hide text. The same set as
/// `rox_package::text::misleads`, kept here so rox-cli doesn't pull in zip and image.
pub fn terminal_safe(text: &str) -> String {
    text.chars()
        .filter_map(|c| match c {
            '\n' => Some(c),
            _ if c.is_control() => Some(' '),
            '\u{2028}' | '\u{2029}' => Some(' '),
            '\u{061C}' | '\u{200B}' | '\u{200E}' | '\u{200F}' | '\u{FEFF}' => None,
            '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' => None,
            _ => Some(c),
        })
        .collect()
}

/// Flattens every string in an answer onto one line before a printer formats it, so a break in
/// a tag can't pass for another line of output. Lyrics and multi-value tags keep their breaks,
/// since their printers lay those out.
pub fn one_line_strings(value: &mut Value) {
    walk(value, None, None);
}

fn walk(value: &mut Value, parent: Option<&str>, key: Option<&str>) {
    match value {
        Value::String(text) => {
            let keeps_lines = matches!(
                (parent, key),
                (Some("lyrics"), Some("text")) | (Some("tags"), Some("value"))
            );
            if !keeps_lines {
                *text = text.replace(['\n', '\r'], " ");
            }
        }

        // An item stands where its array does, so a tag's fields still sit under "tags".
        Value::Array(items) => {
            for item in items {
                walk(item, parent, key);
            }
        }

        Value::Object(fields) => {
            for (name, field) in fields.iter_mut() {
                walk(field, key, Some(name));
            }
        }

        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn no_escape_sequence_reaches_the_terminal() {
        assert_eq!(terminal_safe("CTRL\u{1b}]0;owned\u{7}"), "CTRL ]0;owned ");
        assert_eq!(terminal_safe("C1\u{9b}31m and NUL\0"), "C1 31m and NUL ");
        assert_eq!(terminal_safe("cr\rover\ttab"), "cr over tab");
        assert_eq!(
            terminal_safe("right\u{202E}gnp.exe\u{2028}x"),
            "rightgnp.exe x"
        );
        assert_eq!(
            terminal_safe("title  Gen\nnext line\n"),
            "title  Gen\nnext line\n"
        );
    }

    #[test]
    fn a_break_in_a_tag_is_flattened_and_layout_breaks_stay() {
        let mut answer = json!({
            "title": "One\nFAKE  line",
            "tracks": [{ "artist": "A\r\nB" }],
            "tags": [{ "key": "ARTIST", "value": "A\nB" }],
            "lyrics": { "text": "first\nsecond", "source": "x\ny" },
        });
        one_line_strings(&mut answer);

        assert_eq!(answer["title"], "One FAKE  line");
        assert_eq!(answer["tracks"][0]["artist"], "A  B");
        assert_eq!(answer["tags"][0]["value"], "A\nB");
        assert_eq!(answer["lyrics"]["text"], "first\nsecond");
        assert_eq!(answer["lyrics"]["source"], "x y");
    }
}
