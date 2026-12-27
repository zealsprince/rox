use std::borrow::Cow;

use serde::Deserialize;

use std::time::Duration;

use super::{LookupFailure, LyricsCandidate, LyricsProvider, TrackQuery, agent, net_reason};

pub const API: &str = "https://lrclib.net/api/search";

pub struct Lrclib;

impl LyricsProvider for Lrclib {
    fn name(&self) -> Cow<'static, str> {
        "lrclib".into()
    }

    fn search(&self, query: &TrackQuery) -> Result<Vec<LyricsCandidate>, String> {
        search_at(API, query).map_err(|e| e.to_string())
    }
}

pub(super) fn search_at(
    api: &str,
    query: &TrackQuery,
) -> Result<Vec<LyricsCandidate>, LookupFailure> {
    let text = agent()
        .get(api)
        .query("artist_name", &query.artist)
        .query("track_name", &query.title)
        .call()
        .map_err(|e| failure(&e))?
        .into_string()
        .map_err(|e| LookupFailure::Failed(e.to_string()))?;

    read_results(&text).map_err(LookupFailure::Failed)
}

fn failure(e: &ureq::Error) -> LookupFailure {
    match e {
        ureq::Error::Status(code @ (429 | 503), response) => LookupFailure::Busy {
            code: *code,
            wait: response
                .header("retry-after")
                .and_then(|v| v.trim().parse().ok())
                .map(Duration::from_secs),
        },

        ureq::Error::Status(code @ (400 | 404), _) => LookupFailure::Refused(*code),

        _ => LookupFailure::Failed(net_reason(e)),
    }
}

fn read_results(text: &str) -> Result<Vec<LyricsCandidate>, String> {
    let results: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let Some(array) = results.as_array() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(array.len());
    for item in array {
        let str_field = |name: &str| {
            item.get(name)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let words = item.get("hasWordSync").and_then(|v| v.as_bool()) == Some(true);
        let synced = str_field("lyricsfile")
            .filter(|_| words)
            .and_then(|file| word_timed(&file))
            .or_else(|| str_field("syncedLyrics"));

        let Some((text, is_synced)) = synced
            .map(|s| (s, true))
            .or_else(|| str_field("plainLyrics").map(|s| (s, false)))
        else {
            continue;
        };
        out.push(LyricsCandidate {
            provider: Lrclib.name(),
            artist: str_field("artistName").unwrap_or_default(),
            title: str_field("trackName").unwrap_or_default(),
            album: str_field("albumName").unwrap_or_default(),
            duration_secs: item.get("duration").and_then(|v| v.as_f64()),
            synced: is_synced,
            text,
            confidence: 0.0,
            hint: None,
        });
    }
    Ok(out)
}

/// The parts of a Lyricsfile that hold its timings, all in milliseconds.
#[derive(Deserialize)]
struct Lyricsfile {
    #[serde(default)]
    metadata: Metadata,
    #[serde(default)]
    lines: Vec<Line>,
}

#[derive(Default, Deserialize)]
struct Metadata {
    #[serde(default)]
    offset_ms: i64,
}

#[derive(Deserialize)]
struct Line {
    text: String,
    start_ms: u32,
    end_ms: Option<u32>,
    #[serde(default)]
    words: Vec<Word>,
}

#[derive(Deserialize)]
struct Word {
    text: String,
    start_ms: u32,
    end_ms: Option<u32>,
}

/// A Lyricsfile as LRC with a stamp before each word. None when it doesn't read, has no word
/// timings, or shifts them by an offset: the format doesn't say which way that one goes.
fn word_timed(file: &str) -> Option<String> {
    let file: Lyricsfile = serde_saphyr::from_str(file).ok()?;
    if file.metadata.offset_ms != 0 || file.lines.iter().all(|line| line.words.is_empty()) {
        return None;
    }

    let mut out = String::new();
    for line in &file.lines {
        out.push_str(&format!("[{}]", stamp(line.start_ms)));

        for word in &line.words {
            out.push_str(&format!(
                "<{}>{}",
                stamp(word.start_ms),
                one_row(&word.text)
            ));
        }

        match line.words.last() {
            None => out.push_str(&one_row(&line.text)),

            Some(last) => {
                if let Some(end) = last.end_ms.or(line.end_ms) {
                    out.push_str(&format!("<{}>", stamp(end)));
                }
            }
        }
        out.push('\n');
    }

    Some(out.trim_end().to_string())
}

fn stamp(ms: u32) -> String {
    let hundredths = (ms + 5) / 10;
    format!(
        "{:02}:{:02}.{:02}",
        hundredths / 6000,
        hundredths / 100 % 60,
        hundredths % 100
    )
}

fn one_row(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "version: '1.0'
metadata:
  title: Song
  instrumental: false
lines:
- text: Hello 1999
  start_ms: 5330
  end_ms: 9747
  words:
  - text: 'Hello '
    start_ms: 5330
  - text: 1999
    start_ms: 65474
- text: No words here
  start_ms: 10320
";

    #[test]
    fn a_lyricsfile_becomes_word_stamped_lrc() {
        assert_eq!(
            word_timed(FILE).as_deref(),
            Some(
                "[00:05.33]<00:05.33>Hello <01:05.47>1999<00:09.75>\n\
                 [00:10.32]No words here"
            )
        );
    }

    #[test]
    fn a_lyricsfile_without_usable_word_times_is_passed_over() {
        let shifted = FILE.replace("  instrumental: false", "  offset_ms: 200");
        assert_eq!(word_timed(&shifted), None);

        let lines_only = "metadata: {}\nlines:\n- text: One\n  start_ms: 10\n";
        assert_eq!(word_timed(lines_only), None);
        assert_eq!(word_timed("lines: [oops"), None);
        assert_eq!(word_timed(""), None);
    }

    #[test]
    fn a_lyricsfile_that_expands_itself_is_refused() {
        let mut bomb = String::from("a0: &a0 [x, x, x, x, x, x, x, x, x, x]\n");
        for n in 1..12 {
            let last = format!("*a{}", n - 1);
            bomb.push_str(&format!("a{n}: &a{n} [{}]\n", vec![last; 10].join(", ")));
        }
        bomb.push_str(FILE);

        assert_eq!(word_timed(&bomb), None);
    }
}
