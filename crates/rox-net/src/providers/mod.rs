use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

pub mod acoustid;
pub mod deezer;
pub mod itunes;
pub mod lastfm;
pub mod lrclib;
pub mod musicbrainz;
pub mod theaudiodb;

/// MusicBrainz requires a contactable User-Agent.
pub(crate) const USER_AGENT: &str = concat!(
    "rox/",
    env!("CARGO_PKG_VERSION"),
    " (",
    rox_core::repo_url!(""),
    ")"
);

pub fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(10))
            .build()
    })
}

/// The only sanctioned way to stringify a provider's ureq error. ureq's
/// Display prints the full URL, and Last.fm's carries the api key.
pub fn net_reason(e: &ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, _) => format!("service returned {code}"),
        ureq::Error::Transport(t) => match t.kind() {
            ureq::ErrorKind::Dns | ureq::ErrorKind::ConnectionFailed | ureq::ErrorKind::Io => {
                "no connection".to_string()
            }
            other => other.to_string(),
        },
    }
}

static LYRICS_ONLINE: AtomicBool = AtomicBool::new(true);

pub fn lyrics_online() -> bool {
    LYRICS_ONLINE.load(Ordering::Relaxed)
}

pub fn set_lyrics_online(on: bool) {
    LYRICS_ONLINE.store(on, Ordering::Relaxed);
}

/// Whether a track starting looks its lyrics up. Off, playback never asks for them.
static LYRICS_ON_START: AtomicBool = AtomicBool::new(false);

pub fn lyrics_on_start() -> bool {
    LYRICS_ON_START.load(Ordering::Relaxed)
}

pub fn set_lyrics_on_start(on: bool) {
    LYRICS_ON_START.store(on, Ordering::Relaxed);
}

static METADATA_ONLINE: AtomicBool = AtomicBool::new(true);

pub fn metadata_online() -> bool {
    METADATA_ONLINE.load(Ordering::Relaxed)
}

pub fn set_metadata_online(on: bool) {
    METADATA_ONLINE.store(on, Ordering::Relaxed);
}

static ACOUSTID_ONLINE: AtomicBool = AtomicBool::new(true);

pub fn acoustid_online() -> bool {
    ACOUSTID_ONLINE.load(Ordering::Relaxed)
}

pub fn set_acoustid_online(on: bool) {
    ACOUSTID_ONLINE.store(on, Ordering::Relaxed);
}

pub fn acoustid_available() -> bool {
    acoustid_online() && (!acoustid::CLIENT_KEY.is_empty() || !acoustid::client_key().is_empty())
}

static ITUNES_ONLINE: AtomicBool = AtomicBool::new(true);
static DEEZER_ONLINE: AtomicBool = AtomicBool::new(true);
static LASTFM_ART_ONLINE: AtomicBool = AtomicBool::new(true);

pub fn itunes_online() -> bool {
    ITUNES_ONLINE.load(Ordering::Relaxed)
}

pub fn set_itunes_online(on: bool) {
    ITUNES_ONLINE.store(on, Ordering::Relaxed);
}

pub fn deezer_online() -> bool {
    DEEZER_ONLINE.load(Ordering::Relaxed)
}

pub fn set_deezer_online(on: bool) {
    DEEZER_ONLINE.store(on, Ordering::Relaxed);
}

pub fn lastfm_art_online() -> bool {
    LASTFM_ART_ONLINE.load(Ordering::Relaxed)
}

pub fn set_lastfm_art_online(on: bool) {
    LASTFM_ART_ONLINE.store(on, Ordering::Relaxed);
}

pub fn art_online() -> bool {
    itunes_online() || deezer_online() || lastfm_art_online()
}

/// Whether a Cover Art panel looks for a cover by itself. Off, it searches only when asked.
static SUGGEST_COVERS: AtomicBool = AtomicBool::new(false);

pub fn suggest_covers() -> bool {
    SUGGEST_COVERS.load(Ordering::Relaxed)
}

pub fn set_suggest_covers(on: bool) {
    SUGGEST_COVERS.store(on, Ordering::Relaxed);
}

static ARTIST_ONLINE: AtomicBool = AtomicBool::new(true);

pub fn artist_online() -> bool {
    ARTIST_ONLINE.load(Ordering::Relaxed)
}

pub fn set_artist_online(on: bool) {
    ARTIST_ONLINE.store(on, Ordering::Relaxed);
}

/// How many answers a [`SessionCache`] keeps. With lyrics looked up as a track starts, every track
/// played adds one, and it holds several whole sheets.
const ANSWERS_KEPT: usize = 128;

struct SessionCache<T> {
    /// The oldest first.
    entries: Mutex<VecDeque<(String, T)>>,
    inflight: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl<T> Default for SessionCache<T> {
    fn default() -> Self {
        Self {
            entries: Mutex::new(VecDeque::new()),
            inflight: Mutex::new(HashMap::new()),
        }
    }
}

impl<T: Clone> SessionCache<T> {
    fn get_or_compute(
        &self,
        key: String,
        compute: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        if let Some(hit) = self.held(&key) {
            return Ok(hit);
        }

        let gate = self
            .inflight
            .lock()
            .unwrap()
            .entry(key.clone())
            .or_default()
            .clone();
        let answer = {
            let _held = gate.lock().unwrap();

            match self.held(&key) {
                Some(hit) => Ok(hit),
                None => compute().inspect(|value| self.keep(&key, value.clone())),
            }
        };

        // The map's own and this one: nobody else is waiting on the gate, and nobody can start
        // to without the lock held here.
        let mut inflight = self.inflight.lock().unwrap();
        if Arc::strong_count(&gate) == 2 {
            inflight.remove(&key);
        }
        answer
    }

    fn held(&self, key: &str) -> Option<T> {
        self.entries
            .lock()
            .unwrap()
            .iter()
            .find(|(held, _)| held == key)
            .map(|(_, value)| value.clone())
    }

    fn keep(&self, key: &str, value: T) {
        let mut entries = self.entries.lock().unwrap();

        if entries.len() >= ANSWERS_KEPT {
            entries.pop_front();
        }
        entries.push_back((key.to_string(), value));
    }
}

fn collect_candidates<T>(
    searches: impl IntoIterator<Item = Result<Vec<T>, String>>,
) -> Result<Vec<T>, String> {
    let mut found = Vec::new();
    let mut first_error = None;
    for result in searches {
        match result {
            Ok(candidates) => found.extend(candidates),
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
    }
    if found.is_empty()
        && let Some(e) = first_error
    {
        return Err(e);
    }
    Ok(found)
}

fn query_key(query: &TrackQuery) -> String {
    format!(
        "{}\u{1f}{}\u{1f}{}\u{1f}{}",
        normalize(&query.artist),
        normalize(&query.title),
        normalize(&query.album),
        query.duration_secs.map(|s| s.round() as i64).unwrap_or(-1),
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackQuery {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration_secs: Option<f64>,
}

#[derive(Clone)]
pub struct LyricsCandidate {
    pub provider: Cow<'static, str>,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration_secs: Option<f64>,
    pub synced: bool,
    pub text: String,
    pub confidence: f32,
    pub hint: Option<f32>,
}

/// How closely a sheet follows the song, the closest last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LyricsTiming {
    Plain,
    Line,
    Word,
}

impl LyricsCandidate {
    pub fn timing(&self) -> LyricsTiming {
        match self.synced {
            false => LyricsTiming::Plain,
            true if has_word_stamp(&self.text) => LyricsTiming::Word,
            true => LyricsTiming::Line,
        }
    }
}

/// Whether a sheet has a `<mm:ss>` stamp in it.
fn has_word_stamp(text: &str) -> bool {
    text.split('<').skip(1).any(|rest| {
        rest.split_once('>').is_some_and(|(stamp, _)| {
            stamp.contains(':')
                && stamp.starts_with(|c: char| c.is_ascii_digit())
                && stamp
                    .chars()
                    .all(|c| c.is_ascii_digit() || ":.".contains(c))
        })
    })
}

/// Matches this close to the best one count as equally good. A wider margin would let in
/// recordings of another length, whose timings are off.
const NEAR: f32 = 0.03;

/// Best match first. Among those near the best, the ones that follow the song closer go first.
fn rank(found: &mut [LyricsCandidate]) {
    found.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));

    let Some(best) = found.first().map(|c| c.confidence) else {
        return;
    };
    let near = found.partition_point(|c| c.confidence >= best - NEAR);
    found[..near].sort_by_key(|c| std::cmp::Reverse(c.timing()));
}

pub trait LyricsProvider {
    fn name(&self) -> Cow<'static, str>;
    fn search(&self, query: &TrackQuery) -> Result<Vec<LyricsCandidate>, String>;
}

/// Why a provider gave no answer, for a caller with many more tracks to ask about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LookupFailure {
    /// Asked too often, or overloaded, with how long it wants to be left alone.
    Busy {
        code: u16,
        wait: Option<Duration>,
    },
    /// This one query isn't one it answers.
    Refused(u16),
    Failed(String),
}

impl std::fmt::Display for LookupFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LookupFailure::Busy { code, .. } | LookupFailure::Refused(code) => {
                write!(f, "service returned {code}")
            }
            LookupFailure::Failed(reason) => f.write_str(reason),
        }
    }
}

/// What a pass over the library heard about one track.
pub struct LyricsAnswer {
    pub found: Vec<LyricsCandidate>,
    /// An extra provider that failed, so finding nothing isn't the last word on the track.
    pub failed: Option<String>,
}

/// `search_lyrics` for a pass over the library. It keeps no answers, since a library's worth of
/// sheets would stay in memory, and asks nobody else while LRCLIB at `lrclib` is failing.
pub fn sweep_lyrics(
    query: &TrackQuery,
    lrclib: Option<&str>,
    extra: &[&dyn LyricsProvider],
) -> Result<LyricsAnswer, LookupFailure> {
    let mut found = match lrclib.map(|api| lrclib::search_at(api, query)) {
        Some(Err(LookupFailure::Refused(_))) | None => Vec::new(),
        Some(answer) => answer?,
    };

    let mut failed = None;
    for provider in extra {
        match provider.search(query) {
            Ok(more) => found.extend(more),
            Err(e) => failed = Some(format!("{}: {e}", provider.name())),
        }
    }

    score(query, &mut found);
    Ok(LyricsAnswer { found, failed })
}

fn score(query: &TrackQuery, found: &mut [LyricsCandidate]) {
    for candidate in found.iter_mut() {
        candidate.confidence = blend(confidence(query, candidate), candidate.hint);
    }

    rank(found);
}

fn providers_key(
    query: &TrackQuery,
    online: bool,
    extra: impl Iterator<Item = Cow<'static, str>>,
) -> String {
    let names: Vec<Cow<'static, str>> = extra.collect();
    format!(
        "{}\u{1f}{online}\u{1f}{}",
        query_key(query),
        names.join(",")
    )
}

pub fn search_lyrics(
    query: &TrackQuery,
    extra: &[&dyn LyricsProvider],
) -> Result<Vec<LyricsCandidate>, String> {
    let online = lyrics_online();
    let mut providers: Vec<&dyn LyricsProvider> = Vec::new();
    if online {
        providers.push(&lrclib::Lrclib);
    }
    providers.extend_from_slice(extra);
    if providers.is_empty() {
        return Ok(Vec::new());
    }

    let key = providers_key(query, online, extra.iter().map(|p| p.name()));
    static CACHE: OnceLock<SessionCache<Vec<LyricsCandidate>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    cache.get_or_compute(key, || {
        let mut found = collect_candidates(providers.iter().map(|p| p.search(query)))?;
        score(query, &mut found);
        Ok(found)
    })
}

#[derive(Clone)]
pub struct MetadataCandidate {
    pub provider: Cow<'static, str>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub artist_sort: String,
    pub album_artist_sort: String,
    pub year: String,
    pub track_no: String,
    pub disc_no: String,
    pub duration_secs: Option<f64>,
    pub confidence: f32,
    pub hint: Option<f32>,
}

pub trait MetadataProvider {
    fn name(&self) -> Cow<'static, str>;
    fn search(&self, query: &TrackQuery) -> Result<Vec<MetadataCandidate>, String>;
}

pub fn search_metadata(
    query: &TrackQuery,
    extra: &[&dyn MetadataProvider],
) -> Result<Vec<MetadataCandidate>, String> {
    let online = metadata_online();
    let mut providers: Vec<&dyn MetadataProvider> = Vec::new();
    if online {
        providers.push(&musicbrainz::MusicBrainz);
    }
    providers.extend_from_slice(extra);
    if providers.is_empty() {
        return Ok(Vec::new());
    }

    let key = providers_key(query, online, extra.iter().map(|p| p.name()));
    static CACHE: OnceLock<SessionCache<Vec<MetadataCandidate>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    cache.get_or_compute(key, || {
        let mut found = collect_candidates(providers.iter().map(|p| p.search(query)))?;
        for candidate in &mut found {
            let scored = score_fields(
                query,
                &candidate.title,
                &candidate.artist,
                &candidate.album,
                candidate.duration_secs,
            );
            candidate.confidence = blend(scored, candidate.hint);
        }
        found.sort_by(|a, b| {
            b.confidence
                .partial_cmp(&a.confidence)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        Ok(found)
    })
}

const IDENTIFY_HITS: usize = 5;

pub fn identify(
    fingerprint: &str,
    duration_secs: u32,
    query: &TrackQuery,
) -> Result<Vec<MetadataCandidate>, String> {
    if !acoustid_available() {
        return Ok(Vec::new());
    }
    static CACHE: OnceLock<SessionCache<Vec<MetadataCandidate>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);

    let key = format!("{fingerprint}\u{1f}{duration_secs}");
    cache.get_or_compute(key, || {
        let hits = acoustid::lookup(fingerprint, duration_secs)?;
        collect_candidates(hits.iter().take(IDENTIFY_HITS).map(|hit| {
            musicbrainz::recording_by_id(&hit.recording_id, query).map(|found| {
                found
                    .into_iter()
                    .map(|mut candidate| {
                        candidate.provider = "acoustid".into();
                        candidate.confidence = hit.score;
                        candidate
                    })
                    .collect::<Vec<_>>()
            })
        }))
    })
}

#[derive(Clone)]
pub struct ArtCandidate {
    pub provider: &'static str,
    pub album: String,
    pub artist: String,
    pub thumb_url: String,
    pub full_url: String,
    pub width: u32,
    pub height: u32,
}

pub trait ArtProvider {
    fn name(&self) -> &'static str;
    fn search(&self, query: &TrackQuery) -> Result<Vec<ArtCandidate>, String>;
}

pub fn search_art(query: &TrackQuery) -> Result<Vec<ArtCandidate>, String> {
    let (itunes, deezer, lastfm_art) = (itunes_online(), deezer_online(), lastfm_art_online());

    let key = format!(
        "{}\u{1f}{itunes}\u{1f}{deezer}\u{1f}{lastfm_art}",
        query_key(query)
    );
    static CACHE: OnceLock<SessionCache<Vec<ArtCandidate>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    cache.get_or_compute(key, || {
        let mut providers: Vec<&dyn ArtProvider> = Vec::new();
        if itunes {
            providers.push(&itunes::Itunes);
        }
        if deezer {
            providers.push(&deezer::Deezer);
        }
        if lastfm_art {
            providers.push(&lastfm::LastfmArt);
        }
        let mut found = collect_candidates(providers.iter().map(|p| p.search(query)))?;
        found.sort_by_key(|b| std::cmp::Reverse(b.width * b.height));
        Ok(found)
    })
}

pub fn art_confidence(query: &TrackQuery, candidate: &ArtCandidate) -> f32 {
    let subject = if query.album.is_empty() {
        &query.title
    } else {
        &query.album
    };
    let album = similarity(subject, &candidate.album);
    if candidate.artist.is_empty() {
        album
    } else {
        (0.6 * album + 0.4 * similarity(&query.artist, &candidate.artist)).clamp(0.0, 1.0)
    }
}

const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

pub fn fetch_image(url: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let response = agent().get(url).call().map_err(|e| net_reason(&e))?;
    let mut bytes = Vec::new();
    // Read one byte past the cap: truncating silently would cache a corrupt
    // image the exists-gates never refetch.
    response
        .into_reader()
        .take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(format!("image exceeds the {MAX_IMAGE_BYTES} byte cap"));
    }
    Ok(bytes)
}

fn confidence(query: &TrackQuery, candidate: &LyricsCandidate) -> f32 {
    score_fields(
        query,
        &candidate.title,
        &candidate.artist,
        &candidate.album,
        candidate.duration_secs,
    )
}

/// A hinted junk match (text 0.6, hint 1.0) lands at 0.76, under the lyrics
/// auto-save bar.
pub const HINT_WEIGHT: f32 = 0.4;

pub fn blend(scored: f32, hint: Option<f32>) -> f32 {
    let blended = match hint {
        Some(hint) => (1.0 - HINT_WEIGHT) * scored + HINT_WEIGHT * hint.clamp(0.0, 1.0),
        None => scored,
    };
    blended.clamp(0.0, 1.0)
}

fn score_fields(
    query: &TrackQuery,
    title: &str,
    artist: &str,
    album: &str,
    duration_secs: Option<f64>,
) -> f32 {
    let title = similarity(&query.title, title);
    let artist = similarity(&query.artist, artist);
    let album = if query.album.is_empty() || album.is_empty() {
        0.5
    } else {
        similarity(&query.album, album)
    };
    let duration = match (query.duration_secs, duration_secs) {
        (Some(a), Some(b)) => {
            let delta = (a - b).abs();

            (1.0 - ((delta - 2.0).max(0.0) / 10.0)).clamp(0.0, 1.0) as f32
        }
        _ => 0.5,
    };
    (0.45 * title + 0.30 * artist + 0.10 * album + 0.15 * duration).clamp(0.0, 1.0)
}

fn similarity(a: &str, b: &str) -> f32 {
    let (a, b) = (normalize(a), normalize(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    let aw: std::collections::HashSet<&str> = a.split_whitespace().collect();
    let bw: std::collections::HashSet<&str> = b.split_whitespace().collect();
    let intersection = aw.intersection(&bw).count();
    let union = aw.union(&bw).count();
    if union == 0 {
        0.0
    } else {
        intersection as f32 / union as f32
    }
}

pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_space = true;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

pub fn normalize_folded(s: &str) -> String {
    let normalized = normalize(s);
    if normalized.is_ascii() {
        return normalized;
    }
    let mut out = String::with_capacity(normalized.len());
    for ch in normalized.chars() {
        match unaccent(ch) {
            Some(base) => out.push_str(base),
            None => out.push(ch),
        }
    }
    out
}

fn unaccent(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{00C0}'..='\u{00C5}' | '\u{00E0}'..='\u{00E5}' => "a",
        '\u{00C6}' | '\u{00E6}' => "ae",
        '\u{00C7}' | '\u{00E7}' => "c",
        '\u{00C8}'..='\u{00CB}' | '\u{00E8}'..='\u{00EB}' => "e",
        '\u{00CC}'..='\u{00CF}' | '\u{00EC}'..='\u{00EF}' => "i",
        '\u{00D0}' | '\u{00F0}' => "d",
        '\u{00D1}' | '\u{00F1}' => "n",
        '\u{00D2}'..='\u{00D6}' | '\u{00D8}' => "o",
        '\u{00F2}'..='\u{00F6}' | '\u{00F8}' => "o",
        '\u{00D9}'..='\u{00DC}' | '\u{00F9}'..='\u{00FC}' => "u",
        '\u{00DD}' | '\u{00FD}' | '\u{00FF}' => "y",
        '\u{00DE}' | '\u{00FE}' => "th",
        '\u{00DF}' => "ss",
        '\u{0100}'..='\u{0105}' => "a",
        '\u{0106}'..='\u{010D}' => "c",
        '\u{010E}'..='\u{0111}' => "d",
        '\u{0112}'..='\u{011B}' => "e",
        '\u{011C}'..='\u{0123}' => "g",
        '\u{0124}'..='\u{0127}' => "h",
        '\u{0128}'..='\u{0131}' => "i",
        '\u{0132}'..='\u{0133}' => "ij",
        '\u{0134}'..='\u{0135}' => "j",
        '\u{0136}'..='\u{0138}' => "k",
        '\u{0139}'..='\u{0142}' => "l",
        '\u{0143}'..='\u{014B}' => "n",
        '\u{014C}'..='\u{0151}' => "o",
        '\u{0152}'..='\u{0153}' => "oe",
        '\u{0154}'..='\u{0159}' => "r",
        '\u{015A}'..='\u{0161}' => "s",
        '\u{0162}'..='\u{0167}' => "t",
        '\u{0168}'..='\u{0173}' => "u",
        '\u{0174}'..='\u{0175}' => "w",
        '\u{0176}'..='\u{0178}' => "y",
        '\u{0179}'..='\u{017E}' => "z",
        '\u{017F}' => "s",
        _ => return None,
    })
}

fn string(value: Option<&serde_json::Value>) -> String {
    let s = value.and_then(|v| v.as_str()).map(str::trim).unwrap_or("");
    if s.eq_ignore_ascii_case("null") {
        String::new()
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(title: &str, artist: &str, album: &str, dur: Option<f64>) -> LyricsCandidate {
        LyricsCandidate {
            provider: "test".into(),
            artist: artist.into(),
            title: title.into(),
            album: album.into(),
            duration_secs: dur,
            synced: false,
            text: String::new(),
            confidence: 0.0,
            hint: None,
        }
    }

    #[test]
    fn normalize_folds_punctuation_and_case() {
        assert_eq!(normalize("Harder, Better!"), "harder better");
        assert_eq!(similarity("Harder, Better", "harder better"), 1.0);
    }

    #[test]
    fn normalize_folded_takes_the_accents_off_too() {
        assert_eq!(normalize_folded("Beyoncé!"), "beyonce");
        assert_eq!(normalize_folded("Sigur Rós"), "sigur ros");
        assert_eq!(normalize_folded("Motörhead"), "motorhead");
        assert_eq!(normalize_folded("Mylène Farmer"), "mylene farmer");
        assert_eq!(normalize_folded("Straße"), "strasse");
        assert_eq!(normalize_folded("Antonín Dvořák"), "antonin dvorak");
        assert_eq!(normalize_folded("Daft Punk"), "daft punk");
        assert_eq!(normalize_folded("米津玄師"), "米津玄師");
    }

    #[test]
    fn normalize_collapses_and_trims_separators() {
        assert_eq!(normalize("  Air - Talkie Walkie  "), "air talkie walkie");
        assert_eq!(normalize("Sunday!!! (Live)"), "sunday live");
        assert_eq!(normalize("AC/DC"), "ac dc");
        assert_eq!(normalize("Blink-182"), "blink 182");
    }

    #[test]
    fn punctuation_only_names_fold_empty_and_do_not_collide() {
        assert_eq!(normalize("!!!"), "");
        assert_eq!(normalize("+/-"), "");
        assert_eq!(similarity("!!!", "+/-"), 0.0);
        assert_eq!(similarity("!!!", "!!!"), 0.0);
    }

    #[test]
    fn similarity_is_word_set_overlap() {
        assert_eq!(similarity("Better Harder", "Harder Better"), 1.0);
        let partial = similarity("one more time", "one more");
        assert!((partial - 2.0 / 3.0).abs() < 1e-6);
        assert!(similarity("a b c", "a b c d") > similarity("a b c", "a b c d e f"));
    }

    #[test]
    fn exact_match_outranks_a_loose_one() {
        let query = TrackQuery {
            artist: "Daft Punk".into(),
            title: "Harder Better Faster Stronger".into(),
            album: "Discovery".into(),
            duration_secs: Some(224.0),
        };
        let exact = confidence(
            &query,
            &candidate(
                "Harder, Better, Faster, Stronger",
                "Daft Punk",
                "Discovery",
                Some(224.0),
            ),
        );
        let loose = confidence(
            &query,
            &candidate(
                "Harder Better Faster Stronger",
                "Daft Punk",
                "Deep Cuts",
                Some(313.0),
            ),
        );
        assert!(exact > loose);
        assert!(exact > 0.9);
    }

    #[test]
    fn confidence_orders_exact_partial_none() {
        let query = TrackQuery {
            artist: "Air".into(),
            title: "La Femme d'Argent".into(),
            album: "Moon Safari".into(),
            duration_secs: Some(430.0),
        };
        let exact = confidence(
            &query,
            &candidate("La Femme d'Argent", "Air", "Moon Safari", Some(430.0)),
        );
        let partial = confidence(
            &query,
            &candidate("La Femme d'Argent", "Nobody", "Wrong", Some(120.0)),
        );
        let none = confidence(
            &query,
            &candidate("Unrelated", "Nobody", "Wrong", Some(10.0)),
        );
        assert!(exact > partial);
        assert!(partial > none);
        assert!(exact > 0.9);
    }

    #[test]
    fn title_outweighs_artist() {
        let query = TrackQuery {
            artist: "Right Artist".into(),
            title: "Right Title".into(),
            album: String::new(),
            duration_secs: None,
        };
        let title_hit = confidence(&query, &candidate("Right Title", "Wrong Artist", "", None));
        let artist_hit = confidence(&query, &candidate("Wrong Title", "Right Artist", "", None));
        assert!(title_hit > artist_hit);
    }

    #[test]
    fn confidence_stays_in_unit_range() {
        let query = TrackQuery {
            artist: "Air".into(),
            title: "Sexy Boy".into(),
            album: "Moon Safari".into(),
            duration_secs: Some(298.0),
        };
        let best = confidence(
            &query,
            &candidate("Sexy Boy", "Air", "Moon Safari", Some(298.0)),
        );
        let worst = confidence(&query, &candidate("", "", "", None));
        assert!((0.0..=1.0).contains(&best));
        assert!((0.0..=1.0).contains(&worst));
    }

    #[test]
    fn cache_computes_once_negatives_included() {
        let cache: SessionCache<Vec<i32>> = SessionCache::default();
        let mut runs = 0;
        let mut run = |value: Vec<i32>| {
            cache.get_or_compute("k".into(), || {
                runs += 1;
                Ok(value)
            })
        };
        assert_eq!(run(Vec::new()).unwrap(), Vec::<i32>::new());
        assert_eq!(run(vec![1, 2, 3]).unwrap(), Vec::<i32>::new());
        assert_eq!(runs, 1);
    }

    #[test]
    fn cache_does_not_store_errors() {
        let cache: SessionCache<Vec<i32>> = SessionCache::default();
        assert!(
            cache
                .get_or_compute("k".into(), || Err("boom".into()))
                .is_err()
        );
        let mut runs = 0;
        let got = cache
            .get_or_compute("k".into(), || {
                runs += 1;
                Ok(vec![7])
            })
            .unwrap();
        assert_eq!(got, vec![7]);
        assert_eq!(runs, 1);
    }

    #[test]
    fn query_key_folds_casing_and_spacing() {
        let a = TrackQuery {
            artist: "Daft Punk".into(),
            title: "Harder, Better".into(),
            album: "Discovery".into(),
            duration_secs: Some(224.4),
        };
        let b = TrackQuery {
            artist: "  daft   punk ".into(),
            title: "harder better".into(),
            album: "DISCOVERY".into(),
            duration_secs: Some(224.0),
        };
        assert_eq!(query_key(&a), query_key(&b));
        let c = TrackQuery {
            title: "One More Time".into(),
            ..a.clone()
        };
        assert_ne!(query_key(&a), query_key(&c));
    }

    fn art(album: &str, artist: &str) -> ArtCandidate {
        ArtCandidate {
            provider: "test",
            album: album.into(),
            artist: artist.into(),
            thumb_url: String::new(),
            full_url: String::new(),
            width: 0,
            height: 0,
        }
    }

    #[test]
    fn art_confidence_prefers_the_right_album() {
        let query = TrackQuery {
            artist: "Daft Punk".into(),
            title: "One More Time".into(),
            album: "Discovery".into(),
            duration_secs: None,
        };
        let right = art_confidence(&query, &art("Discovery", "Daft Punk"));
        let reissue = art_confidence(&query, &art("Discovery (Deluxe Edition)", "Daft Punk"));
        let wrong = art_confidence(&query, &art("Human After All", "Daft Punk"));
        assert!(right > reissue);
        assert!(reissue > wrong);
        assert!(right > 0.9);
        assert!(reissue >= 0.5);
        assert!(wrong < 0.5);
    }

    #[test]
    fn art_confidence_handles_missing_fields() {
        let query = TrackQuery {
            artist: "Air".into(),
            title: "Sexy Boy".into(),
            album: String::new(),
            duration_secs: None,
        };
        assert_eq!(art_confidence(&query, &art("Sexy Boy", "")), 1.0);
        assert!(art_confidence(&query, &art("Moon Safari", "Air")) < 0.5);
    }

    #[test]
    fn missing_fields_score_neutral_not_zero() {
        let query = TrackQuery {
            artist: "Boards of Canada".into(),
            title: "Roygbiv".into(),
            album: String::new(),
            duration_secs: None,
        };
        let score = confidence(
            &query,
            &candidate(
                "Roygbiv",
                "Boards of Canada",
                "Music Has the Right",
                Some(151.0),
            ),
        );
        assert!(score > 0.8);
    }

    #[test]
    fn blend_weights_the_hint_at_forty_percent() {
        assert!((blend(0.6, Some(1.0)) - 0.76).abs() < 1e-6);
        assert_eq!(blend(0.5, None), 0.5);
        assert_eq!(blend(0.5, Some(2.0)), blend(0.5, Some(1.0)));
    }

    static FLAGS: Mutex<()> = Mutex::new(());

    struct OfflineBuiltins {
        _flags: std::sync::MutexGuard<'static, ()>,
    }

    impl OfflineBuiltins {
        fn hold() -> Self {
            let guard = FLAGS.lock().unwrap_or_else(|e| e.into_inner());
            set_lyrics_online(false);
            set_metadata_online(false);
            Self { _flags: guard }
        }
    }

    impl Drop for OfflineBuiltins {
        fn drop(&mut self) {
            set_lyrics_online(true);
            set_metadata_online(true);
        }
    }

    struct FakeLyrics {
        name: &'static str,
        answer: Vec<LyricsCandidate>,
        calls: std::sync::atomic::AtomicUsize,
    }

    impl FakeLyrics {
        fn new(name: &'static str, answer: Vec<LyricsCandidate>) -> Self {
            Self {
                name,
                answer,
                calls: Default::default(),
            }
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::Relaxed)
        }
    }

    impl LyricsProvider for FakeLyrics {
        fn name(&self) -> Cow<'static, str> {
            self.name.into()
        }

        fn search(&self, _query: &TrackQuery) -> Result<Vec<LyricsCandidate>, String> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            Ok(self.answer.clone())
        }
    }

    struct FakeMetadata;

    impl MetadataProvider for FakeMetadata {
        fn name(&self) -> Cow<'static, str> {
            "fake metadata".into()
        }

        fn search(&self, query: &TrackQuery) -> Result<Vec<MetadataCandidate>, String> {
            Ok(vec![MetadataCandidate {
                provider: self.name(),
                title: query.title.clone(),
                artist: query.artist.clone(),
                album: query.album.clone(),
                album_artist: String::new(),
                artist_sort: String::new(),
                album_artist_sort: String::new(),
                year: String::new(),
                track_no: String::new(),
                disc_no: String::new(),
                duration_secs: query.duration_secs,
                confidence: 0.0,
                hint: Some(0.5),
            }])
        }
    }

    fn query(title: &str) -> TrackQuery {
        TrackQuery {
            artist: "Air".into(),
            title: title.into(),
            album: "Moon Safari".into(),
            duration_secs: Some(300.0),
        }
    }

    fn hinted(
        provider: &'static str,
        title: &str,
        artist: &str,
        hint: Option<f32>,
    ) -> LyricsCandidate {
        LyricsCandidate {
            provider: provider.into(),
            hint,
            ..candidate(title, artist, "", None)
        }
    }

    #[test]
    fn a_closer_timed_sheet_goes_first_only_among_near_equal_matches() {
        let sheet = |text: &str, synced: bool, confidence: f32| LyricsCandidate {
            synced,
            text: text.into(),
            confidence,
            ..candidate("", "", "", None)
        };
        let mut found = vec![
            sheet("[00:01.00]<00:01.00>far", true, 0.90),
            sheet("plain", false, 1.0),
            sheet("[00:01.00]<00:01.00>word", true, 0.98),
            sheet("[00:01.00]line <3", true, 0.99),
        ];
        rank(&mut found);

        let order: Vec<_> = found.iter().map(|c| (c.timing(), c.confidence)).collect();
        assert_eq!(
            order,
            [
                (LyricsTiming::Word, 0.98),
                (LyricsTiming::Line, 0.99),
                (LyricsTiming::Plain, 1.0),
                (LyricsTiming::Word, 0.90),
            ]
        );
    }

    #[test]
    fn extra_providers_rank_with_the_builtins() {
        let _offline = OfflineBuiltins::hold();
        let q = query("Kelly Watch the Stars");

        let plain = FakeLyrics::new(
            "plain",
            vec![hinted("plain", "Kelly Watch the Stars", "Air", None)],
        );
        let sure = FakeLyrics::new(
            "sure",
            vec![hinted("sure", "Kelly Watch the Stars", "Air", Some(1.0))],
        );

        let found = search_lyrics(&q, &[&plain, &sure]).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].provider, "sure");
        assert_eq!(found[1].provider, "plain");

        let text = confidence(&q, &found[1]);
        assert_eq!(found[1].confidence, text);
        assert!((found[0].confidence - blend(text, Some(1.0))).abs() < 1e-6);
    }

    #[test]
    fn an_extra_provider_answers_with_the_flag_off() {
        let _offline = OfflineBuiltins::hold();
        let q = query("Remember");

        let extra = FakeLyrics::new("extra", vec![hinted("extra", "Remember", "Air", Some(0.8))]);
        let found = search_lyrics(&q, &[&extra]).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].provider, "extra");

        assert!(search_lyrics(&q, &[]).unwrap().is_empty());
        assert_eq!(extra.calls(), 1);

        let tags = search_metadata(&q, &[&FakeMetadata]).unwrap();
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].provider, "fake metadata");
        assert!(search_metadata(&q, &[]).unwrap().is_empty());
    }

    #[test]
    fn cache_keys_name_the_extras() {
        let _offline = OfflineBuiltins::hold();
        let q = query("Ce Matin La");

        let first = FakeLyrics::new("first", vec![hinted("first", "Ce Matin La", "Air", None)]);
        let second = FakeLyrics::new("second", Vec::new());

        search_lyrics(&q, &[&first]).unwrap();
        search_lyrics(&q, &[&first]).unwrap();
        assert_eq!(first.calls(), 1);

        search_lyrics(&q, &[&first, &second]).unwrap();
        assert_eq!(first.calls(), 2);
        assert_eq!(second.calls(), 1);
    }

    #[test]
    fn the_session_cache_forgets_the_oldest_answer() {
        let cache = SessionCache::<usize>::default();
        for at in 0..=ANSWERS_KEPT {
            assert_eq!(cache.get_or_compute(at.to_string(), || Ok(at)), Ok(at));
        }

        assert_eq!(cache.entries.lock().unwrap().len(), ANSWERS_KEPT);
        assert!(cache.inflight.lock().unwrap().is_empty());

        // The newest is still held, the first is asked for again.
        let newest = ANSWERS_KEPT.to_string();
        assert_eq!(cache.get_or_compute(newest, || Ok(0)), Ok(ANSWERS_KEPT));
        assert_eq!(cache.get_or_compute("0".into(), || Ok(7)), Ok(7));

        let failed = cache.get_or_compute("bad".into(), || Err("no".into()));
        assert_eq!(failed, Err("no".to_string()));
        assert!(cache.inflight.lock().unwrap().is_empty());
    }
}
