pub mod album_meta;
mod alphabet;
mod ape;
pub mod art;
pub mod artist_meta;
pub mod bake;
pub mod bookmarks;
pub mod compilation;
pub mod cue;
pub mod duplicates;
pub mod embed_tag;
pub mod embeddings;
pub mod exclude;
pub mod extra_tags;
pub mod fold;
pub mod folders;
pub mod genre;
pub mod genre_meta;
pub mod genre_suggest;
pub mod hash;
pub mod health;
pub mod intake;
pub mod links;
pub mod listen_reach;
pub mod listen_scope;
pub mod listen_time;
pub mod listen_trends;
pub mod listens;
pub mod locator;
pub mod lyrics;
pub mod m3u;
pub mod medley;
pub mod members;
pub mod migrate;
pub mod mp4;
pub(crate) mod ogg;
pub mod open_files;
pub mod order;
pub mod peaks;
pub mod playlist_file;
pub mod playlist_folders;
pub mod playlist_undo;
pub mod playlists;
pub mod pls;
pub mod projection;
pub mod rating;
pub mod replaygain;
pub mod resume;
pub mod scanner;
pub mod song;
pub mod sort;
pub mod source_playlists;
pub mod source_plays;
pub mod stations;
pub mod store;
pub mod tag_source;
pub mod tempo;
pub mod text_tags;
pub mod thumbs;
pub mod track_meta;
pub mod track_row;
pub mod unknown;
pub mod view;
pub mod watch;
pub mod writer;
pub mod xspf;
pub mod year;

pub use rusqlite;

/// Relaxed: BestAttempt hard-errors on a malformed frame (a TDRC of "06-08"), and one bad frame
/// must cost that frame, never the file.
pub(crate) fn parse_opts() -> lofty::config::ParseOptions {
    lofty::config::ParseOptions::new().parsing_mode(lofty::config::ParsingMode::Relaxed)
}

/// A file found by its name in a library folder may be a pipe, a socket or a device, and
/// opening a pipe waits for a writer that may never come. A symlink counts by its target.
pub(crate) fn regular_file(path: &std::path::Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file())
}

/// A test path written with `/`, on this platform's separator.
#[cfg(test)]
pub(crate) fn native(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

pub fn value_eq(a: &str, b: &str, fold: bool) -> bool {
    a == b || (fold && a.to_lowercase() == b.to_lowercase())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CueSlice {
    pub cue_path: String,
    pub span: cue::Span,
}

#[derive(Default)]
pub struct TrackRow {
    pub path: String,
    pub sub: u16,
    pub cue: Option<CueSlice>,
    /// Credentials never land here.
    pub remote_url: String,
    pub remote_live: bool,
    pub title: String,
    pub artist: String,
    pub album_artist: String,
    pub album: String,
    pub title_sort: String,
    pub artist_sort: String,
    pub album_artist_sort: String,
    pub album_sort: String,
    pub genre: String,
    pub comment: String,
    /// Every composer the tags hold, joined with "; ".
    pub composer: String,
    pub recording_id: String,
    pub isrc: String,
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub disc_no: u16,
    pub track_no: u16,
    pub duration_ms: u32,
    pub codec: String,
    pub bitrate_kbps: u16,
    pub sample_rate_hz: u32,
    pub bit_depth: u8,
    pub rating: u8,
    pub replay_gain: replaygain::ReplayGain,
    pub bpm: Option<f32>,
    pub original_date: year::Date,
    /// None when the file carries no flag, so the compilation guess still runs.
    pub compilation: Option<bool>,
    pub movement_no: u16,
    pub text_tags: text_tags::TextTags,
    /// Every other text tag of the file, a name and its value.
    pub custom_tags: Vec<(String, String)>,
    pub size: u64,
    pub mtime: i64,
    /// Whether the file's tag holds lyrics.
    pub lyrics: bool,
}
