//! A cue track's tags live in its sheet, so an edit to one is written there. Only the lines the
//! edit names change. Every other byte stays: the encoding, the BOM, CRLF or LF, trailing
//! whitespace and lines rox doesn't know.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::commit::{Stage, landing, sync_folder, writable};
use super::{Change, Failure, Field, Refusal, WriteError, break_hard_links, hold, tmp_path};
use crate::cue::{self, CueSheet, SheetEncoding, UTF8_BOM};

/// One cue track's changes, by the image it's cut from and its TRACK number.
pub struct CueEdit<'a> {
    pub image: &'a Path,
    pub number: u16,
    pub changes: &'a [Change],
}

/// A sheet that took its edits. `pinned` counts the PERFORMER lines added so tracks kept their
/// artist when the album artist changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CueSaved {
    pub sheet: PathBuf,
    pub pinned: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CueRefusal {
    /// None when it's about the sheet as a whole.
    pub field: Option<Field>,
    pub why: CueWhy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CueWhy {
    /// A sheet has no line for it, and the image's own tag would change every track on it.
    NoHome,
    /// The number is the sheet's TRACK line, and renumbering would restructure the sheet.
    TrackNumber,
    /// A sheet holds it once for all its tracks, and the selection isn't all of them.
    AlbumWide,
    Quote,
    LineBreak,
    Unencodable {
        ch: char,
        encoding: &'static str,
    },
    /// The sheet's encoding is a guess, so only ASCII is sure to read back as written.
    GuessedEncoding,
    /// A track with no TITLE would show the image's title.
    ClearTitle,
    /// The track has no line of its own: its value is the sheet's, for every track.
    ClearInherited,
    /// A one-track sheet shows the image's own tags, so a sheet edit wouldn't show.
    SingleTrack,
    Utf16,
    DuplicateTrack,
    /// The sheet no longer claims the file or no longer has the track.
    SheetChanged,
    /// A line the edit replaces doesn't read back in the sheet's encoding.
    LineEncoding,
    /// After the edit the reader would take the sheet for another encoding than `encoding`.
    EncodingWouldChange {
        encoding: &'static str,
    },
    /// A cover lives in the image, shared by every track cut from it.
    Cover,
}

/// What a cue track shows from its sheet, for the editor's starting values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CueFields {
    pub sheet: PathBuf,
    /// A one-track sheet shows the image's own tags instead, so these don't apply.
    pub single: bool,
    pub title: String,
    pub artist: String,
    pub composer: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub year: u16,
}

/// The TRACK numbers a sheet cuts from `image`, or None when no sheet claims it.
pub fn cue_tracks(image: &Path) -> Option<Vec<u16>> {
    let (_, tracks) = crate::scanner::claim_for(image)?;
    Some(tracks.iter().map(|track| track.number).collect())
}

pub fn cue_fields(image: &Path, number: u16) -> Option<CueFields> {
    let (sheet_path, tracks) = crate::scanner::claim_for(image)?;
    let sheet = cue::parse(&fs::read(&sheet_path).ok()?)?;
    let track = tracks.iter().find(|track| track.number == number)?;

    Some(CueFields {
        single: tracks.len() == 1,
        title: track.title.clone(),
        artist: track.performer.clone(),
        composer: track.songwriter.clone(),
        album: sheet.title,
        album_artist: sheet.performer,
        genre: sheet.genre,
        year: sheet.year,
        sheet: sheet_path,
    })
}

/// Writes cue track edits into their sheets, one write per sheet. Returns one result per edit, in
/// order. Every edit on a sheet shares that sheet's result, and a refused sheet is left whole.
pub fn commit_cue(edits: &[CueEdit]) -> Vec<Result<CueSaved, WriteError>> {
    commit_cue_linked(edits, break_hard_links())
}

pub(super) fn commit_cue_linked(
    edits: &[CueEdit],
    break_links: bool,
) -> Vec<Result<CueSaved, WriteError>> {
    let mut results: Vec<Option<Result<CueSaved, WriteError>>> = vec![None; edits.len()];
    let mut sheets: Vec<(PathBuf, Vec<(usize, Target<'_>)>)> = Vec::new();

    for (ix, edit) in edits.iter().enumerate() {
        let Some((sheet, tracks)) = crate::scanner::claim_for(edit.image) else {
            results[ix] = Some(Err(refusal(None, CueWhy::SheetChanged)));
            continue;
        };

        let target = Target {
            image: edit.image,
            number: edit.number,
            changes: edit.changes,
            single: tracks.len() == 1,
        };
        match sheets.iter_mut().find(|(path, _)| *path == sheet) {
            Some((_, group)) => group.push((ix, target)),
            None => sheets.push((sheet, vec![(ix, target)])),
        }
    }

    for (sheet, group) in sheets {
        let targets: Vec<&Target> = group.iter().map(|(_, target)| target).collect();
        let result = commit_sheet(&sheet, &targets, break_links);

        // The count is the sheet's, so it goes with one of its edits only.
        for (n, (ix, _)) in group.iter().enumerate() {
            results[*ix] = Some(result.clone().map(|saved| CueSaved {
                pinned: if n == 0 { saved.pinned } else { 0 },
                ..saved
            }));
        }
    }

    results
        .into_iter()
        .map(|result| result.unwrap_or_else(|| Err(refusal(None, CueWhy::SheetChanged))))
        .collect()
}

struct Target<'a> {
    image: &'a Path,
    number: u16,
    changes: &'a [Change],
    single: bool,
}

pub(super) fn refusal(field: Option<Field>, why: CueWhy) -> WriteError {
    refused(vec![CueRefusal { field, why }])
}

fn refused(list: Vec<CueRefusal>) -> WriteError {
    let detail = list
        .iter()
        .map(|r| match &r.field {
            Some(field) => format!("{field:?}: {:?}", r.why),
            None => format!("{:?}", r.why),
        })
        .collect::<Vec<_>>()
        .join("; ");
    WriteError::refused(Refusal::Cue(list), format!("cue sheet: {detail}"))
}

fn commit_sheet(
    sheet: &Path,
    targets: &[&Target],
    break_links: bool,
) -> Result<CueSaved, WriteError> {
    let bytes = fs::read(sheet)
        .map_err(|e| WriteError::from(format!("read: {e}")).stopped_at(Stage::Read, sheet))?;
    let plan = plan(&bytes, targets)?;

    // A rating alone, or values the sheet already holds: the sheet isn't touched at all.
    if !plan.empty {
        let real = landing(sheet, break_links).map_err(|e| e.stopped_at(Stage::Read, sheet))?;
        write_planned(&real, &bytes, &plan)?;
    }

    Ok(CueSaved {
        sheet: sheet.to_path_buf(),
        pinned: plan.pinned,
    })
}

// ── Reading the sheet's lines ──

struct Line<'a> {
    text: &'a [u8],
    end: &'a [u8],
}

/// Split at LF, the way the reader splits. A CR before it belongs to the ending.
fn split_lines(body: &[u8]) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut rest = body;
    while !rest.is_empty() {
        let (piece, after) = match rest.iter().position(|&b| b == b'\n') {
            Some(at) => (&rest[..=at], &rest[at + 1..]),
            None => (rest, &rest[rest.len()..]),
        };
        let cut = match (piece.ends_with(b"\r\n"), piece.ends_with(b"\n")) {
            (true, _) => piece.len() - 2,
            (false, true) => piece.len() - 1,
            _ => piece.len(),
        };
        lines.push(Line {
            text: &piece[..cut],
            end: &piece[cut..],
        });
        rest = after;
    }

    lines
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Cmd {
    Title,
    Performer,
    Songwriter,
}

impl Cmd {
    fn keyword(self) -> &'static str {
        match self {
            Cmd::Title => "TITLE",
            Cmd::Performer => "PERFORMER",
            Cmd::Songwriter => "SONGWRITER",
        }
    }
}

/// Every line an edit can land on. The order is the order new lines go in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Slot {
    Genre,
    Date,
    Album(Cmd),
    Track(u16, Cmd),
}

#[derive(Default)]
struct TrackLines {
    at: usize,
    indent: Option<Vec<u8>>,
    own: HashMap<Cmd, (usize, String)>,
}

#[derive(Default)]
struct Layout {
    first_file: Option<usize>,
    album: HashMap<Cmd, usize>,
    genre: Option<usize>,
    date: Option<usize>,
    tracks: HashMap<u16, TrackLines>,
    duplicate: bool,
}

impl Layout {
    fn line_of(&self, slot: Slot) -> Option<usize> {
        match slot {
            Slot::Genre => self.genre,
            Slot::Date => self.date,
            Slot::Album(cmd) => self.album.get(&cmd).copied(),
            Slot::Track(n, cmd) => self.tracks.get(&n)?.own.get(&cmd).map(|(at, _)| *at),
        }
    }

    /// The track's own value for `cmd`. An empty one falls back like a missing one.
    fn own_value(&self, n: u16, cmd: Cmd) -> Option<&str> {
        let (_, value) = self.tracks.get(&n)?.own.get(&cmd)?;
        (!value.is_empty()).then_some(value.as_str())
    }
}

fn token(s: &str) -> Option<(&str, &str)> {
    let s = s.trim_start();
    let at = s.find(char::is_whitespace).unwrap_or(s.len());
    (!s.is_empty()).then(|| (&s[..at], &s[at..]))
}

/// The value as the reader takes it: quoted up to the next quote, or one bare word.
fn value_of(rest: &str) -> String {
    let rest = rest.trim_start();
    match rest.strip_prefix('"') {
        Some(quoted) => match quoted.find('"') {
            Some(at) => quoted[..at].to_string(),
            None => quoted.trim_end().to_string(),
        },
        None => token(rest)
            .map(|(word, _)| word.to_string())
            .unwrap_or_default(),
    }
}

/// Follows the reader's states: header lines until the first TRACK, a track's own lines after
/// it, and back to the header after a FILE. REM GENRE and REM DATE count wherever they sit, and
/// the last of each wins, as in the reader.
fn layout(lines: &[Line], encoding: SheetEncoding) -> Layout {
    enum State {
        Album,
        Skipped,
        Track(u16),
    }

    let mut out = Layout::default();
    let mut state = State::Album;
    for (i, line) in lines.iter().enumerate() {
        let text = cue::decode_as(line.text, encoding);
        let Some((command, rest)) = token(&text) else {
            continue;
        };
        let command = command.to_ascii_uppercase();

        if let State::Track(n) = state
            && command != "TRACK"
            && command != "FILE"
            && let Some(track) = out.tracks.get_mut(&n)
            && track.indent.is_none()
        {
            let indent = line.text.iter().take_while(|b| matches!(b, b' ' | b'\t'));
            track.indent = Some(indent.copied().collect());
        }

        let cmd = match command.as_str() {
            "TITLE" => Some(Cmd::Title),
            "PERFORMER" => Some(Cmd::Performer),
            "SONGWRITER" => Some(Cmd::Songwriter),
            _ => None,
        };
        match (command.as_str(), cmd) {
            ("FILE", _) => {
                out.first_file.get_or_insert(i);
                state = State::Album;
            }

            ("TRACK", _) => {
                let mut args = rest.split_whitespace();
                let number = args.next().and_then(|n| n.parse::<u16>().ok());
                let audio = args.next().is_some_and(|k| k.eq_ignore_ascii_case("AUDIO"));
                state = match number.filter(|_| audio) {
                    Some(n) => {
                        let track = TrackLines {
                            at: i,
                            ..TrackLines::default()
                        };
                        out.duplicate |= out.tracks.insert(n, track).is_some();
                        State::Track(n)
                    }
                    None => State::Skipped,
                };
            }

            ("REM", _) => {
                let keyword = token(rest).map(|(k, _)| k.to_ascii_uppercase());
                match keyword.as_deref() {
                    Some("GENRE") => out.genre = Some(i),
                    Some("DATE") => out.date = Some(i),
                    _ => {}
                }
            }

            (_, Some(cmd)) => match state {
                State::Album => {
                    out.album.insert(cmd, i);
                }
                State::Track(n) => {
                    if let Some(track) = out.tracks.get_mut(&n) {
                        track.own.insert(cmd, (i, value_of(rest)));
                    }
                }
                State::Skipped => {}
            },

            _ => {}
        }
    }

    out
}

// ── Planning the edit ──

enum Home {
    Track(Cmd),
    Sheet(Slot, Field),
    /// Kept in the library, not in any file.
    Library,
}

fn home(field: &Field) -> Result<Home, CueWhy> {
    let composer =
        |key: &str| key.eq_ignore_ascii_case("COMPOSER") || key.eq_ignore_ascii_case("SONGWRITER");

    Ok(match field {
        Field::Title => Home::Track(Cmd::Title),
        Field::Artist => Home::Track(Cmd::Performer),
        Field::Composer => Home::Track(Cmd::Songwriter),
        Field::Custom(key) | Field::Unknown(key) if composer(key) => Home::Track(Cmd::Songwriter),
        Field::Album => Home::Sheet(Slot::Album(Cmd::Title), field.clone()),
        Field::AlbumArtist => Home::Sheet(Slot::Album(Cmd::Performer), field.clone()),
        Field::Genre => Home::Sheet(Slot::Genre, field.clone()),
        Field::Year => Home::Sheet(Slot::Date, field.clone()),
        Field::Rating => Home::Library,
        Field::TrackNo => return Err(CueWhy::TrackNumber),
        _ => return Err(CueWhy::NoHome),
    })
}

/// Every change is one the library keeps, so no sheet has a line for any of them.
pub(super) fn library_only(changes: &[Change]) -> bool {
    changes
        .iter()
        .all(|change| matches!(home(&change.field), Ok(Home::Library)))
}

/// A sheet-wide field and what each track's edit asked of it.
type SheetWide = (Field, Vec<(u16, Option<String>)>);

struct Plan {
    /// Nothing in the sheet changes, so nothing is written.
    empty: bool,
    out: Vec<u8>,
    /// Pairs of (line in `out`, line in the original) that must match byte for byte.
    kept: Vec<(usize, usize)>,
    /// The last line on each side. Its ending may differ, since the sheet keeps the way it ended.
    last_out: usize,
    last_in: usize,
    expected: View,
    pinned: usize,
}

/// Checks a value against the sheet's encoding before anything is written.
fn check_value(value: &str, encoding: SheetEncoding) -> Result<(), CueWhy> {
    if value.contains('"') {
        return Err(CueWhy::Quote);
    }
    if value.contains(['\r', '\n']) {
        return Err(CueWhy::LineBreak);
    }

    match encoding {
        SheetEncoding::Ascii | SheetEncoding::Utf8 { .. } => Ok(()),

        SheetEncoding::ShiftJis => {
            let mut buf = [0u8; 4];
            match value
                .chars()
                .find(|c| encoding_rs::SHIFT_JIS.encode(c.encode_utf8(&mut buf)).2)
            {
                Some(ch) => Err(CueWhy::Unencodable {
                    ch,
                    encoding: "Shift-JIS",
                }),
                None => Ok(()),
            }
        }

        SheetEncoding::Cp1252 if value.is_ascii() => Ok(()),
        SheetEncoding::Cp1252 => Err(CueWhy::GuessedEncoding),

        SheetEncoding::Utf16 => Err(CueWhy::Utf16),
    }
}

fn encoding_name(encoding: SheetEncoding) -> &'static str {
    match encoding {
        SheetEncoding::Ascii => "ASCII",
        SheetEncoding::Utf8 { .. } => "UTF-8",
        SheetEncoding::ShiftJis => "Shift-JIS",
        SheetEncoding::Cp1252 => "Windows-1252",
        SheetEncoding::Utf16 => "UTF-16",
    }
}

fn encode(value: &str, encoding: SheetEncoding) -> Vec<u8> {
    match encoding {
        SheetEncoding::ShiftJis => encoding_rs::SHIFT_JIS.encode(value).0.into_owned(),
        SheetEncoding::Cp1252 => cue::encode_cp1252(value).unwrap_or_default(),
        _ => value.as_bytes().to_vec(),
    }
}

/// The line decodes and encodes back to the same bytes, so the encoding read for the sheet is
/// the one this line was written in.
fn round_trips(line: &[u8], encoding: SheetEncoding) -> bool {
    match encoding {
        SheetEncoding::Ascii | SheetEncoding::Utf8 { .. } => std::str::from_utf8(line).is_ok(),

        SheetEncoding::ShiftJis => encoding_rs::SHIFT_JIS
            .decode_without_bom_handling_and_without_replacement(line)
            .is_some_and(|text| *encoding_rs::SHIFT_JIS.encode(&text).0 == *line),

        SheetEncoding::Cp1252 => {
            cue::encode_cp1252(&cue::decode_as(line, encoding)).is_ok_and(|back| back == line)
        }

        SheetEncoding::Utf16 => false,
    }
}

fn refuse(list: &mut Vec<CueRefusal>, field: Option<&Field>, why: CueWhy) {
    let refusal = CueRefusal {
        field: field.cloned(),
        why,
    };
    if !list.contains(&refusal) {
        list.push(refusal);
    }
}

fn plan(bytes: &[u8], targets: &[&Target]) -> Result<Plan, WriteError> {
    let encoding = cue::detect(bytes);
    if encoding == SheetEncoding::Utf16 {
        return Err(refusal(None, CueWhy::Utf16));
    }

    let before = cue::parse(bytes)
        .ok_or_else(|| WriteError::failed(Failure::Unreadable, "no tracks in the sheet".into()))?;
    let bom = if bytes.starts_with(UTF8_BOM) {
        UTF8_BOM.len()
    } else {
        0
    };
    let lines = split_lines(&bytes[bom..]);
    let layout = layout(&lines, encoding);

    let mut refusals: Vec<CueRefusal> = Vec::new();

    let shown: HashMap<u16, &cue::CueTrack> = before
        .files
        .iter()
        .flat_map(|file| file.tracks.iter().map(|track| (track.number, track)))
        .collect();

    let mut ops: BTreeMap<Slot, Option<String>> = BTreeMap::new();
    let mut sheet_wide: BTreeMap<Slot, SheetWide> = BTreeMap::new();
    let mut single = false;
    for target in targets {
        single |= target.single;
        let Some(current) = shown.get(&target.number) else {
            if target
                .changes
                .iter()
                .any(|c| !matches!(home(&c.field), Ok(Home::Library)))
            {
                refuse(&mut refusals, None, CueWhy::SheetChanged);
            }
            continue;
        };

        for change in target.changes {
            let value = change.value.clone().filter(|v| !v.is_empty());
            if let Some(v) = &value
                && let Err(why) = check_value(v, encoding)
            {
                refuse(&mut refusals, Some(&change.field), why);
                continue;
            }

            match home(&change.field) {
                Ok(Home::Track(cmd)) => {
                    let inherited = layout.own_value(target.number, cmd).is_none();
                    let now = match cmd {
                        Cmd::Title => &current.title,
                        Cmd::Performer => &current.performer,
                        Cmd::Songwriter => &current.songwriter,
                    };

                    // Asking for what the track already shows changes nothing, so no line moves.
                    if value.as_deref() == Some(now.as_str()) {
                        continue;
                    }
                    match (cmd, &value) {
                        (Cmd::Title, None) => {
                            refuse(&mut refusals, Some(&change.field), CueWhy::ClearTitle)
                        }
                        (_, None) if inherited => {
                            refuse(&mut refusals, Some(&change.field), CueWhy::ClearInherited)
                        }
                        _ => {
                            ops.insert(Slot::Track(target.number, cmd), value);
                        }
                    }
                }

                Ok(Home::Sheet(slot, field)) => {
                    let entry = sheet_wide.entry(slot).or_insert((field, Vec::new()));
                    entry.1.push((target.number, value));
                }

                Ok(Home::Library) => {}

                Err(why) => refuse(&mut refusals, Some(&change.field), why),
            }
        }
    }

    // A sheet-wide line changes every track, so it takes a selection of every track, all asking
    // for the same value.
    let mut every: Vec<u16> = before
        .files
        .iter()
        .flat_map(|file| file.tracks.iter().map(|track| track.number))
        .collect();
    every.sort_unstable();
    every.dedup();
    for (slot, (field, asks)) in sheet_wide {
        let holds = |value: &Option<String>| {
            let value = value.as_deref().unwrap_or_default();
            match slot {
                Slot::Album(Cmd::Title) => value == before.title,
                Slot::Album(Cmd::Performer) => value == before.performer,
                Slot::Genre => value == before.genre,
                Slot::Date => crate::year::parse(value) == before.year,
                _ => false,
            }
        };
        if asks.iter().all(|(_, value)| holds(value)) {
            continue;
        }

        let mut numbers: Vec<u16> = asks.iter().map(|(n, _)| *n).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let same = asks.windows(2).all(|pair| pair[0].1 == pair[1].1);

        match (numbers == every, same) {
            (true, true) => {
                ops.insert(slot, asks[0].1.clone());
            }
            _ => refuse(&mut refusals, Some(&field), CueWhy::AlbumWide),
        }
    }

    // Tracks without a PERFORMER of their own show the sheet's. When that changes, each gets a
    // line with the artist it showed, so only the album artist moves.
    let mut pinned = 0;
    if ops.contains_key(&Slot::Album(Cmd::Performer)) {
        let images: HashMap<u16, &Path> = targets.iter().map(|t| (t.number, t.image)).collect();
        for &n in &every {
            if layout.own_value(n, Cmd::Performer).is_some()
                || ops.contains_key(&Slot::Track(n, Cmd::Performer))
            {
                continue;
            }

            // An empty sheet PERFORMER means the track showed the image's own artist.
            let shown = match before.performer.is_empty() {
                false => before.performer.clone(),
                true => images
                    .get(&n)
                    .and_then(|image| crate::scanner::read_tags(image))
                    .map(|row| row.artist)
                    .unwrap_or_default(),
            };
            if shown.is_empty() {
                continue;
            }
            if let Err(why) = check_value(&shown, encoding) {
                refuse(&mut refusals, Some(&Field::AlbumArtist), why);
                continue;
            }

            ops.insert(Slot::Track(n, Cmd::Performer), Some(shown));
            pinned += 1;
        }
    }

    for slot in ops.keys() {
        if let Some(at) = layout.line_of(*slot)
            && !round_trips(lines[at].text, encoding)
        {
            refuse(&mut refusals, None, CueWhy::LineEncoding);
        }
    }

    // These only matter to a save that has a line to change. A rating alone goes through.
    if !ops.is_empty() || !refusals.is_empty() {
        if layout.duplicate {
            refuse(&mut refusals, None, CueWhy::DuplicateTrack);
        }
        if single {
            refuse(&mut refusals, None, CueWhy::SingleTrack);
        }
    }

    if !refusals.is_empty() {
        return Err(refused(refusals));
    }

    // A pure ASCII sheet has no encoding to keep. A new non-ASCII value goes in as UTF-8, which
    // the reader tries first, so it reads back as written.
    let written = match encoding {
        SheetEncoding::Ascii if ops.values().flatten().any(|v| !v.is_ascii()) => {
            SheetEncoding::Utf8 { bom: false }
        }
        other => other,
    };

    let expected = expected_view(&before, &layout, &ops);
    let (out, kept, last_out) = assemble(bytes, bom, &lines, &layout, &ops, written);

    // The reader picks the encoding from the bytes, so the sheet has to read the way it was
    // written. A sheet left with nothing past ASCII reads the same in any of them.
    let reads_as = cue::detect(&out);
    if !ops.is_empty() && reads_as != written && reads_as != SheetEncoding::Ascii {
        let encoding = encoding_name(written);
        return Err(refusal(None, CueWhy::EncodingWouldChange { encoding }));
    }

    Ok(Plan {
        empty: ops.is_empty(),
        out,
        kept,
        last_out,
        last_in: lines.len().saturating_sub(1),
        expected,
        pinned,
    })
}

// ── Writing the lines ──

fn skip_ws(text: &[u8], mut at: usize) -> usize {
    while at < text.len() && matches!(text[at], b' ' | b'\t') {
        at += 1;
    }
    at
}

fn skip_word(text: &[u8], mut at: usize) -> usize {
    while at < text.len() && !matches!(text[at], b' ' | b'\t') {
        at += 1;
    }
    at
}

fn quoted(value: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(value.len() + 2);
    out.push(b'"');
    out.extend_from_slice(value);
    out.push(b'"');
    out
}

/// The line with its value swapped. Indent, keyword spelling and whatever follows the old value
/// stay as they were. A bare value stays bare when the new one is a single word.
fn rewrite(text: &[u8], words: usize, value: &[u8]) -> Vec<u8> {
    let mut at = skip_ws(text, 0);
    let mut keyword_end = at;
    for _ in 0..words {
        keyword_end = skip_word(text, at);
        at = skip_ws(text, keyword_end);
    }

    let (end, was_quoted) = match text.get(at) {
        Some(b'"') => match text[at + 1..].iter().position(|&b| b == b'"') {
            Some(close) => (at + 1 + close + 1, true),
            None => (text.len(), true),
        },
        Some(_) => (skip_word(text, at), false),
        None => (text.len(), false),
    };
    let bare = !was_quoted && !value.is_empty() && !value.iter().any(|b| matches!(b, b' ' | b'\t'));

    let mut out = text[..at].to_vec();
    if at == keyword_end {
        out.push(b' ');
    }
    match bare {
        true => out.extend_from_slice(value),
        false => out.extend(quoted(value)),
    }
    out.extend_from_slice(&text[end..]);
    out
}

fn assemble(
    bytes: &[u8],
    bom: usize,
    lines: &[Line],
    layout: &Layout,
    ops: &BTreeMap<Slot, Option<String>>,
    written: SheetEncoding,
) -> (Vec<u8>, Vec<(usize, usize)>, usize) {
    let ending: &[u8] = lines
        .iter()
        .map(|line| line.end)
        .find(|end| !end.is_empty())
        .unwrap_or(b"\n");

    let mut replace: HashMap<usize, Option<Vec<u8>>> = HashMap::new();
    let mut before: HashMap<usize, Vec<Vec<u8>>> = HashMap::new();
    let mut after: HashMap<usize, Vec<Vec<u8>>> = HashMap::new();

    for (slot, value) in ops {
        let words = match slot {
            Slot::Genre | Slot::Date => 2,
            _ => 1,
        };
        let value = value.as_deref().map(|v| encode(v, written));

        match (layout.line_of(*slot), value) {
            (Some(at), Some(value)) => {
                replace.insert(at, Some(rewrite(lines[at].text, words, &value)));
            }
            (Some(at), None) => {
                replace.insert(at, None);
            }
            (None, None) => {}
            (None, Some(value)) => {
                let (keyword, indent, anchor) = match *slot {
                    Slot::Genre => ("REM GENRE", Vec::new(), Anchor::Header),
                    Slot::Date => ("REM DATE", Vec::new(), Anchor::Header),
                    Slot::Album(cmd) => (cmd.keyword(), Vec::new(), Anchor::Header),
                    Slot::Track(n, cmd) => {
                        let track = &layout.tracks[&n];
                        let own = |cmd: Cmd| track.own.get(&cmd).map(|(at, _)| *at);

                        // TITLE right after TRACK, PERFORMER after TITLE, SONGWRITER after both.
                        let at = match cmd {
                            Cmd::Title => track.at,
                            Cmd::Performer => own(Cmd::Title).unwrap_or(track.at),
                            Cmd::Songwriter => {
                                own(Cmd::Performer).or(own(Cmd::Title)).unwrap_or(track.at)
                            }
                        };
                        let indent = track.indent.clone().unwrap_or_else(|| {
                            let lead = lines[track.at]
                                .text
                                .iter()
                                .take_while(|b| matches!(b, b' ' | b'\t'));
                            lead.copied().chain(*b"  ").collect()
                        });
                        (cmd.keyword(), indent, Anchor::After(at))
                    }
                };

                let mut line = indent;
                line.extend_from_slice(keyword.as_bytes());
                line.push(b' ');
                line.extend(quoted(&value));

                match anchor {
                    Anchor::After(at) => after.entry(at).or_default().push(line),
                    Anchor::Header => {
                        let at = layout.first_file.unwrap_or(0);
                        before.entry(at).or_default().push(line);
                    }
                }
            }
        }
    }

    let mut emitted: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    let mut kept = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        for new in before.remove(&i).unwrap_or_default() {
            emitted.push((new, ending.to_vec()));
        }

        match replace.remove(&i) {
            Some(Some(new)) => emitted.push((new, line.end.to_vec())),
            Some(None) => {}
            None => {
                kept.push((emitted.len(), i));
                emitted.push((line.text.to_vec(), line.end.to_vec()));
            }
        }

        for new in after.remove(&i).unwrap_or_default() {
            emitted.push((new, ending.to_vec()));
        }
    }

    // A line that had no ending gets one when something now follows it, and the sheet ends the
    // way it ended before.
    let count = emitted.len();
    for (k, (_, end)) in emitted.iter_mut().enumerate() {
        if k + 1 < count && end.is_empty() {
            *end = ending.to_vec();
        }
    }
    if let (Some(last), Some(was)) = (emitted.last_mut(), lines.last()) {
        last.1 = was.end.to_vec();
    }

    let mut out = bytes[..bom].to_vec();
    for (text, end) in &emitted {
        out.extend_from_slice(text);
        out.extend_from_slice(end);
    }

    (out, kept, count.saturating_sub(1))
}

enum Anchor {
    Header,
    After(usize),
}

// ── Checking what was written ──

/// What the library takes from a sheet, plus the structure an edit must not move.
#[derive(Clone, Debug, PartialEq, Eq)]
struct View {
    title: String,
    performer: String,
    genre: String,
    year: u16,
    tracks: Vec<(String, u16, String, String, String, cue::Span)>,
}

fn view(sheet: &CueSheet) -> View {
    View {
        title: sheet.title.clone(),
        performer: sheet.performer.clone(),
        genre: sheet.genre.clone(),
        year: sheet.year,
        tracks: sheet
            .files
            .iter()
            .flat_map(|file| {
                file.tracks.iter().map(|t| {
                    let fields = (t.title.clone(), t.performer.clone(), t.songwriter.clone());
                    (
                        file.path.clone(),
                        t.number,
                        fields.0,
                        fields.1,
                        fields.2,
                        t.span,
                    )
                })
            })
            .collect(),
    }
}

fn expected_view(before: &CueSheet, layout: &Layout, ops: &BTreeMap<Slot, Option<String>>) -> View {
    let mut out = view(before);
    let get = |slot: Slot| ops.get(&slot).map(|v| v.clone().unwrap_or_default());

    if let Some(v) = get(Slot::Album(Cmd::Title)) {
        out.title = v;
    }
    if let Some(v) = get(Slot::Album(Cmd::Performer)) {
        out.performer = v;
    }
    if let Some(v) = get(Slot::Genre) {
        out.genre = v;
    }
    if let Some(v) = get(Slot::Date) {
        out.year = crate::year::parse(&v);
    }

    for (_, n, title, performer, songwriter, _) in &mut out.tracks {
        if let Some(v) = get(Slot::Track(*n, Cmd::Title)) {
            *title = v;
        }

        // A track without a value of its own shows the sheet's, after the edit.
        let own_performer = get(Slot::Track(*n, Cmd::Performer))
            .or_else(|| layout.own_value(*n, Cmd::Performer).map(str::to_string))
            .filter(|v| !v.is_empty());
        *performer = own_performer.unwrap_or_else(|| out.performer.clone());

        let own_songwriter = get(Slot::Track(*n, Cmd::Songwriter))
            .or_else(|| layout.own_value(*n, Cmd::Songwriter).map(str::to_string))
            .filter(|v| !v.is_empty());
        *songwriter = own_songwriter.unwrap_or_else(|| before.songwriter.clone());
    }

    out
}

fn verify(original: &[u8], back: &[u8], plan: &Plan) -> Result<(), String> {
    if back != plan.out {
        return Err("the clone doesn't hold the bytes written".into());
    }

    let strip = |b: &'_ [u8]| -> usize { if b.starts_with(UTF8_BOM) { 3 } else { 0 } };
    if strip(original) != strip(back) {
        return Err("the byte order mark changed".into());
    }
    let was = split_lines(&original[strip(original)..]);
    let now = split_lines(&back[strip(back)..]);
    for &(k, i) in &plan.kept {
        let (Some(now), Some(was)) = (now.get(k), was.get(i)) else {
            return Err(format!("line {} is missing from the clone", i + 1));
        };
        let edge = k == plan.last_out || i == plan.last_in;
        if now.text != was.text || (!edge && now.end != was.end) {
            return Err(format!(
                "line {} changed though the edit didn't touch it",
                i + 1
            ));
        }
    }

    let sheet = cue::parse(back).ok_or("the clone doesn't read as a sheet")?;
    let read = view(&sheet);
    if read != plan.expected {
        return Err(format!(
            "the sheet read back as {read:?}, not {:?}",
            plan.expected
        ));
    }

    Ok(())
}

fn write_planned(real: &Path, original: &[u8], plan: &Plan) -> Result<(), WriteError> {
    writable(real)?;

    let tmp = tmp_path(real);
    let _held = hold(&tmp);
    let landed = land(real, &tmp, original, plan);
    if landed.is_err() {
        let _ = fs::remove_file(&tmp);
    }

    landed
}

fn land(real: &Path, tmp: &Path, original: &[u8], plan: &Plan) -> Result<(), WriteError> {
    // The clone starts as a copy, so it carries the sheet's owner, mode and attributes.
    rox_package::fresh::copy_replacing(real, tmp).map_err(|e| {
        let failure = match e.kind() {
            std::io::ErrorKind::PermissionDenied => Failure::FolderReadOnly,
            std::io::ErrorKind::StorageFull => Failure::DiskFull,
            _ => Failure::Copy,
        };
        WriteError::failed(failure, format!("copy for write: {e}"))
    })?;

    fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(tmp)
        .and_then(|mut file| {
            file.write_all(&plan.out)?;
            file.sync_all()
        })
        .map_err(|e| WriteError::failed(Failure::Write, format!("write clone: {e}")))?;

    let back = fs::read(tmp).map_err(|e| format!("read clone: {e}"));
    back.and_then(|back| verify(original, &back, plan))
        .map_err(|e| WriteError::failed(Failure::Verify, e))?;

    // A sheet is a text file someone may have open. A save of theirs since the plan was made
    // would be lost under the rename, so it stops the write instead.
    if fs::read(real).ok().as_deref() != Some(original) {
        return Err(refusal(None, CueWhy::SheetChanged));
    }

    fs::rename(tmp, real)
        .map_err(|e| WriteError::failed(Failure::Replace, format!("rename over sheet: {e}")))?;
    sync_folder(real);

    Ok(())
}

#[cfg(test)]
#[path = "cue_tests.rs"]
mod tests;
