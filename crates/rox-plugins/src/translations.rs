//! A package's own text in the languages it carries, from the manifest's `translations`.
//!
//! Only descriptive text is translated: a renderer setting's title and its choices' labels, an
//! action's label, and the titles and descriptions of config and action fields. Identity never
//! is, and neither is a config field that names a folder the consent card shows. A translation
//! that breaks the rule its plain string is held to is left out with a reason in
//! [`Translations::left_out`], and the package still loads. The plain strings are the fallback.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::manifest::Manifest;

pub const TAG_MAX: usize = 35;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Translated(Vec<(String, String)>);

impl Translated {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|(tag, text)| (tag.as_str(), text.as_str()))
    }

    pub fn get(&self, tag: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(held, _)| held.eq_ignore_ascii_case(tag))
            .map(|(_, text)| text.as_str())
    }

    pub fn shown<'a>(&'a self, plain: &'a str, locale: &str) -> &'a str {
        fallbacks(locale)
            .find_map(|tag| self.get(tag))
            .unwrap_or(plain)
    }

    fn set(&mut self, tag: &str, text: &str) {
        self.0.push((tag.to_string(), text.to_string()));
    }

    pub(crate) fn clean(&mut self, clean: impl Fn(&str) -> String) {
        for (_, text) in &mut self.0 {
            *text = clean(text);
        }
        self.0.retain(|(_, text)| !text.is_empty());
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldText {
    pub title: Translated,
    pub description: Translated,
}

impl FieldText {
    pub fn is_empty(&self) -> bool {
        self.title.is_empty() && self.description.is_empty()
    }

    pub(crate) fn clean(
        &mut self,
        title: impl Fn(&str) -> String,
        description: impl Fn(&str) -> String,
    ) {
        self.title.clean(title);
        self.description.clean(description);
    }

    pub fn apply(&self, property: &mut Value, locale: &str) {
        let Value::Object(property) = property else {
            return;
        };

        for (key, texts) in [("title", &self.title), ("description", &self.description)] {
            let plain = property
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default();
            let shown = texts.shown(plain, locale);
            if shown != plain {
                property.insert(key.into(), Value::from(shown));
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Translations {
    pub languages: Vec<String>,
    pub config: BTreeMap<String, FieldText>,
    pub left_out: Vec<String>,
}

/// The exact tag, then its language alone. rox's own fallback to its source language isn't
/// followed: a package's plain strings are its source.
pub fn fallbacks(locale: &str) -> impl Iterator<Item = &str> {
    let language = locale.split('-').next().unwrap_or(locale);

    std::iter::once(locale).chain((language != locale).then_some(language))
}

pub fn valid_tag(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or_default();

    tag.len() <= TAG_MAX
        && (2..=3).contains(&language.len())
        && language.bytes().all(|b| b.is_ascii_alphabetic())
        && parts.all(|part| {
            (1..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

/// Reads `translations` into the strings it translates. Never refuses the manifest.
pub(crate) fn spread(manifest: &mut Manifest) {
    let file = manifest.kind().manifest();
    let raw = std::mem::take(&mut manifest.translations);
    let mut out = Translations::default();

    match &raw {
        Value::Null => {}

        Value::Object(languages) => {
            for (tag, strings) in languages {
                let mut said = Said {
                    file,
                    tag,
                    left_out: &mut out.left_out,
                };

                if !valid_tag(tag) {
                    said.drop("", "isn't a language tag like de, pt-BR or zh-Hans");
                    continue;
                }
                if out
                    .languages
                    .iter()
                    .any(|held| held.eq_ignore_ascii_case(tag))
                {
                    said.drop("", "names a language a second time");
                    continue;
                }
                let Value::Object(strings) = strings else {
                    said.drop("", "isn't an object");
                    continue;
                };

                out.languages.push(tag.clone());
                language(manifest, &mut out.config, strings, &mut said);
            }
        }

        _ => out
            .left_out
            .push(format!("{file}: translations isn't an object of languages")),
    }

    manifest.translations = raw;
    manifest.translated = out;
}

struct Said<'a> {
    file: &'a str,
    tag: &'a str,
    left_out: &'a mut Vec<String>,
}

impl Said<'_> {
    fn drop(&mut self, at: &str, why: &str) {
        let at = match at.is_empty() {
            true => String::new(),
            false => format!(".{at}"),
        };
        self.left_out.push(format!(
            "{}: translations.{}{at} {why}",
            self.file, self.tag
        ));
    }

    fn text<'v>(&mut self, at: &str, value: &'v Value) -> Option<&'v str> {
        let text = value.as_str();
        if text.is_none() {
            self.drop(at, "isn't text");
        }
        text
    }

    fn object<'v>(&mut self, at: &str, value: &'v Value) -> Option<&'v Map<String, Value>> {
        let object = value.as_object();
        if object.is_none() {
            self.drop(at, "isn't an object");
        }
        object
    }
}

fn language(
    manifest: &mut Manifest,
    config: &mut BTreeMap<String, FieldText>,
    strings: &Map<String, Value>,
    said: &mut Said,
) {
    let renderer = manifest.is_renderer();

    for (part, value) in strings {
        match (part.as_str(), renderer) {
            ("settings", true) => settings(manifest, value, said),
            ("config", false) => config_fields(manifest, config, value, said),
            ("actions", false) => actions(manifest, value, said),
            _ => said.drop(part, "isn't text rox translates"),
        }
    }
}

fn settings(manifest: &mut Manifest, value: &Value, said: &mut Said) {
    let Some(given) = said.object("settings", value) else {
        return;
    };
    let Some(cap) = manifest.capabilities.renderer.as_mut() else {
        return;
    };

    for (key, value) in given {
        let at = format!("settings.{key}");
        let Some(texts) = said.object(&at, value) else {
            continue;
        };
        let Some(setting) = cap.settings.iter_mut().find(|s| s.key == *key) else {
            said.drop(&at, "names a setting the renderer doesn't declare");
            continue;
        };

        for (part, value) in texts {
            let at = format!("{at}.{part}");
            match part.as_str() {
                "title" => {
                    let Some(text) = said.text(&at, value) else {
                        continue;
                    };
                    match crate::renderer_settings::plain(text) {
                        Ok(()) => setting.titles.set(said.tag, text),
                        Err(why) => said.drop(&at, &why),
                    }
                }

                "choices" => {
                    let Some(labels) = said.object(&at, value) else {
                        continue;
                    };
                    for (choice, value) in labels {
                        let at = format!("{at}.{choice}");
                        let Some(text) = said.text(&at, value) else {
                            continue;
                        };
                        let Some(held) = setting.choices.iter_mut().find(|c| c.value == *choice)
                        else {
                            said.drop(&at, "names a choice the setting doesn't offer");
                            continue;
                        };
                        match crate::renderer_settings::plain(text) {
                            Ok(()) => held.labels.set(said.tag, text),
                            Err(why) => said.drop(&at, &why),
                        }
                    }
                }

                _ => said.drop(&at, "isn't text rox translates"),
            }
        }
    }
}

fn config_fields(
    manifest: &Manifest,
    config: &mut BTreeMap<String, FieldText>,
    value: &Value,
    said: &mut Said,
) {
    let Some(given) = said.object("config", value) else {
        return;
    };
    // The card and the Plugins page name a picked folder by its field's title.
    let picked = manifest
        .capabilities
        .sandbox
        .as_ref()
        .map(|access| access.picked())
        .unwrap_or_default();

    for (key, value) in given {
        let at = format!("config.{key}");
        if !manifest.config_schema["properties"][key.as_str()].is_object() {
            said.drop(&at, "names a field config_schema doesn't have");
            continue;
        }
        if picked.contains(key) {
            said.drop(
                &at,
                "is a folder the consent card names, which is never translated",
            );
            continue;
        }

        let mut field = std::mem::take(config.entry(key.clone()).or_default());
        field_texts(&mut field, &at, value, said);
        config.insert(key.clone(), field);
    }
}

fn actions(manifest: &mut Manifest, value: &Value, said: &mut Said) {
    let Some(given) = said.object("actions", value) else {
        return;
    };
    let Some(source) = manifest.capabilities.source.as_mut() else {
        if !given.is_empty() {
            said.drop("actions", "names actions the plugin doesn't declare");
        }
        return;
    };

    for (id, value) in given {
        let at = format!("actions.{id}");
        let Some(texts) = said.object(&at, value) else {
            continue;
        };
        let Some(action) = source.actions.iter_mut().find(|a| a.id == *id) else {
            said.drop(&at, "names an action the plugin doesn't declare");
            continue;
        };

        for (part, value) in texts {
            let at = format!("{at}.{part}");
            match part.as_str() {
                "label" => {
                    let Some(text) = said.text(&at, value) else {
                        continue;
                    };
                    match text.trim().is_empty() {
                        true => said.drop(&at, "is empty"),
                        false => action.labels.set(said.tag, text),
                    }
                }

                "params" => {
                    let Some(fields) = said.object(&at, value) else {
                        continue;
                    };
                    for (key, value) in fields {
                        let at = format!("{at}.{key}");
                        if !action.params["properties"][key.as_str()].is_object() {
                            said.drop(&at, "names a field the action's params don't have");
                            continue;
                        }
                        let field = action.fields.entry(key.clone()).or_default();
                        field_texts(field, &at, value, said);
                    }
                }

                _ => said.drop(&at, "isn't text rox translates"),
            }
        }
    }
}

fn field_texts(field: &mut FieldText, at: &str, value: &Value, said: &mut Said) {
    let Some(texts) = said.object(at, value) else {
        return;
    };

    for (part, value) in texts {
        let at = format!("{at}.{part}");
        let slot = match part.as_str() {
            "title" => &mut field.title,
            "description" => &mut field.description,
            _ => {
                said.drop(&at, "isn't text rox translates");
                continue;
            }
        };
        if let Some(text) = said.text(&at, value) {
            slot.set(said.tag, text);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn plugin(translations: Value) -> Manifest {
        let document = json!({
            "id": "tones", "name": "Tones", "version": "1.0.0", "api": 1,
            "entry": { "script": { "path": "tones.py", "interpreter": "python3" } },
            "capabilities": {
                "sandbox": { "read": ["config:folder"] },
                "source": {
                    "label": "Tones",
                    "actions": [{
                        "id": "export", "label": "Export WAV", "on": ["track"],
                        "params": { "type": "object", "properties": {
                            "seconds": { "type": "integer", "title": "Length" } } }
                    }]
                }
            },
            "config_schema": { "type": "object", "properties": {
                "volume": { "type": "integer", "title": "Volume", "description": "Peak level." },
                "folder": { "type": "string", "format": "folder", "title": "Folder" }
            } },
            "translations": translations,
        });
        crate::manifest::parse(&document.to_string()).expect("loads")
    }

    fn renderer(translations: Value) -> Manifest {
        let document = json!({
            "id": "plasma", "name": "Plasma", "version": "1.0.0", "api": 1,
            "entry": { "script": { "path": "plasma.py", "interpreter": "python3" } },
            "capabilities": { "renderer": {
                "label": "Plasma",
                "settings": [{
                    "key": "look", "type": "enum", "title": "Look",
                    "choices": [{ "value": "ice", "label": "Ice" }, { "value": "ember", "label": "Ember" }]
                }]
            } },
            "translations": translations,
        });
        crate::manifest::parse(&document.to_string()).expect("loads")
    }

    #[test]
    fn a_package_with_no_translations_is_the_package_it_was() {
        let manifest = renderer(Value::Null);

        assert!(manifest.translated.languages.is_empty());
        assert!(manifest.translated.left_out.is_empty());
        let setting = &manifest.capabilities.renderer.as_ref().unwrap().settings[0];
        assert!(setting.titles.is_empty());
        assert_eq!(setting.titles.shown(&setting.title, "de"), "Look");
    }

    #[test]
    fn a_renderer_carries_its_settings_in_each_language() {
        let manifest = renderer(json!({
            "de": { "settings": { "look": { "title": "Aussehen", "choices": { "ice": "Eis" } } } },
            "pt": { "settings": { "look": { "title": "Visual" } } },
            "pt-BR": { "settings": { "look": { "choices": { "ice": "Gelo" } } } },
        }));

        let mut languages = manifest.translated.languages.clone();
        languages.sort();
        assert_eq!(languages, ["de", "pt", "pt-BR"]);
        assert!(
            manifest.translated.left_out.is_empty(),
            "{:?}",
            manifest.translated.left_out
        );

        let setting = &manifest.capabilities.renderer.as_ref().unwrap().settings[0];
        let (ice, ember) = (&setting.choices[0], &setting.choices[1]);
        assert_eq!(setting.titles.shown(&setting.title, "de"), "Aussehen");
        assert_eq!(ice.labels.shown(&ice.label, "de"), "Eis");
        assert_eq!(
            ember.labels.shown(&ember.label, "de"),
            "Ember",
            "untranslated, it's plain"
        );

        assert_eq!(
            ice.labels.shown(&ice.label, "pt-BR"),
            "Gelo",
            "the exact tag first"
        );
        assert_eq!(
            setting.titles.shown(&setting.title, "pt-BR"),
            "Visual",
            "then the language"
        );
        assert_eq!(
            setting.titles.shown(&setting.title, "fr"),
            "Look",
            "then the plain string"
        );
        assert_eq!(setting.titles.shown(&setting.title, "en-CA"), "Look");
    }

    #[test]
    fn a_language_without_its_region_never_reaches_a_regional_translation() {
        let manifest =
            renderer(json!({ "zh-Hant": { "settings": { "look": { "title": "外觀" } } } }));
        let setting = &manifest.capabilities.renderer.as_ref().unwrap().settings[0];

        assert_eq!(setting.titles.shown(&setting.title, "zh-Hans"), "Look");
        assert_eq!(
            setting.titles.shown(&setting.title, "ZH-hant"),
            "外觀",
            "tags match in any case"
        );
    }

    #[test]
    fn a_hostile_translation_is_left_out_and_the_package_still_loads() {
        let manifest = renderer(json!({
            "de": { "settings": { "look": {
                "title": "Aus\u{202e}sehen",
                "choices": { "ice": "E".repeat(49), "ember": "  " }
            } } },
            "fr": { "settings": { "look": { "title": "Rendu\u{2066}" } } },
        }));

        let setting = &manifest.capabilities.renderer.as_ref().unwrap().settings[0];
        assert!(setting.titles.is_empty());
        assert!(
            setting
                .choices
                .iter()
                .all(|choice| choice.labels.is_empty())
        );
        assert_eq!(setting.titles.shown(&setting.title, "de"), "Look");

        let left_out = &manifest.translated.left_out;
        assert_eq!(left_out.len(), 4, "{left_out:?}");
        assert!(left_out.contains(
            &"renderer.json: translations.de.settings.look.title has a control or direction character".to_string()
        ));
        assert!(
            left_out.contains(
                &"renderer.json: translations.de.settings.look.choices.ice is over 48 characters"
                    .to_string()
            )
        );
        assert!(left_out.contains(
            &"renderer.json: translations.de.settings.look.choices.ember is empty".to_string()
        ));
    }

    #[test]
    fn identity_and_strangers_are_left_out() {
        let manifest = renderer(json!({
            "de": {
                "name": "Plasma auf Deutsch",
                "label": "Plasma DE",
                "settings": { "speed": { "title": "Tempo" }, "look": { "choices": { "fire": "Feuer" } } },
                "config": {},
            },
            "pt_BR": { "settings": {} },
            "fr": { "settings": {} },
            "FR": { "settings": {} },
            "x": "y",
        }));

        assert_eq!(manifest.name, "Plasma");
        assert_eq!(
            manifest.capabilities.renderer.as_ref().unwrap().label,
            "Plasma"
        );
        let french = manifest
            .translated
            .languages
            .iter()
            .filter(|tag| tag.eq_ignore_ascii_case("fr"));
        assert_eq!(french.count(), 1, "one spelling of a tag is kept");

        let left_out = manifest.translated.left_out.join("\n");
        for reason in [
            "translations.de.name isn't text rox translates",
            "translations.de.label isn't text rox translates",
            "translations.de.config isn't text rox translates",
            "translations.de.settings.speed names a setting the renderer doesn't declare",
            "translations.de.settings.look.choices.fire names a choice the setting doesn't offer",
            "names a language a second time",
            "translations.pt_BR isn't a language tag",
            "translations.x isn't a language tag",
        ] {
            assert!(left_out.contains(reason), "{reason}\n{left_out}");
        }
    }

    #[test]
    fn a_plugin_translates_its_actions_and_fields_but_never_a_picked_folder() {
        let manifest = plugin(json!({
            "de": {
                "actions": { "export": {
                    "label": "WAV exportieren",
                    "params": { "seconds": { "title": "Länge", "description": "Sekunden." } }
                } },
                "config": {
                    "volume": { "title": "Lautstärke" },
                    "folder": { "title": "Mein Ordner" }
                },
            },
        }));

        let action = &manifest.capabilities.source.as_ref().unwrap().actions[0];
        assert_eq!(action.labels.shown(&action.label, "de"), "WAV exportieren");
        assert_eq!(
            action.label, "Export WAV",
            "the plain label stays for the card"
        );

        let mut seconds = action.params["properties"]["seconds"].clone();
        action.fields["seconds"].apply(&mut seconds, "de");
        assert_eq!(seconds["title"], "Länge");
        assert_eq!(seconds["description"], "Sekunden.");

        let volume = &manifest.translated.config["volume"];
        assert_eq!(volume.title.shown("Volume", "de"), "Lautstärke");
        assert!(volume.description.is_empty());

        assert!(!manifest.translated.config.contains_key("folder"));
        assert_eq!(
            manifest.translated.left_out,
            [
                "plugin.json: translations.de.config.folder is a folder the consent card names, which is never translated"
            ]
        );
    }

    #[test]
    fn a_translation_is_shown_as_plain_as_the_string_it_replaces() {
        let manifest = plugin(json!({
            "de": {
                "actions": { "export": { "label": "WAV\u{202e} exportieren\n".to_string() + &"x".repeat(100) } },
                "config": { "volume": { "title": "\u{202e}\u{2066}", "description": "Spitze\u{2028}pegel." } },
            },
        }));
        let shown = crate::shown::manifest(manifest);

        let action = &shown.capabilities.source.as_ref().unwrap().actions[0];
        let label = action.labels.get("de").unwrap();
        assert!(label.starts_with("WAV exportieren x"));
        assert_eq!(label.chars().count(), crate::shown::NAME_MAX);

        let volume = &shown.translated.config["volume"];
        assert!(
            volume.title.is_empty(),
            "nothing left once cleaned, so the plain title shows"
        );
        assert_eq!(volume.title.shown("Volume", "de"), "Volume");
        assert_eq!(volume.description.get("de"), Some("Spitze pegel."));
    }

    #[test]
    fn a_tag_is_a_language_and_its_subtags() {
        for tag in ["de", "pt-BR", "zh-Hans", "sr-Latn-RS", "gsw"] {
            assert!(valid_tag(tag), "{tag}");
        }
        for tag in [
            "",
            "d",
            "deutsch",
            "pt_BR",
            "de-",
            "-de",
            "de-toolongsubtag",
            "1a",
            "de\u{202e}",
        ] {
            assert!(!valid_tag(tag), "{tag}");
        }
        assert!(!valid_tag(&format!("de{}", "-ab".repeat(12))));
    }

    #[test]
    fn the_fallbacks_are_the_tag_then_its_language() {
        assert_eq!(fallbacks("pt-BR").collect::<Vec<_>>(), ["pt-BR", "pt"]);
        assert_eq!(fallbacks("zh-Hans").collect::<Vec<_>>(), ["zh-Hans", "zh"]);
        assert_eq!(fallbacks("de").collect::<Vec<_>>(), ["de"]);
    }
}
