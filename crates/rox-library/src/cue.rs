use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start_ms: u32,
    pub end_ms: Option<u32>,
}

impl Span {
    pub fn len_ms(&self) -> Option<u32> {
        self.end_ms.map(|end| end.saturating_sub(self.start_ms))
    }
}

pub type SourceId = Arc<str>;

pub const LOCAL: &str = "local";

pub fn local() -> SourceId {
    static LOCAL_ID: OnceLock<SourceId> = OnceLock::new();

    LOCAL_ID.get_or_init(|| Arc::from(LOCAL)).clone()
}

pub fn source_id(source: &str) -> SourceId {
    if source == LOCAL {
        local()
    } else {
        Arc::from(source)
    }
}

static SOURCE_LABELS: RwLock<Option<HashMap<String, String>>> = RwLock::new(None);

pub fn set_source_labels(labels: HashMap<String, String>) {
    if let Ok(mut table) = SOURCE_LABELS.write() {
        *table = Some(labels);
    }
}

pub fn source_label(source: &str) -> String {
    SOURCE_LABELS
        .read()
        .ok()
        .and_then(|table| table.as_ref()?.get(source).cloned())
        .unwrap_or_else(|| source.to_string())
}

/// Must match rox-net's format, which sits above this crate.
pub const SUBSONIC_PREFIX: &str = "subsonic:";
pub const PLUGIN_PREFIX: &str = "plugin:";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Origin {
    Local,
    Subsonic,
    Radio,
    Plugin,
    Unknown,
}

impl Origin {
    pub fn of(source: &str) -> Origin {
        if source == crate::stations::SOURCE {
            Origin::Radio
        } else if source.starts_with(SUBSONIC_PREFIX) {
            Origin::Subsonic
        } else if source.starts_with(PLUGIN_PREFIX) {
            Origin::Plugin
        } else if source == crate::unknown::SOURCE {
            Origin::Unknown
        } else {
            Origin::Local
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TrackKey {
    pub source: SourceId,
    pub path: PathBuf,
    pub sub: u16,
}

impl From<PathBuf> for TrackKey {
    fn from(path: PathBuf) -> Self {
        TrackKey {
            source: local(),
            path,
            sub: 0,
        }
    }
}

impl TrackKey {
    pub fn is_local(&self) -> bool {
        &*self.source == LOCAL
    }

    pub fn origin(&self) -> Origin {
        Origin::of(&self.source)
    }

    pub fn to_fragment(&self) -> String {
        let path = self.path.display();

        let body = if self.sub == 0 {
            path.to_string()
        } else {
            format!("{path}#{}", self.sub)
        };

        if self.is_local() {
            body
        } else {
            format!("{}|{body}", self.source)
        }
    }

    pub fn from_fragment(s: &str, exists: impl Fn(&str) -> bool) -> TrackKey {
        if !exists(s)
            && let Some((source, rest)) = s.split_once('|')
            && !source.is_empty()
            && source != LOCAL
        {
            let (path, sub) = match rest.rsplit_once('#') {
                Some((path, sub)) => match sub.parse::<u16>() {
                    Ok(sub) if sub > 0 => (path, sub),

                    _ => (rest, 0),
                },

                None => (rest, 0),
            };

            return TrackKey {
                source: Arc::from(source),
                path: PathBuf::from(path),
                sub,
            };
        }

        if !exists(s)
            && let Some((path, sub)) = s.rsplit_once('#')
            && let Ok(sub) = sub.parse::<u16>()
            && sub > 0
            && exists(path)
        {
            return TrackKey {
                source: local(),
                path: PathBuf::from(path),
                sub,
            };
        }

        TrackKey {
            source: local(),
            path: PathBuf::from(s),
            sub: 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CueSheet {
    pub title: String,
    pub performer: String,
    pub songwriter: String,
    pub genre: String,
    pub year: u16,
    pub files: Vec<CueFile>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CueFile {
    pub path: String,
    pub tracks: Vec<CueTrack>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CueTrack {
    pub number: u16,
    pub title: String,
    pub performer: String,
    pub songwriter: String,
    pub span: Span,
}

const CP1252_HIGH: [char; 32] = [
    '\u{20ac}', '\u{fffd}', '\u{201a}', '\u{0192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02c6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{fffd}', '\u{017d}', '\u{fffd}',
    '\u{fffd}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02dc}', '\u{2122}', '\u{0161}', '\u{203a}', '\u{0153}', '\u{fffd}', '\u{017e}', '\u{0178}',
];

pub(crate) const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];

/// How a sheet's bytes are read, and so how a value written into it has to be encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetEncoding {
    /// Nothing past ASCII, so every reading below gives the same text.
    Ascii,
    Utf8 {
        bom: bool,
    },
    ShiftJis,
    /// Windows-1252, read that way because nothing else fits. Always a guess: no byte proves it.
    Cp1252,
    /// UTF-16 with its byte order mark. Read as Windows-1252 bytes, as before, and never written.
    Utf16,
}

/// UTF-8 first, since valid UTF-8 is almost never anything else. Shift-JIS needs strong evidence,
/// because ordinary Western text decodes as Shift-JIS too: "év" in Windows-1252 is one valid
/// double-byte character. Everything else is read as Windows-1252, as it always was.
pub fn detect(bytes: &[u8]) -> SheetEncoding {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return SheetEncoding::Utf16;
    }

    let bom = bytes.starts_with(UTF8_BOM);
    let body = bytes.strip_prefix(UTF8_BOM).unwrap_or(bytes);
    if body.is_ascii() {
        return match bom {
            true => SheetEncoding::Utf8 { bom },
            false => SheetEncoding::Ascii,
        };
    }
    if std::str::from_utf8(body).is_ok() {
        return SheetEncoding::Utf8 { bom };
    }
    if !bom && shift_jis_evidence(body) {
        return SheetEncoding::ShiftJis;
    }

    SheetEncoding::Cp1252
}

/// The bytes decode strictly as Shift-JIS, and either one of them is a byte Windows-1252 leaves
/// undefined or the text holds kana. Halfwidth katakana alone is no evidence: those single bytes
/// are accented letters in Windows-1252.
fn shift_jis_evidence(body: &[u8]) -> bool {
    let Some(text) =
        encoding_rs::SHIFT_JIS.decode_without_bom_handling_and_without_replacement(body)
    else {
        return false;
    };

    let undefined = body
        .iter()
        .any(|b| matches!(b, 0x81 | 0x8D | 0x8F | 0x90 | 0x9D));
    let kana = text
        .chars()
        .any(|c| matches!(c, '\u{3041}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}'));

    undefined || kana
}

pub fn decode_as(bytes: &[u8], encoding: SheetEncoding) -> String {
    let bytes = bytes.strip_prefix(UTF8_BOM).unwrap_or(bytes);
    match encoding {
        SheetEncoding::Ascii | SheetEncoding::Utf8 { .. } => {
            String::from_utf8_lossy(bytes).into_owned()
        }

        SheetEncoding::ShiftJis => encoding_rs::SHIFT_JIS
            .decode_without_bom_handling(bytes)
            .0
            .into_owned(),

        SheetEncoding::Cp1252 | SheetEncoding::Utf16 => bytes
            .iter()
            .map(|&b| match b {
                0x80..=0x9F => CP1252_HIGH[(b - 0x80) as usize],
                other => other as char,
            })
            .collect(),
    }
}

/// The Windows-1252 bytes for `text`, or the first character it has no byte for.
pub(crate) fn encode_cp1252(text: &str) -> Result<Vec<u8>, char> {
    text.chars()
        .map(|c| match c as u32 {
            0..=0x7F | 0xA0..=0xFF => Ok(c as u8),
            _ => CP1252_HIGH
                .iter()
                .position(|&high| high == c && c != '\u{fffd}')
                .map(|at| 0x80 + at as u8)
                .ok_or(c),
        })
        .collect()
}

fn decode(bytes: &[u8]) -> String {
    decode_as(bytes, detect(bytes))
}

fn split_token(s: &str) -> Option<(&str, &str)> {
    let s = s.trim_start();
    if s.is_empty() {
        return None;
    }
    match s.find(char::is_whitespace) {
        Some(at) => Some((&s[..at], &s[at..])),
        None => Some((s, "")),
    }
}

fn read_arg(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    if let Some(rest) = s.strip_prefix('"') {
        return Some(match rest.find('"') {
            Some(at) => (rest[..at].to_string(), &rest[at + 1..]),
            None => (rest.trim_end().to_string(), ""),
        });
    }
    split_token(s).map(|(word, rest)| (word.to_string(), rest))
}

fn parse_time(s: &str) -> Option<u32> {
    let mut parts = s.split(':');
    let minutes: u64 = parts.next()?.trim().parse().ok()?;
    let seconds: u64 = parts.next()?.trim().parse().ok()?;
    let frames: u64 = parts
        .next()
        .and_then(|f| f.trim().parse().ok())
        .unwrap_or(0);
    let ms = (minutes * 60 + seconds) * 1000 + frames * 1000 / 75;
    Some(ms.min(u32::MAX as u64) as u32)
}

struct Pending {
    number: u16,
    title: String,
    performer: String,
    songwriter: String,
    index00: Option<u32>,
    index01: Option<u32>,
}

enum TrackState {
    Album,
    Skipped,
    Audio(Pending),
}

fn flush_track(state: &mut TrackState, file: &mut Option<CueFile>) -> bool {
    let TrackState::Audio(pending) = std::mem::replace(state, TrackState::Album) else {
        return false;
    };
    let (Some(start_ms), Some(file)) = (pending.index01.or(pending.index00), file.as_mut()) else {
        return false;
    };
    file.tracks.push(CueTrack {
        number: pending.number,
        title: pending.title,
        performer: pending.performer,
        songwriter: pending.songwriter,
        span: Span {
            start_ms,
            end_ms: None,
        },
    });

    true
}

struct Held {
    file: usize,
    track: CueTrack,
}

fn end_track(
    state: &mut TrackState,
    current: &mut Option<CueFile>,
    held: &mut Option<Held>,
    files: &mut [CueFile],
) {
    let landed = flush_track(state, current);

    if let Some(held) = held.take()
        && !landed
        && let Some(file) = files.get_mut(held.file)
    {
        file.tracks.push(held.track);
    }
}

pub fn parse(bytes: &[u8]) -> Option<CueSheet> {
    let text = decode(bytes);
    let mut sheet = CueSheet::default();
    let mut current: Option<CueFile> = None;
    let mut state = TrackState::Album;
    let mut held: Option<Held> = None;

    for line in text.lines() {
        let Some((command, rest)) = split_token(line) else {
            continue;
        };
        match command.to_ascii_uppercase().as_str() {
            "FILE" => {
                let waiting =
                    matches!(&state, TrackState::Audio(pending) if pending.index01.is_none());
                if !waiting {
                    end_track(&mut state, &mut current, &mut held, &mut sheet.files);
                }

                let ended = current.take().map(|done| {
                    sheet.files.push(done);
                    sheet.files.len() - 1
                });
                if let TrackState::Audio(pending) = &mut state
                    && let (Some(start_ms), Some(file)) = (pending.index00.take(), ended)
                {
                    held = Some(Held {
                        file,
                        track: CueTrack {
                            number: pending.number,
                            title: pending.title.clone(),
                            performer: pending.performer.clone(),
                            songwriter: pending.songwriter.clone(),
                            span: Span {
                                start_ms,
                                end_ms: None,
                            },
                        },
                    });
                }

                if let Some((path, _)) = read_arg(rest) {
                    current = Some(CueFile {
                        path,
                        tracks: Vec::new(),
                    });
                }
            }
            "TRACK" => {
                end_track(&mut state, &mut current, &mut held, &mut sheet.files);
                let number = read_arg(rest).and_then(|(n, tail)| {
                    let kind = read_arg(tail).map(|(k, _)| k).unwrap_or_default();
                    n.parse::<u16>()
                        .ok()
                        .filter(|_| kind.eq_ignore_ascii_case("AUDIO"))
                });
                state = match number {
                    Some(number) => TrackState::Audio(Pending {
                        number,
                        title: String::new(),
                        performer: String::new(),
                        songwriter: String::new(),
                        index00: None,
                        index01: None,
                    }),
                    None => TrackState::Skipped,
                };
            }
            "TITLE" => {
                let value = read_arg(rest).map(|(v, _)| v).unwrap_or_default();
                match &mut state {
                    TrackState::Audio(pending) => pending.title = value,
                    TrackState::Album => sheet.title = value,
                    TrackState::Skipped => {}
                }
            }
            "PERFORMER" => {
                let value = read_arg(rest).map(|(v, _)| v).unwrap_or_default();
                match &mut state {
                    TrackState::Audio(pending) => pending.performer = value,
                    TrackState::Album => sheet.performer = value,
                    TrackState::Skipped => {}
                }
            }
            "SONGWRITER" => {
                let value = read_arg(rest).map(|(v, _)| v).unwrap_or_default();
                match &mut state {
                    TrackState::Audio(pending) => pending.songwriter = value,
                    TrackState::Album => sheet.songwriter = value,
                    TrackState::Skipped => {}
                }
            }
            "INDEX" => {
                if let TrackState::Audio(pending) = &mut state
                    && let Some((number, tail)) = read_arg(rest)
                {
                    let at = read_arg(tail).and_then(|(time, _)| parse_time(&time));
                    match (number.trim().parse::<u8>().ok(), at) {
                        (Some(0), Some(at)) => pending.index00 = Some(at),
                        (Some(1), Some(at)) => pending.index01 = Some(at),
                        _ => {}
                    }
                }
            }
            "REM" => {
                let Some((keyword, tail)) = split_token(rest) else {
                    continue;
                };
                let value = read_arg(tail).map(|(v, _)| v).unwrap_or_default();
                if keyword.eq_ignore_ascii_case("GENRE") {
                    sheet.genre = value;
                } else if keyword.eq_ignore_ascii_case("DATE") {
                    sheet.year = crate::year::parse(&value);
                }
            }
            _ => {}
        }
    }

    end_track(&mut state, &mut current, &mut held, &mut sheet.files);
    if let Some(done) = current.take() {
        sheet.files.push(done);
    }

    for file in &mut sheet.files {
        let starts: Vec<u32> = file.tracks.iter().map(|t| t.span.start_ms).collect();
        for (i, track) in file.tracks.iter_mut().enumerate() {
            track.span.end_ms = starts.get(i + 1).copied();
        }

        file.tracks
            .retain(|t| t.span.end_ms.is_none_or(|end| end > t.span.start_ms));
    }
    sheet.files.retain(|file| !file.tracks.is_empty());

    for file in &mut sheet.files {
        for track in &mut file.tracks {
            if track.performer.is_empty() {
                track.performer = sheet.performer.clone();
            }
            if track.songwriter.is_empty() {
                track.songwriter = sheet.songwriter.clone();
            }
        }
    }

    (!sheet.files.is_empty()).then_some(sheet)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STANDARD: &str = r#"REM GENRE "Alternative Rock"
REM DATE 1997
REM COMMENT "ExactAudioCopy v1.3"
PERFORMER "The Verve"
TITLE "Urban Hymns"
FILE "Urban Hymns.flac" WAVE
  TRACK 01 AUDIO
    TITLE "Bitter Sweet Symphony"
    INDEX 01 00:00:00
  TRACK 02 AUDIO
    TITLE "Sonnet"
    PERFORMER "Richard Ashcroft"
    INDEX 00 05:58:00
    INDEX 01 05:58:37
  TRACK 03 AUDIO
    TITLE "The Rolling People"
    INDEX 01 10:20:11
"#;

    #[test]
    fn reads_album_tags_and_spans() {
        let sheet = parse(STANDARD.as_bytes()).expect("sheet parses");
        assert_eq!(sheet.title, "Urban Hymns");
        assert_eq!(sheet.performer, "The Verve");
        assert_eq!(sheet.genre, "Alternative Rock");
        assert_eq!(sheet.year, 1997);
        assert_eq!(sheet.files.len(), 1);

        let file = &sheet.files[0];
        assert_eq!(file.path, "Urban Hymns.flac");
        let numbers: Vec<u16> = file.tracks.iter().map(|t| t.number).collect();
        assert_eq!(numbers, [1, 2, 3]);

        assert_eq!(file.tracks[0].span.start_ms, 0);
        assert_eq!(file.tracks[0].span.end_ms, Some(358_493));
        assert_eq!(file.tracks[1].span.start_ms, 358_493);
        assert_eq!(file.tracks[1].span.end_ms, Some(620_146));
        assert_eq!(file.tracks[2].span.start_ms, 620_146);
        assert_eq!(file.tracks[2].span.end_ms, None, "last track runs to EOF");

        assert_eq!(file.tracks[0].title, "Bitter Sweet Symphony");
        assert_eq!(file.tracks[0].performer, "The Verve", "falls back to album");
        assert_eq!(file.tracks[1].performer, "Richard Ashcroft");
    }

    #[test]
    fn span_len_matches_the_gap() {
        let sheet = parse(STANDARD.as_bytes()).expect("sheet parses");
        let tracks = &sheet.files[0].tracks;
        assert_eq!(tracks[0].span.len_ms(), Some(358_493));
        assert_eq!(tracks[1].span.len_ms(), Some(261_653));
        assert_eq!(tracks[2].span.len_ms(), None);
    }

    #[test]
    fn decodes_windows_1252_bytes() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"PERFORMER \"Bj");
        bytes.push(0xF6);
        bytes.extend_from_slice(b"rk\"\nTITLE \"Caf");
        bytes.push(0xE9);
        bytes.extend_from_slice(b" de Flore\"\nFILE \"live.flac\" WAVE\n");
        bytes.extend_from_slice(b"  TRACK 01 AUDIO\n    TITLE \"L");
        bytes.push(0x92);
        bytes.extend_from_slice(b"amour\"\n    INDEX 01 00:00:00\n");

        assert!(
            std::str::from_utf8(&bytes).is_err(),
            "fixture has to be invalid UTF-8 or it never hits the fallback"
        );
        let sheet = parse(&bytes).expect("sheet parses");
        assert_eq!(sheet.performer, "Björk");
        assert_eq!(sheet.title, "Café de Flore");
        assert_eq!(sheet.files[0].tracks[0].title, "L\u{2019}amour");
    }

    #[test]
    fn keeps_utf8_when_it_is_valid() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(
            "PERFORMER \"Sigur Rós\"\nFILE \"a.flac\" WAVE\n\
             TRACK 01 AUDIO\nINDEX 01 00:00:00\n"
                .as_bytes(),
        );
        let sheet = parse(&bytes).expect("sheet parses");
        assert_eq!(sheet.performer, "Sigur Rós", "BOM stripped, UTF-8 kept");
    }

    #[test]
    fn ends_do_not_cross_file_boundaries() {
        let text = "FILE \"disc1.flac\" WAVE\n\
                    TRACK 01 AUDIO\nINDEX 01 00:00:00\n\
                    TRACK 02 AUDIO\nINDEX 01 03:00:00\n\
                    FILE \"disc2.flac\" WAVE\n\
                    TRACK 03 AUDIO\nINDEX 01 00:00:00\n\
                    TRACK 04 AUDIO\nINDEX 01 02:00:00\n";
        let sheet = parse(text.as_bytes()).expect("sheet parses");
        assert_eq!(sheet.files.len(), 2);
        assert_eq!(sheet.files[0].tracks[0].span.end_ms, Some(180_000));
        assert_eq!(
            sheet.files[0].tracks[1].span.end_ms, None,
            "last track of disc 1 runs to its own EOF"
        );
        assert_eq!(sheet.files[1].tracks[0].span.start_ms, 0);
        assert_eq!(sheet.files[1].tracks[0].span.end_ms, Some(120_000));
        assert_eq!(sheet.files[1].tracks[1].span.end_ms, None);
    }

    #[test]
    fn falls_back_to_index_00() {
        let text = "FILE \"a.flac\" WAVE\n\
                    TRACK 01 AUDIO\nINDEX 01 00:00:00\n\
                    TRACK 02 AUDIO\nINDEX 00 01:00:00\n";
        let sheet = parse(text.as_bytes()).expect("sheet parses");
        assert_eq!(sheet.files[0].tracks[1].span.start_ms, 60_000);
    }

    #[test]
    fn a_track_indexed_in_the_next_file_belongs_to_that_file() {
        let text = "PERFORMER \"toe\"\n\
                    FILE \"01.wav\" WAVE\n\
                    TRACK 01 AUDIO\nTITLE \"One\"\nINDEX 01 00:00:00\n\
                    TRACK 02 AUDIO\nTITLE \"Two\"\nINDEX 00 00:39:10\n\
                    FILE \"02.wav\" WAVE\n\
                    INDEX 01 00:00:00\n\
                    TRACK 03 AUDIO\nTITLE \"Three\"\nINDEX 00 03:20:11\n\
                    FILE \"03.wav\" WAVE\n\
                    INDEX 01 00:00:00\n";
        let sheet = parse(text.as_bytes()).expect("sheet parses");

        let whole = Span {
            start_ms: 0,
            end_ms: None,
        };
        let cut: Vec<String> = sheet
            .files
            .iter()
            .flat_map(|file| {
                file.tracks.iter().map(|t| {
                    assert_eq!(t.span, whole, "{} starts its own file", t.title);
                    format!("{} {} {}", file.path, t.number, t.title)
                })
            })
            .collect();
        assert_eq!(cut, ["01.wav 1 One", "02.wav 2 Two", "03.wav 3 Three"]);
    }

    #[test]
    fn a_pregap_the_next_file_never_indexes_stays_where_it_was() {
        let text = "FILE \"a.flac\" WAVE\n\
                    TRACK 01 AUDIO\nINDEX 01 00:00:00\n\
                    TRACK 02 AUDIO\nINDEX 00 01:00:00\n\
                    FILE \"b.flac\" WAVE\n\
                    TRACK 03 AUDIO\nINDEX 01 00:00:00\n";
        let sheet = parse(text.as_bytes()).expect("sheet parses");

        let numbers = |file: &CueFile| file.tracks.iter().map(|t| t.number).collect::<Vec<_>>();
        assert_eq!(numbers(&sheet.files[0]), [1, 2]);
        assert_eq!(sheet.files[0].tracks[1].span.start_ms, 60_000);
        assert_eq!(numbers(&sheet.files[1]), [3]);
    }

    #[test]
    fn skips_data_tracks_whole() {
        let text = "FILE \"mixed.bin\" BINARY\n\
                    TRACK 01 AUDIO\nTITLE \"Song\"\nINDEX 01 00:00:00\n\
                    TRACK 02 MODE1/2352\nTITLE \"Data\"\nINDEX 01 02:00:00\n\
                    TRACK 03 AUDIO\nTITLE \"Other\"\nINDEX 01 04:00:00\n";
        let sheet = parse(text.as_bytes()).expect("sheet parses");
        let tracks = &sheet.files[0].tracks;
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].number, 1);
        assert_eq!(tracks[1].number, 3, "numbers stay the sheet's own");
        assert_eq!(
            tracks[0].span.end_ms,
            Some(240_000),
            "the data track's index never becomes a boundary"
        );
        assert_eq!(
            sheet.title, "",
            "the data track's title stays off the album"
        );
    }

    #[test]
    fn reads_bare_and_quoted_arguments() {
        let text = "TITLE Nevermind\n\
                    PERFORMER \"Nirvana\"\n\
                    FILE nevermind.flac WAVE\n\
                    TRACK 01 AUDIO\nTITLE \"Smells Like Teen Spirit\"\nINDEX 01 00:00:00\n";
        let sheet = parse(text.as_bytes()).expect("sheet parses");
        assert_eq!(sheet.title, "Nevermind");
        assert_eq!(sheet.performer, "Nirvana");
        assert_eq!(sheet.files[0].path, "nevermind.flac");
        assert_eq!(sheet.files[0].tracks[0].title, "Smells Like Teen Spirit");
    }

    #[test]
    fn ignores_junk_and_unknown_commands() {
        let text = "CATALOG 0602527915100\n\
                    REM RIPPER whatever\n\
                    \n\
                    @@@ not a command @@@\n\
                    FILE \"a.flac\" WAVE\n\
                    TRACK 01 AUDIO\n\
                    FLAGS DCP\n\
                    ISRC GBAYE9700251\n\
                    SONGWRITER \"Someone\"\n\
                    PREGAP 00:02:00\n\
                    INDEX 01 00:00:00\n\
                    INDEX 02 00:30:00\n\
                    POSTGAP 00:01:00\n";
        let sheet = parse(text.as_bytes()).expect("sheet parses");
        assert_eq!(sheet.files[0].tracks.len(), 1);
        assert_eq!(
            sheet.files[0].tracks[0].span.start_ms, 0,
            "pregap and INDEX 02 leave the start alone"
        );
    }

    #[test]
    fn commands_are_case_insensitive() {
        let text = "rem genre Jazz\n\
                    rem date 1959-08-17\n\
                    title \"Kind of Blue\"\n\
                    performer \"Miles Davis\"\n\
                    file \"kob.flac\" wave\n\
                    track 01 audio\n\
                    title \"So What\"\n\
                    index 01 00:00:00\n";
        let sheet = parse(text.as_bytes()).expect("sheet parses");
        assert_eq!(sheet.title, "Kind of Blue");
        assert_eq!(sheet.genre, "Jazz");
        assert_eq!(sheet.year, 1959);
        assert_eq!(sheet.files[0].tracks[0].title, "So What");
    }

    #[test]
    fn tolerates_crlf_and_indentation() {
        let text = "TITLE \"Album\"\r\nFILE \"a.flac\" WAVE\r\n\
                    \tTRACK 01 AUDIO\r\n\t\tINDEX 01 00:00:00\r\n";
        let sheet = parse(text.as_bytes()).expect("sheet parses");
        assert_eq!(sheet.files[0].path, "a.flac");
        assert_eq!(sheet.files[0].tracks.len(), 1);
    }

    #[test]
    fn drops_tracks_without_an_index() {
        let text = "FILE \"a.flac\" WAVE\n\
                    TRACK 01 AUDIO\nTITLE \"No index\"\n\
                    TRACK 02 AUDIO\nINDEX 01 01:00:00\n";
        let sheet = parse(text.as_bytes()).expect("sheet parses");
        assert_eq!(sheet.files[0].tracks.len(), 1);
        assert_eq!(sheet.files[0].tracks[0].number, 2);
    }

    #[test]
    fn drops_zero_length_and_backwards_spans() {
        let text = "FILE \"a.flac\" WAVE\n\
                    TRACK 01 AUDIO\nINDEX 01 01:00:00\n\
                    TRACK 02 AUDIO\nINDEX 01 01:00:00\n\
                    TRACK 03 AUDIO\nINDEX 01 05:00:00\n";
        let sheet = parse(text.as_bytes()).expect("sheet parses");
        let numbers: Vec<u16> = sheet.files[0].tracks.iter().map(|t| t.number).collect();
        assert_eq!(numbers, [2, 3], "track 1 ends where it starts, so it goes");
    }

    #[test]
    fn drops_files_with_no_surviving_tracks() {
        let text = "FILE \"empty.flac\" WAVE\n\
                    FILE \"real.flac\" WAVE\n\
                    TRACK 01 AUDIO\nINDEX 01 00:00:00\n";
        let sheet = parse(text.as_bytes()).expect("sheet parses");
        assert_eq!(sheet.files.len(), 1);
        assert_eq!(sheet.files[0].path, "real.flac");
    }

    #[test]
    fn no_audio_tracks_is_none() {
        let data_only = "FILE \"disc.bin\" BINARY\n\
                         TRACK 01 MODE1/2352\nINDEX 01 00:00:00\n";
        assert!(parse(data_only.as_bytes()).is_none());
        assert!(parse(b"").is_none());
        assert!(parse(b"this is not a cue sheet at all\n").is_none());
        let no_index = "FILE \"a.flac\" WAVE\nTRACK 01 AUDIO\nTITLE \"x\"\n";
        assert!(parse(no_index.as_bytes()).is_none());
    }

    #[test]
    fn missing_album_tags_are_empty() {
        let text = "FILE \"a.flac\" WAVE\nTRACK 01 AUDIO\nINDEX 01 00:00:00\n";
        let sheet = parse(text.as_bytes()).expect("sheet parses");
        assert_eq!(sheet.title, "");
        assert_eq!(sheet.performer, "");
        assert_eq!(sheet.genre, "");
        assert_eq!(sheet.year, 0);
        assert_eq!(sheet.files[0].tracks[0].performer, "");
    }

    #[test]
    fn frame_rounding_floors() {
        assert_eq!(parse_time("00:00:74"), Some(986));
        assert_eq!(parse_time("00:00:75"), Some(1000));
        assert_eq!(parse_time("00:00:01"), Some(13));
        assert_eq!(parse_time("99:59:00"), Some(5_999_000));
        assert_eq!(parse_time("01:30"), Some(90_000), "frames may be absent");
        assert_eq!(parse_time("nope"), None);
    }

    #[test]
    fn track_key_fragments_round_trip() {
        let plain = TrackKey::from(PathBuf::from("/m/album.flac"));
        assert_eq!(plain.to_fragment(), "/m/album.flac");
        assert_eq!(
            TrackKey::from_fragment(&plain.to_fragment(), |s| s == "/m/album.flac"),
            plain
        );

        let cue = TrackKey {
            source: local(),
            path: PathBuf::from("/m/album.flac"),
            sub: 7,
        };
        assert_eq!(cue.to_fragment(), "/m/album.flac#7");
        assert_eq!(
            TrackKey::from_fragment(&cue.to_fragment(), |s| s == "/m/album.flac"),
            cue
        );

        let literal = TrackKey::from(PathBuf::from("/m/track#2"));
        assert_eq!(
            TrackKey::from_fragment("/m/track#2", |s| s == "/m/track#2"),
            literal
        );
    }

    #[test]
    fn non_local_fragments_carry_their_source() {
        let remote = TrackKey {
            source: Arc::from("subsonic:home"),
            path: PathBuf::from("tr-1042"),
            sub: 0,
        };
        assert_eq!(remote.to_fragment(), "subsonic:home|tr-1042");
        assert_eq!(
            TrackKey::from_fragment(&remote.to_fragment(), |_| false),
            remote
        );

        let remote_cue = TrackKey {
            source: Arc::from("subsonic:home"),
            path: PathBuf::from("tr-1042"),
            sub: 3,
        };
        assert_eq!(remote_cue.to_fragment(), "subsonic:home|tr-1042#3");
        assert_eq!(
            TrackKey::from_fragment(&remote_cue.to_fragment(), |_| false),
            remote_cue
        );
    }

    #[test]
    fn origins_read_off_the_source_string() {
        assert_eq!(Origin::of("local"), Origin::Local);
        assert_eq!(Origin::of("radio"), Origin::Radio);
        assert_eq!(Origin::of("subsonic:9f2a1c"), Origin::Subsonic);
        assert_eq!(Origin::of("plugin:demo"), Origin::Plugin);
        assert_eq!(Origin::of("unknown"), Origin::Unknown);

        assert_eq!(Origin::of("unknown:abc"), Origin::Local);
        assert_eq!(Origin::of(""), Origin::Local);

        assert_eq!(Origin::of("subsonic"), Origin::Local);
        assert_eq!(Origin::of("plugins"), Origin::Local);
    }

    #[test]
    fn keys_carry_their_origin() {
        assert_eq!(
            TrackKey::from(PathBuf::from("/m/a.flac")).origin(),
            Origin::Local
        );

        let station = TrackKey {
            source: Arc::from("radio"),
            path: PathBuf::from("https://stream.example/live"),
            sub: 0,
        };
        assert_eq!(station.origin(), Origin::Radio);

        let served = TrackKey {
            source: Arc::from("subsonic:home"),
            path: PathBuf::from("tr-1042"),
            sub: 0,
        };
        assert_eq!(served.origin(), Origin::Subsonic);
    }

    #[test]
    fn a_path_with_a_pipe_in_it_stays_local() {
        let piped = TrackKey::from(PathBuf::from("/m/a|b.flac"));
        assert_eq!(piped.to_fragment(), "/m/a|b.flac");
        assert_eq!(
            TrackKey::from_fragment("/m/a|b.flac", |s| s == "/m/a|b.flac"),
            piped
        );
    }
}
