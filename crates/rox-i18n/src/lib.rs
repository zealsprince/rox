pub mod format;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, OnceLock, RwLock};

pub use fluent_bundle::FluentArgs;
use fluent_bundle::FluentResource;
use fluent_langneg::{NegotiationStrategy, negotiate_languages};
use gpui::SharedString;
use unic_langid::LanguageIdentifier;

type Bundle = fluent_bundle::concurrent::FluentBundle<FluentResource>;

pub struct LocaleInfo {
    pub id: &'static str,
    pub flag: &'static str,
    pub native: &'static str,
    pub aliases: &'static [&'static str],
    /// The file's text in a release build. A debug build holds its path under the locales folder
    /// and reads it at first use, so a string edit doesn't rebuild every crate above this one.
    ftl: &'static str,
}

#[cfg(not(debug_assertions))]
macro_rules! ftl {
    ($id:literal) => {
        include_str!(concat!("../locales/", $id, "/rox.ftl"))
    };
}

#[cfg(debug_assertions)]
macro_rules! ftl {
    ($id:literal) => {
        concat!($id, "/rox.ftl")
    };
}

pub const SOURCE_LOCALE: &str = "en-CA";

pub const LOCALES: &[LocaleInfo] = &[
    LocaleInfo {
        id: "en-CA",
        flag: "🇨🇦",
        native: "English",
        aliases: &[
            "english",
            "englisch",
            "anglais",
            "inglese",
            "inglés",
            "ingles",
            "inglês",
            "английский",
            "англійська",
            "英語",
            "えいご",
            "eigo",
            "英语",
            "英文",
            "yingyu",
            "yingwen",
            "canada",
            "canadian",
            "kanada",
            "canadá",
            "канада",
            "канадский",
            "канадський",
            "カナダ",
            "加拿大",
            "jianada",
            "en",
            "en-ca",
        ],
        ftl: ftl!("en-CA"),
    },
    LocaleInfo {
        id: "de",
        flag: "🇩🇪",
        native: "Deutsch",
        aliases: &[
            "deutsch",
            "german",
            "germany",
            "deutschland",
            "allemand",
            "allemagne",
            "tedesco",
            "germania",
            "alemán",
            "aleman",
            "alemania",
            "alemão",
            "alemao",
            "alemanha",
            "немецкий",
            "германия",
            "німецька",
            "німеччина",
            "ドイツ語",
            "どいつご",
            "doitsugo",
            "ドイツ",
            "doitsu",
            "德语",
            "德文",
            "deyu",
            "dewen",
            "德国",
            "deguo",
            "de",
        ],
        ftl: ftl!("de"),
    },
    LocaleInfo {
        id: "fr",
        flag: "🇫🇷",
        native: "Français",
        aliases: &[
            "français",
            "francais",
            "french",
            "france",
            "französisch",
            "franzosisch",
            "frankreich",
            "francese",
            "francia",
            "francés",
            "frances",
            "francês",
            "frança",
            "franca",
            "французский",
            "франция",
            "французька",
            "франція",
            "フランス語",
            "ふらんすご",
            "furansugo",
            "フランス",
            "furansu",
            "法语",
            "法文",
            "fayu",
            "fawen",
            "法国",
            "faguo",
            "fr",
        ],
        ftl: ftl!("fr"),
    },
    LocaleInfo {
        id: "it",
        flag: "🇮🇹",
        native: "Italiano",
        aliases: &[
            "italiano",
            "italian",
            "italy",
            "italia",
            "italienisch",
            "italien",
            "italie",
            "itália",
            "итальянский",
            "италия",
            "італійська",
            "італія",
            "イタリア語",
            "いたりあご",
            "itariago",
            "イタリア",
            "itaria",
            "意大利语",
            "yidaliyu",
            "意大利",
            "yidali",
            "it",
        ],
        ftl: ftl!("it"),
    },
    LocaleInfo {
        id: "es",
        flag: "🇪🇸",
        native: "Español",
        aliases: &[
            "español",
            "espanol",
            "castellano",
            "spanish",
            "spain",
            "españa",
            "espana",
            "spanisch",
            "spanien",
            "espagnol",
            "espagne",
            "spagnolo",
            "spagna",
            "іспанська",
            "іспанія",
            "es",
        ],
        ftl: ftl!("es"),
    },
    LocaleInfo {
        id: "pt-BR",
        flag: "🇧🇷",
        native: "Português",
        aliases: &[
            "português",
            "portugues",
            "portuguese",
            "portugiesisch",
            "portugais",
            "portoghese",
            "portugal",
            "brasil",
            "brasileiro",
            "brazil",
            "brazilian",
            "brasilianisch",
            "brasilien",
            "brésilien",
            "bresilien",
            "brésil",
            "bresil",
            "brasiliano",
            "brasile",
            "португальська",
            "бразилія",
            "pt",
            "pt-br",
        ],
        ftl: ftl!("pt-BR"),
    },
    LocaleInfo {
        id: "ru",
        flag: "🇷🇺",
        native: "Русский",
        aliases: &[
            "русский",
            "русский язык",
            "russkiy",
            "russkij",
            "російська",
            "росія",
            "russian",
            "russia",
            "россия",
            "rossiya",
            "russisch",
            "russland",
            "russe",
            "russie",
            "russo",
            "ru",
        ],
        ftl: ftl!("ru"),
    },
    LocaleInfo {
        id: "uk",
        flag: "🇺🇦",
        native: "Українська",
        aliases: &[
            "українська",
            "українська мова",
            "ukrainska",
            "ukrayinska",
            "ukrainian",
            "ukraine",
            "україна",
            "ukrayina",
            "ukrainisch",
            "ukrainien",
            "ucraino",
            "ucraina",
            "ucraniano",
            "ucrania",
            "ucrânia",
            "украинский",
            "украина",
            "ウクライナ語",
            "うくらいなご",
            "ukurainago",
            "ウクライナ",
            "ukuraina",
            "乌克兰语",
            "wukelanyu",
            "乌克兰",
            "wukelan",
            "uk",
            "ua",
        ],
        ftl: ftl!("uk"),
    },
    LocaleInfo {
        id: "ja",
        flag: "🇯🇵",
        native: "日本語",
        aliases: &[
            "日本語",
            "にほんご",
            "nihongo",
            "japanese",
            "japan",
            "японська",
            "японія",
            "japanisch",
            "japonais",
            "japon",
            "giapponese",
            "giappone",
            "ja",
            "jp",
        ],
        ftl: ftl!("ja"),
    },
    LocaleInfo {
        id: "zh-Hans",
        flag: "🇨🇳",
        native: "简体中文",
        aliases: &[
            "中文",
            "简体中文",
            "汉语",
            "zhongwen",
            "jiantizhongwen",
            "hanyu",
            "chinese",
            "китайська",
            "китай",
            "simplified chinese",
            "mandarin",
            "chinesisch",
            "chinois",
            "cinese",
            "中国",
            "zhongguo",
            "china",
            "cina",
            "chine",
            "zh",
            "zh-hans",
            "zh-cn",
        ],
        ftl: ftl!("zh-Hans"),
    },
];

#[cfg(not(debug_assertions))]
fn ftl_text(loc: &LocaleInfo) -> Cow<'static, str> {
    Cow::Borrowed(loc.ftl)
}

/// A missing folder or file leaves that locale empty, so its keys render the missing-key way.
#[cfg(debug_assertions)]
fn ftl_text(loc: &LocaleInfo) -> Cow<'static, str> {
    use std::path::PathBuf;

    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let dir = std::env::var_os("ROX_LOCALES_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/locales").into());
        if dir.is_dir() {
            return Some(dir);
        }

        eprintln!(
            "rox: no locale folder at {}, set ROX_LOCALES_DIR",
            dir.display()
        );
        None
    });
    let Some(dir) = dir else {
        return Cow::Borrowed("");
    };

    let path = dir.join(loc.ftl);
    match std::fs::read_to_string(&path) {
        Ok(text) => Cow::Owned(text),
        Err(err) => {
            eprintln!("rox: couldn't read {}: {err}", path.display());
            Cow::Borrowed("")
        }
    }
}

static BUNDLES: OnceLock<Vec<(LanguageIdentifier, Bundle)>> = OnceLock::new();

static ACTIVE: OnceLock<RwLock<Vec<usize>>> = OnceLock::new();

fn bundles() -> &'static [(LanguageIdentifier, Bundle)] {
    BUNDLES.get_or_init(|| {
        LOCALES
            .iter()
            .map(|loc| {
                let lang: LanguageIdentifier =
                    loc.id.parse().expect("registry ids are static and valid");
                let resource = match FluentResource::try_new(ftl_text(loc).into_owned()) {
                    Ok(resource) => resource,
                    Err((resource, errors)) => {
                        for error in errors {
                            log::error!("i18n: parsing {}: {error}", loc.id);
                        }
                        resource
                    }
                };
                let mut bundle = Bundle::new_concurrent(vec![lang.clone()]);
                // Bidi isolate marks render as tofu in width measuring, and no shipped locale is
                // RTL.
                bundle.set_use_isolating(false);

                bundle.set_formatter(Some(format::fluent_number));
                if let Err(errors) = bundle.add_resource(resource) {
                    for error in errors {
                        log::error!("i18n: loading {}: {error}", loc.id);
                    }
                }
                (lang, bundle)
            })
            .collect()
    })
}

fn active() -> &'static RwLock<Vec<usize>> {
    ACTIVE.get_or_init(|| RwLock::new(negotiate(None)))
}

thread_local! {
    static PINNED: RefCell<Option<Vec<usize>>> = const { RefCell::new(None) };
}

fn chain() -> Vec<usize> {
    PINNED
        .with_borrow(Clone::clone)
        .unwrap_or_else(|| active().read().unwrap().clone())
}

fn primary() -> usize {
    PINNED
        .with_borrow(|pinned| pinned.as_ref().map(|chain| chain[0]))
        .unwrap_or_else(|| active().read().unwrap()[0])
}

fn negotiate(pref: Option<&str>) -> Vec<usize> {
    let requested: Vec<LanguageIdentifier> = match pref {
        Some(id) => id.parse().ok().into_iter().collect(),
        None => sys_locale::get_locales()
            .filter_map(|id| id.parse().ok())
            .collect(),
    };
    let available: Vec<LanguageIdentifier> =
        bundles().iter().map(|(lang, _)| lang.clone()).collect();
    let matched = negotiate_languages(&requested, &available, None, NegotiationStrategy::Filtering);
    let mut chain: Vec<usize> = matched
        .iter()
        .filter_map(|lang| available.iter().position(|l| l == *lang))
        .collect();
    let source = LOCALES
        .iter()
        .position(|loc| loc.id == SOURCE_LOCALE)
        .expect("source locale is registered");
    if !chain.contains(&source) {
        chain.push(source);
    }
    chain
}

pub fn set_locale(pref: Option<&str>) {
    let chain = negotiate(pref);
    let primary = LOCALES[chain[0]].id;
    format::retarget(primary);
    *active().write().unwrap() = chain;
}

#[doc(hidden)]
pub fn pin_thread_locale(pref: &str) {
    let chain = negotiate(Some(pref));
    format::pin_thread(LOCALES[chain[0]].id);
    PINNED.with_borrow_mut(|pinned| *pinned = Some(chain));
}

pub fn locale() -> &'static str {
    LOCALES[primary()].id
}

pub fn translate(key: &str, args: Option<&FluentArgs>) -> SharedString {
    let (id, attr) = match key.split_once('.') {
        Some((id, attr)) => (id, Some(attr)),
        None => (key, None),
    };
    let bundles = bundles();
    for index in chain() {
        let (_, bundle) = &bundles[index];
        let Some(message) = bundle.get_message(id) else {
            continue;
        };
        let pattern = match attr {
            Some(attr) => message.get_attribute(attr).map(|a| a.value()),
            None => message.value(),
        };
        let Some(pattern) = pattern else { continue };
        let mut errors = Vec::new();
        let text = bundle.format_pattern(pattern, args, &mut errors);
        for error in errors {
            log::warn!("i18n: formatting {key}: {error}");
        }
        return decorate(text.into_owned()).into();
    }
    missing(key);
    format!("⟦{key}⟧").into()
}

pub fn try_translate(key: &str) -> Option<SharedString> {
    let (id, attr) = match key.split_once('.') {
        Some((id, attr)) => (id, Some(attr)),
        None => (key, None),
    };
    let bundles = bundles();
    for index in chain() {
        let (_, bundle) = &bundles[index];
        let Some(message) = bundle.get_message(id) else {
            continue;
        };
        let pattern = match attr {
            Some(attr) => message.get_attribute(attr).map(|a| a.value()),
            None => message.value(),
        };
        let Some(pattern) = pattern else { continue };
        let mut errors = Vec::new();
        let text = bundle.format_pattern(pattern, None, &mut errors);
        for error in errors {
            log::warn!("i18n: formatting {key}: {error}");
        }
        return Some(decorate(text.into_owned()).into());
    }
    None
}

#[macro_export]
macro_rules! t {
    ($key:expr) => {
        $crate::translate($key, None)
    };
    ($key:expr, $($name:ident = $value:expr),+ $(,)?) => {{
        let mut args = $crate::FluentArgs::new();
        $(args.set(stringify!($name), $value);)+
        $crate::translate($key, Some(&args))
    }};
}

pub fn t_static(key: &str) -> &'static str {
    static INTERNED: Mutex<BTreeMap<(usize, String), &'static str>> = Mutex::new(BTreeMap::new());
    let primary = primary();
    let mut interned = INTERNED.lock().unwrap();
    if let Some(text) = interned.get(&(primary, key.to_string())) {
        return text;
    }
    let text: &'static str = Box::leak(translate(key, None).to_string().into_boxed_str());
    interned.insert((primary, key.to_string()), text);
    text
}

pub struct LocaleCache<T>(Mutex<Option<(&'static str, T)>>);

impl<T: Clone> LocaleCache<T> {
    pub const fn new() -> Self {
        Self(Mutex::new(None))
    }

    pub fn get(&self, build: impl FnOnce() -> T) -> T {
        let locale = locale();
        let mut held = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((built_in, value)) = held.as_ref()
            && *built_in == locale
        {
            return value.clone();
        }

        let value = build();
        *held = Some((locale, value.clone()));
        value
    }
}

impl<T: Clone> Default for LocaleCache<T> {
    fn default() -> Self {
        Self::new()
    }
}

fn decorate(text: String) -> String {
    // Never under test: a var inherited from the dev shell would break assertions.
    if cfg!(test) {
        return text;
    }
    static PSEUDO: OnceLock<bool> = OnceLock::new();
    if !*PSEUDO.get_or_init(|| std::env::var_os("ROX_PSEUDOLOCALE").is_some()) {
        return text;
    }
    let pad = "~".repeat(text.chars().count().div_ceil(3));
    format!("⟦{text}{pad}⟧")
}

fn missing(key: &str) {
    static SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    if SEEN.lock().unwrap().insert(key.to_string()) {
        log::warn!("i18n: no locale defines {key}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales_carry_every_source_key() {
        fn inventory(ftl: &str) -> BTreeSet<String> {
            let resource = FluentResource::try_new(ftl.to_string())
                .unwrap_or_else(|_| panic!("locale file parses"));
            let mut keys = BTreeSet::new();
            for entry in resource.entries() {
                if let fluent_syntax::ast::Entry::Message(message) = entry {
                    keys.insert(message.id.name.to_string());
                    for attribute in &message.attributes {
                        keys.insert(format!("{}.{}", message.id.name, attribute.id.name));
                    }
                }
            }
            keys
        }
        let source = LOCALES
            .iter()
            .find(|loc| loc.id == SOURCE_LOCALE)
            .expect("source locale registered");
        let want = inventory(&ftl_text(source));
        // A debug build that can't find the files reads every locale as empty, and empty matches
        // empty.
        assert!(!want.is_empty(), "the source locale has no keys");

        for loc in LOCALES {
            let got = inventory(&ftl_text(loc));
            let missing: Vec<_> = want.difference(&got).collect();
            let extra: Vec<_> = got.difference(&want).collect();
            assert!(
                missing.is_empty() && extra.is_empty(),
                "{}: missing {missing:?}, extra {extra:?}",
                loc.id
            );
        }
    }

    #[test]
    fn translations_name_the_same_variables_as_the_source() {
        use fluent_syntax::ast;

        fn in_pattern(pattern: &ast::Pattern<&str>, out: &mut BTreeSet<String>) {
            for element in &pattern.elements {
                if let ast::PatternElement::Placeable { expression } = element {
                    in_expression(expression, out);
                }
            }
        }

        fn in_expression(expression: &ast::Expression<&str>, out: &mut BTreeSet<String>) {
            match expression {
                ast::Expression::Inline(inline) => in_inline(inline, out),
                ast::Expression::Select { selector, variants } => {
                    in_inline(selector, out);
                    for variant in variants {
                        in_pattern(&variant.value, out);
                    }
                }
            }
        }

        fn in_inline(inline: &ast::InlineExpression<&str>, out: &mut BTreeSet<String>) {
            match inline {
                ast::InlineExpression::VariableReference { id } => {
                    out.insert(id.name.to_string());
                }
                ast::InlineExpression::Placeable { expression } => in_expression(expression, out),
                ast::InlineExpression::FunctionReference { arguments, .. } => {
                    for positional in &arguments.positional {
                        in_inline(positional, out);
                    }
                    for named in &arguments.named {
                        in_inline(&named.value, out);
                    }
                }

                _ => {}
            }
        }

        fn inventory(ftl: &str) -> BTreeMap<String, BTreeSet<String>> {
            let resource = FluentResource::try_new(ftl.to_string()).expect("locale file parses");
            let mut out = BTreeMap::new();
            for entry in resource.entries() {
                let ast::Entry::Message(message) = entry else {
                    continue;
                };
                if let Some(value) = &message.value {
                    let mut vars = BTreeSet::new();
                    in_pattern(value, &mut vars);
                    out.insert(message.id.name.to_string(), vars);
                }
                for attribute in &message.attributes {
                    let mut vars = BTreeSet::new();
                    in_pattern(&attribute.value, &mut vars);
                    out.insert(format!("{}.{}", message.id.name, attribute.id.name), vars);
                }
            }
            out
        }

        let source = LOCALES
            .iter()
            .find(|loc| loc.id == SOURCE_LOCALE)
            .expect("source locale registered");
        let want = inventory(&ftl_text(source));
        for loc in LOCALES {
            if loc.id == SOURCE_LOCALE {
                continue;
            }
            for (key, got) in inventory(&ftl_text(loc)) {
                let Some(want) = want.get(&key) else { continue };
                let dropped: Vec<_> = want.difference(&got).collect();
                let invented: Vec<_> = got.difference(want).collect();
                assert!(
                    dropped.is_empty() && invented.is_empty(),
                    "{}: {key} drops {dropped:?} and invents {invented:?}; \
                     the source names {want:?}",
                    loc.id
                );
            }
        }
    }

    #[test]
    fn plural_selectors_cover_their_locales_categories() {
        use fluent_syntax::ast;
        use intl_pluralrules::{PluralRuleType, PluralRules};

        const CATEGORIES: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

        fn needed(lang: &LanguageIdentifier) -> BTreeSet<String> {
            let bare: LanguageIdentifier = lang
                .language
                .as_str()
                .parse()
                .expect("a language subtag is a valid identifier");
            let rules = PluralRules::create(bare, PluralRuleType::CARDINAL)
                .expect("every shipped locale has cardinal rules");
            (0..=200u64)
                .map(|n| format!("{:?}", rules.select(n).expect("a count selects")).to_lowercase())
                .collect()
        }

        fn declared(pattern: &ast::Pattern<&str>, out: &mut Vec<BTreeSet<String>>) {
            for element in &pattern.elements {
                let ast::PatternElement::Placeable { expression } = element else {
                    continue;
                };
                let ast::Expression::Select { variants, .. } = expression else {
                    continue;
                };
                let mut keys = BTreeSet::new();
                for variant in variants {
                    if let ast::VariantKey::Identifier { name } = &variant.key {
                        keys.insert(name.to_string());
                    }
                    declared(&variant.value, out);
                }

                if keys.len() >= 2 && keys.iter().all(|k| CATEGORIES.contains(&k.as_str())) {
                    out.push(keys);
                }
            }
        }

        for loc in LOCALES {
            let lang: LanguageIdentifier = loc.id.parse().expect("registry ids are valid");
            let want = needed(&lang);
            let resource =
                FluentResource::try_new(ftl_text(loc).into_owned()).expect("locale file parses");
            for entry in resource.entries() {
                let ast::Entry::Message(message) = entry else {
                    continue;
                };
                let mut selects = Vec::new();
                if let Some(value) = &message.value {
                    declared(value, &mut selects);
                }
                for attribute in &message.attributes {
                    declared(&attribute.value, &mut selects);
                }
                for keys in selects {
                    let missing: Vec<_> = want.difference(&keys).collect();
                    assert!(
                        missing.is_empty(),
                        "{}: {} is missing the {missing:?} plural {}; {} needs {want:?}",
                        loc.id,
                        message.id.name,
                        if missing.len() == 1 {
                            "branch"
                        } else {
                            "branches"
                        },
                        loc.id,
                    );
                }
            }
        }
    }

    #[test]
    fn aliases_are_lowercase_and_present() {
        for loc in LOCALES {
            assert!(!loc.aliases.is_empty(), "{}: no aliases", loc.id);
            for alias in loc.aliases {
                assert_eq!(
                    *alias,
                    alias.to_lowercase(),
                    "{}: alias {alias} isn't lowercase",
                    loc.id
                );
            }
        }
    }

    #[test]
    fn falls_back_to_source_for_unknown_locale() {
        pin_thread_locale("sv-SE");
        assert_eq!(locale(), SOURCE_LOCALE);
    }

    #[test]
    fn os_spellings_reach_their_locale() {
        for (reported, want) in [
            ("zh-CN", "zh-Hans"),
            ("zh-Hans-CN", "zh-Hans"),
            ("pt-BR", "pt-BR"),
            ("es-MX", "es"),
            ("es-419", "es"),
            ("ru-RU", "ru"),
            ("uk-UA", "uk"),
            ("ja-JP", "ja"),
        ] {
            pin_thread_locale(reported);
            assert_eq!(locale(), want, "{reported} should land on {want}");
        }
    }

    #[test]
    fn attribute_lookup_reaches_into_messages() {
        pin_thread_locale("en-CA");
        let label = translate("settings-language", None);
        let description = translate("settings-language.description", None);
        assert_ne!(label, description);
        assert!(!label.contains('⟦'), "label resolved: {label}");
    }

    #[test]
    fn keyword_lists_are_per_locale() {
        pin_thread_locale("en-CA");
        let english = try_translate("settings-audio-crossfade.keywords")
            .expect("the source locale defines the list");
        pin_thread_locale("de");
        let german = try_translate("settings-audio-crossfade.keywords")
            .expect("German defines its own list");
        assert_ne!(english, german);
        assert!(german.split_whitespace().any(|term| term == "uebergang"));
    }

    #[test]
    fn a_row_without_keywords_answers_none() {
        pin_thread_locale("en-CA");
        assert!(try_translate("settings-audio-crossfade.nonesuch").is_none());
    }

    #[test]
    fn a_message_reference_carries_the_callers_args() {
        pin_thread_locale("en-CA");
        let mut args = FluentArgs::new();
        args.set("estimate", "about 2 hours");
        args.set("workers", "4 workers");
        let wrapped = translate("tasks-estimate-at-workers", Some(&args));
        assert_eq!(wrapped, "(about 2 hours at 4 workers)");
    }

    #[test]
    fn every_locale_resolves_the_wrapped_estimate() {
        for loc in LOCALES {
            pin_thread_locale(loc.id);
            let mut args = FluentArgs::new();
            args.set("estimate", "ESTIMATE");
            args.set("workers", "WORKERS");
            let wrapped = translate("tasks-estimate-at-workers", Some(&args)).to_string();
            assert!(
                wrapped.contains("ESTIMATE") && wrapped.contains("WORKERS"),
                "{}: both arguments should survive, got {wrapped}",
                loc.id
            );
            assert!(
                !wrapped.contains("tasks-estimate-at"),
                "{}: the reference rendered literally, got {wrapped}",
                loc.id
            );
        }
    }

    #[test]
    fn a_locale_cache_rebuilds_when_the_language_changes() {
        static BUILDS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let cache: LocaleCache<String> = LocaleCache::new();
        let read = || {
            cache.get(|| {
                BUILDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                translate("settings-language", None).to_string()
            })
        };

        pin_thread_locale("en-CA");
        let english = read();
        assert_eq!(read(), english, "a second read is served from the cache");
        pin_thread_locale("de");
        let german = read();

        assert_ne!(english, german);
        assert_eq!(BUILDS.load(std::sync::atomic::Ordering::Relaxed), 2);
    }

    #[test]
    fn plurals_select_per_locale() {
        pin_thread_locale("de");
        let one = t!("bake-detail-writes", count = 1);
        let many = t!("bake-detail-writes", count = 2);
        assert_ne!(one, many);
    }
}

pub fn fold(text: &str) -> String {
    static NFD: OnceLock<icu_normalizer::DecomposingNormalizerBorrowed<'static>> = OnceLock::new();
    let nfd = NFD.get_or_init(icu_normalizer::DecomposingNormalizerBorrowed::new_nfd);
    let lowered = text.to_lowercase().replace('ß', "ss");
    nfd.normalize(&lowered)
        .chars()
        .filter(|c| {
            !icu_properties::CodePointMapData::<icu_properties::props::GeneralCategory>::new()
                .get(*c)
                .eq(&icu_properties::props::GeneralCategory::NonspacingMark)
        })
        .collect()
}

#[cfg(test)]
mod fold_tests {
    use super::fold;

    #[test]
    fn accents_fold_to_their_base_letter() {
        assert_eq!(fold("Préréglages"), "prereglages");
        assert_eq!(fold("Überblenden"), "uberblenden");
        assert_eq!(fold("Città"), "citta");
    }

    #[test]
    fn sharp_s_spells_itself_out() {
        assert_eq!(fold("Größe"), "grosse");
    }

    #[test]
    fn plain_ascii_is_only_lowercased() {
        assert_eq!(fold("Row Height"), "row height");
    }
}
