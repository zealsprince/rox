pub mod format;
pub mod import;
mod plain;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};

pub use fluent_bundle::FluentArgs;
use fluent_bundle::FluentResource;
use fluent_langneg::{NegotiationStrategy, negotiate_languages};
use gpui::SharedString;
use unic_langid::LanguageIdentifier;

type Bundle = fluent_bundle::concurrent::FluentBundle<FluentResource>;

#[derive(Clone, Copy)]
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

/// Languages whose text a person has checked. Adding an id here is all it takes for a build with
/// the `verified-languages` feature to carry it.
pub const VERIFIED: &[&str] = &["en-CA", "de"];

/// The languages compiled into this build. Text left out here never reaches the binary, because
/// `EVERY` is only read while compiling.
pub const LOCALES: &[LocaleInfo] = &compiled_in();

const COMPILED_IN: usize = {
    let mut count = 0;
    let mut at = 0;
    while at < EVERY.len() {
        if ships(EVERY[at].id) {
            count += 1;
        }
        at += 1;
    }
    count
};

const fn compiled_in() -> [LocaleInfo; COMPILED_IN] {
    let mut kept = [EVERY[0]; COMPILED_IN];
    let mut count = 0;
    let mut at = 0;
    while at < EVERY.len() {
        if ships(EVERY[at].id) {
            kept[count] = EVERY[at];
            count += 1;
        }
        at += 1;
    }
    kept
}

const fn ships(id: &str) -> bool {
    if !cfg!(feature = "verified-languages") {
        return true;
    }

    let mut at = 0;
    while at < VERIFIED.len() {
        if same(VERIFIED[at], id) {
            return true;
        }
        at += 1;
    }
    false
}

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }

    let mut at = 0;
    while at < a.len() {
        if a[at] != b[at] {
            return false;
        }
        at += 1;
    }
    true
}

const EVERY: &[LocaleInfo] = &[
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

// Built on first use, so a session parses only the locales its chain reaches.
static BUILT: [OnceLock<Built>; LOCALES.len()] = [const { OnceLock::new() }; LOCALES.len()];

struct Built {
    plain: plain::Plain,
    bundle: Bundle,
}

/// One step of the fallback chain.
#[derive(Clone)]
enum Slot {
    Built(usize),
    Imported(Arc<Import>),
}

/// An imported file as it runs. `serial` tells two imports of one language apart, so a cache
/// built from the first never serves the second.
struct Import {
    serial: usize,
    id: &'static str,
    name: String,
    bundle: Bundle,
}

static IMPORTS: RwLock<Vec<Arc<Import>>> = RwLock::new(Vec::new());

impl Slot {
    fn id(&self) -> &'static str {
        match self {
            Slot::Built(index) => LOCALES[*index].id,
            Slot::Imported(import) => import.id,
        }
    }

    fn serial(&self) -> usize {
        match self {
            Slot::Built(index) => *index,
            Slot::Imported(import) => import.serial,
        }
    }

    fn bundle(&self) -> &Bundle {
        match self {
            Slot::Built(index) => &built(*index).bundle,
            Slot::Imported(import) => &import.bundle,
        }
    }

    /// The text of a message with nothing to fill in. An import has them all in its bundle.
    fn plain(&self, id: &str, attr: Option<&str>) -> Option<&'static str> {
        match self {
            Slot::Built(index) => built(*index).plain.get(id, attr),
            Slot::Imported(_) => None,
        }
    }
}

/// What a text is looked up in, first to last. It always ends in the compiled-in source.
#[derive(Clone)]
struct Chain {
    wording: usize,
    slots: Vec<Slot>,
}

impl Chain {
    fn new(slots: Vec<Slot>) -> Chain {
        static SEEN: Mutex<Vec<Vec<usize>>> = Mutex::new(Vec::new());

        let serials: Vec<usize> = slots.iter().map(Slot::serial).collect();
        let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        let wording = seen
            .iter()
            .position(|known| *known == serials)
            .unwrap_or_else(|| {
                seen.push(serials);
                seen.len() - 1
            });

        Chain { wording, slots }
    }
}

static ACTIVE: OnceLock<RwLock<Chain>> = OnceLock::new();

fn parsed(id: &str) -> LanguageIdentifier {
    id.parse().expect("registry ids are checked on the way in")
}

fn built(index: usize) -> &'static Built {
    BUILT[index].get_or_init(|| {
        let loc = &LOCALES[index];
        // A debug build's text is read from disk, and kept for good as the binary's is.
        let text: &'static str = match ftl_text(loc) {
            Cow::Borrowed(text) => text,
            Cow::Owned(text) => Box::leak(text.into_boxed_str()),
        };
        let split = plain::split(text);

        let resource = match FluentResource::try_new(split.rest) {
            Ok(resource) => resource,
            Err((resource, errors)) => {
                for error in errors {
                    log::error!("i18n: parsing {}: {error}", loc.id);
                }
                resource
            }
        };

        Built {
            plain: split.plain,
            bundle: bundle_of(loc.id, resource),
        }
    })
}

fn bundle_of(id: &str, resource: FluentResource) -> Bundle {
    let mut bundle = Bundle::new_concurrent(vec![parsed(id)]);
    // Bidi isolate marks render as tofu in width measuring, and no shipped locale is RTL.
    bundle.set_use_isolating(false);

    bundle.set_formatter(Some(format::fluent_number));
    if let Err(errors) = bundle.add_resource(resource) {
        for error in errors {
            log::error!("i18n: loading {id}: {error}");
        }
    }
    bundle
}

fn active() -> &'static RwLock<Chain> {
    ACTIVE.get_or_init(|| RwLock::new(negotiate(None)))
}

thread_local! {
    static PINNED: RefCell<Option<Chain>> = const { RefCell::new(None) };
}

fn with_chain<T>(read: impl FnOnce(&Chain) -> T) -> T {
    PINNED.with_borrow(|pinned| match pinned {
        Some(chain) => read(chain),
        None => read(&active().read().unwrap_or_else(PoisonError::into_inner)),
    })
}

/// Every language there is to pick, an import standing in for the built-in it replaces.
fn slots() -> Vec<Slot> {
    let imports = IMPORTS.read().unwrap_or_else(PoisonError::into_inner);
    let mut slots: Vec<Slot> = LOCALES
        .iter()
        .enumerate()
        .map(
            |(index, loc)| match imports.iter().find(|import| import.id == loc.id) {
                Some(import) => Slot::Imported(import.clone()),
                None => Slot::Built(index),
            },
        )
        .collect();

    slots.extend(
        imports
            .iter()
            .filter(|import| LOCALES.iter().all(|loc| loc.id != import.id))
            .cloned()
            .map(Slot::Imported),
    );
    slots
}

fn negotiate(pref: Option<&str>) -> Chain {
    let requested: Vec<LanguageIdentifier> = match pref {
        Some(id) => id.parse().ok().into_iter().collect(),
        None => sys_locale::get_locales()
            .filter_map(|id| id.parse().ok())
            .collect(),
    };
    let slots = slots();
    let available: Vec<LanguageIdentifier> = slots.iter().map(|slot| parsed(slot.id())).collect();
    let matched = negotiate_languages(&requested, &available, None, NegotiationStrategy::Filtering);
    let mut chain: Vec<Slot> = matched
        .iter()
        .filter_map(|lang| available.iter().position(|l| l == *lang))
        .map(|at| slots[at].clone())
        .collect();

    // The compiled-in one, whatever is imported: it's the only text known to be complete.
    let source = LOCALES
        .iter()
        .position(|loc| loc.id == SOURCE_LOCALE)
        .expect("source locale is registered");
    if !chain
        .iter()
        .any(|slot| matches!(slot, Slot::Built(index) if *index == source))
    {
        chain.push(Slot::Built(source));
    }
    Chain::new(chain)
}

pub fn set_locale(pref: Option<&str>) {
    let chain = negotiate(pref);
    format::retarget(chain.slots[0].id());
    *active().write().unwrap_or_else(PoisonError::into_inner) = chain;
}

#[doc(hidden)]
pub fn pin_thread_locale(pref: &str) {
    let chain = negotiate(Some(pref));
    format::pin_thread(chain.slots[0].id());
    PINNED.with_borrow_mut(|pinned| *pinned = Some(chain));
}

pub fn locale() -> &'static str {
    with_chain(|chain| chain.slots[0].id())
}

/// Stands for the text shown, as `locale` stands for the language. Importing a file for the
/// language in use changes this and leaves `locale` alone, so a cache of text is keyed on this.
pub fn wording() -> usize {
    with_chain(|chain| chain.wording)
}

/// A language to pick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Language {
    pub id: &'static str,
    /// Its own name, with its flag when it has one.
    pub name: String,
    pub aliases: &'static [&'static str],
    pub imported: bool,
}

/// The compiled-in languages in their order, then the imported ones that replace none of them.
pub fn languages() -> Vec<Language> {
    slots()
        .iter()
        .map(|slot| {
            let known = LOCALES.iter().find(|loc| loc.id == slot.id());
            let native = match (slot, known) {
                (Slot::Imported(import), _) => import.name.as_str(),
                (Slot::Built(index), _) => LOCALES[*index].native,
            };

            Language {
                id: slot.id(),
                name: match known {
                    Some(loc) => format!("{} {native}", loc.flag),
                    None => native.to_string(),
                },
                aliases: known.map(|loc| loc.aliases).unwrap_or_default(),
                imported: matches!(slot, Slot::Imported(_)),
            }
        })
        .collect()
}

/// Lists a checked file as a language, in place of an earlier import of the same one. What's on
/// screen keeps its text until the next `set_locale`.
pub fn add_import(checked: import::Checked) -> &'static str {
    static SERIAL: AtomicUsize = AtomicUsize::new(LOCALES.len());

    let id = interned(&checked.id);
    let import = Arc::new(Import {
        serial: SERIAL.fetch_add(1, Ordering::Relaxed),
        id,
        name: checked.name,
        bundle: checked.bundle,
    });

    let mut imports = IMPORTS.write().unwrap_or_else(PoisonError::into_inner);
    imports.retain(|held| held.id != id);
    imports.push(import);
    imports.sort_by_key(|held| fold(&held.name));
    id
}

pub fn remove_import(id: &str) {
    IMPORTS
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|held| held.id != id);
}

/// `locale` hands out `&'static str`, so an imported id is kept for good, once.
fn interned(id: &str) -> &'static str {
    static IDS: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());

    if let Some(loc) = LOCALES.iter().find(|loc| loc.id == id) {
        return loc.id;
    }

    let mut ids = IDS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = ids.get(id) {
        return known;
    }
    let kept: &'static str = Box::leak(id.to_string().into_boxed_str());
    ids.insert(kept);
    kept
}

pub fn translate(key: &str, args: Option<&FluentArgs>) -> SharedString {
    look_up(key, args).unwrap_or_else(|| {
        missing(key);
        format!("⟦{key}⟧").into()
    })
}

pub fn try_translate(key: &str) -> Option<SharedString> {
    look_up(key, None)
}

fn look_up(key: &str, args: Option<&FluentArgs>) -> Option<SharedString> {
    let (id, attr) = match key.split_once('.') {
        Some((id, attr)) => (id, Some(attr)),
        None => (key, None),
    };

    // Cloned, because formatting a number can read the active chain again.
    let slots = with_chain(|chain| chain.slots.clone());

    slots.iter().find_map(|slot| {
        if let Some(text) = slot.plain(id, attr) {
            return Some(shown_as_is(text));
        }

        let bundle = slot.bundle();
        let message = bundle.get_message(id)?;
        let pattern = match attr {
            Some(attr) => message.get_attribute(attr).map(|a| a.value()),
            None => message.value(),
        }?;

        let mut errors = Vec::new();
        let text = bundle.format_pattern(pattern, args, &mut errors);
        if !errors.is_empty() {
            unformatted(key, &errors);
        }
        Some(decorate(text.into_owned()).into())
    })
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
    let wording = wording();
    let mut interned = INTERNED.lock().unwrap();
    if let Some(text) = interned.get(&(wording, key.to_string())) {
        return text;
    }
    let text: &'static str = Box::leak(translate(key, None).to_string().into_boxed_str());
    interned.insert((wording, key.to_string()), text);
    text
}

pub struct LocaleCache<T>(Mutex<Option<(usize, T)>>);

impl<T: Clone> LocaleCache<T> {
    pub const fn new() -> Self {
        Self(Mutex::new(None))
    }

    pub fn get(&self, build: impl FnOnce() -> T) -> T {
        let wording = wording();
        let mut held = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((built_in, value)) = held.as_ref()
            && *built_in == wording
        {
            return value.clone();
        }

        let value = build();
        *held = Some((wording, value.clone()));
        value
    }
}

impl<T: Clone> Default for LocaleCache<T> {
    fn default() -> Self {
        Self::new()
    }
}

fn pseudo() -> bool {
    static PSEUDO: OnceLock<bool> = OnceLock::new();

    // Never under test: a var inherited from the dev shell would break assertions.
    !cfg!(test) && *PSEUDO.get_or_init(|| std::env::var_os("ROX_PSEUDOLOCALE").is_some())
}

fn shown_as_is(text: &'static str) -> SharedString {
    if pseudo() {
        return decorate(text.to_string()).into();
    }
    SharedString::new_static(text)
}

fn decorate(text: String) -> String {
    if !pseudo() {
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

fn unformatted(key: &str, errors: &[fluent_bundle::FluentError]) {
    static SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if seen.insert(key.to_string()) {
        for error in errors {
            log::warn!("i18n: formatting {key}: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_carries_the_verified_languages_and_only_a_full_one_the_rest() {
        let ids: Vec<&str> = LOCALES.iter().map(|loc| loc.id).collect();

        assert!(VERIFIED.iter().all(|id| ids.contains(id)), "{ids:?}");
        assert!(VERIFIED.contains(&SOURCE_LOCALE));
        match cfg!(feature = "verified-languages") {
            true => assert_eq!(ids.len(), VERIFIED.len()),
            false => assert_eq!(ids.len(), EVERY.len()),
        }
    }

    #[test]
    fn a_file_says_the_language_it_is() {
        for loc in LOCALES {
            let checked = import::check(ftl_text(loc).as_bytes(), "rox.ftl")
                .unwrap_or_else(|e| panic!("{}: {}", loc.id, e.describe("rox.ftl")));

            assert_eq!(
                (checked.id.as_str(), checked.name.as_str()),
                (loc.id, loc.native)
            );
            assert_eq!(checked.left_out, [], "{}", loc.id);
            assert_eq!(checked.strings, checked.total, "{}", loc.id);
        }
    }

    /// Imports are the process's own, so this is the one test here that makes any.
    #[test]
    fn an_import_words_rox_and_leaves_no_trace_when_it_goes() {
        let add = |text: &str| add_import(import::check(text.as_bytes(), "x.ftl").unwrap());
        let shown = || t!("settings-language");

        // Breton, whose plurals have five forms and which rox doesn't ship.
        add(
            "language-code = br\nlanguage-name = Brezhoneg\nsettings-language = Yezh\n\
             bake-detail-writes = { $count ->\n    [one] unan\n    [two] daou\n   *[other] kalz { $count }\n }\n",
        );
        pin_thread_locale("br");
        assert_eq!((locale(), shown().as_ref()), ("br", "Yezh"));
        assert_eq!(t!("bake-detail-writes", count = 2), "daou");
        assert!(t!("bake-detail-writes", count = 12345).contains("345"));
        assert!(!format::format_date(2026, 1, 2).is_empty());

        // What it doesn't have is the source's.
        assert_eq!(t!("settings-language-get"), "Get Languages");

        // A tag no table knows still counts and formats.
        add(
            "language-code = qaa\nsettings-language = Q\nbake-detail-writes = { $count ->\n    [one] uno\n   *[other] { $count }\n }\n",
        );
        pin_thread_locale("qaa");
        assert_eq!(shown(), "Q");
        assert!(t!("bake-detail-writes", count = 12345).contains("345"));
        assert!(!format::format_date(2026, 1, 2).is_empty());

        // A built-in one is replaced, and what's cached for it goes.
        pin_thread_locale("de");
        let (before, built_in) = (wording(), shown());
        assert_eq!(t_static("settings-language"), built_in.as_ref());
        let german = add("language-code = de\nsettings-language = Mundart\n");
        pin_thread_locale("de");
        assert_ne!(wording(), before);
        assert_eq!((locale(), shown().as_ref()), ("de", "Mundart"));
        assert_eq!(t_static("settings-language"), "Mundart");
        assert_eq!(languages().iter().filter(|l| l.id == "de").count(), 1);
        assert!(languages().iter().any(|l| l.id == "de" && l.imported));

        // A broken-off source file can't take the source away.
        add("language-code = en-CA\nsettings-language = Tongue\n");
        pin_thread_locale("en-CA");
        assert_eq!(
            (shown().as_ref(), t!("settings-language-get").as_ref()),
            ("Tongue", "Get Languages")
        );

        for id in ["br", "qaa", german, "en-CA"] {
            remove_import(id);
        }
        pin_thread_locale("de");
        assert_eq!((wording(), shown()), (before, built_in));
        pin_thread_locale("br");
        assert_eq!(locale(), SOURCE_LOCALE);
        assert!(languages().iter().all(|l| !l.imported));
    }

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
    #[cfg(not(feature = "verified-languages"))]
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
