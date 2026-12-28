use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::writer::{self, Change, Field, WriteError};

pub mod authoring;
pub mod held;
mod xlrc;

/// In the order a load tries them, so an `.xlrc` beside an `.lrc` wins.
const SIDECAR_EXTS: [&str; 3] = ["xlrc", "lrc", "txt"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Tag,
    Sidecar(PathBuf),
    Store(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Subject {
    File(PathBuf),
    Remote(String),
}

impl Subject {
    pub fn remote(fragment: &str) -> Subject {
        Subject::Remote(format!("track:{fragment}"))
    }

    pub fn song(artist: &str, title: &str) -> Option<Subject> {
        let artist = artist.trim();
        let title = title.trim();
        if artist.is_empty() || title.is_empty() {
            return None;
        }

        let mut id = String::from("song:");
        id.push_str(&artist.to_lowercase());
        id.push('\u{1}');
        id.push_str(&title.to_lowercase());

        Some(Subject::Remote(id))
    }

    pub fn file(&self) -> Option<&Path> {
        match self {
            Subject::File(path) => Some(path),
            Subject::Remote(_) => None,
        }
    }

    /// A file hashes its bare path: changing that orphans every existing store sheet.
    fn ident(&self) -> &[u8] {
        match self {
            Subject::File(path) => path.as_os_str().as_encoded_bytes(),
            Subject::Remote(id) => id.as_bytes(),
        }
    }
}

impl From<PathBuf> for Subject {
    fn from(path: PathBuf) -> Self {
        Subject::File(path)
    }
}

#[derive(Clone, Debug)]
pub struct Word {
    pub at: f64,
    pub range: Range<usize>,
}

/// A reading set over `range` of its line's text: furigana over a run of kanji.
#[derive(Clone, Debug, PartialEq)]
pub struct Ruby {
    pub range: Range<usize>,
    pub reading: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Translation {
    pub lang: String,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct Line {
    pub at: Option<f64>,
    pub text: String,
    pub words: Vec<Word>,
    pub end: Option<f64>,
    pub voice: Option<String>,
    pub ruby: Vec<Ruby>,
    pub translations: Vec<Translation>,
    /// The `[bg:]` rows under the line. Each has its own word times, and always an `at`.
    pub background: Vec<Line>,
    /// A blank row stands above it in a synced sheet, whose blank rows make no line of their own.
    pub after_blank: bool,
}

impl Line {
    pub fn translation(&self, lang: &str) -> Option<&Translation> {
        self.translations.iter().find(|t| t.lang == lang)
    }
}

/// The sheet's header tags. Only `offset` changes how the sheet plays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub length: Option<String>,
    pub by: Option<String>,
    pub offset_ms: Option<f64>,
    pub lang: Option<String>,
    pub langs: Vec<String>,
    pub version: Option<String>,
    pub other: Vec<(String, String)>,
}

/// What the parser stepped over. A sheet with warnings still plays whatever it could read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    MalformedOffset,
    OrphanTranslation,
    OrphanBackground,
    MalformedTranslation,
    TranslationVoice,
    MalformedTimestamp,
    MalformedWordTimestamp,
    MalformedFurigana,
    EmptyVoice,
    UnrecognizedLine,
}

impl Warning {
    /// The reference parser's code for the same warning, where it has one.
    pub fn code(self) -> &'static str {
        match self {
            Warning::MalformedOffset => "malformed-offset",
            Warning::OrphanTranslation => "orphan-translation",
            Warning::OrphanBackground => "orphan-background",
            Warning::MalformedTranslation => "malformed-translation",
            Warning::TranslationVoice => "translation-voice",
            Warning::MalformedTimestamp => "malformed-timestamp",
            Warning::MalformedWordTimestamp => "malformed-word-timestamp",
            Warning::MalformedFurigana => "malformed-furigana",
            Warning::EmptyVoice => "empty-voice",
            Warning::UnrecognizedLine => "unrecognized-line",
        }
    }
}

/// A parsed sheet. `warnings` pairs each with its 1-based row in the text.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub lines: Vec<Line>,
    pub synced: bool,
    pub meta: Meta,
    pub warnings: Vec<(usize, Warning)>,
    /// A line names its voice as XLRC writes it.
    tagged_voices: bool,
}

impl Sheet {
    /// Whether the sheet uses anything LRC can't carry.
    pub fn is_xlrc(&self) -> bool {
        let meta = &self.meta;
        let lines = self.lines.iter().any(|line| {
            let background = line.background.iter().any(|row| !row.ruby.is_empty());
            background || !line.ruby.is_empty() || !line.translations.is_empty()
        });

        self.tagged_voices
            || lines
            || meta.lang.is_some()
            || !meta.langs.is_empty()
            || meta.version.is_some()
    }

    pub fn format(&self) -> Format {
        match (self.is_xlrc(), self.synced) {
            (true, _) => Format::Xlrc,
            (false, true) => Format::Lrc,
            (false, false) => Format::Plain,
        }
    }
}

/// What a sheet's text amounts to, which is what a save writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Xlrc,
    Lrc,
    Plain,
}

/// A BCP 47 tag in shape, which is all a `[>lang]` row checks.
pub fn is_language_tag(tag: &str) -> bool {
    xlrc::language_tag(tag)
}

pub struct Lyrics {
    pub source: Source,
    pub text: String,
    pub lines: Vec<Line>,
    pub synced: bool,
    pub meta: Meta,
}

impl Lyrics {
    pub fn from_text(text: String, source: Source) -> Lyrics {
        let sheet = parse_sheet(&text);
        Lyrics {
            source,
            text,
            lines: sheet.lines,
            synced: sheet.synced,
            meta: sheet.meta,
        }
    }

    /// The words as they're sung, one line per row with a blank one between verses: no stamps,
    /// headers, voices, readings or translations. Background vocals follow the line they back.
    pub fn plain(&self) -> String {
        let mut rows: Vec<String> = Vec::new();
        for line in &self.lines {
            if self.synced {
                if line.after_blank {
                    rows.push(String::new());
                }
                rows.push(line.text.clone());
                rows.extend(line.background.iter().map(|row| row.text.clone()));
            } else {
                rows.extend(unsynced_words(&line.text));
            }
        }

        rows.dedup_by(|next, last| next.trim().is_empty() && last.trim().is_empty());
        rows.join("\n").trim_matches('\n').to_string()
    }

    /// Every translation language the sheet carries, in the order its `langs` header lists
    /// them and then as they first appear.
    pub fn languages(&self) -> Vec<String> {
        let mut found: Vec<&str> = Vec::new();
        for line in &self.lines {
            for translation in &line.translations {
                if !found.contains(&translation.lang.as_str()) {
                    found.push(&translation.lang);
                }
            }
        }

        let mut ordered: Vec<String> = self
            .meta
            .langs
            .iter()
            .filter(|lang| found.contains(&lang.as_str()))
            .cloned()
            .collect();
        for lang in found {
            if !ordered.iter().any(|known| known == lang) {
                ordered.push(lang.to_string());
            }
        }
        ordered
    }
}

/// The words in a row of a sheet that isn't synced, which can still have marks from before its
/// stamps were taken out. None for a row that holds no words. A `[Chorus: Name]` stays: it only
/// looks like a header.
fn unsynced_words(row: &str) -> Option<String> {
    if xlrc::translation(row).is_some() {
        return None;
    }
    if let Some((key, value)) = xlrc::header(row).filter(|(key, _)| *key != "bg") {
        let mut meta = Meta::default();
        let known = xlrc::apply_header(&mut meta, key, value).is_err() || meta.other.is_empty();
        return (!known).then(|| row.to_string());
    }

    let words = xlrc::background(row).unwrap_or(row);
    let voice = voice_mark(words.trim_start()).filter(|mark| mark.tagged);
    let words = match voice {
        Some(mark) => words.trim_start()[mark.len..].trim_start(),
        None => words,
    };
    Some(scan_body(words, 0, &mut Vec::new()).text)
}

pub fn load(subject: &Subject, store_dir: Option<&Path>) -> Option<Lyrics> {
    if marked_none(subject, store_dir) {
        return None;
    }
    if let Some((text, source)) = sheet_text(subject, store_dir) {
        return Some(Lyrics::from_text(text, source));
    }
    Some(Lyrics::from_text(tag_lyrics(subject.file()?)?, Source::Tag))
}

/// The text of the sheet a load shows ahead of the file's tag, with where it is.
fn sheet_text(subject: &Subject, store_dir: Option<&Path>) -> Option<(String, Source)> {
    if let Some(path) = subject.file() {
        for side in sidecar_candidates(path) {
            if !crate::regular_file(&side) {
                continue;
            }

            if let Ok(text) = fs::read_to_string(&side)
                && !text.trim().is_empty()
            {
                return Some((text, Source::Sidecar(side)));
            }
        }
    }

    let file = store_file(store_dir?, subject);
    let text = fs::read_to_string(&file).ok()?;
    (!text.trim().is_empty()).then_some((text, Source::Store(file)))
}

pub fn has_sheet_file(subject: &Subject, store_dir: Option<&Path>) -> bool {
    let sidecar = subject
        .file()
        .is_some_and(|path| sidecar_candidates(path).iter().any(|side| side.is_file()));

    sidecar || store_dir.is_some_and(|dir| store_file(dir, subject).is_file())
}

pub(crate) fn tag_lyrics(path: &Path) -> Option<String> {
    writer::read(path)
        .ok()?
        .into_iter()
        .find(|(field, _)| *field == Field::Lyrics)
        .map(|(_, value)| value)
        .filter(|text| !text.trim().is_empty())
}

pub fn wipe(subject: &Subject, store_dir: Option<&Path>) -> Result<(), SaveError> {
    if let Some(path) = subject.file() {
        for side in sidecar_candidates(path) {
            remove_if_present(&side).map_err(|e| format!("remove lyrics file: {e}"))?;
        }
    }
    if let Some(dir) = store_dir {
        remove_if_present(&store_file(dir, subject))
            .map_err(|e| format!("remove lyrics file: {e}"))?;
    }
    if let Some(path) = subject.file()
        && tag_lyrics(path).is_some()
    {
        writer::commit(
            path,
            &[Change {
                field: Field::Lyrics,
                value: None,
            }],
        )?;
    }
    Ok(())
}

fn remove_if_present(file: &Path) -> Result<(), std::io::Error> {
    match fs::remove_file(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Why a lyrics save failed. Only a save into the tag goes through the tag writer.
#[derive(Debug)]
pub enum SaveError {
    Tag(WriteError),
    Other(String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Tag(e) => e.fmt(f),
            SaveError::Other(detail) => f.write_str(detail),
        }
    }
}

impl From<WriteError> for SaveError {
    fn from(error: WriteError) -> Self {
        SaveError::Tag(error)
    }
}

impl From<String> for SaveError {
    fn from(detail: String) -> Self {
        SaveError::Other(detail)
    }
}

pub fn save(
    subject: &Subject,
    target: &Source,
    text: &str,
    store_dir: Option<&Path>,
) -> Result<(), SaveError> {
    match target {
        Source::Tag => {
            let path = subject
                .file()
                .ok_or_else(|| "no file to write lyrics into".to_string())?;
            let value = (!text.trim().is_empty()).then(|| text.to_string());
            writer::commit(
                path,
                &[Change {
                    field: Field::Lyrics,
                    value,
                }],
            )?;
        }
        Source::Sidecar(file) => save_file(&sidecar_path(file, text), text, false)?,
        Source::Store(file) => save_file(file, text, true)?,
    }

    if let Some(dir) = store_dir {
        set_marked_none(subject, dir, text.trim().is_empty())?;
    }
    Ok(())
}

/// Where a save lands: over the sheet a load found, since a save into any other home sits
/// under that sheet and never shows. With no sheet, the home the user chose.
pub fn home(found: Option<&Lyrics>, chosen: Source) -> Source {
    found.map_or(chosen, |sheet| sheet.source.clone())
}

pub fn marked_none(subject: &Subject, store_dir: Option<&Path>) -> bool {
    store_dir.is_some_and(|dir| none_marker(dir, subject).exists())
}

pub fn set_marked_none(subject: &Subject, store_dir: &Path, on: bool) -> Result<(), String> {
    let file = none_marker(store_dir, subject);
    if !on {
        return remove_if_present(&file).map_err(|e| format!("clear lyrics mark: {e}"));
    }
    fs::create_dir_all(store_dir).map_err(|e| format!("create lyrics folder: {e}"))?;
    fs::write(&file, []).map_err(|e| format!("write lyrics mark: {e}"))
}

fn save_file(file: &Path, text: &str, make_dir: bool) -> Result<(), String> {
    if text.trim().is_empty() {
        return remove_if_present(file).map_err(|e| format!("remove lyrics file: {e}"));
    }
    if make_dir && let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create lyrics folder: {e}"))?;
    }

    let tmp = writer::tmp_path(file);
    rox_package::fresh::write(&tmp, text).map_err(|e| format!("write lyrics file: {e}"))?;
    fs::rename(&tmp, file).map_err(|e| format!("rename lyrics file: {e}"))
}

pub fn store_file(dir: &Path, subject: &Subject) -> PathBuf {
    store_entry(dir, subject, "lrc")
}

pub fn none_marker(dir: &Path, subject: &Subject) -> PathBuf {
    store_entry(dir, subject, "none")
}

fn store_entry(dir: &Path, subject: &Subject, ext: &str) -> PathBuf {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in subject.ident() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    dir.join(format!("{hash:016x}.{ext}"))
}

pub fn default_sidecar(path: &Path) -> PathBuf {
    path.with_extension("lrc")
}

/// Where a sidecar save lands. A sheet LRC can't carry goes to an `.xlrc` beside the track,
/// which rox reads ahead of `.lrc` and `.txt`. The `.lrc` or `.txt` it came from is never
/// rewritten, so other players keep the file they could read.
pub fn sidecar_path(file: &Path, text: &str) -> PathBuf {
    let xlrc = file.extension().is_some_and(|ext| ext == "xlrc");
    if !xlrc && parse_sheet(text).is_xlrc() {
        return file.with_extension("xlrc");
    }

    file.to_path_buf()
}

pub fn format_stamp(secs: f64) -> String {
    format!("[{}]", stamp_body(secs, 2))
}

fn stamp_body(secs: f64, decimals: usize) -> String {
    let unit = 10_u64.pow(decimals as u32);
    let total = (secs.max(0.0) * unit as f64).round() as u64;
    let mins = total / (60 * unit);
    let rest = total % (60 * unit);
    if decimals == 0 {
        format!("{mins:02}:{rest:02}")
    } else {
        format!(
            "{mins:02}:{:02}.{:0width$}",
            rest / unit,
            rest % unit,
            width = decimals
        )
    }
}

pub fn shift_stamps(text: &str, delta: f64) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find(['[', '<']) {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let close = if rest.starts_with('[') { ']' } else { '>' };
        let Some(end) = rest.find(close) else {
            break;
        };
        let inner = &rest[1..end];

        // A background row's bracket closes past its word stamps, which move too.
        if close == ']' && inner.starts_with("bg:") {
            out.push_str("[bg:");
            rest = &rest["[bg:".len()..];
            continue;
        }

        match parse_time(inner) {
            Some(secs) => {
                let decimals = inner
                    .split_once('.')
                    .map_or(0, |(_, frac)| frac.trim().len())
                    .max(2);
                out.push_str(&rest[..1]);
                out.push_str(&stamp_body(secs + delta, decimals));
                out.push(close);
            }
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

pub fn stamp_rows(text: &str) -> Vec<(usize, f64)> {
    let offset = parse_meta(text).0.offset_ms.unwrap_or(0.0) / 1000.0;
    let mut rows: Vec<(usize, f64)> = text
        .lines()
        .enumerate()
        .flat_map(|(row, raw)| {
            let times = match scan_head(raw) {
                Head::Timed { times, .. } => times,
                Head::Untimed | Head::Malformed => Vec::new(),
            };
            times
                .into_iter()
                .map(move |at| (row, (at - offset).max(0.0)))
        })
        .collect();
    rows.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    rows
}

pub fn row_at(rows: &[(usize, f64)], position: f64) -> Option<usize> {
    rows.iter()
        .take_while(|(_, at)| *at <= position + 0.05)
        .last()
        .map(|(row, _)| *row)
}

pub fn strip_leading_stamps(line: &str) -> &str {
    let mut rest = line;
    loop {
        let trimmed = rest.trim_start();
        let Some(inner_end) = trimmed.strip_prefix('[').and_then(|r| r.find(']')) else {
            return trimmed;
        };
        if parse_time(&trimmed[1..=inner_end]).is_none() {
            return trimmed;
        }
        rest = &trimmed[inner_end + 2..];
    }
}

/// Whether a path is named like a sheet beside a track. A text file that belongs to no track is
/// one too.
pub fn is_sidecar(path: &Path) -> bool {
    !crate::scanner::is_junk(path) && held::is_sheet_name(path)
}

pub fn sidecar_candidates(path: &Path) -> Vec<PathBuf> {
    let mut out = Vec::with_capacity(SIDECAR_EXTS.len() * 2);
    for ext in SIDECAR_EXTS {
        out.push(path.with_extension(ext));
        let mut full = path.as_os_str().to_os_string();
        full.push(".");
        full.push(ext);
        out.push(PathBuf::from(full));
    }
    out
}

pub fn parse(text: &str) -> (Vec<Line>, bool) {
    let sheet = parse_sheet(text);
    (sheet.lines, sheet.synced)
}

/// One parser for LRC and XLRC, since XLRC's base layer is LRC. A sheet with no timed line
/// falls back to plain text, one line per row.
pub fn parse_sheet(text: &str) -> Sheet {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let (mut meta, mut warnings) = parse_meta(text);
    let offset = meta.offset_ms.unwrap_or(0.0) / 1000.0;

    let mut timed: Vec<Line> = Vec::new();
    // The lines the last timed row made, which the translation rows under it attach to.
    let mut parent = 0..0;
    let mut tagged_voices = false;
    let mut after_blank = false;

    for (ix, raw) in text.lines().enumerate() {
        let row = ix + 1;
        let line = raw.trim_end();
        if line.trim().is_empty() {
            after_blank = true;
            continue;
        }

        if let Some(found) = xlrc::translation(line) {
            match found {
                Ok(_) if parent.is_empty() => warnings.push((row, Warning::OrphanTranslation)),

                Ok((translation, voice)) => {
                    warnings.extend(voice.map(|w| (row, w)));
                    for lyric in &mut timed[parent.clone()] {
                        lyric.translations.push(translation.clone());
                    }
                }

                Err(warning) => {
                    warnings.push((row, warning));
                    parent = 0..0;
                }
            }
            continue;
        }

        if let Some(inner) = xlrc::background(line) {
            let body = scan_body(inner.trim_start(), row, &mut warnings);
            if parent.is_empty() {
                // With no word times it may be any tool's own header, so it's kept as one.
                if !body.words.is_empty() {
                    warnings.push((row, Warning::OrphanBackground));
                }
                meta.other.push(("bg".to_string(), inner.to_string()));
                continue;
            }
            if body.text.is_empty() {
                continue;
            }

            let sung = timed[parent.start].at;
            for lyric in &mut timed[parent.clone()] {
                let shift = lyric.at.unwrap_or(0.0) - sung.unwrap_or(0.0) - offset;
                let starts = body.words.first().map(|word| (word.at + shift).max(0.0));
                lyric.background.push(Line {
                    at: starts.or(lyric.at),
                    text: body.text.clone(),
                    words: body.words_moved(shift),
                    end: body.end.map(|end| (end + shift).max(0.0)),
                    ruby: body.ruby.clone(),
                    ..Line::default()
                });
            }
            continue;
        }

        let (times, voice, tagged, body) = match scan_head(line) {
            Head::Timed {
                times,
                voice,
                tagged,
                body,
            } => (times, voice, tagged, body),

            Head::Malformed => {
                warnings.push((row, Warning::MalformedTimestamp));
                parent = 0..0;
                continue;
            }

            Head::Untimed => {
                if xlrc::header(line).is_none() {
                    warnings.push((row, Warning::UnrecognizedLine));
                }
                parent = 0..0;
                continue;
            }
        };

        let voice = match voice {
            Some(label) if label.trim().is_empty() => {
                warnings.push((row, Warning::EmptyVoice));
                None
            }
            label => label.map(str::to_string),
        };
        tagged_voices |= tagged && voice.is_some();
        let body = scan_body(body, row, &mut warnings);

        // A repeated stamp sings the line again, so its word clock moves with it.
        let from = timed.len();
        let first = times.first().copied();
        for at in times {
            let shift = at - first.unwrap_or(at);
            timed.push(Line {
                at: Some((at - offset).max(0.0)),
                text: body.text.clone(),
                words: body.words_moved(shift - offset),
                end: body.end.map(|end| (end + shift - offset).max(0.0)),
                voice: voice.clone(),
                ruby: body.ruby.clone(),
                translations: Vec::new(),
                background: Vec::new(),
                after_blank,
            });
        }
        after_blank = false;
        parent = from..timed.len();
    }
    warnings.sort_by_key(|(row, _)| *row);

    if !timed.is_empty() {
        timed.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
        return Sheet {
            lines: timed,
            synced: true,
            meta,
            warnings,
            tagged_voices,
        };
    }

    let lines = text
        .lines()
        .map(|line| Line {
            at: None,
            text: line.trim_end().to_string(),
            ..Line::default()
        })
        .collect();
    Sheet {
        lines,
        synced: false,
        meta,
        warnings,
        tagged_voices: false,
    }
}

/// Header tags anywhere in the sheet, so an `[offset:]` below the first line still shifts
/// every stamp.
fn parse_meta(text: &str) -> (Meta, Vec<(usize, Warning)>) {
    let mut meta = Meta::default();
    let mut warnings = Vec::new();
    for (ix, line) in text.lines().enumerate() {
        // Whether it's a header depends on the row above, which `parse_sheet` knows.
        if xlrc::background(line).is_some() {
            continue;
        }

        let Some((key, value)) = xlrc::header(line) else {
            continue;
        };
        if let Err(warning) = xlrc::apply_header(&mut meta, key, value) {
            warnings.push((ix + 1, warning));
        }
    }
    (meta, warnings)
}

enum Head<'a> {
    Timed {
        times: Vec<f64>,
        voice: Option<&'a str>,
        /// The voice is a `[v:label]`, never the `v1:` of an LRC.
        tagged: bool,
        body: &'a str,
    },
    Untimed,
    Malformed,
}

/// The stamps that open a line, then an optional voice. The first other bracket starts the body, so `[Chorus]` after a stamp stays in the words.
fn scan_head(line: &str) -> Head<'_> {
    let mut rest = line.trim_start();
    let mut times = Vec::new();
    while let Some(inner) = bracket(rest) {
        match parse_time(inner) {
            Some(at) => times.push(at),
            None if looks_like_time(inner) => return Head::Malformed,
            None => break,
        }
        rest = rest[inner.len() + 2..].trim_start();
    }
    if times.is_empty() {
        return Head::Untimed;
    }

    let mark = voice_mark(rest);
    if let Some(mark) = &mark {
        rest = rest[mark.len..].trim_start();
    }

    Head::Timed {
        times,
        voice: mark.as_ref().map(|mark| mark.label),
        tagged: mark.is_some_and(|mark| mark.tagged),
        body: rest,
    }
}

struct VoiceMark<'a> {
    label: &'a str,
    /// Bytes the mark takes, brackets and colon included.
    len: usize,
    tagged: bool,
}

/// The voice a stamped line opens with: XLRC's `[v:label]`, or the `v1:` that word-synced LRC
/// from other tools has.
fn voice_mark(rest: &str) -> Option<VoiceMark<'_>> {
    if let Some(label) = bracket(rest).and_then(|inner| inner.strip_prefix("v:")) {
        return Some(VoiceMark {
            label,
            len: "[v:]".len() + label.len(),
            tagged: true,
        });
    }

    let (label, _) = rest.split_once(':')?;
    let number = label.strip_prefix('v')?;
    let numbered = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    numbered.then_some(VoiceMark {
        label,
        len: label.len() + 1,
        tagged: false,
    })
}

fn bracket(text: &str) -> Option<&str> {
    let (inner, _) = text.strip_prefix('[')?.split_once(']')?;
    Some(inner)
}

/// Minutes and the first digit of the seconds, which is all it takes to be read as a stamp
/// that went wrong rather than as words in brackets.
fn looks_like_time(inner: &str) -> bool {
    let Some((mins, secs)) = inner.trim_start().split_once(':') else {
        return false;
    };

    !mins.is_empty()
        && mins.bytes().all(|b| b.is_ascii_digit())
        && secs.bytes().next().is_some_and(|b| b.is_ascii_digit())
}

struct Body {
    text: String,
    words: Vec<Word>,
    ruby: Vec<Ruby>,
    end: Option<f64>,
}

impl Body {
    fn words_moved(&self, by: f64) -> Vec<Word> {
        self.words
            .iter()
            .map(|word| Word {
                at: (word.at + by).max(0.0),
                range: word.range.clone(),
            })
            .collect()
    }
}

/// The words of a timed line: word stamps come out as ranges into the text, furigana as
/// readings over its kanji. A stamp also bounds the kanji run a reading can cover, since a
/// reading belongs to the word its stamp opens.
fn scan_body(body: &str, row: usize, warnings: &mut Vec<(usize, Warning)>) -> Body {
    let mut text = String::with_capacity(body.len());
    let mut words: Vec<Word> = Vec::new();
    let mut ruby: Vec<Ruby> = Vec::new();
    let mut open: Option<(f64, usize)> = None;
    let mut floor = 0;
    // A `<...>` that isn't a stamp warns once, however many `<` sit inside it.
    let mut warned_to = 0;
    let mut rest = body;

    while let Some(c) = rest.chars().next() {
        match c {
            '<' => {
                let Some(close) = rest.find('>') else {
                    text.push_str(rest);
                    break;
                };

                if let Some(at) = parse_time(&rest[1..close]) {
                    push_word(&mut words, open.take(), &text);
                    open = Some((at, text.len()));
                    floor = text.len();
                    rest = &rest[close + 1..];
                    continue;
                }

                let here = body.len() - rest.len();
                if here >= warned_to {
                    warnings.push((row, Warning::MalformedWordTimestamp));
                    warned_to = here + close;
                }
                text.push('<');
                rest = &rest[1..];
            }

            '[' => {
                let reading = bracket(rest);
                let before = text.chars().next_back();
                let follows = before.is_some_and(|b| !b.is_whitespace() && b != ']');

                if let Some(reading) = reading.filter(|r| follows && xlrc::is_kana(r)) {
                    if let Some(start) = xlrc::ruby_base(&text, floor) {
                        ruby.push(Ruby {
                            range: start..text.len(),
                            reading: reading.to_string(),
                        });
                        floor = text.len();
                        rest = &rest[reading.len() + 2..];
                        continue;
                    }
                    if xlrc::mixed_base(&text, floor) {
                        warnings.push((row, Warning::MalformedFurigana));
                    }
                } else if reading.is_some() && follows && before.is_some_and(xlrc::is_kanji) {
                    warnings.push((row, Warning::MalformedFurigana));
                }

                text.push('[');
                rest = &rest[1..];
            }

            _ => {
                text.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }

    let end = match open {
        Some((at, start)) if text[start..].trim().is_empty() => Some(at),
        open => {
            push_word(&mut words, open, &text);
            None
        }
    };
    text.truncate(text.trim_end().len());

    Body {
        text,
        words,
        ruby,
        end,
    }
}

fn push_word(words: &mut Vec<Word>, open: Option<(f64, usize)>, text: &str) {
    let Some((at, start)) = open else { return };

    let span = &text[start..];
    let from = start + (span.len() - span.trim_start().len());
    let to = start + span.trim_end().len();
    if from >= to {
        return;
    }

    words.push(Word {
        at,
        range: from..to,
    });
}

fn parse_time(inner: &str) -> Option<f64> {
    let (mins, secs) = inner.split_once(':')?;
    let mins: f64 = mins.trim().parse().ok()?;
    let secs: f64 = secs.trim().parse().ok()?;
    (mins >= 0.0 && (0.0..60.0).contains(&secs)).then_some(mins * 60.0 + secs)
}

const REST_HOLD_SECS: f64 = 4.0;

/// The least a rest pushed back by a long line has to last to be worth showing.
const REST_MIN_SECS: f64 = 1.0;

pub fn weave_rests(raw: &Arc<Lyrics>, intro: bool, gap: bool, gap_secs: f64) -> Arc<Lyrics> {
    if !raw.synced || (!intro && !gap) {
        return raw.clone();
    }
    let mut lines = Vec::with_capacity(raw.lines.len() + 4);
    let mut prev_timed: Option<f64> = None;
    // No rest comes in while a line above is still being sung.
    let mut sung_to = 0.0_f64;
    for (ix, line) in raw.lines.iter().enumerate() {
        if let Some(at) = line.at {
            match prev_timed {
                None if intro && at > gap_secs => lines.push(rest_line(0.0)),
                Some(prev) if gap && at - prev > gap_secs => {
                    let hold = ((at - prev) * 0.5).min(REST_HOLD_SECS);
                    let from = (prev + hold).max(sung_to);
                    if from == prev + hold || at - from >= REST_MIN_SECS {
                        lines.push(rest_line(from));
                    }
                }
                _ => {}
            }
            prev_timed = Some(at);

            for end in line.background.iter().map(|row| row.end).chain([line.end]) {
                if let Some(end) = end.filter(|end| !strays(&raw.lines, ix, *end)) {
                    sung_to = sung_to.max(end);
                }
            }
        }
        lines.push(line.clone());
    }
    Arc::new(Lyrics {
        source: raw.source.clone(),
        text: raw.text.clone(),
        lines,
        synced: raw.synced,
        meta: raw.meta.clone(),
    })
}

pub fn rest_line(at: f64) -> Line {
    Line {
        at: Some(at),
        text: String::new(),
        ..Line::default()
    }
}

/// How far ahead of its stamp a line lights.
const LEAD_SECS: f64 = 0.05;

/// The newest line to have started. It only ever moves forward as a song plays, so it holds
/// the scroll position while older lines may still be lit.
pub fn active_line(lyrics: &Lyrics, position: f64) -> Option<usize> {
    let mut active = None;
    for (ix, line) in lyrics.lines.iter().enumerate() {
        match line.at {
            Some(at) if at <= position + LEAD_SECS => active = Some(ix),
            Some(_) => break,
            None => {}
        }
    }
    active
}

/// How many later lines a line may be sung across. An end past the start of one more is taken
/// for a wrong stamp, and the line dims when the next one starts, as one with no end does.
const MAX_CROSSED: usize = 4;

fn strays(lines: &[Line], ix: usize, end: f64) -> bool {
    let later = lines.partition_point(|line| line.at <= lines[ix].at);

    lines
        .get(later + MAX_CROSSED)
        .and_then(|line| line.at)
        .is_some_and(|at| at < end)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backing {
    /// Neither it nor its line is being sung.
    Off,
    /// Its first word is still to come.
    Waiting,
    Sung,
}

/// A line being sung, or one with a background row being sung.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Singing {
    pub line: usize,
    pub lit: bool,
    /// One per background row of the line.
    pub background: Vec<Backing>,
}

/// Everything being sung at `position`, in sheet order. The active line is lit, with every
/// line that shares its stamp and every line before it that hasn't reached its own end.
pub fn singing(lyrics: &Lyrics, position: f64) -> Vec<Singing> {
    let lines = &lyrics.lines;
    let clock = position + LEAD_SECS;
    let active = active_line(lyrics, position);
    let started = active.map_or(0, |ix| ix + 1);

    let mut found = Vec::new();

    // A background row can come in just ahead of its line.
    if let Some(next) = lines.get(started)
        && next.background.iter().any(|row| row.at <= Some(clock))
    {
        found.extend(sung(lines, started, false, true, clock));
    }

    for ix in (0..started).rev() {
        let at = lines[ix].at;
        let later = lines.partition_point(|line| line.at <= at);
        if started.saturating_sub(later) > MAX_CROSSED {
            break;
        }

        // A blank row sharing the stamp would only add a rest mark beside the words.
        let blank = lines[ix].text.is_empty() && lines[ix].background.is_empty();
        let together =
            active == Some(ix) || (!blank && active.is_some_and(|active| lines[active].at == at));
        found.extend(sung(lines, ix, together, false, clock));
    }
    found.reverse();

    found
}

fn sung(lines: &[Line], ix: usize, together: bool, early: bool, clock: f64) -> Option<Singing> {
    let line = &lines[ix];
    let holds = |end: Option<f64>| end.is_some_and(|end| end > clock && !strays(lines, ix, end));
    let lit = !early && (together || holds(line.end));

    let background: Vec<Backing> = line
        .background
        .iter()
        .map(|row| match row.at <= Some(clock) {
            _ if !lit && !holds(row.end) => Backing::Off,
            true => Backing::Sung,
            false if early => Backing::Off,
            false => Backing::Waiting,
        })
        .collect();

    let any = lit || background.iter().any(|row| *row != Backing::Off);
    any.then_some(Singing {
        line: ix,
        lit,
        background,
    })
}

/// When the line at `ix` gives way with no end of its own: the next stamp after its own.
pub fn sung_until(lines: &[Line], ix: usize) -> Option<f64> {
    let at = lines[ix].at;
    lines[ix + 1..]
        .iter()
        .map(|line| line.at)
        .find(|next| next.is_some() && *next > at)
        .flatten()
}

pub fn read_head(line: &Line, position: f64, until: Option<f64>) -> usize {
    let Some(start) = line.at else {
        return 0;
    };

    let end = line.end.or(until);

    if position <= start {
        return 0;
    }

    let (from, to, opens, closes) = match word_at(line, position) {
        Some(ix) => {
            let word = &line.words[ix];
            let next = line.words.get(ix + 1);
            (
                word.range.start,
                word.range.end,
                word.at,
                next.map(|next| next.at).or(end).unwrap_or(word.at),
            )
        }
        None if !line.words.is_empty() => {
            return match line.words.first() {
                Some(first) if position < first.at => 0,
                _ => line.text.len(),
            };
        }
        None => (
            0,
            line.text.len(),
            start,
            end.unwrap_or(start + LINE_SPAN_SECS),
        ),
    };

    let frac = if closes > opens {
        ((position - opens) / (closes - opens)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let head = from + ((to - from) as f64 * frac).round() as usize;

    floor_boundary(&line.text, head.min(line.text.len()))
}

fn word_at(line: &Line, position: f64) -> Option<usize> {
    let mut found = None;
    for (ix, word) in line.words.iter().enumerate() {
        if word.at > position {
            break;
        }
        found = Some(ix);
    }
    match (found, line.end) {
        (Some(ix), Some(end)) if ix + 1 == line.words.len() && position > end => None,
        (found, _) => found,
    }
}

fn floor_boundary(text: &str, mut at: usize) -> usize {
    while at > 0 && !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

const LINE_SPAN_SECS: f64 = 4.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timed_lines_parse_and_sort() {
        let (lines, synced) = parse("[00:12.50]second\n[00:01.00]first\n");
        assert!(synced);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "first");
        assert_eq!(lines[0].at, Some(1.0));
        assert_eq!(lines[1].text, "second");
        assert_eq!(lines[1].at, Some(12.5));

        let (lines, _) = parse("[00:30.00]c\n[00:05.00]a\n[00:05.00]b\n[00:20.00]d\n");
        let read: Vec<(Option<f64>, &str)> =
            lines.iter().map(|l| (l.at, l.text.as_str())).collect();
        assert_eq!(
            read,
            [
                (Some(5.0), "a"),
                (Some(5.0), "b"),
                (Some(20.0), "d"),
                (Some(30.0), "c"),
            ]
        );
    }

    #[test]
    fn repeated_timestamps_repeat_the_line() {
        let (lines, _) = parse("[00:05.00][00:20.00]chorus\n");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].at, Some(5.0));
        assert_eq!(lines[1].at, Some(20.0));
        assert!(lines.iter().all(|l| l.text == "chorus"));
    }

    #[test]
    fn id_tags_drop_and_offset_shifts() {
        let (lines, synced) = parse("[ti:Song]\n[offset:500]\n[00:10.00]line\n");
        assert!(synced);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "line");
        assert_eq!(lines[0].at, Some(9.5));
    }

    #[test]
    fn stamp_formats_and_strips_round_trip() {
        assert_eq!(format_stamp(83.5), "[01:23.50]");
        assert_eq!(format_stamp(0.0), "[00:00.00]");
        assert_eq!(strip_leading_stamps("hello"), "hello");
        assert_eq!(strip_leading_stamps("[00:12.00]hello"), "hello");
        assert_eq!(strip_leading_stamps("[00:01.00][00:05.00]hi"), "hi");
        assert_eq!(strip_leading_stamps("[ti:Song]"), "[ti:Song]");
    }

    #[test]
    fn stamps_round_at_the_last_place_not_at_sixty_seconds() {
        assert_eq!(format_stamp(59.999), "[01:00.00]");
        assert_eq!(format_stamp(119.996), "[02:00.00]");
        assert_eq!(format_stamp(-3.0), "[00:00.00]");
    }

    #[test]
    fn shifting_moves_every_stamp_and_nothing_else() {
        let sheet = "[ti:Song]\r\n[00:10.00][00:20.50]chorus <00:10.20>word\n\n[00:00.10]early\n[01:59.900]late\nplain [Chorus] line\n";
        assert_eq!(
            shift_stamps(sheet, 0.25),
            "[ti:Song]\r\n[00:10.25][00:20.75]chorus <00:10.45>word\n\n[00:00.35]early\n[02:00.150]late\nplain [Chorus] line\n"
        );
        assert_eq!(
            shift_stamps(sheet, -0.25),
            "[ti:Song]\r\n[00:09.75][00:20.25]chorus <00:09.95>word\n\n[00:00.00]early\n[01:59.650]late\nplain [Chorus] line\n"
        );
        assert_eq!(shift_stamps("[00:05]hi", 0.25), "[00:05.25]hi");
        assert_eq!(shift_stamps("[00:05.00]a [b", 1.0), "[00:06.00]a [b");
    }

    #[test]
    fn stamp_rows_keep_editor_line_indices() {
        let sheet = "[offset:500]\n\n[00:10.00][00:30.00]chorus\n[00:20.00]verse\n";
        let rows = stamp_rows(sheet);
        assert_eq!(rows, [(2, 9.5), (3, 19.5), (2, 29.5)]);
        assert_eq!(row_at(&rows, 0.0), None);
        assert_eq!(row_at(&rows, 9.46), Some(2));
        assert_eq!(row_at(&rows, 19.5), Some(3));
        assert_eq!(row_at(&rows, 40.0), Some(2));
        assert!(stamp_rows("no stamps\n[ti:x]").is_empty());
    }

    #[test]
    fn clearing_a_store_sheet_marks_the_track_and_writing_lifts_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-lyrics-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let track = Subject::File(PathBuf::from("/music/instrumental.flac"));
        let target = Source::Store(store_file(&dir, &track));

        save(&track, &target, "[00:01.00]words", Some(&dir)).unwrap();
        assert!(!marked_none(&track, Some(&dir)));
        assert!(load(&track, Some(&dir)).is_some());

        save(&track, &target, "", Some(&dir)).unwrap();
        assert!(marked_none(&track, Some(&dir)));
        assert!(load(&track, Some(&dir)).is_none());

        save(&track, &target, "words", Some(&dir)).unwrap();
        assert!(!marked_none(&track, Some(&dir)));
        assert!(load(&track, Some(&dir)).is_some());

        let _ = fs::remove_dir_all(&dir);
    }

    /// Reading a pipe waits for a writer, so a load that tried would never come back.
    #[cfg(unix)]
    #[test]
    fn a_pipe_named_like_a_sidecar_loses_to_the_next_one() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = crate::writer::scratch(&tmp, "lyrics-pipe");
        let track = crate::writer::flac_file(&dir, "track.flac");
        let real = dir.join("track.flac.lrc");
        fs::write(&real, "[00:01.00]the real words").unwrap();

        let made = std::process::Command::new("mkfifo")
            .arg(track.with_extension("lrc"))
            .status()
            .unwrap();
        assert!(made.success());

        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(load(&Subject::File(track), None).map(|lyrics| lyrics.source));
        });

        // Fails here instead of hanging the run if the load opened the pipe.
        let source = rx.recv_timeout(std::time::Duration::from_secs(20));
        assert!(matches!(
            source.expect("the load finished"),
            Some(Source::Sidecar(side)) if side == real
        ));
    }

    #[test]
    fn wipe_clears_every_home_including_the_tag() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = crate::writer::scratch(&tmp, "lyrics-wipe");
        let track = crate::writer::flac_file(&dir, "track.flac");
        let store = dir.join("store");
        writer::commit(
            &track,
            &[Change {
                field: Field::Lyrics,
                value: Some("embedded words".into()),
            }],
        )
        .unwrap();
        fs::write(track.with_extension("lrc"), "[00:01.00]sidecar words").unwrap();
        let subject = Subject::File(track.clone());
        save(
            &subject,
            &Source::Store(store_file(&store, &subject)),
            "stored",
            Some(&store),
        )
        .unwrap();

        let loaded = load(&subject, Some(&store)).unwrap();
        assert!(matches!(loaded.source, Source::Sidecar(_)));

        wipe(&subject, Some(&store)).unwrap();
        assert!(!track.with_extension("lrc").exists());
        assert!(!store_file(&store, &subject).exists());
        assert!(tag_lyrics(&track).is_none());
        assert!(load(&subject, Some(&store)).is_none());

        wipe(&subject, Some(&store)).unwrap();

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_mark_outranks_a_sidecar() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-lyrics-mark-{}", std::process::id()));
        let side = dir.join("track.lrc");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(&side, "[00:01.00]words").unwrap();
        let track = Subject::File(dir.join("track.flac"));

        assert!(load(&track, Some(&dir)).is_some());
        set_marked_none(&track, &dir, true).unwrap();
        assert!(load(&track, Some(&dir)).is_none());
        set_marked_none(&track, &dir, false).unwrap();
        assert!(load(&track, Some(&dir)).is_some());

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_planted_at_the_sheet_temp_name_is_replaced_and_the_save_still_lands() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-lyrics-planted-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let side = dir.join("track.lrc");
        let decoy = dir.join("decoy");
        fs::write(&decoy, b"not yours").unwrap();
        std::os::unix::fs::symlink(&decoy, writer::tmp_path(&side)).unwrap();

        let track = Subject::File(dir.join("track.flac"));
        save(
            &track,
            &Source::Sidecar(side.clone()),
            "[00:01.00]words",
            None,
        )
        .unwrap();

        assert_eq!(fs::read(&decoy).unwrap(), b"not yours");
        assert_eq!(fs::read_to_string(&side).unwrap(), "[00:01.00]words");
        assert!(writer::tmp_path(&side).symlink_metadata().is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_save_says_whether_the_tag_writer_refused_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = crate::writer::scratch(&tmp, "lyrics-save-errors");
        let junk = dir.join("junk.flac");
        fs::write(&junk, b"not audio").unwrap();

        let err = save(&Subject::File(junk), &Source::Tag, "words", None).unwrap_err();
        assert!(matches!(err, SaveError::Tag(_)), "{err}");

        let missing = dir.join("missing").join("track.lrc");
        let track = Subject::File(dir.join("track.flac"));
        let err = save(&track, &Source::Sidecar(missing), "words", None).unwrap_err();
        assert!(matches!(err, SaveError::Other(_)), "{err}");
    }

    #[test]
    fn a_wipe_that_cant_remove_a_file_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = crate::writer::scratch(&tmp, "lyrics-wipe-errors");
        let track = crate::writer::flac_file(&dir, "track.flac");

        // A folder where the sidecar would be can't be removed as a file.
        fs::create_dir(track.with_extension("lrc")).unwrap();
        let err = wipe(&Subject::File(track), None).unwrap_err();
        assert!(matches!(err, SaveError::Other(_)), "{err}");
    }

    #[test]
    fn store_files_are_stable_and_distinct() {
        let dir = Path::new("/data/lyrics");
        let file = |p: &str| Subject::File(PathBuf::from(p));
        let a = store_file(dir, &file("/music/a.mp3"));
        let b = store_file(dir, &file("/music/b.mp3"));
        assert_eq!(a, store_file(dir, &file("/music/a.mp3")));
        assert_ne!(a, b);
        assert!(a.starts_with(dir));
        assert_eq!(a.extension().and_then(|e| e.to_str()), Some("lrc"));
    }

    #[test]
    fn a_stations_song_files_under_the_song() {
        let dir = Path::new("/data/lyrics");
        let one = Subject::song("Boards of Canada", "Roygbiv").unwrap();
        assert_eq!(
            Subject::song("  BOARDS OF CANADA ", "roygbiv  "),
            Some(one.clone())
        );
        assert_ne!(
            Subject::song("Boards of Canada", "Olson"),
            Some(one.clone())
        );
        assert_eq!(Subject::song("", "Roygbiv"), None);
        assert_eq!(Subject::song("Boards of Canada", " "), None);

        assert!(one.file().is_none());
        assert_ne!(
            store_file(dir, &one),
            store_file(dir, &Subject::remote("subsonic-1|abc"))
        );
    }

    fn plain(text: &str) -> String {
        Lyrics::from_text(text.to_string(), Source::Tag).plain()
    }

    #[test]
    fn plain_keeps_the_words_and_the_breaks_between_verses() {
        let sheet = "[ti:Song]\r\n[offset:100]\r\n\r\n\
            [00:01.00][v:A]<00:01.00>Bring <00:01.50>me <00:01.90>\r\n\
            [bg:<00:02.00>ooh <00:02.50>]\r\n[>de]Bring mich\r\n\
            [00:03.00]v2: 歌[うた] <3\r\n\r\n[00:05.00]second verse\r\n\
            [00:07.00]\r\n\r\n[00:09.00][Chorus] third\r\n[00:12.00]\r\n";
        assert_eq!(
            plain(sheet),
            "Bring me\nooh\n歌 <3\n\nsecond verse\n\n[Chorus] third"
        );
    }

    #[test]
    fn plain_repeats_a_line_wherever_its_stamps_sing_it() {
        let sheet = "[00:01.00]one\n\n[00:02.00][00:06.00]chorus\n\n[00:04.00]two";
        assert_eq!(plain(sheet), "one\n\nchorus\n\ntwo\n\nchorus");
    }

    #[test]
    fn plain_takes_the_marks_off_an_unsynced_sheet_and_leaves_its_words() {
        assert_eq!(
            plain("[ar:Name]\n[v:A]One\n[bg:ooh]\n[>en]Uno\n\n\n[Chorus: Name]\n two\n"),
            "One\nooh\n\n[Chorus: Name]\n two"
        );
        assert_eq!(
            plain("just words\nv1: and more"),
            "just words\nv1: and more"
        );
    }

    #[test]
    fn plain_text_keeps_lines_untimed() {
        let (lines, synced) = parse("verse one\n\nverse two\n");
        assert!(!synced);
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|l| l.at.is_none()));
        assert_eq!(lines[1].text, "");
    }

    #[test]
    fn enhanced_line_times_its_words() {
        let (lines, synced) =
            parse("[00:12.00]<00:12.00>Bring <00:12.40>me <00:12.80>to <00:13.10>life<00:15.00>\n");
        assert!(synced);
        assert_eq!(lines.len(), 1);

        let line = &lines[0];
        assert_eq!(line.text, "Bring me to life");
        assert_eq!(line.end, Some(15.0));

        let words: Vec<(&str, f64)> = line
            .words
            .iter()
            .map(|w| (&line.text[w.range.clone()], w.at))
            .collect();
        assert_eq!(
            words,
            vec![("Bring", 12.0), ("me", 12.4), ("to", 12.8), ("life", 13.1)]
        );
    }

    #[test]
    fn plain_synced_line_has_no_words() {
        let (lines, _) = parse("[00:12.00]Bring me to life\n");
        assert_eq!(lines[0].text, "Bring me to life");
        assert!(lines[0].words.is_empty());
        assert_eq!(lines[0].end, None);
    }

    #[test]
    fn non_time_brackets_stay_in_the_text() {
        let (lines, _) = parse("[00:12.00]i <3 you <not a tag>\n");
        assert_eq!(lines[0].text, "i <3 you <not a tag>");
        assert!(lines[0].words.is_empty());
    }

    #[test]
    fn offset_shifts_words_with_the_line() {
        let (lines, _) = parse("[offset:500]\n[00:12.00]<00:12.00>Bring <00:12.40>me<00:13.00>\n");
        assert_eq!(lines[0].at, Some(11.5));
        assert_eq!(lines[0].words[0].at, 11.5);
        assert_eq!(lines[0].words[1].at, 11.9);
        assert_eq!(lines[0].end, Some(12.5));
    }

    #[test]
    fn repeated_stamp_shifts_its_word_clock() {
        let (lines, _) = parse("[00:10.00][00:30.00]<00:10.00>na <00:10.50>na<00:11.00>\n");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].words[0].at, 10.0);
        assert_eq!(lines[1].at, Some(30.0));
        assert_eq!(lines[1].words[0].at, 30.0);
        assert_eq!(lines[1].words[1].at, 30.5);
        assert_eq!(lines[1].end, Some(31.0));
    }

    #[test]
    fn read_head_slides_through_the_sung_word() {
        let (lines, _) =
            parse("[00:12.00]<00:12.00>Bring <00:12.40>me <00:12.80>to <00:13.10>life<00:15.00>\n");
        let line = &lines[0];
        let head = |at| &line.text[..read_head(line, at, None)];

        assert_eq!(head(11.0), "");
        assert_eq!(head(12.0), "");

        assert!(head(12.2).starts_with("Br"));
        assert!(head(12.2).len() < "Bring".len());
        assert_eq!(head(12.4), "Bring ");
        assert_eq!(head(12.8), "Bring me ");
        assert_eq!(head(13.1), "Bring me to ");
        assert_eq!(head(20.0), "Bring me to life");
    }

    #[test]
    fn stamps_inside_a_word_time_its_syllables() {
        let (lines, _) =
            parse("[00:12.00]<00:12.00>Hel<00:12.30>lo <00:12.60>wor<00:12.90>ld<00:13.50>\n");
        let line = &lines[0];
        assert_eq!(line.text, "Hello world");

        let syllables: Vec<(&str, f64)> = line
            .words
            .iter()
            .map(|word| (&line.text[word.range.clone()], word.at))
            .collect();
        assert_eq!(
            syllables,
            [("Hel", 12.0), ("lo", 12.3), ("wor", 12.6), ("ld", 12.9)]
        );
        assert_eq!(line.end, Some(13.5));

        let head = |at| &line.text[..read_head(line, at, None)];
        assert_eq!(head(12.3), "Hel");
        assert_eq!(head(12.6), "Hello ");
        assert_eq!(head(12.9), "Hello wor");
        assert_eq!(head(14.0), "Hello world");
    }

    #[test]
    fn read_head_spreads_a_line_synced_line() {
        let (lines, _) = parse("[00:10.00]abcd\n[00:20.00]next\n");
        let line = &lines[0];

        assert_eq!(read_head(line, 10.0, Some(20.0)), 0);
        assert_eq!(read_head(line, 15.0, Some(20.0)), 2);
        assert_eq!(read_head(line, 20.0, Some(20.0)), 4);
    }

    #[test]
    fn read_head_lands_on_a_character_boundary() {
        let (lines, _) = parse("[00:10.00]\u{3042}\u{3044}\u{3046}\n");
        let line = &lines[0];
        for step in 0..=40 {
            let at = 10.0 + f64::from(step) * 0.1;
            let head = read_head(line, at, Some(14.0));
            assert!(line.text.is_char_boundary(head), "cut at {head} at {at}");
        }
    }

    #[test]
    fn an_xlrc_sidecar_wins_over_an_lrc_beside_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = crate::writer::scratch(&tmp, "lyrics-xlrc-first");
        let track = dir.join("track.flac");
        fs::write(dir.join("track.lrc"), "[00:01.00]plain words").unwrap();
        fs::write(
            dir.join("track.flac.xlrc"),
            "[00:01.00]私[わたし]\n[>en]I\n",
        )
        .unwrap();

        let loaded = load(&Subject::File(track.clone()), None).unwrap();
        assert_eq!(loaded.source, Source::Sidecar(dir.join("track.flac.xlrc")));
        assert_eq!(loaded.lines[0].text, "私");
        assert_eq!(loaded.lines[0].translations[0].text, "I");

        let candidates = sidecar_candidates(&track);
        assert_eq!(candidates[0], dir.join("track.xlrc"));
        assert!(candidates.contains(&dir.join("track.flac.lrc")));
        assert!(has_sheet_file(&Subject::File(track), None));
    }

    #[test]
    fn a_new_sidecar_takes_xlrc_when_its_words_need_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = crate::writer::scratch(&tmp, "lyrics-xlrc-name");
        let subject = Subject::File(dir.join("track.flac"));
        let lrc = dir.join("track.lrc");
        let xlrc = dir.join("track.xlrc");

        save(
            &subject,
            &Source::Sidecar(lrc.clone()),
            "[00:01.00]words",
            None,
        )
        .unwrap();
        assert!(lrc.is_file() && !xlrc.exists());

        fs::remove_file(&lrc).unwrap();
        let sheet = "[00:01.00][v:A]君は\n[>en]You are\n";
        save(&subject, &Source::Sidecar(lrc.clone()), sheet, None).unwrap();
        assert!(!lrc.exists());
        assert_eq!(fs::read_to_string(&xlrc).unwrap(), sheet);

        wipe(&subject, None).unwrap();
        assert!(!lrc.exists() && !xlrc.exists());
    }

    #[test]
    fn an_xlrc_sheet_from_a_txt_sidecar_saves_beside_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = crate::writer::scratch(&tmp, "lyrics-xlrc-beside");
        let subject = Subject::File(dir.join("track.flac"));
        let txt = dir.join("track.txt");
        let xlrc = dir.join("track.xlrc");
        fs::write(&txt, "君は\n").unwrap();

        let found = load(&subject, None).unwrap();
        assert_eq!(found.source, Source::Sidecar(txt.clone()));

        let sheet = "[00:01.00]君は\n[>en]You are\n";
        save(&subject, &home(Some(&found), Source::Tag), sheet, None).unwrap();
        assert_eq!(fs::read_to_string(&txt).unwrap(), "君は\n");
        assert_eq!(fs::read_to_string(&xlrc).unwrap(), sheet);

        // The new file is the sheet from here on, and later saves go to it.
        let found = load(&subject, None).unwrap();
        assert_eq!(found.source, Source::Sidecar(xlrc.clone()));
        let edited = "[00:02.00]君は\n[>en]You are\n";
        save(&subject, &home(Some(&found), Source::Tag), edited, None).unwrap();
        assert_eq!(fs::read_to_string(&xlrc).unwrap(), edited);
        assert_eq!(fs::read_to_string(&txt).unwrap(), "君は\n");

        wipe(&subject, None).unwrap();
        assert!(!txt.exists() && !xlrc.exists());
    }

    #[test]
    fn a_sidecar_save_takes_xlrc_only_when_lrc_cannot_carry_the_sheet() {
        let txt = Path::new("/music/track.txt");
        let lrc = Path::new("/music/track.lrc");
        let named = Path::new("/music/track.flac.lrc");
        let xlrc = Path::new("/music/track.xlrc");
        let plain = "[00:01.00]words";
        let sheet = "[00:01.00]君[きみ]は\n[>en]You are";

        assert_eq!(sidecar_path(txt, sheet), xlrc);
        assert_eq!(sidecar_path(lrc, sheet), xlrc);
        assert_eq!(
            sidecar_path(named, sheet),
            Path::new("/music/track.flac.xlrc")
        );

        assert_eq!(sidecar_path(lrc, plain), lrc);
        assert_eq!(sidecar_path(txt, "words\nmore"), txt);

        assert_eq!(sidecar_path(xlrc, sheet), xlrc);
        assert_eq!(sidecar_path(xlrc, plain), xlrc);
    }

    #[test]
    fn a_sheet_names_its_format() {
        assert_eq!(parse_sheet("words\nmore").format(), Format::Plain);
        assert_eq!(parse_sheet("[00:01.00]words").format(), Format::Lrc);
        assert_eq!(
            parse_sheet("[00:01.00]words\n[>en]words").format(),
            Format::Xlrc
        );
    }

    #[test]
    fn an_xlrc_sheet_comes_back_from_every_home_as_it_went_in() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = crate::writer::scratch(&tmp, "lyrics-xlrc-round-trip");
        let store = dir.join("store");
        let sheet = "[ti:Duet]\n[lang:ja]\n[langs:ja,en]\n\n\
                     [00:12.40]<00:12.40>私[わたし]<00:12.90>が<00:13.10>歌[うた]う<00:14.00>\n\
                     [>en]I sing\n[00:15.00][v:B]僕は\n[>en]I am\n";

        for (name, home) in [("tag", 0), ("sidecar", 1), ("store", 2)] {
            let track = crate::writer::flac_file(&dir, &format!("{name}.flac"));
            let subject = Subject::File(track.clone());
            let target = match home {
                0 => Source::Tag,
                1 => Source::Sidecar(track.with_extension("xlrc")),
                _ => Source::Store(store_file(&store, &subject)),
            };

            save(&subject, &target, sheet, Some(&store)).unwrap();
            let loaded = load(&subject, Some(&store)).unwrap();
            assert_eq!(loaded.source, target, "{name}");
            assert_eq!(loaded.text.trim_end(), sheet.trim_end(), "{name}");
            assert_eq!(loaded.meta.langs, ["ja", "en"], "{name}");

            let first = &loaded.lines[0];
            assert_eq!(first.text, "私が歌う", "{name}");
            assert_eq!(first.words.len(), 3, "{name}");
            assert_eq!(first.ruby.len(), 2, "{name}");
            assert_eq!(first.end, Some(14.0), "{name}");
            assert_eq!(loaded.lines[1].voice.as_deref(), Some("B"), "{name}");
        }
    }

    /// A save straight into the chosen home sits under a sheet that outranks it, so the
    /// track shows the old words. Through `home` it replaces that sheet where it is.
    #[test]
    fn a_save_through_home_shows_whichever_home_the_track_already_has() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = crate::writer::scratch(&tmp, "lyrics-home");
        let store = dir.join("store");
        let track = crate::writer::opus_file(&dir, "track.opus");
        let subject = Subject::File(track.clone());
        let side = track.with_extension("lrc");
        let stored = Source::Store(store_file(&store, &subject));

        let found = load(&subject, Some(&store));
        let target = home(found.as_ref(), Source::Sidecar(side.clone()));
        assert_eq!(
            target,
            Source::Sidecar(side.clone()),
            "no sheet: the chosen home"
        );
        save(&subject, &target, "[00:01.00]first", Some(&store)).unwrap();
        assert_eq!(
            load(&subject, Some(&store)).unwrap().text,
            "[00:01.00]first"
        );

        save(&subject, &Source::Tag, "[00:01.00]shadowed", Some(&store)).unwrap();
        let shown = load(&subject, Some(&store)).unwrap();
        assert_eq!(
            shown.text, "[00:01.00]first",
            "the sidecar outranks the tag"
        );

        let found = load(&subject, Some(&store));
        let target = home(found.as_ref(), Source::Tag);
        assert_eq!(target, Source::Sidecar(side.clone()));
        save(&subject, &target, "[00:01.00]second", Some(&store)).unwrap();
        assert_eq!(
            load(&subject, Some(&store)).unwrap().text,
            "[00:01.00]second"
        );

        fs::remove_file(&side).unwrap();
        writer::commit(
            &track,
            &[Change {
                field: Field::Lyrics,
                value: None,
            }],
        )
        .unwrap();
        let found = load(&subject, Some(&store));
        assert!(found.is_none());
        let target = home(found.as_ref(), stored.clone());
        save(&subject, &target, "[00:01.00]third", Some(&store)).unwrap();
        let shown = load(&subject, Some(&store)).unwrap();
        assert_eq!(
            (shown.source, shown.text.as_str()),
            (stored, "[00:01.00]third")
        );
    }

    #[test]
    fn a_bracket_after_the_stamps_stays_in_the_words() {
        let (lines, _) = parse("[00:10.00] [00:20.00] [Chorus] la\n[00:30.00][v:A] lead\n");
        assert_eq!(lines[0].text, "[Chorus] la");
        assert_eq!(lines[1].at, Some(20.0));
        assert_eq!(lines[2].text, "lead");
        assert_eq!(lines[2].voice.as_deref(), Some("A"));
    }

    #[test]
    fn a_translation_follows_its_line_through_the_sort() {
        let sheet = parse_sheet("[00:20.00]second\n[>en]two\n[00:10.00]first\n[>en]one\n");
        let read: Vec<(&str, &str)> = sheet
            .lines
            .iter()
            .map(|l| (l.text.as_str(), l.translations[0].text.as_str()))
            .collect();
        assert_eq!(read, [("first", "one"), ("second", "two")]);
    }

    #[test]
    fn languages_follow_the_header_then_first_use() {
        let lyrics = Lyrics::from_text(
            "[langs:ja,ja-Latn,en]\n[00:01.00]a\n[>en]A\n[>ko]에이\n[>ja-Latn]a\n".into(),
            Source::Tag,
        );
        assert_eq!(lyrics.languages(), ["ja-Latn", "en", "ko"]);
        assert_eq!(lyrics.lines[0].translation("ko").unwrap().text, "에이");
        assert!(lyrics.lines[0].translation("de").is_none());
    }
}
