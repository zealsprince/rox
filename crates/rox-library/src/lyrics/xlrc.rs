//! The parts of a lyric sheet that XLRC adds over LRC: header metadata, `[>lang]`
//! translation lines, `[v:label]` voices and furigana written as `漢字[かんじ]`. Timestamps
//! and word stamps stay with the LRC core in the parent module, which calls in here line by
//! line. Nothing here decides what a line means on its own; it answers the questions the
//! parser asks of one.

use super::{Meta, Translation, Warning};

/// A line that is one `[key:value]` tag and nothing else. Timestamps never match, since a
/// key starts with a letter.
pub(super) fn header(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line
        .trim()
        .strip_prefix('[')?
        .strip_suffix(']')?
        .split_once(':')?;
    let mut chars = key.chars();
    let keyed = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');

    (keyed && !value.contains(']')).then_some((key, value))
}

/// What a `[bg:words]` row holds. The bracket closes at the end of the row, past the word
/// stamps and readings inside it.
///
/// XLRC has no such row. Word-synced LRC from other tools does, under the line it backs:
/// `[bg:<00:12.30>ooh <00:12.90>]`.
pub(super) fn background(line: &str) -> Option<&str> {
    line.trim().strip_prefix("[bg:")?.strip_suffix(']')
}

pub(super) fn apply_header(meta: &mut Meta, key: &str, value: &str) -> Result<(), Warning> {
    let text = Some(value.to_string());
    match key.to_ascii_lowercase().as_str() {
        "ti" => meta.title = text,
        "ar" => meta.artist = text,
        "al" => meta.album = text,
        "length" => meta.length = text,
        "by" => meta.by = text,
        "lang" => meta.lang = text,
        "xlrc" => meta.version = text,

        "langs" => {
            meta.langs = value
                .split(',')
                .map(str::trim)
                .filter(|lang| !lang.is_empty())
                .map(str::to_string)
                .collect();
        }

        // The first offset that reads wins; a later one never moves a sheet already shifted.
        "offset" => {
            let Ok(ms) = value.trim().parse::<f64>() else {
                return Err(Warning::MalformedOffset);
            };
            if meta.offset_ms.is_none() && ms.is_finite() {
                meta.offset_ms = Some(ms);
            }
        }

        _ => meta.other.push((key.to_string(), value.to_string())),
    }
    Ok(())
}

/// A `[>lang]` line: `None` when it isn't one, `Some(Err)` when the tag is malformed. A
/// voice on it is dropped, since a translation takes its parent's.
pub(super) fn translation(line: &str) -> Option<Result<(Translation, Option<Warning>), Warning>> {
    let rest = line.trim_start().strip_prefix("[>")?;
    let Some((lang, text)) = rest.split_once(']') else {
        return Some(Err(Warning::MalformedTranslation));
    };
    if !language_tag(lang) {
        return Some(Err(Warning::MalformedTranslation));
    }

    let (text, warning) = match text.strip_prefix("[v:").and_then(|v| v.split_once(']')) {
        Some((_, after)) => (after, Some(Warning::TranslationVoice)),
        None => (text, None),
    };
    let translation = Translation {
        lang: lang.to_string(),
        text: text.trim().to_string(),
    };

    Some(Ok((translation, warning)))
}

/// BCP 47 in shape only: alphanumeric subtags joined by hyphens. Parsers keep any code that
/// fits, known or not.
pub(super) fn language_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag
            .split('-')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric()))
}

pub(super) fn is_kana(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|c| {
            matches!(c,
                '\u{3040}'..='\u{309f}'
                | '\u{30a0}'..='\u{30ff}'
                | '\u{31f0}'..='\u{31ff}'
                | '\u{ff66}'..='\u{ff9f}')
        })
}

pub(super) fn is_kanji(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9fff}' | '々' | '〆' | 'ヵ' | 'ヶ')
}

/// Where the kanji run that ends `text` starts, never reaching back past `floor`. A reading
/// sits over that run and nothing before it.
pub(super) fn ruby_base(text: &str, floor: usize) -> Option<usize> {
    let mut start = text.len();
    for (ix, c) in text[floor..].char_indices().rev() {
        if !is_kanji(c) {
            break;
        }
        start = floor + ix;
    }

    (start < text.len()).then_some(start)
}

/// A reading after a word of kana and kanji mixed, where the spec wants the kanji annotated
/// on its own.
pub(super) fn mixed_base(text: &str, floor: usize) -> bool {
    let (mut kana, mut kanji) = (false, false);
    for c in text[floor..].chars().rev() {
        let mut one = [0u8; 4];
        if is_kana(c.encode_utf8(&mut one)) {
            kana = true;
        } else if is_kanji(c) {
            kanji = true;
        } else {
            break;
        }
    }

    kana && kanji
}

#[cfg(test)]
#[path = "xlrc_tests.rs"]
mod tests;
