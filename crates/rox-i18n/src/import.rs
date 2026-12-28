//! Checks a language file someone picked before any of it runs. The file is untrusted: what
//! can't be read refuses it, and a message that wouldn't come out right is left out on its own,
//! so English shows in its place.

use std::collections::{BTreeMap, BTreeSet, btree_map};
use std::ops::Range;
use std::sync::OnceLock;

use fluent_bundle::FluentResource;
use fluent_syntax::ast::{
    Entry, Expression, InlineExpression, Pattern, PatternElement, VariantKey,
};
use fluent_syntax::parser;
use fluent_syntax::unicode::unescape_unicode_to_string;
use unic_langid::LanguageIdentifier;

use crate::{Bundle, LOCALES, SOURCE_LOCALE, bundle_of, ftl_text};

/// The largest shipped file is 610 KB.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The message holding the file's language tag, and the one holding the language's own name.
pub const CODE: &str = "language-code";
pub const NAME: &str = "language-name";

const NAME_MAX: usize = 40;

/// The longest tag BCP 47 asks software to take.
const TAG_MAX: usize = 35;

/// The parser recurses once per open brace or bracket, so this bounds its stack. The most in a
/// shipped message is 17.
const MAX_OPENERS: usize = 512;

/// Room for `MAX_OPENERS` levels in a debug build, whose frames are the big ones.
const STACK: usize = 32 * 1024 * 1024;

/// Nesting that survives the check is walked again on the caller's stack at every lookup.
const MAX_DEPTH: usize = 8;

/// What Fluent resolves in one message before it gives up halfway through.
const MAX_PLACEABLES: usize = 100;

/// Text a message can come to with everything it refers to, every branch counted.
const MAX_TEXT: usize = 32 * 1024;

/// Fluent panics selecting on a number that doesn't fit its operands.
const MAX_DIGITS: usize = 15;

/// Why a whole file is turned away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    TooLarge { mib: u64 },
    NotText,
    Character { line: usize },
    Syntax { line: usize, reason: String },
    TooDeep { line: usize },
    NoLanguage,
    BadCode { code: String },
    Nothing,
    Unreadable(String),
    Unsaved(String),
}

impl Refusal {
    /// The log line, naming the file.
    pub fn describe(&self, file: &str) -> String {
        match self {
            Refusal::TooLarge { mib } => format!("{file} is over {mib} MB"),
            Refusal::NotText => format!("{file} isn't UTF-8 text"),
            Refusal::Character { line } => {
                format!("{file}: line {line} holds a control character")
            }
            Refusal::Syntax { line, reason } => format!("{file}: line {line}: {reason}"),
            Refusal::TooDeep { line } => format!("{file}: line {line} nests too deep"),
            Refusal::NoLanguage => format!("{file} doesn't say which language it is"),
            Refusal::BadCode { code } => format!("{file}: {code:?} isn't a language tag"),
            Refusal::Nothing => format!("{file} holds none of rox's strings"),
            Refusal::Unreadable(e) => format!("couldn't read {file}: {e}"),
            Refusal::Unsaved(e) => format!("couldn't keep {file}: {e}"),
        }
    }
}

/// Why one message is left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// It names a variable the code doesn't pass.
    Variable(String),
    /// It refers to a message or term the file doesn't have.
    Reference(String),
    /// It refers to itself, straight or through another.
    Loop,
    TooLong,
    Function(String),
    Character,
    Number,
    Twice,
}

impl Why {
    pub fn describe(&self) -> String {
        match self {
            Why::Variable(name) => format!("rox doesn't pass ${name}"),
            Why::Reference(name) => format!("it refers to {name}, which isn't there"),
            Why::Loop => "it refers to itself".to_string(),
            Why::TooLong => "it comes out too long".to_string(),
            Why::Function(name) => format!("it calls {name}, and rox has no functions"),
            Why::Character => "it holds a control character".to_string(),
            Why::Number => "it holds a number that's too long".to_string(),
            Why::Twice => "the file has it twice".to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    pub key: String,
    pub line: usize,
    pub why: Why,
}

/// A file that passed, ready for [`crate::add_import`].
pub struct Checked {
    pub id: String,
    pub name: String,
    /// How many of rox's strings it translates, of how many there are.
    pub strings: usize,
    pub total: usize,
    pub left_out: Vec<LeftOut>,
    pub(crate) bundle: Bundle,
}

/// `file` is the file's name, which says the language when the text doesn't.
pub fn check(bytes: &[u8], file: &str) -> Result<Checked, Refusal> {
    let text = readable(bytes)?;

    // A stack of its own, and a parser panic ends the thread instead of rox.
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("language check".into())
            .stack_size(STACK)
            .spawn_scoped(scope, || check_text(&text, file))
            .map_err(|e| Refusal::Unreadable(e.to_string()))?
            .join()
            .unwrap_or_else(|_| {
                Err(Refusal::Unreadable(
                    "the file stopped the check".to_string(),
                ))
            })
    })
}

fn readable(bytes: &[u8]) -> Result<String, Refusal> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Refusal::TooLarge {
            mib: MAX_BYTES / (1024 * 1024),
        });
    }

    let text = std::str::from_utf8(bytes).map_err(|_| Refusal::NotText)?;
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");

    for (at, line) in text.split('\n').enumerate() {
        if line.chars().any(|c| c != '\t' && unshowable(c)) {
            return Err(Refusal::Character { line: at + 1 });
        }
    }
    Ok(text)
}

/// Controls, and the marks that reorder the text around them. The isolates and the plain
/// direction marks stay, which right-to-left languages write with.
fn unshowable(c: char) -> bool {
    c.is_control() || matches!(c, '\u{202A}'..='\u{202E}')
}

/// One message or term as it stands in the file.
struct Chunk {
    line: usize,
    range: Range<usize>,
}

/// A message starts at a line's first column and everything of its own is indented or a bracket,
/// so splitting there keeps one message's brackets from reaching into the next.
fn chunks(text: &str) -> Result<Vec<Chunk>, Refusal> {
    let mut chunks: Vec<Chunk> = Vec::new();
    let mut open = false;
    let mut at = 0;

    for (index, line) in text.split_inclusive('\n').enumerate() {
        let range = at..at + line.len();
        at = range.end;

        match line.bytes().next() {
            Some(b'#') => open = false,

            Some(b'-' | b'a'..=b'z' | b'A'..=b'Z') => {
                open = true;
                chunks.push(Chunk {
                    line: index + 1,
                    range,
                });
            }

            _ if open => {
                if let Some(chunk) = chunks.last_mut() {
                    chunk.range.end = range.end;
                }
            }

            _ if line.trim().is_empty() => {}

            _ => {
                return Err(Refusal::Syntax {
                    line: index + 1,
                    reason: "Expected a message".to_string(),
                });
            }
        }
    }

    Ok(chunks)
}

struct Item<'a> {
    chunk: Chunk,
    entry: Entry<&'a str>,
}

impl<'a> Item<'a> {
    fn read(text: &'a str, chunk: Chunk) -> Result<Item<'a>, Refusal> {
        let source = &text[chunk.range.clone()];
        let line = chunk.line;
        if source.bytes().filter(|b| matches!(b, b'{' | b'(')).count() > MAX_OPENERS {
            return Err(Refusal::TooDeep { line });
        }

        let resource = parser::parse(source).map_err(|(_, errors)| {
            let error = errors.first();
            let before = error.map_or(0, |e| e.pos.start.min(source.trim_end().len()));
            let down = source.as_bytes()[..before]
                .iter()
                .filter(|b| **b == b'\n')
                .count();

            Refusal::Syntax {
                line: line + down,
                reason: error.map_or_else(String::new, |e| e.to_string()),
            }
        })?;

        let mut body = resource.body.into_iter();
        let entry = match (body.next(), body.next()) {
            (Some(entry @ (Entry::Message(_) | Entry::Term(_))), None) => entry,
            _ => {
                return Err(Refusal::Syntax {
                    line,
                    reason: "Expected a message".to_string(),
                });
            }
        };

        let item = Item { chunk, entry };
        if item
            .patterns()
            .iter()
            .any(|(_, pattern)| deeper(pattern, MAX_DEPTH))
        {
            return Err(Refusal::TooDeep { line });
        }
        Ok(item)
    }

    /// A term keeps its dash, so it never passes for a message of the same name.
    fn key(&self) -> String {
        match &self.entry {
            Entry::Term(term) => format!("-{}", term.id.name),
            Entry::Message(message) => message.id.name.to_string(),
            _ => String::new(),
        }
    }

    fn is_term(&self) -> bool {
        matches!(self.entry, Entry::Term(_))
    }

    /// The value under no name, then each attribute under its own.
    fn patterns(&self) -> Vec<(Option<&'a str>, &Pattern<&'a str>)> {
        let (value, attributes) = match &self.entry {
            Entry::Message(message) => (message.value.as_ref(), &message.attributes),
            Entry::Term(term) => (Some(&term.value), &term.attributes),
            _ => return Vec::new(),
        };

        value
            .map(|value| (None, value))
            .into_iter()
            .chain(attributes.iter().map(|a| (Some(a.id.name), &a.value)))
            .collect()
    }

    fn pattern(&self, attribute: Option<&str>) -> Option<&Pattern<&'a str>> {
        self.patterns()
            .into_iter()
            .find(|(name, _)| *name == attribute)
            .map(|(_, pattern)| pattern)
    }
}

fn deeper(pattern: &Pattern<&str>, left: usize) -> bool {
    pattern.elements.iter().any(|element| match element {
        PatternElement::Placeable { expression } => deeper_expression(expression, left),
        PatternElement::TextElement { .. } => false,
    })
}

fn deeper_expression(expression: &Expression<&str>, left: usize) -> bool {
    let Some(left) = left.checked_sub(1) else {
        return true;
    };

    match expression {
        Expression::Inline(inline) => deeper_inline(inline, left),
        Expression::Select { selector, variants } => {
            deeper_inline(selector, left) || variants.iter().any(|v| deeper(&v.value, left))
        }
    }
}

fn deeper_inline(inline: &InlineExpression<&str>, left: usize) -> bool {
    let arguments = match inline {
        InlineExpression::Placeable { expression } => return deeper_expression(expression, left),
        InlineExpression::FunctionReference { arguments, .. } => arguments,
        InlineExpression::TermReference {
            arguments: Some(arguments),
            ..
        } => arguments,
        _ => return false,
    };
    let Some(left) = left.checked_sub(1) else {
        return true;
    };

    arguments
        .positional
        .iter()
        .chain(arguments.named.iter().map(|named| &named.value))
        .any(|argument| deeper_inline(argument, left))
}

/// The entries that hold, by key.
type Items<'a> = BTreeMap<String, Item<'a>>;

fn read_all(text: &str) -> Result<(Items<'_>, Vec<LeftOut>), Refusal> {
    let mut items = Items::new();
    let mut twice = Vec::new();

    for chunk in chunks(text)? {
        let item = Item::read(text, chunk)?;

        match items.entry(item.key()) {
            btree_map::Entry::Occupied(first) => twice.push(LeftOut {
                key: first.key().clone(),
                line: item.chunk.line,
                why: Why::Twice,
            }),

            btree_map::Entry::Vacant(slot) => {
                slot.insert(item);
            }
        }
    }

    Ok((items, twice))
}

type Names = BTreeSet<String>;

/// The variables rox passes with each string, which are the ones the source text uses.
fn passed() -> &'static BTreeMap<String, Names> {
    static PASSED: OnceLock<BTreeMap<String, Names>> = OnceLock::new();

    PASSED.get_or_init(|| {
        let Some(source) = LOCALES.iter().find(|loc| loc.id == SOURCE_LOCALE) else {
            return BTreeMap::new();
        };
        let text = ftl_text(source).replace("\r\n", "\n");
        let items = match read_all(&text) {
            Ok((items, _)) => items,
            Err(refusal) => {
                log::error!("i18n: {}", refusal.describe(SOURCE_LOCALE));
                return BTreeMap::new();
            }
        };

        let mut passed = BTreeMap::new();
        for (id, item) in &items {
            for (attribute, pattern) in item.patterns() {
                let mut walk = Walk::new(&items, None);
                if let Err(why) = walk.pattern(pattern, None) {
                    log::error!("i18n: {SOURCE_LOCALE}: {id}: {}", why.describe());
                }
                passed.insert(full_key(id, attribute), walk.used);
            }
        }
        passed
    })
}

fn full_key(id: &str, attribute: Option<&str>) -> String {
    match attribute {
        Some(attribute) => format!("{id}.{attribute}"),
        None => id.to_string(),
    }
}

/// Reads a pattern with everything it refers to, the way Fluent would, and stops at the first
/// thing that would come out wrong.
struct Walk<'a, 'i> {
    items: &'i Items<'a>,
    /// What rox passes. None collects the variables into `used` instead of checking them.
    passed: Option<&'i Names>,
    used: Names,
    text: usize,
    placeables: usize,
    path: Vec<String>,
}

impl<'a, 'i> Walk<'a, 'i> {
    fn new(items: &'i Items<'a>, passed: Option<&'i Names>) -> Self {
        Walk {
            items,
            passed,
            used: Names::new(),
            text: 0,
            placeables: 0,
            path: Vec::new(),
        }
    }

    fn weigh(&mut self, bytes: usize) -> Result<(), Why> {
        self.text += bytes;

        if self.text > MAX_TEXT {
            return Err(Why::TooLong);
        }
        Ok(())
    }

    /// `term` holds the arguments a term was called with, the only variables one sees.
    fn pattern(&mut self, pattern: &'i Pattern<&'a str>, term: Option<&[&str]>) -> Result<(), Why> {
        for element in &pattern.elements {
            match element {
                PatternElement::TextElement { value } => self.weigh(value.len())?,

                PatternElement::Placeable { expression } => {
                    self.placeables += 1;
                    if self.placeables > MAX_PLACEABLES {
                        return Err(Why::TooLong);
                    }
                    self.expression(expression, term)?;
                }
            }
        }
        Ok(())
    }

    fn expression(
        &mut self,
        expression: &'i Expression<&'a str>,
        term: Option<&[&str]>,
    ) -> Result<(), Why> {
        let (selector, variants) = match expression {
            Expression::Inline(inline) => return self.inline(inline, term),
            Expression::Select { selector, variants } => (selector, variants),
        };

        // A term picks its default branch when the caller passed no such argument, which is how
        // a term offers grammatical cases.
        let optional =
            term.is_some() && matches!(selector, InlineExpression::VariableReference { .. });
        if !optional {
            self.inline(selector, term)?;
        }

        for variant in variants {
            if let VariantKey::NumberLiteral { value } = variant.key {
                number(value)?;
            }
            self.pattern(&variant.value, term)?;
        }
        Ok(())
    }

    fn inline(
        &mut self,
        inline: &'i InlineExpression<&'a str>,
        term: Option<&[&str]>,
    ) -> Result<(), Why> {
        match inline {
            InlineExpression::StringLiteral { value } => {
                if unescape_unicode_to_string(value).chars().any(unshowable) {
                    return Err(Why::Character);
                }
                self.weigh(value.len())
            }

            InlineExpression::NumberLiteral { value } => number(value),

            InlineExpression::VariableReference { id } => {
                let known = match (term, self.passed) {
                    (Some(arguments), _) => arguments.contains(&id.name),
                    (None, Some(passed)) => passed.contains(id.name),
                    (None, None) => {
                        self.used.insert(id.name.to_string());
                        true
                    }
                };

                known
                    .then_some(())
                    .ok_or_else(|| Why::Variable(id.name.to_string()))
            }

            InlineExpression::MessageReference { id, attribute } => self.follow(
                id.name.to_string(),
                attribute.as_ref().map(|a| a.name),
                term,
            ),

            InlineExpression::TermReference {
                id,
                attribute,
                arguments,
            } => {
                let mut given = Vec::new();
                if let Some(arguments) = arguments {
                    for argument in &arguments.positional {
                        self.inline(argument, term)?;
                    }
                    for argument in &arguments.named {
                        self.inline(&argument.value, term)?;
                        given.push(argument.name.name);
                    }
                }

                self.follow(
                    format!("-{}", id.name),
                    attribute.as_ref().map(|a| a.name),
                    Some(&given),
                )
            }

            InlineExpression::FunctionReference { id, .. } => {
                Err(Why::Function(id.name.to_string()))
            }

            InlineExpression::Placeable { expression } => self.expression(expression, term),
        }
    }

    fn follow(
        &mut self,
        id: String,
        attribute: Option<&str>,
        term: Option<&[&str]>,
    ) -> Result<(), Why> {
        let key = full_key(&id, attribute);
        if self.path.contains(&key) {
            return Err(Why::Loop);
        }
        if self.path.len() >= MAX_DEPTH {
            return Err(Why::TooLong);
        }

        let items = self.items;
        let pattern = items
            .get(&id)
            .and_then(|item| item.pattern(attribute))
            .ok_or_else(|| Why::Reference(key.clone()))?;

        // An empty target still costs something, or a file of them could be walked forever.
        self.weigh(1)?;
        self.path.push(key);
        self.pattern(pattern, term)?;
        self.path.pop();
        Ok(())
    }
}

fn number(digits: &str) -> Result<(), Why> {
    match digits.len() > MAX_DIGITS {
        true => Err(Why::Number),
        false => Ok(()),
    }
}

fn check_text(text: &str, file: &str) -> Result<Checked, Refusal> {
    let (mut items, mut left_out) = read_all(text)?;
    let id = language_of(&items, file)?;
    let name = name_of(&items, &id);

    // A string rox doesn't have is never looked up, so an older file's are nothing to report.
    let passed = passed();
    items.retain(|key, item| item.is_term() || rox_has(passed, key, item));

    // Leaving one out can take away what another refers to, so it goes round until all hold.
    loop {
        let bad: Vec<(String, Why)> = items
            .iter()
            .filter(|(_, item)| !item.is_term())
            .filter_map(|(key, item)| Some((key.clone(), wrong(&items, key, item, passed)?)))
            .collect();
        if bad.is_empty() {
            break;
        }

        for (key, why) in bad {
            if let Some(item) = items.remove(&key) {
                left_out.push(LeftOut {
                    key,
                    line: item.chunk.line,
                    why,
                });
            }
        }
    }
    left_out.sort_by_key(|left| left.line);

    let strings = items
        .iter()
        .flat_map(|(key, item)| {
            item.patterns()
                .into_iter()
                .map(move |(attribute, _)| full_key(key, attribute))
        })
        .filter(|key| passed.contains_key(key))
        .filter(|key| key != CODE && key != NAME)
        .count();
    if strings == 0 {
        return Err(Refusal::Nothing);
    }

    let kept: String = items
        .values()
        .map(|item| &text[item.chunk.range.clone()])
        .flat_map(|source| [source, "\n"])
        .collect();
    let resource = FluentResource::try_new(kept).map_err(|(_, errors)| Refusal::Syntax {
        line: 1,
        reason: errors.first().map_or_else(String::new, |e| e.to_string()),
    })?;

    Ok(Checked {
        bundle: bundle_of(&id, resource),
        id,
        name,
        strings,
        total: passed.len().saturating_sub(2),
        left_out,
    })
}

fn rox_has(passed: &BTreeMap<String, Names>, key: &str, item: &Item) -> bool {
    item.patterns()
        .iter()
        .any(|(attribute, _)| passed.contains_key(&full_key(key, *attribute)))
}

fn wrong(
    items: &Items<'_>,
    key: &str,
    item: &Item<'_>,
    passed: &BTreeMap<String, Names>,
) -> Option<Why> {
    // Settings rows look for keywords and a description the source may not have.
    let none = Names::new();

    item.patterns().into_iter().find_map(|(attribute, _)| {
        let full = full_key(key, attribute);
        let names = passed.get(&full).unwrap_or(&none);

        Walk::new(items, Some(names))
            .follow(key.to_string(), attribute, None)
            .err()
    })
}

fn plain(items: &Items<'_>, key: &str) -> Option<String> {
    let pattern = items.get(key)?.pattern(None)?;
    let text: String = pattern
        .elements
        .iter()
        .map(|element| match element {
            PatternElement::TextElement { value } => value.to_string(),
            PatternElement::Placeable {
                expression: Expression::Inline(InlineExpression::StringLiteral { value }),
            } => unescape_unicode_to_string(value).into_owned(),
            PatternElement::Placeable { .. } => String::new(),
        })
        .collect();

    let text = text.replace(unshowable, " ");
    Some(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn language_of(items: &Items<'_>, file: &str) -> Result<String, Refusal> {
    match plain(items, CODE) {
        Some(code) => tag(&code).ok_or_else(|| Refusal::BadCode {
            code: code.chars().take(TAG_MAX).collect(),
        }),
        None => tag_in_name(file).ok_or(Refusal::NoLanguage),
    }
}

/// `sv.ftl`, or the names Weblate and rox's own data folder give one.
fn tag_in_name(file: &str) -> Option<String> {
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let rest = ["rox-app-", "rox-"]
        .iter()
        .find_map(|prefix| stem.strip_prefix(prefix))
        .unwrap_or(stem);

    // Every file in the source tree is a rox.ftl, and "rox" would pass for a language.
    match rest {
        "rox" => None,
        rest => tag(rest),
    }
}

/// The tag in its usual spelling. It ends up in a file name, so it has to stay letters, digits
/// and dashes, which the parser sees to.
fn tag(text: &str) -> Option<String> {
    let text = text.trim().replace('_', "-");
    if text.len() > TAG_MAX {
        return None;
    }

    let id: LanguageIdentifier = text.parse().ok()?;
    if !matches!(id.language.as_str().len(), 2..=3) || id.language.as_str() == "und" {
        return None;
    }

    let id = id.to_string();
    id.parse::<icu_locale_core::Locale>().ok()?;
    Some(id)
}

fn name_of(items: &Items<'_>, id: &str) -> String {
    let own = plain(items, NAME)
        .map(|name| name.chars().take(NAME_MAX).collect::<String>())
        .filter(|name| !name.trim().is_empty());

    own.unwrap_or_else(|| {
        LOCALES
            .iter()
            .find(|loc| loc.id == id)
            .map_or(id, |loc| loc.native)
            .to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "language-code = sv\nlanguage-name = Svenska\nsettings-language = Språk\n";

    fn refused(text: &str) -> Refusal {
        match check(text.as_bytes(), "x.ftl") {
            Err(refusal) => refusal,
            Ok(_) => panic!("taken: {text:.80}"),
        }
    }

    /// Why each message after `HEAD` was left out. The rest of the file has to come through.
    fn left_out(rest: &str) -> Vec<(String, usize, Why)> {
        let checked = check(format!("{HEAD}{rest}").as_bytes(), "x.ftl")
            .unwrap_or_else(|e| panic!("{}", e.describe("x.ftl")));
        assert!(checked.bundle.has_message("settings-language"));

        for left in &checked.left_out {
            assert!(left.why == Why::Twice || !checked.bundle.has_message(&left.key));
        }
        checked
            .left_out
            .into_iter()
            .map(|left| (left.key, left.line, left.why))
            .collect()
    }

    fn one(rest: &str) -> Why {
        let mut left = left_out(rest);
        assert_eq!(left.len(), 1, "{left:?}");
        left.remove(0).2
    }

    #[test]
    fn a_plain_file_is_taken() {
        let checked = check(HEAD.as_bytes(), "whatever.ftl").ok().unwrap();
        assert_eq!(
            (checked.id.as_str(), checked.name.as_str()),
            ("sv", "Svenska")
        );
        assert_eq!(checked.strings, 1);
        assert!(checked.total > 1000);

        let windows = format!("\u{feff}{}", HEAD.replace('\n', "\r\n"));
        assert_eq!(check(windows.as_bytes(), "x.ftl").ok().unwrap().id, "sv");
    }

    #[test]
    fn the_language_comes_from_the_text_then_the_file_name() {
        let named = |file: &str| check(b"settings-language = X\n", file).map(|c| c.id);

        assert_eq!(named("sv.ftl").as_deref(), Ok("sv"));
        assert_eq!(named("rox-app-pt_BR.ftl").as_deref(), Ok("pt-BR"));
        assert_eq!(named("ZH-hans.ftl").as_deref(), Ok("zh-Hans"));
        for file in [
            "rox.ftl",
            "my file.ftl",
            "",
            "..",
            "translation.ftl",
            "und.ftl",
        ] {
            assert_eq!(named(file).unwrap_err(), Refusal::NoLanguage, "{file}");
        }

        for code in [
            "../../etc/passwd",
            "sv/..",
            "x",
            "",
            "C:\\sv",
            "root",
            &"sv-".repeat(40),
        ] {
            let text = format!(
                "language-code = {{ \"{}\" }}\nsettings-language = X\n",
                code.replace('\\', "\\\\")
            );
            assert!(matches!(refused(&text), Refusal::BadCode { .. }), "{code}");
        }
    }

    #[test]
    fn a_name_is_one_short_line() {
        let named = |name: &str| {
            let text =
                format!("language-code = sv\nlanguage-name = {name}\nsettings-language = X\n");
            check(text.as_bytes(), "x.ftl").ok().unwrap().name
        };

        assert_eq!(named("Sven\n    ska"), "Sven ska");
        assert_eq!(named(&"å".repeat(5000)).chars().count(), NAME_MAX);
        assert_eq!(named("{ \"\\u0007\\u202E\" }"), "sv");
        assert_eq!(named("{ $oops }"), "sv");
    }

    #[test]
    fn a_file_that_isnt_text_is_refused() {
        assert_eq!(
            check(b"\x7fELF\xff\xfe", "x.ftl").err(),
            Some(Refusal::NotText)
        );
        assert_eq!(
            refused(&format!("{HEAD}toast = a\u{0}b\n")),
            Refusal::Character { line: 4 }
        );
        assert_eq!(
            refused(&format!("{HEAD}# \u{202e}x\n")),
            Refusal::Character { line: 4 }
        );

        let huge = vec![b'#'; MAX_BYTES as usize + 1];
        assert_eq!(
            check(&huge, "x.ftl").err(),
            Some(Refusal::TooLarge { mib: 4 })
        );
        assert_eq!(refused("language-code = sv\n"), Refusal::Nothing);
        assert_eq!(
            refused("language-code = sv\nnot-one-of-ours = X\n"),
            Refusal::Nothing
        );
        assert_eq!(refused(""), Refusal::NoLanguage);
    }

    #[test]
    fn a_broken_message_names_its_line() {
        let line = |text: &str| match refused(&format!("{HEAD}{text}")) {
            Refusal::Syntax { line, reason } => {
                assert!(!reason.is_empty());
                line
            }
            other => panic!("{other:?}"),
        };

        assert_eq!(line("picker-no-matches = { $a\ntoast = b\n"), 4);
        assert_eq!(line("\n\npicker-no-matches\n"), 6);
        assert_eq!(line("picker-no-matches = a\n\n\ntoast b\n"), 7);
        assert_eq!(line("# a comment\n    stray\n"), 5);
        assert_eq!(line("<html>\n"), 4);
    }

    #[test]
    fn a_message_rox_cant_word_is_left_out() {
        assert_eq!(
            one("picker-no-matches = { $nope }\n"),
            Why::Variable("nope".into())
        );
        assert_eq!(
            one("picker-no-matches = { nope }\n"),
            Why::Reference("nope".into())
        );
        assert_eq!(
            one("picker-no-matches = { -nope }\n"),
            Why::Reference("-nope".into())
        );
        assert_eq!(
            one("picker-no-matches = { NUMBER(1) }\n"),
            Why::Function("NUMBER".into())
        );
        assert_eq!(one("picker-no-matches = { \"\\u001b\" }\n"), Why::Character);
        assert_eq!(
            one("picker-no-matches = { 1234567890123456789012 }\n"),
            Why::Number
        );
        assert_eq!(
            one("picker-no-matches = a\npicker-no-matches = b\n"),
            Why::Twice
        );
        assert_eq!(
            left_out(
                "picker-no-matches = { settings-language-get }\nsettings-language-get = { $x }\n"
            )
            .len(),
            2,
            "one that leans on another goes with it"
        );
    }

    #[test]
    fn terms_work_with_the_arguments_they_are_given() {
        assert_eq!(
            left_out(
                "-app = { $case ->\n    [gen] rox'\n   *[nom] rox\n }\npicker-no-matches = { -app(case: \"gen\") } { -app }\n"
            ),
            []
        );
        assert_eq!(
            one("-app = { $who }\npicker-no-matches = { -app }\n"),
            Why::Variable("who".into())
        );
    }

    #[test]
    fn a_message_that_never_ends_is_left_out() {
        assert_eq!(one("-a = { -a }\npicker-no-matches = { -a }\n"), Why::Loop);
        assert_eq!(
            one("-a = { -b }\n-b = { -a }\npicker-no-matches = { -a }\n"),
            Why::Loop
        );
        assert_eq!(
            one("picker-no-matches = { picker-no-matches }\n"),
            Why::Loop
        );

        // Ten times ten times ten and so on.
        let mut laughs = String::from("-l0 = ha\n");
        for level in 1..8 {
            let row = format!("{{ -l{} }}", level - 1).repeat(10);
            laughs.push_str(&format!("-l{level} = {row}\n"));
        }
        laughs.push_str("picker-no-matches = { -l7 }\n");
        assert_eq!(one(&laughs), Why::TooLong);

        let long = format!("picker-no-matches = {}\n", "x".repeat(MAX_TEXT + 1));
        assert_eq!(one(&long), Why::TooLong);

        let branches = "{ -e }".repeat(90);
        let mut empties = String::from("-e = { \"\" }\n");
        empties.push_str(&format!(
            "-f = {branches}\npicker-no-matches = {}\n",
            "{ -f }".repeat(90)
        ));
        assert_eq!(one(&empties), Why::TooLong);
    }

    #[test]
    fn a_deep_message_is_refused_and_not_followed() {
        for deep in [
            format!(
                "picker-no-matches = {}\"a\"{}\n",
                "{ ".repeat(200_000),
                " }".repeat(200_000)
            ),
            format!(
                "picker-no-matches = {}\"a\"{}\n",
                "{ ".repeat(500),
                " }".repeat(500)
            ),
            format!(
                "picker-no-matches = {}\"a\"{}\n",
                "{ ".repeat(20),
                " }".repeat(20)
            ),
            format!("picker-no-matches = {}1\n", "{ F(".repeat(100_000)),
        ] {
            assert_eq!(
                refused(&format!("{HEAD}{deep}")),
                Refusal::TooDeep { line: 4 }
            );
        }
    }

    #[test]
    fn a_big_file_of_small_messages_is_quick() {
        let mut text = HEAD.to_string();
        for n in 0..120_000 {
            text.push_str(&format!("junk-{n} = {{ -t }}\n"));
        }

        let start = std::time::Instant::now();
        assert!(check(text.as_bytes(), "x.ftl").is_ok());
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }
}
