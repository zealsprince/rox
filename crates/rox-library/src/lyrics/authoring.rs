//! Edits the lyrics editor makes to a sheet's text: stamping lines and words, adding
//! translations, readings and voices, writing headers. Each works on the whole text and
//! hands back the new text, so the editor can splice in only the span that changed and keep
//! its undo history. Rows are the text split on `\n`, the same rows the editor's cursor
//! counts.

use std::ops::Range;

use super::{
    bracket, format_stamp, parse_sheet, parse_time, stamp_body, strip_leading_stamps, voice_mark,
};
use super::{xlrc, xlrc::is_kanji};

/// A text after an edit, with where the cursor goes as a byte offset into it.
#[derive(Clone, Debug, PartialEq)]
pub struct Edited {
    pub text: String,
    pub cursor: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Blank,
    Header,
    Translation,
    Background,
    Lyric,
}

pub fn row_kind(row: &str) -> Row {
    let line = row.trim_end();
    if line.trim().is_empty() {
        return Row::Blank;
    }
    if xlrc::translation(line).is_some() {
        return Row::Translation;
    }
    if xlrc::background(line).is_some() {
        return Row::Background;
    }

    let timed = matches!(super::scan_head(line), super::Head::Timed { .. });
    match !timed && xlrc::header(line).is_some() {
        true => Row::Header,
        false => Row::Lyric,
    }
}

/// The parts of a lyric row before its words: the stamps, then an optional voice. A voice
/// counts without a stamp too, since a line gets its voice before it's synced.
struct Head<'a> {
    stamped: bool,
    voice: Option<(Range<usize>, &'a str)>,
    stamps_end: usize,
    body: usize,
    /// Where the words stop: ahead of the bracket that closes a background row.
    end: usize,
}

fn head(row: &str) -> Head<'_> {
    let mut at = row.len() - row.trim_start().len();
    if row_kind(row) == Row::Background {
        let words = &row[at + "[bg:".len()..];
        let body = row.len() - words.trim_start().len();

        // Its line has the stamp, so the row never takes one.
        return Head {
            stamped: true,
            voice: None,
            stamps_end: body,
            body,
            end: row.trim_end().len() - 1,
        };
    }

    let mut stamped = false;
    while let Some(inner) = bracket(&row[at..]) {
        if parse_time(inner).is_none() {
            break;
        }
        stamped = true;
        at += inner.len() + 2;
        at += row[at..].len() - row[at..].trim_start().len();
    }
    let stamps_end = at;

    // Without a stamp, `v1:` is words.
    let voice = voice_mark(&row[at..])
        .filter(|mark| mark.tagged || stamped)
        .map(|mark| (at..at + mark.len, mark.label));
    if let Some((range, _)) = &voice {
        at = range.end;
        at += row[at..].len() - row[at..].trim_start().len();
    }

    Head {
        stamped,
        voice,
        stamps_end,
        body: at,
        end: row.len(),
    }
}

/// Where each word a tap can stamp starts in a row's body, and whether a word stamp
/// already opens it. Words split on spaces. Japanese also splits where kanji follow kana,
/// so `夜[よる]の空[そら]に` taps as `夜[よる]の` and `空[そら]に`; a reading rides with its kanji.
/// Chinese, with no kana to go by, taps per character.
fn words(body: &str) -> Vec<(usize, bool)> {
    let kana = body.chars().any(is_kana_char);
    let mut out = Vec::new();
    let mut stamp = false;
    let mut open = false;
    let mut prev: Option<char> = None;
    let mut ix = 0;

    while let Some(c) = body[ix..].chars().next() {
        let rest = &body[ix..];

        if c == '<'
            && let Some(close) = rest.find('>')
            && parse_time(&rest[1..close]).is_some()
        {
            stamp = true;
            open = false;
            ix += close + 1;
            continue;
        }

        if c == '['
            && prev.is_some_and(is_kanji)
            && let Some(reading) = bracket(rest).filter(|r| xlrc::is_kana(r))
        {
            ix += reading.len() + 2;
            continue;
        }

        if c.is_whitespace() {
            open = false;
            prev = None;
            ix += c.len_utf8();
            continue;
        }

        let splits = match prev {
            Some(p) if kana => is_kanji(c) && !is_kanji(p),
            Some(p) => is_kanji(c) || (is_kanji(p) && c.is_alphanumeric()),
            None => true,
        };
        if !open || splits {
            out.push((ix, stamp));
            stamp = false;
            open = true;
        }
        prev = Some(c);
        ix += c.len_utf8();
    }
    out
}

fn is_kana_char(c: char) -> bool {
    let mut one = [0u8; 4];
    xlrc::is_kana(c.encode_utf8(&mut one))
}

/// The word a tap stamps next: the first after the last stamped one, so a tap never goes
/// back over a word the user skipped.
fn next_word(words: &[(usize, bool)]) -> Option<usize> {
    let from = words
        .iter()
        .rposition(|(_, stamped)| *stamped)
        .map_or(0, |ix| ix + 1);
    (from < words.len()).then_some(from)
}

fn rows(text: &str) -> Vec<&str> {
    text.split('\n').collect()
}

fn row_start(rows: &[&str], row: usize) -> usize {
    rows[..row].iter().map(|r| r.len() + 1).sum()
}

fn has_words(row: &str) -> bool {
    row_kind(row) == Row::Lyric && {
        let head = head(row);
        !words(&row[head.body..]).is_empty()
    }
}

/// The first row from `from` on that holds words, the rows a stamp or a tool moves through.
fn next_lyric(rows: &[&str], from: usize) -> Option<usize> {
    (from..rows.len()).find(|&ix| has_words(rows[ix]))
}

/// The first row from `from` on whose words take times: a lyric row, or a background row with
/// a lyric row above it. One with none above may be a header.
fn next_sung(rows: &[&str], from: usize) -> Option<usize> {
    (from..rows.len()).find(|&ix| match row_kind(rows[ix]) {
        Row::Background => {
            let head = head(rows[ix]);
            lyric_above(rows, ix).is_some() && !words(&rows[ix][head.body..head.end]).is_empty()
        }
        _ => has_words(rows[ix]),
    })
}

/// The lyric row a background row backs.
fn lyric_above(rows: &[&str], row: usize) -> Option<usize> {
    let above = (0..row).rev().find(|&ix| {
        !matches!(
            row_kind(rows[ix]),
            Row::Translation | Row::Background | Row::Blank
        )
    })?;

    (row_kind(rows[above]) == Row::Lyric).then_some(above)
}

/// The row a cursor on `row` speaks for: the row itself when it holds words, the lyric row
/// above when it sits on that row's translations or background vocals.
pub fn lyric_row(text: &str, row: usize) -> Option<usize> {
    let rows = rows(text);
    let mut ix = row.min(rows.len().saturating_sub(1));
    loop {
        match row_kind(rows[ix]) {
            Row::Lyric if has_words(rows[ix]) => return Some(ix),
            Row::Translation | Row::Background if ix > 0 => ix -= 1,
            _ => return None,
        }
    }
}

/// Writes `at` at the start of `row` and moves to the next row. Translation, background and
/// header rows never take a stamp: the stamp goes to the next row that can, and the cursor skips them
/// after it. A blank row takes one, which marks a gap. `at` of `None` only moves on.
pub fn stamp_line(text: &str, row: usize, at: Option<f64>) -> Edited {
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let stampable = |line: &str| {
        !matches!(
            row_kind(line),
            Row::Translation | Row::Background | Row::Header
        )
    };
    let from = row.min(lines.len() - 1);

    let ix = match (from..lines.len()).find(|&ix| stampable(&lines[ix])) {
        Some(ix) => ix,
        None => {
            lines.push(String::new());
            lines.len() - 1
        }
    };
    if let Some(at) = at {
        let body = strip_leading_stamps(&lines[ix]).to_owned();
        lines[ix] = format!("{}{body}", format_stamp(at));
    }

    let next = match (ix + 1..lines.len()).find(|&next| stampable(&lines[next])) {
        Some(next) => next,
        None => {
            lines.push(String::new());
            lines.len() - 1
        }
    };
    let text = lines.join("\n");
    let rows = rows(&text);

    Edited {
        cursor: row_start(&rows, next),
        text,
    }
}

/// Stamps the next word on `row` at `at`, or on the next row with words once that row's
/// are all stamped. A row with no line stamp gets one at the same time, since XLRC needs it
/// under word stamps. The cursor lands on the word the next tap stamps.
pub fn stamp_word(text: &str, row: usize, at: f64) -> Option<Edited> {
    let rows = rows(text);
    let mut ix = row.min(rows.len() - 1);
    let (ix, word) = loop {
        ix = next_sung(&rows, ix)?;
        let line = rows[ix];
        let head = head(line);
        let words = words(&line[head.body..head.end]);
        if let Some(next) = next_word(&words) {
            break (ix, head.body + words[next].0);
        }
        ix += 1;
    };

    let start = row_start(&rows, ix);
    let line = rows[ix];
    let mut stamped = String::with_capacity(line.len() + 24);
    if !head(line).stamped {
        stamped.push_str(&format_stamp(at));
    }
    stamped.push_str(&line[..word]);
    stamped.push('<');
    stamped.push_str(&stamp_body(at, 2));
    stamped.push('>');
    stamped.push_str(&line[word..]);

    let mut out = String::with_capacity(text.len() + 24);
    out.push_str(&text[..start]);
    out.push_str(&stamped);
    out.push_str(&text[start + line.len()..]);

    let rows = self::rows(&out);
    let head = head(rows[ix]);
    let words = words(&rows[ix][head.body..head.end]);
    let cursor = match next_word(&words) {
        Some(next) => row_start(&rows, ix) + head.body + words[next].0,
        None => match next_sung(&rows, ix + 1) {
            Some(next) => row_start(&rows, next),
            None => row_start(&rows, ix) + rows[ix].len(),
        },
    };

    Some(Edited { text: out, cursor })
}

fn eol(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r" } else { "" }
}

/// The rows under `lyric` that carry its translations, with any background rows among them.
fn translation_rows(rows: &[&str], lyric: usize) -> Range<usize> {
    let end = (lyric + 1..rows.len())
        .find(|&ix| !matches!(row_kind(rows[ix]), Row::Translation | Row::Background))
        .unwrap_or(rows.len());
    lyric + 1..end
}

fn translation_lang(row: &str) -> Option<&str> {
    let rest = row.trim_start().strip_prefix("[>")?;
    Some(rest.split_once(']')?.0)
}

pub fn translation_of(text: &str, lyric: usize, lang: &str) -> Option<String> {
    let rows = rows(text);
    translation_rows(&rows, lyric).find_map(|ix| match xlrc::translation(rows[ix].trim_end()) {
        Some(Ok((translation, _))) if translation.lang.eq_ignore_ascii_case(lang) => {
            Some(translation.text)
        }
        _ => None,
    })
}

/// Writes `value` as the `lang` translation of the lyric row `lyric`, replacing one that's
/// there; an empty value removes it. A `[langs]` header that doesn't list the language gets
/// it. The cursor moves to the next lyric row, so translating a sheet is type, Enter, type.
pub fn set_translation(text: &str, lyric: usize, lang: &str, value: &str) -> Edited {
    let rows = rows(text);
    let block = translation_rows(&rows, lyric);
    let found = block
        .clone()
        .find(|&ix| translation_lang(rows[ix]).is_some_and(|l| l.eq_ignore_ascii_case(lang)));

    let value = value.trim();
    let written = format!("[>{lang}]{value}{}", eol(text));
    let mut lines: Vec<String> = rows.iter().map(|r| (*r).to_owned()).collect();
    let mut next = block.end;
    match (found, value.is_empty()) {
        (Some(ix), true) => {
            lines.remove(ix);
            next -= 1;
        }
        (Some(ix), false) => lines[ix] = written,
        (None, true) => {}
        (None, false) => {
            let above = block
                .clone()
                .rfind(|&ix| row_kind(rows[ix]) == Row::Translation)
                .unwrap_or(lyric);
            lines.insert(above + 1, written);
            next += 1;
        }
    }
    if !value.is_empty() {
        list_language(&mut lines, lang);
    }

    let text = lines.join("\n");
    let rows = self::rows(&text);
    let cursor = match next_lyric(&rows, next) {
        Some(row) => row_start(&rows, row),
        None => {
            let last = next.min(rows.len()) - 1;
            row_start(&rows, last) + rows[last].len()
        }
    };

    Edited { text, cursor }
}

fn list_language(lines: &mut [String], lang: &str) {
    let Some(ix) = lines.iter().position(|line| {
        xlrc::header(line.trim_end()).is_some_and(|(key, _)| key.eq_ignore_ascii_case("langs"))
    }) else {
        return;
    };
    let (_, value) = xlrc::header(lines[ix].trim_end()).unwrap_or_default();
    let mut langs: Vec<&str> = value
        .split(',')
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if langs.iter().any(|l| l.eq_ignore_ascii_case(lang)) {
        return;
    }

    langs.push(lang);
    let cr = if lines[ix].ends_with('\r') { "\r" } else { "" };
    lines[ix] = format!("[langs:{}]{cr}", langs.join(","));
}

/// A kanji run to set a reading over, and the reading it already has.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadingSpot {
    pub base: Range<usize>,
    pub reading: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadingIssue {
    /// Nothing to read: the cursor isn't on kanji in a lyric line.
    NoKanji,
    /// The selection holds more than kanji, and a reading goes over kanji alone.
    NotKanji,
    /// A reading is written in hiragana or katakana.
    NotKana,
}

/// The kanji a reading would go over: the selection when there is one, or else the run the
/// cursor sits in or just after.
pub fn reading_spot(text: &str, selection: Range<usize>) -> Result<ReadingSpot, ReadingIssue> {
    let rows = rows(text);
    let row = text[..selection.start].matches('\n').count();
    let start = row_start(&rows, row);
    let line = rows[row];
    let (from, to) = (selection.start - start, selection.end - start);
    let sung = matches!(row_kind(line), Row::Lyric | Row::Background);
    if to > line.len() || !sung || from < head(line).body {
        return Err(ReadingIssue::NoKanji);
    }

    let base = match from == to {
        true => kanji_around(line, from).ok_or(ReadingIssue::NoKanji)?,
        false => selected_kanji(line, from..to)?,
    };
    let reading = bracket(&line[base.end..])
        .filter(|r| xlrc::is_kana(r))
        .map(str::to_owned);

    Ok(ReadingSpot {
        base: start + base.start..start + base.end,
        reading,
    })
}

fn selected_kanji(line: &str, range: Range<usize>) -> Result<Range<usize>, ReadingIssue> {
    let picked = &line[range.clone()];
    let lead = picked.len() - picked.trim_start().len();
    let from = range.start + lead;

    // A selection of only spaces trims to an empty run, which reads as no kanji.
    let mut base = from..from + picked.trim().len();

    // A selection that takes the reading along with its kanji means the kanji.
    if let Some(open) = line[base.clone()].find('[')
        && bracket(&line[base.start + open..])
            .is_some_and(|r| xlrc::is_kana(r) && base.start + open + r.len() + 2 == base.end)
    {
        base.end = base.start + open;
    }

    match !base.is_empty() && line[base.clone()].chars().all(is_kanji) {
        true => Ok(base),
        false => Err(ReadingIssue::NotKanji),
    }
}

fn kanji_around(line: &str, at: usize) -> Option<Range<usize>> {
    let start = line[..at]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_kanji(*c))
        .last()
        .map_or(at, |(ix, _)| ix);
    let end = at
        + line[at..]
            .char_indices()
            .take_while(|(_, c)| is_kanji(*c))
            .last()
            .map_or(0, |(ix, c)| ix + c.len_utf8());
    if start < end {
        return Some(start..end);
    }

    // Just after a reading: the kanji under it.
    let open = line[..at].strip_suffix(']')?.rfind('[')?;
    xlrc::is_kana(&line[open + 1..at - 1])
        .then(|| kanji_around(line, open))
        .flatten()
}

/// Sets `reading` over the kanji at `base`, replacing the one there; an empty reading
/// removes it. The cursor moves to the end of the next kanji run without a reading, which is
/// where the next reading goes.
pub fn set_reading(text: &str, base: Range<usize>, reading: &str) -> Result<Edited, ReadingIssue> {
    let reading = reading.trim();
    if !reading.is_empty() && !xlrc::is_kana(reading) {
        return Err(ReadingIssue::NotKana);
    }

    let old = bracket(&text[base.end..])
        .filter(|r| xlrc::is_kana(r))
        .map_or(0, |r| r.len() + 2);
    let written = match reading.is_empty() {
        true => String::new(),
        false => format!("[{reading}]"),
    };

    let mut out = String::with_capacity(text.len() + written.len());
    out.push_str(&text[..base.end]);
    out.push_str(&written);
    out.push_str(&text[base.end + old..]);

    let after = base.end + written.len();
    let cursor = next_bare_kanji(&out, after).unwrap_or(after);
    Ok(Edited { text: out, cursor })
}

/// The end of the first kanji run from `from` on with no reading after it, in lyric and
/// background rows.
pub fn next_bare_kanji(text: &str, from: usize) -> Option<usize> {
    let rows = rows(text);
    let first = text[..from].matches('\n').count();
    for (ix, line) in rows.iter().enumerate().skip(first) {
        if !matches!(row_kind(line), Row::Lyric | Row::Background) {
            continue;
        }
        let start = row_start(&rows, ix);
        let mut at = head(line).body.max(from.saturating_sub(start));

        while at < line.len() {
            let Some((offset, _)) = line[at..].char_indices().find(|(_, c)| is_kanji(*c)) else {
                break;
            };
            let run = at + offset;
            let end = kanji_around(line, run).map_or(run + 3, |r| r.end);
            let read = bracket(&line[end..]).is_some_and(xlrc::is_kana);
            if !read {
                return Some(start + end);
            }
            at = end;
        }
    }
    None
}

/// Every voice the sheet names, in the order they first sing.
pub fn voices(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in rows(text) {
        if row_kind(line) != Row::Lyric {
            continue;
        }
        if let Some((_, label)) = head(line).voice
            && !label.trim().is_empty()
            && !found.iter().any(|known| known == label)
        {
            found.push(label.to_string());
        }
    }
    found
}

pub fn voice_of(text: &str, row: usize) -> Option<String> {
    let line = *rows(text).get(row)?;
    head(line).voice.map(|(_, label)| label.to_string())
}

/// A voice label the sheet can hold: one line, no closing bracket.
pub fn voice_label(label: &str) -> Option<&str> {
    let label = label.trim();
    (!label.is_empty() && !label.contains([']', '[', '\n', '\r'])).then_some(label)
}

/// Gives every lyric row in `rows` the voice `voice`, or none. The cursor moves to the lyric
/// row after them, so a duet is assigned a line at a time.
pub fn set_voice(text: &str, rows: Range<usize>, voice: Option<&str>) -> Edited {
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let end = rows.end.min(lines.len());
    for line in &mut lines[rows.start.min(end)..end] {
        if !has_words(line) {
            continue;
        }
        let head = head(line);
        let tag = voice.map(|v| format!("[v:{v}]")).unwrap_or_default();
        *line = match head.voice {
            Some((range, _)) => {
                let keep = &line[range.end..];
                let keep = match voice {
                    Some(_) => keep,
                    None => keep.trim_start(),
                };
                format!("{}{tag}{keep}", &line[..range.start])
            }
            None => format!(
                "{}{tag}{}",
                &line[..head.stamps_end],
                &line[head.stamps_end..]
            ),
        };
    }

    let text = lines.join("\n");
    let all = self::rows(&text);
    let cursor = match next_lyric(&all, end) {
        Some(next) => row_start(&all, next),
        None => {
            let last = end.max(1) - 1;
            row_start(&all, last) + all[last].len()
        }
    };

    Edited { text, cursor }
}

/// The headers the editor's Details form holds. An empty field has no header.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub length: String,
    pub by: String,
    pub lang: String,
}

impl Details {
    fn fields(&self) -> [(&'static str, &str); 6] {
        [
            ("ti", &self.title),
            ("ar", &self.artist),
            ("al", &self.album),
            ("length", &self.length),
            ("by", &self.by),
            ("lang", &self.lang),
        ]
    }
}

pub fn details(text: &str) -> Details {
    let meta = parse_sheet(text).meta;
    let own = |value: Option<String>| value.unwrap_or_default();
    Details {
        title: own(meta.title),
        artist: own(meta.artist),
        album: own(meta.album),
        length: own(meta.length),
        by: own(meta.by),
        lang: own(meta.lang),
    }
}

/// A track length as the `[length]` header writes it.
pub fn length_tag(secs: f64) -> String {
    let total = secs.max(0.0).round() as u64;
    format!("{:02}:{:02}", total / 60, total % 60)
}

pub const XLRC_VERSION: &str = "0.1";

/// Writes `details` into the sheet's headers, editing each where it is and adding the
/// missing ones to the header block at the top. `[langs]` follows the language and the
/// translations the sheet carries, original first as the spec asks. `[xlrc]` goes in once
/// the sheet uses XLRC, and an existing one keeps its version.
pub fn set_details(text: &str, details: &Details) -> String {
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let cr = eol(text);
    let mut added: Vec<String> = Vec::new();

    let mut put = |lines: &mut Vec<String>, key: &str, value: Option<&str>| {
        let found = lines.iter().position(|line| {
            row_kind(line) == Row::Header
                && xlrc::header(line.trim_end()).is_some_and(|(k, _)| k.eq_ignore_ascii_case(key))
        });
        match (found, value) {
            (Some(ix), None) => {
                lines.remove(ix);
            }
            (Some(ix), Some(value)) => lines[ix] = format!("[{key}:{value}]{cr}"),
            (None, Some(value)) => added.push(format!("[{key}:{value}]{cr}")),
            (None, None) => {}
        }
    };

    for (key, value) in details.fields() {
        let value = value.trim();
        put(&mut lines, key, (!value.is_empty()).then_some(value));
    }

    let sheet = parse_sheet(&lines.join("\n"));
    let lang = details.lang.trim();
    let mut langs: Vec<&str> = Vec::new();
    for line in &sheet.lines {
        for translation in &line.translations {
            if !langs
                .iter()
                .any(|l| l.eq_ignore_ascii_case(&translation.lang))
                && !translation.lang.eq_ignore_ascii_case(lang)
            {
                langs.push(&translation.lang);
            }
        }
    }
    if !langs.is_empty() {
        if !lang.is_empty() {
            langs.insert(0, lang);
        }
        put(&mut lines, "langs", Some(&langs.join(",")));
    }
    if sheet.is_xlrc() && sheet.meta.version.is_none() {
        put(&mut lines, "xlrc", Some(XLRC_VERSION));
    }

    if !added.is_empty() {
        let top = lines
            .iter()
            .position(|line| !matches!(row_kind(line), Row::Header | Row::Blank))
            .unwrap_or(lines.len());
        let at = lines[..top]
            .iter()
            .rposition(|line| row_kind(line) == Row::Header)
            .map_or(0, |ix| ix + 1);
        let open = at == 0 && lines.first().is_some_and(|l| row_kind(l) != Row::Blank);
        if open && !lines.iter().all(|l| l.trim().is_empty()) {
            added.push(cr.to_string());
        }
        lines.splice(at..at, added);
    }

    lines.join("\n")
}

/// Takes the word stamps out of every lyric and background row, and the line stamps too unless
/// `words_only`. A row that held only a stamp is left blank.
pub fn strip_times(text: &str, words_only: bool) -> String {
    let lines: Vec<String> = rows(text)
        .into_iter()
        .map(|line| {
            match row_kind(line) {
                Row::Lyric => {}

                Row::Background => {
                    let end = head(line).end;
                    return format!("{}{}", strip_word_stamps(&line[..end]), &line[end..]);
                }

                _ => return line.to_owned(),
            }

            let line = match words_only {
                true => line,
                false => strip_leading_stamps(line),
            };
            strip_word_stamps(line)
        })
        .collect();
    lines.join("\n")
}

fn strip_word_stamps(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    let mut removed = false;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        match rest.find('>') {
            Some(close) if parse_time(&rest[1..close]).is_some() => {
                rest = &rest[close + 1..];
                removed = true;
            }
            _ => {
                out.push('<');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);

    // A stamp after the last word marked where it ends; the space before it goes too.
    if removed {
        let cr = out.ends_with('\r');
        let kept = out
            .trim_end_matches('\r')
            .trim_end_matches([' ', '\t'])
            .len();
        out.truncate(kept);
        if cr {
            out.push('\r');
        }
    }
    out
}

/// The span `old` and `new` differ over, as a range into each, never splitting a character.
pub fn splice(old: &str, new: &str) -> (Range<usize>, Range<usize>) {
    let mut prefix = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(prefix) || !new.is_char_boundary(prefix) {
        prefix -= 1;
    }

    let room = old.len().min(new.len()) - prefix;
    let mut suffix = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(old.len() - suffix) || !new.is_char_boundary(new.len() - suffix) {
        suffix -= 1;
    }

    (prefix..old.len() - suffix, prefix..new.len() - suffix)
}

/// Where `at`, a byte offset into `old`, sits after `old` becomes `new`.
pub fn carry_cursor(old: &str, new: &str, at: usize) -> usize {
    let (was, is) = splice(old, new);
    if at <= was.start {
        at
    } else if at >= was.end {
        at - was.end + is.end
    } else {
        is.end
    }
}

/// The 0-based row and character column of the byte offset `at`.
pub fn line_col(text: &str, at: usize) -> (u32, u32) {
    let before = &text[..at.min(text.len())];
    let row = before.matches('\n').count();
    let col = before.rsplit('\n').next().unwrap_or("").chars().count();
    (row as u32, col as u32)
}

#[cfg(test)]
#[path = "authoring_tests.rs"]
mod tests;
