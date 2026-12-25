//! A range of listening written out as CSV or JSON: one row per listen and one per measured
//! hour, as `listen_time::exported` reads them. Times carry the local offset.
//!
//! A listen rox timed has no seconds of its own. Time is stored per track per hour, so its
//! seconds are in that hour's row, beside any time that never made a listen. Nothing here splits
//! an hour back into listens.

use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::Path;

use chrono::{SecondsFormat, TimeZone, Utc};
use serde::Serialize;

use rox_library::listen_scope::{self, Artists};
use rox_library::listen_time::{self, Exported, Shape, Timing};
use rox_library::rusqlite::Connection;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Csv,
    Json,
}

impl Format {
    /// JSON for a name ending `.json`, in any case, and CSV for anything else.
    pub fn for_path(path: &Path) -> Format {
        match path.extension().and_then(|ext| ext.to_str()) {
            Some(ext) if ext.eq_ignore_ascii_case("json") => Format::Json,
            _ => Format::Csv,
        }
    }
}

/// The span an export covers, `[since, until)`. `since` at or below 0 and `until` at
/// `i64::MAX` are open ends.
#[derive(Clone, Debug)]
pub struct Span {
    /// The range as the stats window names it in settings: `all`, `year`, `calendar:2025`.
    pub name: String,
    pub since: i64,
    pub until: i64,
    /// The one artist whose listening is written. None writes everyone's.
    pub artist: Option<OneArtist>,
}

/// The artist an export is narrowed to, by the name the Stats page groups them under.
#[derive(Clone, Debug)]
pub struct OneArtist {
    pub name: String,
    /// Whether a name that differs only by case is theirs too.
    pub fold: bool,
}

/// What the file says if it's opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overwrite {
    /// The save dialog asked and the person said yes.
    Confirmed,
    /// Refuse a file that's there. Every write nobody confirmed.
    Never,
}

/// Reads the span and writes it to `path`. Gives the rows written.
pub fn to_file<Tz: TimeZone>(
    conn: &Connection,
    span: &Span,
    path: &Path,
    overwrite: Overwrite,
    now: i64,
    tz: &Tz,
) -> Result<usize, String>
where
    Tz::Offset: std::fmt::Display,
{
    let names = match &span.artist {
        Some(artist) => listen_scope::spellings(conn, &artist.name, artist.fold)
            .map_err(|e| format!("reading the artist's names: {e}"))?,
        None => Vec::new(),
    };
    let artists = match &span.artist {
        Some(_) => Artists::Only(&names),
        None => Artists::All,
    };

    let rows = listen_time::exported(conn, span.since.max(0), span.until, artists)
        .map_err(|e| format!("reading the listens: {e}"))?;

    let file = open(path, overwrite).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = BufWriter::new(file);

    write(&mut out, &rows, Format::for_path(path), span, now, tz)
        .and_then(|()| out.flush())
        .map_err(|e| format!("{}: {e}", path.display()))?;

    Ok(rows.len())
}

fn open(path: &Path, overwrite: Overwrite) -> io::Result<File> {
    match overwrite {
        Overwrite::Confirmed => File::create(path),
        Overwrite::Never => OpenOptions::new().write(true).create_new(true).open(path),
    }
}

pub fn write<Tz: TimeZone>(
    out: &mut impl Write,
    rows: &[Exported],
    format: Format,
    span: &Span,
    now: i64,
    tz: &Tz,
) -> io::Result<()>
where
    Tz::Offset: std::fmt::Display,
{
    match format {
        Format::Csv => write_csv(out, rows, tz),
        Format::Json => write_json(out, rows, span, now, tz),
    }
}

const COLUMNS: [&str; 8] = [
    "kind", "when", "track", "artist", "album", "source", "seconds", "time",
];

/// RFC 4180: CRLF line ends, and a field holding a comma, a quote or a line break goes in
/// quotes with its quotes doubled.
fn write_csv<Tz: TimeZone>(out: &mut impl Write, rows: &[Exported], tz: &Tz) -> io::Result<()>
where
    Tz::Offset: std::fmt::Display,
{
    out.write_all(COLUMNS.join(",").as_bytes())?;
    out.write_all(b"\r\n")?;

    for row in rows {
        let seconds = row.ms.map(seconds_text).unwrap_or_default();
        let fields = [
            shape_name(row.shape),
            &when(row.at, tz),
            &row.title,
            &row.artist,
            &row.album,
            &row.source,
            &seconds,
            timing_name(row.timing),
        ];

        for (i, field) in fields.iter().enumerate() {
            if i > 0 {
                out.write_all(b",")?;
            }
            out.write_all(csv_field(field).as_bytes())?;
        }
        out.write_all(b"\r\n")?;
    }

    Ok(())
}

fn csv_field(field: &str) -> std::borrow::Cow<'_, str> {
    if field.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", field.replace('"', "\"\"")).into()
    } else {
        field.into()
    }
}

#[derive(Serialize)]
struct Header<'a> {
    app: &'static str,
    version: &'static str,
    exported: String,
    range: RangeHeader<'a>,
}

#[derive(Serialize)]
struct RangeHeader<'a> {
    name: &'a str,
    since: Option<String>,
    until: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    artist: Option<&'a str>,
}

#[derive(Serialize)]
struct Row<'a> {
    kind: &'static str,
    when: String,
    track: &'a str,
    artist: &'a str,
    album: &'a str,
    source: &'a str,
    seconds: Option<f64>,
    time: &'static str,
}

/// `{"export": {...}, "rows": [...]}`, a row to a line so a large file streams out and reads
/// in a pager.
fn write_json<Tz: TimeZone>(
    out: &mut impl Write,
    rows: &[Exported],
    span: &Span,
    now: i64,
    tz: &Tz,
) -> io::Result<()>
where
    Tz::Offset: std::fmt::Display,
{
    let header = Header {
        app: "rox",
        version: env!("CARGO_PKG_VERSION"),
        exported: when(now, tz),
        range: RangeHeader {
            name: &span.name,
            since: (span.since > 0).then(|| when(span.since, tz)),
            until: (span.until < i64::MAX).then(|| when(span.until, tz)),
            artist: span.artist.as_ref().map(|artist| artist.name.as_str()),
        },
    };

    out.write_all(b"{\"export\":")?;
    serde_json::to_writer(&mut *out, &header)?;
    out.write_all(b",\n\"rows\":[")?;

    for (i, row) in rows.iter().enumerate() {
        out.write_all(if i == 0 { b"\n" } else { b",\n" })?;
        serde_json::to_writer(
            &mut *out,
            &Row {
                kind: shape_name(row.shape),
                when: when(row.at, tz),
                track: &row.title,
                artist: &row.artist,
                album: &row.album,
                source: &row.source,
                seconds: row.ms.map(|ms| ms as f64 / 1000.),
                time: timing_name(row.timing),
            },
        )?;
    }

    out.write_all(b"\n]}\n")
}

fn shape_name(shape: Shape) -> &'static str {
    match shape {
        Shape::Listen => "listen",
        Shape::Hour => "hour",
    }
}

fn timing_name(timing: Timing) -> &'static str {
    match timing {
        Timing::Measured => "measured",
        Timing::TrackLength => "track-length",
        Timing::InHourRows => "in-hour-rows",
        Timing::Unknown => "unknown",
    }
}

fn seconds_text(ms: u64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}

/// ISO 8601 at the zone's offset, to the second.
fn when<Tz: TimeZone>(unix: i64, tz: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    match tz.timestamp_opt(unix, 0).single() {
        Some(at) => at.to_rfc3339_opts(SecondsFormat::Secs, false),
        None => Utc
            .timestamp_opt(unix, 0)
            .single()
            .map(|at| at.to_rfc3339_opts(SecondsFormat::Secs, false))
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use chrono::FixedOffset;

    use super::*;

    /// 2026-03-01 12:00:00 UTC.
    const NOON: i64 = 1_772_366_400;

    fn mountain() -> FixedOffset {
        FixedOffset::west_opt(7 * 3600).unwrap()
    }

    fn row(shape: Shape, title: &str, ms: Option<u64>, timing: Timing) -> Exported {
        Exported {
            shape,
            at: NOON,
            title: title.into(),
            artist: "Band".into(),
            album: "Album".into(),
            source: "local".into(),
            ms,
            timing,
        }
    }

    fn span() -> Span {
        Span {
            name: "calendar:2026".into(),
            since: NOON - 3600,
            until: i64::MAX,
            artist: None,
        }
    }

    fn written(rows: &[Exported], format: Format) -> String {
        let mut out = Vec::new();
        write(&mut out, rows, format, &span(), NOON, &mountain()).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn csv_quotes_what_needs_it_and_keeps_the_rest_bare() {
        let rows = [
            row(Shape::Hour, "Plain", Some(170_000), Timing::Measured),
            row(
                Shape::Listen,
                "One, Two",
                Some(180_500),
                Timing::TrackLength,
            ),
            row(Shape::Listen, "Say \"Hi\"", None, Timing::InHourRows),
            row(Shape::Listen, "Line\nBreak", None, Timing::Unknown),
            row(Shape::Listen, "Ünïcødé 音楽", Some(1), Timing::TrackLength),
        ];

        let text = written(&rows, Format::Csv);
        let lines: Vec<&str> = text.split("\r\n").collect();

        assert_eq!(lines[0], "kind,when,track,artist,album,source,seconds,time");
        assert_eq!(
            lines[1],
            "hour,2026-03-01T05:00:00-07:00,Plain,Band,Album,local,170.000,measured"
        );
        assert_eq!(
            lines[2],
            "listen,2026-03-01T05:00:00-07:00,\"One, Two\",Band,Album,local,180.500,track-length"
        );
        assert_eq!(
            lines[3],
            "listen,2026-03-01T05:00:00-07:00,\"Say \"\"Hi\"\"\",Band,Album,local,,in-hour-rows"
        );
        assert_eq!(
            lines[4],
            "listen,2026-03-01T05:00:00-07:00,\"Line\nBreak\",Band,Album,local,,unknown"
        );
        assert_eq!(
            lines[5],
            "listen,2026-03-01T05:00:00-07:00,Ünïcødé 音楽,Band,Album,local,0.001,track-length"
        );
        assert_eq!(lines[6], "", "the last record ends its line");
        assert_eq!(lines.len(), 7);
    }

    #[test]
    fn json_is_a_header_and_rows_with_the_same_fields() {
        let rows = [
            row(
                Shape::Hour,
                "A \"quoted\"\ntitle",
                Some(1_500),
                Timing::Measured,
            ),
            row(Shape::Listen, "B", None, Timing::InHourRows),
        ];

        let text = written(&rows, Format::Json);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();

        let export = &value["export"];
        assert_eq!(export["app"], "rox");
        assert_eq!(export["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(export["exported"], "2026-03-01T05:00:00-07:00");
        assert_eq!(export["range"]["name"], "calendar:2026");
        assert_eq!(export["range"]["since"], "2026-03-01T04:00:00-07:00");
        assert!(export["range"]["until"].is_null(), "an open end is null");

        let listed = value["rows"].as_array().unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(
            listed[0],
            serde_json::json!({
                "kind": "hour",
                "when": "2026-03-01T05:00:00-07:00",
                "track": "A \"quoted\"\ntitle",
                "artist": "Band",
                "album": "Album",
                "source": "local",
                "seconds": 1.5,
                "time": "measured",
            })
        );
        assert!(listed[1]["seconds"].is_null());
        assert_eq!(listed[1]["time"], "in-hour-rows");

        let keys: Vec<&str> = listed[0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut columns = COLUMNS.to_vec();
        columns.sort();
        let mut keys = keys;
        keys.sort();
        assert_eq!(keys, columns, "JSON and CSV carry the same fields");
    }

    #[test]
    fn an_empty_range_writes_a_header_and_no_rows() {
        let csv = written(&[], Format::Csv);
        assert_eq!(csv, "kind,when,track,artist,album,source,seconds,time\r\n");

        let json: serde_json::Value = serde_json::from_str(&written(&[], Format::Json)).unwrap();
        assert_eq!(json["rows"], serde_json::json!([]));
    }

    #[test]
    fn the_name_picks_the_format() {
        assert_eq!(Format::for_path(Path::new("/x/a.json")), Format::Json);
        assert_eq!(Format::for_path(Path::new("/x/a.JSON")), Format::Json);
        assert_eq!(Format::for_path(Path::new("/x/a.csv")), Format::Csv);
        assert_eq!(Format::for_path(Path::new("/x/a")), Format::Csv);
    }

    #[test]
    fn an_export_of_one_artist_names_them_and_writes_only_theirs() {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open_in_memory().unwrap();
        rox_library::store::init_schema(&conn).unwrap();

        for (n, artist) in ["Band", "band", "Other"].into_iter().enumerate() {
            conn.execute(
                "INSERT INTO tracks (source, path, title, artist, album, genre, year, track_no,
                                     duration_ms, size, mtime)
                 VALUES ('local', ?1, 'T', ?2, 'B', 'G', 0, 0, 180000, 0, 0)",
                rox_library::rusqlite::params![format!("/m/{n}.flac"), artist],
            )
            .unwrap();
            rox_library::listens::append(
                &conn,
                &rox_library::listens::Listen {
                    track_id: conn.last_insert_rowid(),
                    played_at: NOON + n as i64 * 60,
                    title: "T".into(),
                    artist: artist.into(),
                    album: "B".into(),
                    genre: "G".into(),
                    path: String::new(),
                },
            )
            .unwrap();
        }

        let of = |fold: bool| Span {
            name: "all".into(),
            since: 0,
            until: i64::MAX,
            artist: Some(OneArtist {
                name: "Band".into(),
                fold,
            }),
        };
        let write = |name: &str, span: &Span| {
            let path = dir.path().join(name);
            let rows = to_file(&conn, span, &path, Overwrite::Never, NOON, &mountain()).unwrap();
            (rows, std::fs::read_to_string(path).unwrap())
        };

        let (rows, text) = write("folded.json", &of(true));
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(rows, 2);
        assert_eq!(json["export"]["range"]["artist"], "Band");
        assert_eq!(json["rows"][1]["artist"], "band");

        assert_eq!(write("exact.csv", &of(false)).0, 1);

        // Everyone's listening says nothing about an artist.
        let everyone = Span {
            artist: None,
            ..of(true)
        };
        let (rows, text) = write("all.json", &everyone);
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(rows, 3);
        assert!(json["export"]["range"].get("artist").is_none());
    }

    #[test]
    fn a_file_nobody_confirmed_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open_in_memory().unwrap();
        rox_library::store::init_schema(&conn).unwrap();

        let path = dir.path().join("listens.csv");
        std::fs::write(&path, b"kept").unwrap();

        let all = Span {
            name: "all".into(),
            since: 0,
            until: i64::MAX,
            artist: None,
        };
        assert!(to_file(&conn, &all, &path, Overwrite::Never, NOON, &mountain()).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"kept");

        let written = to_file(&conn, &all, &path, Overwrite::Confirmed, NOON, &mountain());
        assert_eq!(written, Ok(0));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "kind,when,track,artist,album,source,seconds,time\r\n"
        );
    }
}
