//! Every option in a panel's own menu also has a row in that panel's settings. A menu can't be
//! built without the running app, so this reads the panels' source.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Menu options with no settings row, as panel, name and why.
const MENU_ONLY: &[(&str, &str, &str)] = &[
    ("canvas", "menu", "closes the open menu"),
    (
        "canvas",
        "visibility_submenu",
        "edits the selected item, which has its own inspector",
    ),
    ("canvas", "locked", "an item's, in the canvas's item list"),
    ("canvas", "visible", "an item's, in the canvas's item list"),
    (
        "drawer",
        "toggle_pin",
        "holds the drawer open for now and isn't saved",
    ),
    (
        "library",
        "set_all_collapsed",
        "folds the headings on screen, once",
    ),
    (
        "lyrics",
        "dropdown_menu",
        "marks the playing song as one without lyrics",
    ),
    ("navigation", "pin_item", "adds the row's playlist or view"),
    (
        "playlists",
        "move_item",
        "moves a playlist to another folder",
    ),
    (
        "renderer",
        "renderer_menu",
        "the Source page has the same picker, under `choose`",
    ),
    ("transport/playback", "shuffle_menu", "the player's setting"),
    (
        "transport/playback",
        "crossfade_menu",
        "the player's setting",
    ),
    ("transport/playback", "speed_menu", "the player's setting"),
    ("transport/playback", "pitch_rows", "the player's setting"),
];

/// Helpers that draw a tick for a caller, which the caller's own writes cover.
const TICK_HELPERS: &[&str] = &["toggle_item", "disc_pick_row"];

struct Function {
    name: String,
    signature: String,
    body: String,
    in_settings: bool,
}

impl Function {
    fn builds_a_menu(&self) -> bool {
        self.signature.contains("PopupMenu") && !self.in_settings
    }

    fn ticks(&self) -> bool {
        self.body.contains("check_row(") || self.body.contains(".checked(")
    }
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a readable folder") {
        let path = entry.expect("a readable entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") && !path.ends_with("tests.rs") {
            out.push(path);
        }
    }
}

/// The source of each panel, its submodules included. Transport's submodules are panels of their
/// own.
fn panels() -> BTreeMap<String, String> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut out: BTreeMap<String, String> = BTreeMap::new();

    for dir in ["rox-panels/src", "rox/src/panels"] {
        let dir = crates.join(dir);
        let mut files = Vec::new();
        rust_files(&dir, &mut files);
        files.sort();

        for file in files {
            let source = std::fs::read_to_string(&file).expect("a readable source file");
            let code: Vec<&str> = source
                .lines()
                .take_while(|line| *line != "#[cfg(test)]")
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect();

            let relative = file.strip_prefix(&dir).expect("a file under its folder");
            let parts: Vec<String> = relative
                .with_extension("")
                .iter()
                .map(|part| part.to_string_lossy().into_owned())
                .collect();
            let panel = match parts.as_slice() {
                [first, second, ..] if first == "transport" => format!("{first}/{second}"),
                _ => parts[0].clone(),
            };

            let whole = out.entry(panel).or_default();
            whole.push_str(&code.join("\n"));
            whole.push('\n');
        }
    }

    out
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// rustfmt puts an item's closing brace on a line of its own, at the item's indent.
fn end_of(lines: &[&str], start: usize) -> usize {
    let close = format!("{}}}", " ".repeat(indent(lines[start])));

    lines[start..]
        .iter()
        .position(|line| *line == close)
        .map_or(lines.len(), |at| start + at + 1)
}

fn name_after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    let rest = &text[text.find(marker)? + marker.len()..];
    let end = rest
        .find(|c: char| !c.is_alphanumeric() && c != '_')
        .unwrap_or(rest.len());

    (end > 0).then(|| &rest[..end])
}

/// Its functions, and the source of its settings impl.
fn read(source: &str) -> (Vec<Function>, String) {
    let lines: Vec<&str> = source.lines().collect();
    let mut functions = Vec::new();
    let mut settings = String::new();
    let mut settings_until = 0;

    for (at, line) in lines.iter().enumerate() {
        if line.starts_with("impl") && line.contains("PanelSettings for ") {
            settings_until = end_of(&lines, at);
            settings.push_str(&lines[at..settings_until].join("\n"));
        }

        let head = line.trim_start();
        let declares = head.starts_with("fn ") || head.starts_with("pub") && head.contains(" fn ");
        let Some(name) = name_after(line, "fn ").filter(|_| declares) else {
            continue;
        };

        let text = lines[at..end_of(&lines, at)].join("\n");
        let Some(brace) = text.find('{') else {
            continue;
        };
        functions.push(Function {
            name: name.into(),
            signature: text[..brace].into(),
            body: text[brace..].into(),
            in_settings: at < settings_until,
        });
    }

    (functions, settings)
}

fn words(text: &str) -> BTreeSet<&str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
        .collect()
}

/// The settings impl with every function it reaches, so a page split into helpers counts whole.
fn settings_text(functions: &[Function], settings: &str) -> String {
    let mut text = settings.to_string();
    let mut taken = BTreeSet::new();

    loop {
        let known = words(&text);
        let found: Vec<usize> = functions
            .iter()
            .enumerate()
            .filter(|(at, f)| {
                !taken.contains(at)
                    && !f.in_settings
                    && !f.builds_a_menu()
                    && !["new", "render", "body", "dump"].contains(&f.name.as_str())
                    && known.contains(f.name.as_str())
            })
            .map(|(at, _)| at)
            .collect();
        if found.is_empty() {
            return text;
        }

        for at in found {
            taken.insert(at);
            text.push_str(&functions[at].body);
        }
    }
}

/// The fields a body assigns, as `this.config.caps = ..` gives `caps`.
fn assigned(body: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();

    for (at, _) in body.match_indices(" = ") {
        let target = body[..at]
            .rsplit(|c: char| c.is_whitespace() || "({|".contains(c))
            .next()
            .unwrap_or_default();
        if let Some((_, field)) = target.rsplit_once('.') {
            out.insert(field.to_string());
        }
    }

    out
}

/// The panel methods a menu calls that change something, by the names rox gives them.
fn setters(body: &str) -> BTreeSet<String> {
    ["set_", "toggle_", "flip_", "cycle_"]
        .iter()
        .flat_map(|prefix| {
            let call = format!("this.{prefix}");
            body.match_indices(&call)
                .filter_map(|(at, _)| name_after(&body[at..], "this."))
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The consts a menu makes its rows from, as `for field in METADATA_FIELDS`.
fn tables(body: &str) -> BTreeSet<String> {
    body.match_indices(" in ")
        .filter_map(|(at, _)| name_after(&body[at..], " in "))
        .filter(|name| name.len() > 1 && !name.contains(|c: char| c.is_lowercase()))
        .map(str::to_string)
        .collect()
}

fn is_menu_only(panel: &str, name: &str) -> bool {
    MENU_ONLY
        .iter()
        .any(|(on, what, _)| *on == panel && *what == name)
}

/// Whether the settings reach what `setter` changes, by calling it or by its field.
fn covers(settings: &BTreeSet<&str>, functions: &[Function], setter: &str) -> bool {
    settings.contains(setter)
        || functions
            .iter()
            .filter(|f| f.name == setter)
            .flat_map(|f| {
                let fields = f
                    .body
                    .match_indices("self.config.")
                    .filter_map(|(at, _)| name_after(&f.body[at..], "self.config."))
                    .map(str::to_string);
                fields.chain(assigned(&f.body)).collect::<Vec<_>>()
            })
            .any(|field| settings.contains(field.as_str()))
}

fn gaps(panel: &str, source: &str) -> Vec<String> {
    let (functions, settings) = read(source);
    if settings.is_empty() {
        return Vec::new();
    }

    let text = settings_text(&functions, &settings);
    let settings = words(&text);
    let mut out = Vec::new();

    for menu in functions.iter().filter(|f| f.builds_a_menu()) {
        let fields = assigned(&menu.body);
        let setters = setters(&menu.body);
        let tables = tables(&menu.body);

        let traced = !fields.is_empty() || !setters.is_empty() || !tables.is_empty();
        if menu.ticks()
            && !traced
            && !TICK_HELPERS.contains(&menu.name.as_str())
            && !is_menu_only(panel, &menu.name)
        {
            out.push(format!(
                "{panel}: {} ticks a row, but what it changes can't be found",
                menu.name
            ));
        }

        let missing = fields
            .iter()
            .filter(|field| !settings.contains(field.as_str()))
            .chain(
                setters
                    .iter()
                    .filter(|setter| !covers(&settings, &functions, setter)),
            );
        for name in missing {
            if !is_menu_only(panel, name) {
                out.push(format!("{panel}: {} changes `{name}`", menu.name));
            }
        }
    }

    out
}

#[test]
fn every_menu_option_has_a_settings_row() {
    let gaps: Vec<String> = panels()
        .iter()
        .flat_map(|(panel, source)| gaps(panel, source))
        .collect();

    assert!(
        gaps.is_empty(),
        "these menu options have no row in their panel's settings. Add the row, or list the \
         option in MENU_ONLY with the reason:\n  {}",
        gaps.join("\n  ")
    );
}

#[test]
fn every_exception_is_still_needed() {
    let panels = panels();

    for (panel, name, _) in MENU_ONLY {
        let source = panels
            .get(*panel)
            .unwrap_or_else(|| panic!("MENU_ONLY names {panel}, which is gone"));
        assert!(
            words(source).contains(name),
            "MENU_ONLY lists {name} on {panel}, which is gone"
        );
    }
}

#[test]
fn the_reader_finds_the_panels_it_checks() {
    let checked: Vec<String> = panels()
        .iter()
        .filter(|(_, source)| {
            let (functions, settings) = read(source);
            !settings.is_empty() && functions.iter().any(|f| f.builds_a_menu() && f.ticks())
        })
        .map(|(panel, _)| panel.clone())
        .collect();

    for panel in ["library", "grid", "group", "lyrics", "spectrum", "vu"] {
        assert!(
            checked.iter().any(|name| name == panel),
            "{panel} isn't read"
        );
    }
}

#[test]
fn a_menu_option_without_a_row_is_reported() {
    let source = "\
impl PanelSettings for Demo {
    fn behavior_section(&mut self) -> Vec<Section> {
        rows.keyed(\"demo-caps\", toggle(self.config.caps))
    }
}

impl Demo {
    fn config_menu(&self, menu: PopupMenu) -> PopupMenu {
        menu.item(check_row(\"caps\", |this| this.config.caps, |this| {
            this.config.caps = !this.config.caps;
        }))
        .item(check_row(\"grid\", |this| this.config.grid, |this| {
            this.config.grid = !this.config.grid;
        }))
    }
}
";

    assert_eq!(
        gaps("demo", source),
        ["demo: config_menu changes `grid`".to_string()]
    );
}
