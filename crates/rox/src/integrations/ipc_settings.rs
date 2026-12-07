//! Only the keys in [`KEYS`] are reachable. Credentials, data locations, programs rox runs,
//! the audio device, updates and every approval gate stay out.

use gpui::App;
use serde_json::{Value, json};

use rox_core::settings::declared::{self, Kind, Reach, Val};
use rox_core::settings::{
    self, ChromeSide, ChromeStyle, RatingStyle, ReduceMotion, Settings, Theme,
};
use rox_design::palette;
use rox_ipc::RpcError;

struct Key {
    name: &'static str,
    kind: Kind,
    read: fn(&Settings) -> Val,
    write: fn(&mut Settings, &Val),
    apply: fn(&Val, &mut App),
}

fn languages() -> Vec<&'static str> {
    std::iter::once("system")
        .chain(rox_i18n::LOCALES.iter().map(|locale| locale.id))
        .collect()
}

fn themes() -> Vec<&'static str> {
    vec!["dark", "light", "system"]
}

fn theme_of(name: &str) -> Theme {
    match name {
        "dark" => Theme::Dark,
        "light" => Theme::Light,
        _ => Theme::System,
    }
}

fn theme_name(theme: Theme) -> &'static str {
    match theme {
        Theme::Dark => "dark",
        Theme::Light => "light",
        Theme::System => "system",
    }
}

fn reduce_motions() -> Vec<&'static str> {
    vec!["system", "on", "off"]
}

fn reduce_motion_of(name: &str) -> ReduceMotion {
    match name {
        "on" => ReduceMotion::On,
        "off" => ReduceMotion::Off,
        _ => ReduceMotion::System,
    }
}

fn reduce_motion_name(choice: ReduceMotion) -> &'static str {
    match choice {
        ReduceMotion::System => "system",
        ReduceMotion::On => "on",
        ReduceMotion::Off => "off",
    }
}

fn language_name(saved: Option<&str>) -> &'static str {
    match saved {
        None => "system",
        Some(id) => languages()
            .into_iter()
            .find(|known| *known == id)
            .unwrap_or_else(rox_i18n::locale),
    }
}

fn rebuild_menu(cx: &mut App) {
    crate::workspace::native_menu::rebuild(cx);
}

static KEYS: &[Key] = &[
    Key {
        name: "language",
        kind: Kind::Choice(languages),
        read: |s| Val::Choice(language_name(s.language.as_deref())),
        write: |s, v| {
            s.language = match v.choice() {
                "system" => None,
                id => Some(id.to_string()),
            }
        },
        apply: |v, cx| {
            let language = match v.choice() {
                "system" => None,
                id => Some(id),
            };
            settings::set_language(language, cx);
        },
    },
    Key {
        name: "theme",
        kind: Kind::Choice(themes),
        read: |s| Val::Choice(theme_name(s.theme)),
        write: |s, v| s.theme = theme_of(v.choice()),
        apply: |v, cx| settings::set_theme(theme_of(v.choice()), cx),
    },
    Key {
        name: "reduce_motion",
        kind: Kind::Choice(reduce_motions),
        read: |s| Val::Choice(reduce_motion_name(s.reduce_motion)),
        write: |s, v| s.reduce_motion = reduce_motion_of(v.choice()),
        apply: |v, cx| settings::set_reduce_motion(reduce_motion_of(v.choice()), cx),
    },
    Key {
        name: "menubar_tasks",
        kind: Kind::Bool,
        read: |s| Val::Bool(s.look.bundle.appearance.menubar_buttons.tasks),
        write: |s, v| s.look.bundle.appearance.menubar_buttons.tasks = v.on(),
        apply: |v, cx| {
            let mut buttons = settings::menubar_buttons();
            buttons.tasks = v.on();
            settings::set_menubar_buttons(buttons, cx);
        },
    },
    Key {
        name: "menubar_sleep",
        kind: Kind::Bool,
        read: |s| Val::Bool(s.look.bundle.appearance.menubar_buttons.sleep),
        write: |s, v| s.look.bundle.appearance.menubar_buttons.sleep = v.on(),
        apply: |v, cx| {
            let mut buttons = settings::menubar_buttons();
            buttons.sleep = v.on();
            settings::set_menubar_buttons(buttons, cx);
        },
    },
    Key {
        name: "menubar_rescan",
        kind: Kind::Bool,
        read: |s| Val::Bool(s.look.bundle.appearance.menubar_buttons.rescan),
        write: |s, v| s.look.bundle.appearance.menubar_buttons.rescan = v.on(),
        apply: |v, cx| {
            let mut buttons = settings::menubar_buttons();
            buttons.rescan = v.on();
            settings::set_menubar_buttons(buttons, cx);
        },
    },
    Key {
        name: "chrome_style",
        kind: Kind::Choice(|| vec!["icons", "traffic"]),
        read: |s| {
            Val::Choice(match s.look.bundle.appearance.chrome_style {
                ChromeStyle::Icons => "icons",
                ChromeStyle::Traffic => "traffic",
            })
        },
        write: |s, v| {
            s.look.bundle.appearance.chrome_style = match v.choice() {
                "traffic" => ChromeStyle::Traffic,
                _ => ChromeStyle::Icons,
            }
        },
        apply: |v, cx| {
            settings::set_chrome_style(match v.choice() {
                "traffic" => ChromeStyle::Traffic,
                _ => ChromeStyle::Icons,
            });
            crate::workspace::refresh_all_windows(cx);
        },
    },
    Key {
        name: "chrome_side",
        kind: Kind::Choice(|| vec!["left", "right"]),
        read: |s| {
            Val::Choice(match s.look.bundle.appearance.chrome_side {
                ChromeSide::Left => "left",
                ChromeSide::Right => "right",
            })
        },
        write: |s, v| {
            s.look.bundle.appearance.chrome_side = match v.choice() {
                "left" => ChromeSide::Left,
                _ => ChromeSide::Right,
            }
        },
        apply: |v, cx| {
            settings::set_chrome_side(match v.choice() {
                "left" => ChromeSide::Left,
                _ => ChromeSide::Right,
            });
            crate::workspace::refresh_all_windows(cx);
        },
    },
    Key {
        name: "art_theming",
        kind: Kind::Bool,
        read: |s| Val::Bool(s.look.bundle.appearance.art_theming),
        write: |s, v| s.look.bundle.appearance.art_theming = v.on(),
        apply: |v, cx| {
            palette::set_art_theming(v.on(), cx);
            rebuild_menu(cx);
        },
    },
    Key {
        name: "rating_style",
        kind: Kind::Choice(|| vec!["stars", "numeric"]),
        read: |s| {
            Val::Choice(match s.look.bundle.appearance.rating_style {
                RatingStyle::Stars => "stars",
                RatingStyle::Numeric => "numeric",
            })
        },
        write: |s, v| {
            s.look.bundle.appearance.rating_style = match v.choice() {
                "numeric" => RatingStyle::Numeric,
                _ => RatingStyle::Stars,
            }
        },
        apply: |v, cx| {
            let style = match v.choice() {
                "numeric" => RatingStyle::Numeric,
                _ => RatingStyle::Stars,
            };
            settings::set_rating_style(style, cx);
        },
    },
    Key {
        name: "rating_dots",
        kind: Kind::Bool,
        read: |s| Val::Bool(s.look.bundle.appearance.rating_dots),
        write: |s, v| s.look.bundle.appearance.rating_dots = v.on(),
        apply: |v, cx| settings::set_rating_dots(v.on(), cx),
    },
    Key {
        name: "app_font_size",
        kind: Kind::Number {
            min: palette::FONT_SIZE_MIN as f64,
            max: palette::FONT_SIZE_MAX as f64,
        },
        read: |s| Val::Number(s.app_font_size as f64),
        write: |s, v| s.app_font_size = v.number() as f32,
        apply: |v, cx| {
            palette::set_app_font_size(v.number() as f32, cx);
            // The palette repaints through each window's handle, which misses a window mid-update.
            cx.refresh_windows();
        },
    },
    Key {
        name: "track_notifications",
        kind: Kind::Bool,
        read: |s| Val::Bool(s.track_notifications),
        write: |s, v| s.track_notifications = v.on(),
        apply: |v, cx| {
            settings::set_track_notifications(v.on());
            crate::integrations::notifications::sync(cx);
            cx.refresh_windows();
        },
    },
    Key {
        name: "check_updates",
        kind: Kind::Bool,
        read: |s| Val::Bool(s.check_updates),
        write: |s, v| s.check_updates = v.on(),
        apply: |_, _| {},
    },
];

impl Reach for Key {
    fn name(&self) -> &'static str {
        self.name
    }

    fn kind(&self) -> Kind {
        self.kind
    }

    fn read(&self, settings: &Settings) -> Val {
        (self.read)(settings)
    }

    fn write(&self, settings: &mut Settings, value: &Val) {
        (self.write)(settings, value)
    }

    fn set(&'static self, value: Val, cx: &mut App) {
        let stored = value.clone();
        Settings::update(move |s| (self.write)(s, &stored));
        (self.apply)(&value, cx);
    }
}

/// The table above, then the declared settings marked for the socket.
fn rows() -> impl Iterator<Item = &'static dyn Reach> {
    KEYS.iter()
        .map(|key| key as &dyn Reach)
        .chain(declared::socket())
}

fn key_named(name: &str) -> Result<&'static dyn Reach, RpcError> {
    rows().find(|row| row.name() == name).ok_or_else(|| {
        RpcError::invalid_params(format!(
            "no setting {name:?} can be read or set here; settings.list names the ones that can"
        ))
    })
}

fn key_param(params: &Value) -> Result<&'static dyn Reach, RpcError> {
    let name = params
        .get("key")
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::invalid_params("takes {\"key\": a name from settings.list}"))?;

    key_named(name)
}

pub fn list() -> Value {
    let saved = Settings::load();
    let keys: Vec<Value> = rows()
        .map(|key| {
            let mut row = key.kind().describe();
            row["key"] = json!(key.name());
            row["value"] = key.read(&saved).json();
            row
        })
        .collect();

    json!({ "settings": keys })
}

pub fn get(params: &Value) -> Result<Value, RpcError> {
    let key = key_param(params)?;

    Ok(json!({ "key": key.name(), "value": key.read(&Settings::load()).json() }))
}

pub fn set(params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let key = key_param(params)?;
    let given = params
        .get("value")
        .ok_or_else(|| RpcError::invalid_params("takes {\"key\", \"value\"}"))?;
    let value = key
        .kind()
        .parse(given)
        .map_err(|why| RpcError::invalid_params(format!("{} {why}", key.name())))?;

    let shown = value.json();
    key.set(value, cx);

    Ok(json!({ "key": key.name(), "value": shown }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(kind: &Kind) -> Vec<Val> {
        match kind {
            Kind::Bool => vec![Val::Bool(true), Val::Bool(false)],
            Kind::Choice(names) => names().into_iter().map(Val::Choice).collect(),
            Kind::Number { min, max } => vec![
                Val::Number(*min),
                Val::Number(*max),
                Val::Number((min + max) / 2.0),
            ],
        }
    }

    #[test]
    fn every_key_reads_back_what_was_set() {
        let mut store = Settings::default();

        for key in rows() {
            for value in samples(&key.kind()) {
                let parsed = key.kind().parse(&value.json());
                let parsed = parsed.unwrap_or_else(|why| panic!("{}: {why}", key.name()));
                key.write(&mut store, &parsed);
                assert_eq!(key.read(&store), value, "{}", key.name());
            }
        }
    }

    #[test]
    fn an_unknown_key_is_refused() {
        for name in ["nope", "broadcast.password", "plugins_enabled", ""] {
            let err = key_named(name).err().expect(name);
            assert_eq!(err.code, -32602);
        }
        assert!(key_param(&json!({})).is_err());
        assert!(key_param(&json!({ "key": 3 })).is_err());
    }

    #[test]
    fn a_value_of_the_wrong_type_is_refused() {
        let kind = |name: &str| key_named(name).unwrap().kind();

        assert!(kind("design_mode").parse(&json!("true")).is_err());
        assert!(kind("design_mode").parse(&json!(1)).is_err());
        assert!(kind("theme").parse(&json!("purple")).is_err());
        assert!(kind("theme").parse(&json!(true)).is_err());
        assert!(kind("language").parse(&json!("xx-XX")).is_err());
        assert!(kind("app_font_size").parse(&json!("16")).is_err());
        assert!(kind("app_font_size").parse(&json!(4)).is_err());
        assert!(kind("app_font_size").parse(&json!(400)).is_err());

        assert_eq!(kind("language").parse(&json!("de")), Ok(Val::Choice("de")));
        assert_eq!(
            kind("app_font_size").parse(&json!(14)),
            Ok(Val::Number(14.0))
        );
    }

    #[test]
    fn no_key_names_a_secret_or_a_gate() {
        for key in rows().map(|row| row.name()) {
            for word in [
                "password",
                "token",
                "secret",
                "session",
                "account",
                "api",
                "key",
                "approv",
                "plugin",
                "shader",
                "mcp",
                "ai_",
                "device",
                "exclusive",
                "output",
                "folder",
                "root",
                "dir",
                "path",
                "download",
            ] {
                assert!(!key.contains(word), "{key} names {word}");
            }
        }
    }

    #[test]
    fn names_are_unique_and_snake_case() {
        let mut seen = std::collections::HashSet::new();

        // The declared rows chain after the table, so a declared name can't hide a hand one.
        for key in rows().map(|row| row.name()) {
            assert!(seen.insert(key), "{key} twice");
            assert!(
                key.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "{key}"
            );
        }
    }
}
