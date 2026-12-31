use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{App, Context, Entity, EventEmitter, PathPromptOptions, SharedString, Task};

use rox_library::bookmarks::{self, Bookmark, BookmarkRow};
use rox_library::compilation::VARIOUS_ARTISTS;
use rox_library::cue::{Origin, TrackKey};
use rox_library::embeddings;
use rox_library::exclude::Exclusions;
use rox_library::intake;
use rox_library::links;
use rox_library::listen_time;
use rox_library::listens;
use rox_library::locator::Locator;
use rox_library::lyrics::{self, Subject, held};
use rox_library::order::{Cut, Index, Units};
use rox_library::playlist_folders::{self, Folders, Item};
use rox_library::playlist_undo::{self, Change};
use rox_library::playlists;
use rox_library::projection::{self, Builder, Patch, Projection, RowView, SymTable};
use rox_library::rusqlite::{self, Connection};
use rox_library::scanner::{self, ScanSummary};
use rox_library::store;
use rox_library::track_row;
use rox_library::unknown;
use rox_library::watch::{LibraryWatcher, WatchBatch};
use rox_library::writer;

use crate::sources_registry;
use crate::undo::{self, History};

mod mirrors;

pub use mirrors::MirrorEdit;

pub enum LibraryEvent {
    /// The database is open and its schema current. Readers that came up before it read again.
    Opened,
    /// The open failed for good: `damaged` says whether the file wasn't a database at all.
    OpenFailed,
    Updated,
    Rated,
    Played,
    PlaysReloaded,
    PlaylistsChanged,
    BookmarksChanged,
    LinksChanged,
    /// A write failed and its line now leads the status. Only the first of a run of the same
    /// failure: a repeat raises the count in the status and says nothing here.
    WriteFailed(SharedString),
}

pub enum LibraryJob {
    ScanStarted,
    ScanFinished,
    WatchSettled,
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The symbol every one of `rows` has in `column`.
fn shared(rows: &[u32], column: &[u32]) -> Option<u32> {
    let first = column[*rows.first()? as usize];

    rows.iter()
        .all(|&row| column[row as usize] == first)
        .then_some(first)
}

/// The single names every one of `rows` has in `column`, in the order the first has them.
fn shared_names(rows: &[u32], column: &[u32], table: &SymTable) -> Vec<String> {
    let Some(&first) = rows.first() else {
        return Vec::new();
    };
    let mut names = table.held(&column[first as usize]).to_vec();
    let mut last = column[first as usize];
    for &row in rows {
        let sym = column[row as usize];
        if sym != last {
            names.retain(|name| table.held(&sym).contains(name));
            last = sym;
        }
    }

    names
        .into_iter()
        .map(|name| table.strings[name as usize].clone())
        .filter(|name| !name.is_empty())
        .collect()
}

fn meta_from_row(row: &RowView<'_>) -> store::TrackMeta {
    store::TrackMeta {
        title: row.title.to_string(),
        artist: row.artist.to_string(),
        album: row.album.to_string(),
        track_no: row.track_no,
        album_artist: row.album_artist.to_string(),
        year: row.year,
        genre: row.genre.to_string(),
        duration_ms: row.duration_ms,
        codec: row.codec.to_string(),
        bitrate_kbps: row.bitrate_kbps,
        sample_rate_hz: row.sample_rate_hz,
        bit_depth: row.bit_depth,
        rating: row.rating,
    }
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct SortNames {
    pub title: String,
    pub artist: String,
    pub album: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalCopy {
    pub track_id: i64,
    pub path: PathBuf,
}

fn resolve_m3u_entry(conn: &Connection, base_dir: &Path, entry: &str) -> Option<i64> {
    let resolve = |name: &str| {
        let path = Path::new(name);
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            base_dir.join(path)
        }
    };
    let exists = |name: &str| {
        resolve(name)
            .to_str()
            .and_then(|full| {
                store::id_for_path(conn, rox_library::cue::LOCAL, full)
                    .ok()
                    .flatten()
            })
            .is_some()
    };
    let key = TrackKey::from_fragment(entry, exists);

    let path = if key.is_local() {
        resolve(key.path.to_str()?).to_string_lossy().into_owned()
    } else {
        key.path.to_str()?.to_string()
    };

    store::queue_meta_for_key(conn, &key.source, &path, key.sub)
        .ok()?
        .id
}

/// Each change of the count redraws the whole window, for as long as the scan runs.
const SCAN_POLL: Duration = Duration::from_millis(250);

/// How long a failed write leads the status before the scan line comes back.
pub const FAILURE_HOLD: Duration = Duration::from_secs(15);

const SCAN_REFRESH_EMPTY: Duration = Duration::from_secs(1);
const SCAN_REFRESH_FIRST: Duration = Duration::from_secs(15);
const SCAN_REFRESH_STEADY: Duration = Duration::from_secs(30);

const COMPACT_DEAD_FRACTION: f64 = 0.10;

const PATCH_MAX_ROWS: usize = 5_000;

const CATCH_UP_STALE: i64 = 24 * 60 * 60;

// The launch-time writes wait this long on a lock before they step aside, so the first load
// isn't held behind another program's writer. The retry loop takes them from there.
const LAUNCH_WAIT: Duration = Duration::from_millis(100);
pub(crate) const LOCK_RETRY: Duration = Duration::from_secs(1);
const LOCK_TRIES: u32 = 120;

/// The coverage counts the Tasks, Health and Settings windows show. On 50,000 tracks they take
/// tens of milliseconds, the recordings backlog the most, so callers read them off the UI thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    pub acoustic: embeddings::Coverage,
    pub gain: store::GainCoverage,
    pub bpm: store::BpmCoverage,
    /// None unless asked for.
    pub recordings: Option<u64>,
}

pub fn count_coverage(
    conn: &Connection,
    model: &str,
    recordings: bool,
) -> rusqlite::Result<Coverage> {
    Ok(Coverage {
        acoustic: embeddings::coverage(conn, model)?,
        gain: store::replaygain_breakdown(conn)?,
        bpm: store::bpm_breakdown(conn)?,
        recordings: recordings
            .then(|| links::unidentified_count(conn))
            .transpose()?,
    })
}

/// What the Stats window shows from the listen history: about 50 ms of queries on 100,000
/// listens, rerun on every play while the window is open. Under `Measure::Time` every count
/// is milliseconds, the `plays` of each row included.
#[derive(Clone, Default)]
pub struct ListenStats {
    pub week: u64,
    pub month: u64,
    pub year: u64,
    pub total: u64,
    pub range_total: u64,
    pub imported: u64,
    pub bars: Vec<u64>,
    pub artists: Vec<listens::NamePlays>,
    pub albums: Vec<listens::NamePlays>,
    pub genres: Vec<listens::NamePlays>,
    pub top_tracks: Vec<listens::TrackPlays>,
    pub recents: Vec<listens::TrackPlays>,
    /// Only measured by time.
    pub playlists: Vec<listens::NamePlays>,
    pub stations: Vec<listen_time::StationTime>,
    /// Each card's total over the same length of time before it.
    pub week_before: u64,
    pub month_before: u64,
    pub year_before: u64,
    /// The range's total over `ListenAsk::before`.
    pub before: Option<u64>,
    /// The range's total in the measure not asked for.
    pub other_total: u64,
    /// When the listening counted began.
    pub first: Option<i64>,
    /// Each row's amount in the measure not asked for, row for row.
    pub artists_other: Vec<u64>,
    pub albums_other: Vec<u64>,
    pub genres_other: Vec<u64>,
    pub tracks_other: Vec<u64>,
    /// The source each row plays from, row for row, None for a name nothing here can play.
    pub artists_from: Vec<Option<String>>,
    pub albums_from: Vec<Option<String>>,
    pub genres_from: Vec<Option<String>>,
    /// How many places each artist rose against the ranking over `ListenAsk::before`, None
    /// for one that wasn't ranked there. Empty with nothing before.
    pub artist_moves: Vec<Option<i64>>,
    /// Whether each artist was never heard before the range, row for row. Empty when nothing
    /// at all was heard before it, where every row would be new.
    pub artists_new: Vec<bool>,
    /// None while the page is narrowed to an artist.
    pub reach: Option<rox_library::listen_reach::Reach>,
}

/// What the Stats window counts: listens, or the time spent listening.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Measure {
    #[default]
    Plays,
    Time,
}

/// The window's own query shapes: `since`/`until` for the range, `chart` as the
/// histogram's bar edges, and the row limits.
pub struct ListenAsk {
    pub now: i64,
    pub since: i64,
    pub until: i64,
    pub chart: Vec<i64>,
    pub names: usize,
    pub genres: usize,
    pub recents: usize,
    pub songs: usize,
    pub fold: bool,
    pub measure: Measure,
    /// The span of the same length before `since`, None when there's none.
    pub before: Option<(i64, i64)>,
    /// Narrows the page to one artist, by the name the artist rollup groups under.
    pub artist: Option<String>,
    /// The connected sources a name can play from when no file has it.
    pub streams: Vec<String>,
}

pub fn listen_stats<Tz: chrono::TimeZone>(
    conn: &Connection,
    ask: &ListenAsk,
    tz: &Tz,
) -> rusqlite::Result<ListenStats> {
    if let Some(artist) = &ask.artist {
        let mut stats = crate::listen_page::artist_stats(conn, ask, artist, tz)?;
        crate::listen_page::fill_sources(conn, ask, &mut stats)?;
        return Ok(stats);
    }

    let mut stats = whole_stats(conn, ask)?;
    crate::listen_page::fill(conn, ask, &mut stats)?;
    crate::listen_page::fill_sources(conn, ask, &mut stats)?;

    Ok(stats)
}

fn whole_stats(conn: &Connection, ask: &ListenAsk) -> rusqlite::Result<ListenStats> {
    const DAY: i64 = 86_400;
    let (since, until) = (ask.since, ask.until);

    let imported = listens::tally(conn)?.imported;
    let recents = listens::recent(conn, since, until, ask.recents)?;

    if ask.measure == Measure::Time {
        let total = |since| listen_time::total_between(conn, since, i64::MAX);
        let rollup = |by, limit| listen_time::rollup(conn, by, since, until, limit, ask.fold);

        return Ok(ListenStats {
            week: total(ask.now - 7 * DAY)?,
            month: total(ask.now - 30 * DAY)?,
            year: total(ask.now - 365 * DAY)?,
            total: total(0)?,
            range_total: listen_time::total_between(conn, since, until)?,
            imported,
            bars: listen_time::histogram(conn, &ask.chart, until)?,
            artists: rollup(listens::Rollup::Artist, ask.names)?,
            albums: rollup(listens::Rollup::Album, ask.names)?,
            genres: rollup(listens::Rollup::Genre, ask.genres)?,
            top_tracks: listen_time::top_tracks(conn, since, until, ask.names)?,
            recents,
            playlists: listen_time::playlists(conn, since, until, ask.names)?,
            stations: listen_time::stations(conn, since, until, ask.names, ask.songs)?,
            ..ListenStats::default()
        });
    }

    let rollup = |by, limit| listens::rollup(conn, by, since, until, limit, ask.fold);

    Ok(ListenStats {
        week: listens::count_between(conn, ask.now - 7 * DAY, i64::MAX)?,
        month: listens::count_between(conn, ask.now - 30 * DAY, i64::MAX)?,
        year: listens::count_between(conn, ask.now - 365 * DAY, i64::MAX)?,
        total: listens::count_between(conn, 0, i64::MAX)?,
        range_total: listens::count_between(conn, since, until)?,
        imported,
        bars: listens::histogram(conn, &ask.chart, until)?,
        artists: rollup(listens::Rollup::Artist, ask.names)?,
        albums: rollup(listens::Rollup::Album, ask.names)?,
        genres: rollup(listens::Rollup::Genre, ask.genres)?,
        top_tracks: listens::top_tracks(conn, since, until, ask.names)?,
        recents,
        ..ListenStats::default()
    })
}

/// inotify's per-user `max_user_watches` is shared with every watching app,
/// so the library claims at most half. None off Linux.
pub fn watch_limit_dirs() -> Option<u64> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    static LIMIT: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    Some(*LIMIT.get_or_init(|| {
        std::fs::read_to_string("/proc/sys/fs/inotify/max_user_watches")
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(65_536)
            / 2
    }))
}

#[derive(Default)]
struct ScanProgress {
    roots: Vec<PathBuf>,
    scanned: AtomicUsize,
    total: AtomicUsize,
    current: Mutex<String>,
    cancel: AtomicBool,
    pace: rox_core::pace::Pace,
    timing: AtomicBool,
}

impl ScanProgress {
    fn tick(&self, scanned: usize, total: usize, path: &std::path::Path) -> bool {
        if !self.timing.swap(true, Ordering::Relaxed) {
            self.pace.begin();
        }
        self.scanned.store(scanned, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
        *self.current.lock().unwrap() = path.to_string_lossy().into_owned();
        !self.cancel.load(Ordering::Relaxed)
    }
}

pub struct ScanStatus {
    pub done: usize,
    pub total: usize,
    pub current: String,
    pub eta: Option<f64>,
    pub stopping: bool,
}

/// Where the library stands for a panel that has no rows of its own yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// A load or another job is running and nothing has landed in the projection yet.
    Loading,
    /// A scan is running and nothing has landed yet; `total` stays 0 while the walk lists files.
    Scanning {
        done: usize,
        total: usize,
        stopping: bool,
    },
    /// Loaded and idle with no tracks; `folders` says whether any library folder is set.
    Empty { folders: bool },
    /// The database couldn't be opened, so what it holds is unknown.
    Unopened,
    /// The projection holds tracks.
    Filled,
}

impl Phase {
    fn of(tracks: usize, busy: bool, scan: Option<Phase>, unopened: bool, folders: bool) -> Phase {
        if tracks > 0 {
            return Phase::Filled;
        }

        match scan {
            Some(scan) => scan,
            None if busy => Phase::Loading,
            None if unopened => Phase::Unopened,
            None => Phase::Empty { folders },
        }
    }

    pub fn waiting(self) -> bool {
        matches!(self, Phase::Loading | Phase::Scanning { .. })
    }
}

/// What the first load after an open is: the launch's, which scans to catch up only when the
/// last scan is stale, or a fresh library's, which scans the folders outright.
#[derive(Clone, Copy)]
enum First {
    Launch { stale: bool },
    Fresh,
}

impl First {
    fn scans(self, watch_on: bool, roots: &[PathBuf]) -> bool {
        let wanted = match self {
            First::Launch { stale } => watch_on && stale,
            First::Fresh => true,
        };
        wanted && !roots.is_empty()
    }
}

/// What the launch needs to read the library off the UI thread, taken before it starts.
struct LaunchPlan {
    first: First,
    // The launch writes prune the sources these no longer name, from the one settings read.
    accounts: rox_core::settings::AccountsState,
    watch_on: bool,
    roots: Vec<PathBuf>,
    exclude: Arc<Exclusions>,
    link: bool,
}

type LoadResult = Result<
    (Loaded, Option<ScanSummary>, Option<WatchSummary>, Relinked),
    rox_library::rusqlite::Error,
>;

/// One attempt at the launch, as it comes back to the UI thread.
enum Launched {
    /// Another program held the file. The hold stays, and the next attempt takes it over.
    Locked(store::Settling),
    Failed(rusqlite::Error),
    Opened(Box<Opening>),
}

struct Opening {
    conn: Connection,
    root: Option<PathBuf>,
    tidied: rusqlite::Result<usize>,
    // The first load, already read, unless the launch starts with a scan.
    load: Option<LoadResult>,
}

/// How a finished refresh lands, beside its result.
#[derive(Default)]
struct Landing {
    was_scan: bool,
    full_scan: bool,
    was_watch: bool,
    // A watch sync's paths and renames, put back to pend if it fails.
    retry: Option<(Vec<PathBuf>, Renames)>,
}

type Renames = Vec<(PathBuf, PathBuf)>;

enum Refresh {
    Load,
    Scan(Vec<PathBuf>),
    Remove(PathBuf),
    Reindex(Vec<PathBuf>),
    Prune(Vec<PathBuf>),
    /// Dates every track again by the chain.
    Intake(intake::Chain),
    Watch {
        paths: Vec<PathBuf>,
        renames: Vec<(PathBuf, PathBuf)>,
        roots: Vec<PathBuf>,
    },
}

#[derive(Clone, Default)]
struct WatchSummary {
    updated: usize,
    removed: usize,
    renamed: usize,
}

/// A track's listens, when it was added and its rating, as the library holds them. Never
/// played reads 0 plays and 0 for the latest listen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Heard {
    pub plays: u32,
    pub last_played: u32,
    pub added: i64,
    pub rating: u8,
}

pub struct Library {
    db_path: PathBuf,
    conn: Option<Connection>,
    projection: Option<Arc<Projection>>,
    projection_gen: u64,
    revision: u64,
    order: Arc<Vec<u32>>,
    index: OnceLock<Arc<Index>>,
    row_by_id: HashMap<i64, u32>,
    scan_roots: Vec<PathBuf>,
    exclude: Arc<Exclusions>,
    busy: Option<SharedString>,
    interim_loading: bool,
    load_owed: bool,
    intake_owed: Option<intake::Chain>,
    scan: Option<Arc<ScanProgress>>,
    /// Folders removed during a scan. Their tracks go once the scan has ended.
    removals_owed: Vec<PathBuf>,
    /// The other folders of a scan that a removal cut short.
    rescans_owed: Vec<PathBuf>,
    pending_ratings: HashMap<i64, u8>,
    rating_write_running: bool,
    link_on: bool,
    status: StatusLine,
    // Shown over the status while another program holds the database at launch.
    locked: Option<SharedString>,
    // A failed write, shown over the scan line until FAILURE_HOLD passes without another.
    held: Option<Held>,
    held_epoch: u64,
    // The file at launch wasn't a readable database. Only the user's choice moves it.
    damaged: bool,
    // Why the open failed, until one succeeds.
    unopened: Option<SharedString>,
    opening: bool,
    watch_on: bool,
    watcher: Option<LibraryWatcher>,
    watch_task: Option<Task<()>>,
    pending: HashSet<PathBuf>,
    pending_renames: Vec<(PathBuf, PathBuf)>,
    // Batches of writes still running, each a live `WatchHold`.
    holds: usize,
    self_writes: HashMap<PathBuf, std::time::Instant>,
    self_renames: HashMap<(PathBuf, PathBuf), std::time::Instant>,
    playlist_undo: History<PlaylistStep>,
}

/// Keeps the watcher from reloading the library while it's alive. See `Library::hold_watch`.
#[must_use]
pub struct WatchHold(#[allow(dead_code)] async_channel::Sender<()>);

struct Held {
    key: &'static str,
    line: SharedString,
    count: u32,
}

struct PlaylistStep {
    step: playlist_undo::Step,
    /// The mirrors the step's rows are in, named when it was made. A read that rewrites one of
    /// them drops the step, since the rows it names may be other tracks by then.
    mirrors: Vec<(String, i64)>,
}

impl PlaylistStep {
    fn touches(&self, playlist_id: i64) -> bool {
        self.step.touches(playlist_id) || self.mirrors.iter().any(|(_, id)| *id == playlist_id)
    }

    /// Whether the step edits the playlist or moves it to a folder.
    fn names(&self, playlist_id: i64) -> bool {
        self.touches(playlist_id) || self.step.names(playlist_id)
    }
}

impl undo::Step for PlaylistStep {
    fn merge(self, older: Self) -> Self {
        let mut mirrors = self.mirrors;
        mirrors.extend(older.mirrors);
        mirrors.sort_unstable();
        mirrors.dedup();

        PlaylistStep {
            step: self.step.then(older.step),
            mirrors,
        }
    }
}

enum StatusLine {
    Text(SharedString),
    Scan {
        total: usize,
        summary: Option<ScanSummary>,
        watch: Option<WatchSummary>,
    },
}

impl<T: Into<SharedString>> From<T> for StatusLine {
    fn from(text: T) -> Self {
        StatusLine::Text(text.into())
    }
}

impl EventEmitter<LibraryEvent> for Library {}
impl EventEmitter<LibraryJob> for Library {}

impl Library {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let db_path = rox_core::settings::data_dir().join("library.db");

        let prestarted = PRESTARTED
            .lock()
            .unwrap()
            .take()
            .filter(|prestarted| prestarted.db_path == db_path);
        if let Some(prestarted) = prestarted {
            return Self::adopt(prestarted, cx);
        }

        // One read of settings.json for the whole launch. The roots update below touches no field
        // read after it.
        Self::at(db_path, rox_core::settings::Settings::load(), cx)
    }

    /// Always opens its own, where `new` takes over the launch's prestarted job.
    pub fn at(
        db_path: PathBuf,
        settings: rox_core::settings::Settings,
        cx: &mut Context<Self>,
    ) -> Self {
        let plan = launch_plan(&settings);
        let mut this = Self::built(db_path, &settings, &plan);
        this.open(plan, cx);
        this
    }

    /// Takes over the job `prestart` began before the window, and lands it as `open` would.
    fn adopt(prestarted: Prestarted, cx: &mut Context<Self>) -> Self {
        let Prestarted {
            db_path,
            settings,
            plan,
            launched,
        } = prestarted;
        let mut this = Self::built(db_path, &settings, &plan);

        this.opening = true;
        this.busy = Some(rox_i18n::t!("library-busy-loading"));
        cx.spawn(async move |this, cx| {
            let Ok(launched) = launched.recv().await else {
                // The job gave an unclaimed result up, so this opens as it would with no prestart.
                this.update(cx, |this, cx| {
                    let settling = store::settling(&this.db_path);
                    this.attempt_open(settling, plan, 0, cx)
                })
                .ok();
                return;
            };
            this.update(cx, |this, cx| this.land_launch(launched, plan, 0, cx))
                .ok();
        })
        .detach();
        this
    }

    fn built(db_path: PathBuf, settings: &rox_core::settings::Settings, plan: &LaunchPlan) -> Self {
        if plan.roots.len() != settings.library_roots.len() {
            let roots = plan.roots.clone();
            rox_core::settings::Settings::update(move |s| s.library_roots = roots);
        }

        Library {
            db_path,
            conn: None,
            projection: None,
            projection_gen: 0,
            revision: 0,
            order: Arc::new(Vec::new()),
            index: OnceLock::new(),
            row_by_id: HashMap::new(),
            scan_roots: plan.roots.clone(),
            exclude: plan.exclude.clone(),
            busy: None,
            interim_loading: false,
            load_owed: false,
            intake_owed: None,
            scan: None,
            removals_owed: Vec::new(),
            rescans_owed: Vec::new(),
            pending_ratings: HashMap::new(),
            rating_write_running: false,
            link_on: plan.link,
            status: SharedString::default().into(),
            locked: None,
            held: None,
            held_epoch: 0,
            damaged: false,
            unopened: None,
            opening: false,
            watch_on: plan.watch_on,
            watcher: None,
            watch_task: None,
            pending: HashSet::new(),
            pending_renames: Vec::new(),
            holds: 0,
            self_writes: HashMap::new(),
            self_renames: HashMap::new(),
            playlist_undo: History::default(),
        }
    }

    fn plan(&self, first: First, accounts: rox_core::settings::AccountsState) -> LaunchPlan {
        LaunchPlan {
            first,
            accounts,
            watch_on: self.watch_on,
            roots: self.scan_roots.clone(),
            exclude: self.exclude.clone(),
            link: self.link_on,
        }
    }

    /// The schema check, any migrations, the launch writes and the first load run as one job off
    /// the UI thread, with one landing. The job is on a worker before this returns, so it runs
    /// beside the window's construction and first frame.
    fn open(&mut self, plan: LaunchPlan, cx: &mut Context<Self>) {
        self.opening = true;
        self.busy = Some(rox_i18n::t!("library-busy-loading"));
        cx.notify();

        let settling = store::settling(&self.db_path);
        self.attempt_open(settling, Arc::new(plan), 0, cx);
    }

    fn attempt_open(
        &mut self,
        settling: store::Settling,
        plan: Arc<LaunchPlan>,
        attempt: u32,
        cx: &mut Context<Self>,
    ) {
        let last = attempt == LOCK_TRIES;
        let job_plan = plan.clone();
        let job = cx
            .background_executor()
            .spawn(async move { launch_attempt(settling, &job_plan, last) });

        cx.spawn(async move |this, cx| {
            let launched = job.await;
            this.update(cx, |this, cx| this.land_launch(launched, plan, attempt, cx))
                .ok();
        })
        .detach();
    }

    fn land_launch(
        &mut self,
        launched: Launched,
        plan: Arc<LaunchPlan>,
        attempt: u32,
        cx: &mut Context<Self>,
    ) {
        let opening = match launched {
            Launched::Locked(settling) => {
                self.locked = Some(rox_i18n::t!("library-locked-waiting"));
                cx.notify();

                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(LOCK_RETRY).await;
                    this.update(cx, |this, cx| {
                        this.attempt_open(settling, plan, attempt + 1, cx)
                    })
                    .ok();
                })
                .detach();
                return;
            }

            Launched::Failed(e) => {
                self.opening = false;
                self.busy = None;
                self.locked = None;
                self.damaged = store::is_damaged(&e);
                self.unopened = Some(reason(&e));
                log::error!("library: can't open {}: {e}", self.db_path.display());
                self.status = Failed::Open.line(&e).into();
                cx.emit(LibraryEvent::OpenFailed);
                if self.watch_on {
                    self.arm_watch(cx);
                }
                cx.notify();
                return;
            }

            Launched::Opened(opening) => *opening,
        };

        self.opening = false;
        self.busy = None;
        self.locked = None;
        self.unopened = None;
        self.conn = Some(opening.conn);
        cx.emit(LibraryEvent::Opened);

        // Anything that read before the open saw nothing, so everything counts as changed. The
        // first load brings Updated.
        cx.emit(LibraryEvent::PlaylistsChanged);
        cx.emit(LibraryEvent::BookmarksChanged);
        cx.emit(LibraryEvent::PlaysReloaded);
        cx.emit(LibraryEvent::LinksChanged);

        if let Some(root) = opening.root
            && self.scan_roots.is_empty()
        {
            self.scan_roots.push(root);
        }
        if self.watch_on {
            self.arm_watch(cx);
        }

        match opening.load {
            Some(loaded) => self.land_refresh(loaded, Landing::default(), cx),
            None => self.reload(Refresh::Scan(self.scan_roots.clone()), cx),
        }

        if opening.tidied.is_err_and(|e| store::is_busy(&e)) {
            self.wait_for_lock(cx);
        }
    }

    /// True until the launch's open lands, either way.
    pub fn opening(&self) -> bool {
        self.opening
    }

    /// Opened and loaded in place, with no launch behind it: a launch's follow-up loads read the
    /// accounts from the real data folder.
    #[cfg(test)]
    pub(crate) fn loaded_at(db_path: PathBuf) -> Self {
        let settings = rox_core::settings::Settings::default();
        let mut library = Self::built(db_path, &settings, &launch_plan(&settings));

        let (projection, order, row_by_id) =
            load_projection(&library.db_path, &settings.accounts).unwrap();
        library.swap_projection(projection, order, row_by_id);
        library.conn = Some(store::open(&library.db_path).unwrap());
        library
    }

    #[cfg(test)]
    fn opened(&self) -> bool {
        self.conn.is_some()
    }

    pub fn damaged(&self) -> bool {
        self.damaged
    }

    /// Why the database couldn't be opened.
    pub fn unopened(&self) -> Option<SharedString> {
        self.unopened.clone()
    }

    /// Sets a damaged database aside, keeping it, and starts a fresh one from the folders.
    pub fn start_fresh(&mut self, cx: &mut Context<Self>) {
        // A choice the user made long after the launch, so it reads the accounts as they are.
        self.start_fresh_with(crate::sources::accounts_now(), cx);
    }

    fn start_fresh_with(
        &mut self,
        accounts: rox_core::settings::AccountsState,
        cx: &mut Context<Self>,
    ) {
        if !self.damaged {
            return;
        }

        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let kept = match store::set_aside(&self.db_path, &stamp) {
            Ok(kept) => kept,
            Err(e) => {
                let line = rox_i18n::t!("library-error-set-aside", reason = e.to_string());
                self.status = line.into();
                cx.notify();
                return;
            }
        };
        log::info!(
            "library: set the damaged database aside as {}",
            kept.display()
        );

        self.damaged = false;
        self.status = SharedString::default().into();
        self.open(self.plan(First::Fresh, accounts), cx);
    }

    /// Retries the launch-time writes until the other program lets go, or gives up.
    fn wait_for_lock(&mut self, cx: &mut Context<Self>) {
        self.locked = Some(rox_i18n::t!("library-locked-waiting"));
        cx.notify();

        let db_path = self.db_path.clone();
        cx.spawn(async move |this, cx| {
            for _ in 0..LOCK_TRIES {
                cx.background_executor().timer(LOCK_RETRY).await;

                let path = db_path.clone();
                let tidied = cx
                    .background_executor()
                    .spawn(async move {
                        // Minutes can pass between retries, so each prunes by the accounts then.
                        let accounts = crate::sources::accounts_now();
                        tidy_briefly(&mut store::open(&path)?, &accounts)
                    })
                    .await;

                // Only a lock is retried. Any other failure lets the launch go on.
                if !tidied.as_ref().is_err_and(store::is_busy) {
                    this.update(cx, |this, cx| {
                        this.locked = None;

                        // The first load ran without this prune, so it still shows those rows.
                        if tidied.is_ok_and(|gone| gone > 0) {
                            this.reload_projection(cx);
                        }
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            }

            this.update(cx, |this, cx| {
                this.locked = Some(rox_i18n::t!("library-locked-gave-up"));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn projection(&self) -> Option<&Arc<Projection>> {
        self.projection.as_ref()
    }

    pub fn order(&self) -> Arc<Vec<u32>> {
        self.order.clone()
    }

    /// The cuts of the canonical order, replaced whenever the order or the projection is.
    pub fn index(&self) -> Option<Arc<Index>> {
        self.projection.as_ref()?;
        let index = self
            .index
            .get_or_init(|| Arc::new(Index::new(self.order.clone())));

        Some(index.clone())
    }

    /// The units `cut` makes of the library. The first call for a cut builds them, about
    /// one pass over the library's rows, plus a sort of them for any cut but albums and
    /// album artists.
    pub fn units(&self, cut: Cut) -> Option<Arc<Units>> {
        let projection = self.projection.as_ref()?;

        Some(self.index()?.units(projection, cut).clone())
    }

    /// The projection's row for a track, while it's in the library.
    pub fn row_of(&self, id: i64) -> Option<u32> {
        self.row_by_id.get(&id).copied()
    }

    pub fn projection_gen(&self) -> u64 {
        self.projection_gen
    }

    /// Moves on a patch too, where `projection_gen` moves only on a swap.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn swap_projection(
        &mut self,
        projection: Projection,
        order: Vec<u32>,
        row_by_id: HashMap<i64, u32>,
    ) {
        self.row_by_id = row_by_id;
        self.projection = Some(Arc::new(projection));
        self.order = Arc::new(order);
        self.index = OnceLock::new();
        self.projection_gen = self.projection_gen.wrapping_add(1);
        self.revision = self.revision.wrapping_add(1);
    }

    fn apply_patch(
        &mut self,
        shard: Builder,
        gone: &[i64],
        plays: &HashMap<i64, listens::Played>,
        spans: &HashMap<i64, rox_library::cue::Span>,
    ) -> bool {
        let Some(shared) = self.projection.take() else {
            return false;
        };
        let mut projection = match Arc::try_unwrap(shared) {
            Ok(projection) => projection,
            Err(shared) => {
                log::debug!(
                    "catalog: {} other holders of the projection, rebuilding instead of patching",
                    Arc::strong_count(&shared) - 1
                );
                self.projection = Some(shared);
                return false;
            }
        };
        let Some(mut patch) = projection.apply_upserts(shard, &self.row_by_id, plays, spans) else {
            log::warn!("catalog: the projection refused a patch, rebuilding instead");
            self.projection = Some(Arc::new(projection));
            return false;
        };

        let removed = projection.remove_ids(gone, &self.row_by_id);
        patch.dropped.extend(removed.dropped);
        patch.gone = removed.gone;
        self.install_patch(projection, patch);
        true
    }

    fn install_patch(&mut self, projection: Projection, patch: Patch) {
        if !patch.is_empty() {
            self.order = Arc::new(if patch.reordered {
                projection.sort_canonical()
            } else {
                projection.patch_order(&self.order, &patch)
            });
            for &row in &patch.added {
                self.row_by_id.insert(projection.db_id[row as usize], row);
            }
            for id in &patch.gone {
                self.row_by_id.remove(id);
            }
        }
        self.projection = Some(Arc::new(projection));
        self.index = OnceLock::new();
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn busy(&self) -> Option<SharedString> {
        self.busy.clone()
    }

    pub fn show_status(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status = StatusLine::Text(text.into());
        cx.notify();
    }

    /// For a station write made through `library_io`, off the Library's own connection.
    pub fn station_save_failed(
        &mut self,
        count: usize,
        error: &rusqlite::Error,
        cx: &mut Context<Self>,
    ) {
        self.write_failed(Failed::StationSave { count }, error, cx);
    }

    pub fn station_remove_failed(
        &mut self,
        count: usize,
        error: &rusqlite::Error,
        cx: &mut Context<Self>,
    ) {
        self.write_failed(Failed::StationRemove { count }, error, cx);
    }

    fn write_failed(&mut self, failed: Failed, error: &rusqlite::Error, cx: &mut Context<Self>) {
        log::warn!("library: {} failed: {error}", failed.attempt());
        self.hold_failure(failed.key(), failed.line(error), cx);
    }

    /// The latest failure replaces the held one and starts the hold again. The same failure again
    /// inside the hold counts up instead.
    fn hold_failure(&mut self, key: &'static str, line: SharedString, cx: &mut Context<Self>) {
        let count = match &self.held {
            Some(held) if held.key == key => held.count + 1,
            _ => 1,
        };
        if count == 1 {
            cx.emit(LibraryEvent::WriteFailed(line.clone()));
        }
        self.held = Some(Held { key, line, count });

        self.held_epoch += 1;
        let epoch = self.held_epoch;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FAILURE_HOLD).await;
            this.update(cx, |this, cx| {
                if this.held_epoch == epoch {
                    this.held = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// A failed write is leading the status. It stands alone then, without the selection's count.
    pub fn failure_held(&self) -> bool {
        self.held.is_some()
    }

    pub fn status(&self) -> SharedString {
        self.status_in(None)
    }

    /// Whether `status` counts the library, and isn't a message in the count's place.
    pub fn status_counts(&self) -> bool {
        self.locked.is_none()
            && self.held.is_none()
            && matches!(self.status, StatusLine::Scan { .. })
    }

    /// `status`, led by the number of albums where it's given.
    pub fn status_in(&self, albums: Option<usize>) -> SharedString {
        if let Some(locked) = &self.locked {
            return locked.clone();
        }

        if let Some(held) = &self.held {
            return match held.count {
                1 => held.line.clone(),
                count => rox_i18n::t!(
                    "library-error-repeated",
                    line = held.line.to_string(),
                    count = count as u64
                ),
            };
        }

        match &self.status {
            StatusLine::Text(text) => text.clone(),
            StatusLine::Scan {
                total,
                summary,
                watch,
            } => status_line(*total, albums, summary.as_ref(), watch.as_ref()).into(),
        }
    }

    pub fn can_rescan(&self) -> bool {
        !self.scan_roots.is_empty()
    }

    pub fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    pub fn scan_status(&self) -> Option<ScanStatus> {
        let scan = self.scan.as_ref()?;
        let done = scan.scanned.load(Ordering::Relaxed);
        let total = scan.total.load(Ordering::Relaxed);
        Some(ScanStatus {
            done,
            total,
            current: scan.current.lock().unwrap().clone(),
            eta: scan.pace.eta_secs(done, total),
            stopping: scan.cancel.load(Ordering::Relaxed),
        })
    }

    pub fn phase(&self) -> Phase {
        let tracks = self.projection.as_ref().map_or(0, |p| p.len());
        let scan = self.scan.as_ref().map(|scan| Phase::Scanning {
            done: scan.scanned.load(Ordering::Relaxed),
            total: scan.total.load(Ordering::Relaxed),
            stopping: scan.cancel.load(Ordering::Relaxed),
        });
        Phase::of(
            tracks,
            self.busy.is_some(),
            scan,
            self.unopened.is_some(),
            !self.scan_roots.is_empty(),
        )
    }

    pub fn abort_scan(&mut self, cx: &mut Context<Self>) {
        let Some(scan) = &self.scan else {
            return;
        };
        scan.cancel.store(true, Ordering::Relaxed);
        self.busy = Some(rox_i18n::t!("library-busy-stopping"));
        cx.notify();
    }

    pub fn reload_projection(&mut self, cx: &mut Context<Self>) {
        self.forget_rewritten();

        if self.busy.is_some() {
            self.load_owed = true;
            return;
        }

        self.load_owed = false;
        self.reload(Refresh::Load, cx);
    }

    /// Dates the whole library again by `chain`, once whatever runs is done.
    pub fn set_intake_again(&mut self, chain: intake::Chain, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            self.intake_owed = Some(chain);
            return;
        }

        self.reload(Refresh::Intake(chain), cx);
    }

    fn settle_owed_load(&mut self, cx: &mut Context<Self>) {
        // It loads the library again too, so a load owed beside it is settled by the same pass.
        if self.busy.is_none()
            && let Some(chain) = self.intake_owed.take()
        {
            self.load_owed = false;
            self.reload(Refresh::Intake(chain), cx);
            return;
        }

        if std::mem::take(&mut self.load_owed) {
            self.reload(Refresh::Load, cx);
        }
    }

    pub fn merge_genres(&mut self, sources: &[String], target: &str, cx: &mut Context<Self>) {
        let Some(conn) = &self.conn else {
            return;
        };
        let mut failed = None;
        for source in sources {
            if let Err(e) = rox_library::genre_meta::set_alias(conn, source, target) {
                failed = Some((source, e));
            }
        }
        if let Some((source, e)) = failed {
            self.write_failed(Failed::GenreMerge { source, target }, &e, cx);
        }
        self.refresh_genre_aliases(cx);
    }

    pub fn unmerge_genre(&mut self, target: &str, cx: &mut Context<Self>) {
        let Some(conn) = &self.conn else {
            return;
        };
        if let Err(e) = rox_library::genre_meta::clear_aliases_into(conn, target) {
            self.write_failed(Failed::GenreUnmerge { target }, &e, cx);
        }
        self.refresh_genre_aliases(cx);
    }

    pub fn genre_aliases_into(&self, target: &str) -> Vec<String> {
        self.conn
            .as_ref()
            .and_then(|conn| rox_library::genre_meta::aliases_into(conn, target).ok())
            .unwrap_or_default()
    }

    fn refresh_genre_aliases(&mut self, cx: &mut Context<Self>) {
        if let Some(conn) = &self.conn
            && let Ok(aliases) = rox_library::genre_meta::aliases(conn)
        {
            rox_library::genre::set_aliases(aliases);
        }
        self.reload_projection(cx);
    }

    pub fn rescan(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() || self.scan_roots.is_empty() {
            return;
        }
        self.reload(Refresh::Scan(self.scan_roots.clone()), cx);
    }

    pub fn root_stats(&self) -> Vec<(PathBuf, store::Stats)> {
        self.scan_roots
            .iter()
            .map(|root| {
                let stats = self
                    .conn
                    .as_ref()
                    .and_then(|conn| store::stats_under(conn, root).ok())
                    .unwrap_or_default();
                (root.clone(), stats)
            })
            .collect()
    }

    pub fn roots(&self) -> Vec<PathBuf> {
        self.scan_roots.clone()
    }

    pub fn exclusions(&self) -> Arc<Exclusions> {
        self.exclude.clone()
    }

    pub fn set_exclusions(&mut self, patterns: Vec<String>) {
        self.exclude = Arc::new(Exclusions::new(&patterns));
        rox_core::settings::Settings::update(move |s| s.library_exclude = patterns);
    }

    pub fn replaygain_breakdown(&self) -> store::GainCoverage {
        self.conn
            .as_ref()
            .and_then(|conn| store::replaygain_breakdown(conn).ok())
            .unwrap_or_default()
    }

    pub fn bpm_breakdown(&self) -> store::BpmCoverage {
        self.conn
            .as_ref()
            .and_then(|conn| store::bpm_breakdown(conn).ok())
            .unwrap_or_default()
    }

    pub fn analyzed(&self, model: &str) -> bool {
        self.conn
            .as_ref()
            .and_then(|conn| embeddings::any(conn, model).ok())
            .unwrap_or(false)
    }

    pub fn described(&self, track_id: i64, model: &str) -> bool {
        self.conn
            .as_ref()
            .and_then(|conn| embeddings::has(conn, track_id, model).ok())
            .unwrap_or(false)
    }

    pub fn acoustic_coverage(&self, model: &str) -> embeddings::Coverage {
        self.conn
            .as_ref()
            .and_then(|conn| embeddings::coverage(conn, model).ok())
            .unwrap_or_default()
    }

    pub fn embedding_models(&self) -> Vec<embeddings::ModelRows> {
        self.conn
            .as_ref()
            .and_then(|conn| embeddings::models(conn).ok())
            .unwrap_or_default()
    }

    /// The caller must refuse while an analysis pass runs: it opens the library
    /// by path and this VACUUM rewrites the whole file.
    pub fn clear_embeddings(&mut self, model: &str, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(rox_i18n::t!("library-busy-clearing-vectors"));
        let db_path = self.db_path.clone();
        let model = model.to_owned();
        cx.spawn(async move |this, cx| {
            let dropped = cx
                .background_executor()
                .spawn(async move {
                    let conn = store::open(&db_path)?;
                    embeddings::clear(&conn, &model)
                })
                .await;
            this.update(cx, |this, cx| {
                this.busy = None;
                this.settle_owed_load(cx);
                match dropped {
                    Ok(n) => {
                        let line = rox_i18n::t!("library-status-cleared-vectors", count = n as u64);
                        this.status = line.into();
                    }
                    Err(e) => this.write_failed(Failed::ClearVectors, &e, cx),
                }
                let described = this.analyzed(crate::acoustic::acoustic_source().id());
                rox_core::settings::set_acoustic_described(described, cx);
                cx.emit(LibraryEvent::Updated);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The caller must refuse while the tempo pass runs.
    pub fn clear_measured_bpm(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(rox_i18n::t!("library-busy-clearing-tempos"));
        let db_path = self.db_path.clone();
        cx.spawn(async move |this, cx| {
            let cleared = cx
                .background_executor()
                .spawn(async move {
                    let conn = store::open(&db_path)?;
                    store::clear_measured_bpm(&conn)
                })
                .await;
            this.update(cx, |this, cx| {
                this.busy = None;
                match cleared {
                    Ok(n) => {
                        let line = rox_i18n::t!("library-status-cleared-tempos", count = n as u64);
                        this.status = line.into();
                    }
                    Err(e) => this.write_failed(Failed::ClearTempos, &e, cx),
                }
                this.reload_projection(cx);
                cx.emit(LibraryEvent::Updated);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn clear_listens(&mut self, what: listens::Clear, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(rox_i18n::t!("library-busy-clearing-listens"));
        let db_path = self.db_path.clone();
        cx.spawn(async move |this, cx| {
            let cleared = cx
                .background_executor()
                .spawn(async move {
                    let conn = store::open(&db_path)?;
                    listens::clear(&conn, what)
                })
                .await;
            rox_core::settings::Settings::update(|s| s.accounts.lastfm.forget_imports());
            this.update(cx, |this, cx| {
                this.busy = None;
                this.settle_owed_load(cx);
                match cleared {
                    Ok(n) => {
                        let line = rox_i18n::t!("library-status-cleared-listens", count = n as u64);
                        this.status = line.into();
                    }
                    Err(e) => this.write_failed(Failed::ClearListens, &e, cx),
                }
                this.reload_plays(cx);
                cx.emit(LibraryEvent::Updated);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn db_path(&self) -> PathBuf {
        self.db_path.clone()
    }

    pub fn note_gain_written(&mut self, cx: &mut Context<Self>) {
        cx.emit(LibraryEvent::Updated);
        cx.notify();
    }

    pub fn reindex_written(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            self.note_gain_written(cx);
            return;
        }
        self.settle_self_writes(&paths);
        self.reload(Refresh::Reindex(paths), cx);
    }

    pub fn add_root(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        if !self.scan_roots.iter().any(|r| root.starts_with(r)) {
            self.scan_roots.retain(|r| !r.starts_with(&root));
            self.scan_roots.push(root.clone());
            self.persist_roots();
            self.rearm_watch(cx);
        }
        self.reload(Refresh::Scan(vec![root]), cx);
    }

    /// Works during a scan too: one that covers the folder is stopped, and the tracks go once it
    /// has ended.
    pub fn remove_root(&mut self, root: &Path, cx: &mut Context<Self>) {
        if self.busy.is_some() && self.scan.is_none() {
            return;
        }
        let Some(ix) = self.scan_roots.iter().position(|r| r == root) else {
            return;
        };
        self.scan_roots.remove(ix);
        self.persist_roots();
        self.rearm_watch(cx);

        let Some(scan) = &self.scan else {
            self.reload(Refresh::Remove(root.to_path_buf()), cx);
            return;
        };

        // A scan that was already stopped by hand stays stopped.
        if scan.roots.iter().any(|r| r == root) {
            if !scan.cancel.load(Ordering::Relaxed) {
                self.rescans_owed = scan.roots.clone();
            }
            self.abort_scan(cx);
        }
        self.removals_owed.push(root.to_path_buf());

        cx.emit(LibraryEvent::Updated);
        cx.notify();
    }

    /// Runs what a removal during a scan left to do, one job at a time.
    fn settle_removals(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }

        if let Some(root) = self.removals_owed.pop() {
            self.reload(Refresh::Remove(root), cx);
            return;
        }

        let mut rescans = std::mem::take(&mut self.rescans_owed);
        rescans.retain(|root| self.scan_roots.contains(root));
        if !rescans.is_empty() {
            self.reload(Refresh::Scan(rescans), cx);
        }
    }

    fn persist_roots(&self) {
        let roots = self.scan_roots.clone();
        rox_core::settings::Settings::update(move |s| s.library_roots = roots);
    }

    pub fn watching(&self) -> bool {
        self.watcher.is_some()
    }

    pub fn watch_on(&self) -> bool {
        self.watch_on
    }

    pub fn watch_coverage(&self) -> Option<(usize, usize)> {
        self.watcher.as_ref().map(|w| w.coverage())
    }

    /// Leaves what the watcher sees pending until the hold is dropped, for a batch of writes
    /// that hands its files to `apply_edits` at the end. A note from `note_self_write` runs out
    /// after seconds, and each batch of events past that would reload the library mid-save.
    pub fn hold_watch(&mut self, cx: &mut Context<Self>) -> WatchHold {
        let (held, released) = async_channel::bounded::<()>(1);
        self.holds += 1;

        cx.spawn(async move |this, cx| {
            // Nothing is ever sent, so this ends when the hold is dropped.
            released.recv().await.ok();

            this.update(cx, |this, cx| {
                this.holds -= 1;
                this.pump_watch(cx);
            })
            .ok();
        })
        .detach();

        WatchHold(held)
    }

    /// Marks `paths` as written by the app and about to be read again, so the watcher's word of
    /// them is dropped, a held one included.
    fn settle_self_writes(&mut self, paths: &[PathBuf]) {
        for path in paths {
            self.pending.remove(path);
        }
        self.note_self_write(paths.iter().cloned());
    }

    pub fn note_self_write<I>(&mut self, paths: I)
    where
        I: IntoIterator<Item = PathBuf>,
    {
        let now = std::time::Instant::now();
        for path in paths {
            self.self_writes.insert(path, now);
        }
    }

    pub fn note_self_rename<I>(&mut self, moves: I)
    where
        I: IntoIterator<Item = (PathBuf, PathBuf)>,
    {
        let now = std::time::Instant::now();
        for (from, to) in moves {
            self.self_writes.insert(from.clone(), now);
            self.self_writes.insert(to.clone(), now);
            self.self_renames.insert((from, to), now);
        }
    }

    pub fn link_recordings(&self) -> bool {
        self.link_on
    }

    pub fn set_link_recordings(&mut self, on: bool, cx: &mut Context<Self>) {
        self.link_on = on;
        rox_core::settings::Settings::update(move |s| s.link_recordings = on);
        if on {
            self.reload_projection(cx);
        }
        cx.notify();
    }

    pub fn unidentified_recordings(&self) -> u64 {
        self.conn
            .as_ref()
            .and_then(|conn| links::unidentified_count(conn).ok())
            .unwrap_or(0)
    }

    pub fn linked(&self, id: i64) -> Vec<i64> {
        self.conn
            .as_ref()
            .and_then(|conn| links::members(conn, id).ok())
            .unwrap_or_else(|| vec![id])
    }

    pub fn linked_albums(&self, id: i64) -> Vec<String> {
        let group = self.linked(id);
        let Some(projection) = self.projection.as_ref().filter(|_| group.len() > 1) else {
            return Vec::new();
        };

        group
            .iter()
            .filter_map(|member| {
                let row = *self.row_by_id.get(member)?;
                Some(projection.resolve(row).album.to_string())
            })
            .collect()
    }

    pub fn group_files(&self, path: &Path) -> Vec<PathBuf> {
        let Some(conn) = &self.conn else {
            return Vec::new();
        };
        let ids = store::ids_for_paths(conn, &[path.to_path_buf()]).unwrap_or_default();
        let [id] = ids[..] else {
            return Vec::new();
        };
        let group = self.linked(id);
        if group.len() < 2 {
            return Vec::new();
        }

        store::paths_for(conn, &group)
            .map(|paths| paths.into_iter().map(PathBuf::from).collect())
            .unwrap_or_default()
    }

    pub fn linked_files(&self, path: &Path) -> Vec<PathBuf> {
        self.group_files(path)
            .into_iter()
            .filter(|other| other != path)
            .collect()
    }

    pub fn any_linked(&self, ids: &[i64]) -> bool {
        ids.iter().any(|&id| self.linked(id).len() > 1)
    }

    pub fn can_link(&self, ids: &[i64]) -> bool {
        let Some(&first) = ids.first() else {
            return false;
        };
        let group = self.linked(first);
        ids.len() > 1 && ids.iter().any(|id| !group.contains(id))
    }

    pub fn link_tracks(&mut self, ids: &[i64], cx: &mut Context<Self>) {
        let Some(conn) = self.conn.as_mut() else {
            return;
        };
        let change = match links::link(conn, ids) {
            Ok(change) => change,
            Err(e) => {
                self.write_failed(Failed::Link, &e, cx);
                return;
            }
        };
        let hearts = share_hearts(conn, &change.tracks);

        self.mirror_ratings(&change.rated, cx);
        self.after_link_change(&change.tracks, hearts, cx);
    }

    pub fn unlink_tracks(&mut self, ids: &[i64], cx: &mut Context<Self>) {
        let Some(conn) = self.conn.as_mut() else {
            return;
        };
        let change = match links::unlink(conn, ids) {
            Ok(change) => change,
            Err(e) => {
                self.write_failed(Failed::Unlink, &e, cx);
                return;
            }
        };

        self.after_link_change(&change.tracks, false, cx);
    }

    pub fn original_chosen(&self, id: i64) -> bool {
        self.conn
            .as_ref()
            .is_some_and(|conn| links::is_chosen(conn, id).unwrap_or(false))
    }

    /// Makes a track the original of the recordings it's linked to, or goes back to the
    /// earliest one.
    pub fn choose_original(&mut self, id: i64, on: bool, cx: &mut Context<Self>) {
        let Some(conn) = self.conn.as_ref() else {
            return;
        };

        match links::choose_original(conn, id, on) {
            Ok(true) => {
                cx.emit(LibraryEvent::LinksChanged);
                cx.notify();
            }
            Ok(false) => {}
            Err(e) => self.write_failed(Failed::Original, &e, cx),
        }
    }

    /// The tracks kept apart from their copies.
    pub fn apart(&self) -> HashSet<i64> {
        self.conn
            .as_ref()
            .and_then(|conn| links::apart(conn).ok())
            .unwrap_or_default()
    }

    /// Keeps a track out of the duplicates and unlinked, or lets it back in.
    pub fn set_apart(&mut self, id: i64, on: bool, cx: &mut Context<Self>) {
        let Some(conn) = self.conn.as_mut() else {
            return;
        };
        let change = match links::set_apart(conn, id, on) {
            Ok(change) => change,
            Err(e) => {
                self.write_failed(Failed::Apart, &e, cx);
                return;
            }
        };

        if !change.tracks.is_empty() {
            self.after_link_change(&change.tracks, false, cx);
        }
    }

    /// A sheet was saved, deleted or marked away inside rox.
    pub fn lyrics_saved(&mut self, subject: &Subject, cx: &mut Context<Self>) {
        self.lyrics_saved_all(std::slice::from_ref(subject), cx);
    }

    /// Keeps the watcher from reading the files again for a sheet `lyrics_saved_all` is still
    /// to be told of.
    pub fn note_lyrics_write(&mut self, subject: &Subject) {
        if let Some(path) = subject.file() {
            let mut written = lyrics::sidecar_candidates(path);
            written.push(path.to_path_buf());
            self.note_self_write(written);
        }
    }

    /// `lyrics_saved` for many at once, with one update for all of them.
    pub fn lyrics_saved_all(&mut self, subjects: &[Subject], cx: &mut Context<Self>) {
        let Some(conn) = self.conn.as_mut() else {
            return;
        };

        let settled = subjects
            .iter()
            .map(|subject| held::tracks(conn, subject))
            .collect::<rusqlite::Result<Vec<_>>>()
            .and_then(|ids| {
                let ids = ids.concat();
                held::settle(conn, &ids, &lyrics_dir())?;
                Ok(ids)
            });
        let ids = match settled {
            Ok(ids) => ids,
            Err(e) => {
                log::warn!("library: noting saved lyrics: {e}");
                return;
            }
        };
        if ids.is_empty() {
            return;
        }

        // A save into the tag changed the file, which the library reads again. One beside the
        // file is settled already, so the watcher's word of it is dropped too.
        let mut written = Vec::new();
        for path in subjects.iter().filter_map(Subject::file) {
            written.extend(lyrics::sidecar_candidates(path));
            if scanner::is_stale(conn, path) {
                written.push(path.to_path_buf());
                self.pending.insert(path.to_path_buf());
            }
        }
        self.note_self_write(written);

        if self.reshow_lyrics(&ids) {
            cx.emit(LibraryEvent::Updated);
            cx.notify();
        }
        self.pump_watch(cx);
    }

    /// Puts what the library says about lyrics into the projection for `ids` and the tracks
    /// linked to them. False when nothing shown changed.
    fn reshow_lyrics(&mut self, ids: &[i64]) -> bool {
        let (Some(projection), Some(conn)) = (&self.projection, &self.conn) else {
            return false;
        };

        let mut changed = false;
        for id in ids
            .iter()
            .flat_map(|&id| links::members(conn, id).unwrap_or_else(|_| vec![id]))
        {
            let Some(&row) = self.row_by_id.get(&id) else {
                continue;
            };
            if projection.db_id.get(row as usize) != Some(&id) {
                continue;
            }
            let Ok(shown) = held::shown(conn, id) else {
                continue;
            };
            changed |= projection.lyrics[row as usize].swap(shown, Ordering::Relaxed) != shown;
        }

        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    fn mirror_ratings(&mut self, rated: &[(i64, u8)], cx: &mut Context<Self>) {
        for &(id, rating) in rated {
            if let (Some(projection), Some(&row)) = (&self.projection, self.row_by_id.get(&id))
                && projection.db_id.get(row as usize) == Some(&id)
            {
                projection.rating[row as usize].store(rating, Ordering::Relaxed);
            }
            self.queue_rating_write(id, rating, cx);
        }

        if !rated.is_empty() {
            cx.emit(LibraryEvent::Rated);
        }
    }

    fn after_link_change(&mut self, tracks: &[i64], hearts: bool, cx: &mut Context<Self>) {
        let shared = self
            .conn
            .as_mut()
            .is_some_and(|c| !share_fields(c).is_empty());
        if shared {
            self.reload_projection(cx);
        }

        self.reload_plays(cx);
        if self.reshow_lyrics(tracks) {
            cx.emit(LibraryEvent::Updated);
        }
        if hearts {
            cx.emit(LibraryEvent::PlaylistsChanged);
        }
        cx.emit(LibraryEvent::LinksChanged);
        cx.notify();
    }

    pub fn set_watch(&mut self, on: bool, cx: &mut Context<Self>) {
        self.watch_on = on;
        rox_core::settings::Settings::update(move |s| s.watch_library = on);
        if on {
            self.arm_watch(cx);
        } else {
            self.watcher = None;
            self.watch_task = None;
            self.pending.clear();
            self.pending_renames.clear();
        }
        cx.notify();
    }

    fn arm_watch(&mut self, cx: &mut Context<Self>) {
        self.watcher = None;
        self.watch_task = None;
        if self.scan_roots.is_empty() {
            return;
        }
        let roots = self.scan_roots.clone();
        let db_path = self.db_path.clone();
        self.watch_task = Some(cx.spawn(async move |this, cx| {
            let Some(watcher) = cx
                .background_executor()
                .spawn(async move {
                    if let Some(limit) = watch_limit_dirs() {
                        let dirs = store::open(&db_path)
                            .and_then(|conn| store::stats(&conn))
                            .map(|stats| stats.dirs)
                            .unwrap_or(0);
                        if dirs > limit {
                            return None;
                        }
                    }
                    LibraryWatcher::new(&roots)
                })
                .await
            else {
                return;
            };
            let events = watcher.events();

            let stored = this.update(cx, |this, _| {
                if !this.watch_on {
                    return false;
                }
                this.watcher = Some(watcher);
                true
            });
            if !matches!(stored, Ok(true)) {
                return;
            }
            while let Ok(batch) = events.recv().await {
                if this
                    .update(cx, |this, cx| this.note_changes(batch, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    fn rearm_watch(&mut self, cx: &mut Context<Self>) {
        if self.watch_on {
            self.arm_watch(cx);
        }
    }

    fn note_changes(&mut self, batch: WatchBatch, cx: &mut Context<Self>) {
        // A few seconds past the 1s debounce covers the write, flush and deliver
        // round trip.
        let now = std::time::Instant::now();
        let window = std::time::Duration::from_secs(5);
        self.self_writes
            .retain(|_, at| now.duration_since(*at) < window);
        self.self_renames
            .retain(|_, at| now.duration_since(*at) < window);
        self.pending.extend(
            batch
                .paths
                .into_iter()
                .filter(|p| !self.self_writes.contains_key(p)),
        );
        self.pending_renames
            .extend(batch.renames.into_iter().filter(|pair| {
                !self
                    .self_renames
                    .contains_key(&(pair.0.clone(), pair.1.clone()))
            }));
        self.pump_watch(cx);
    }

    fn pump_watch(&mut self, cx: &mut Context<Self>) {
        if self.holds > 0
            || self.busy.is_some()
            || (self.pending.is_empty() && self.pending_renames.is_empty())
        {
            return;
        }

        let paths: Vec<PathBuf> = self.pending.drain().collect();
        let renames = std::mem::take(&mut self.pending_renames);
        let roots = self.scan_roots.clone();
        self.reload(
            Refresh::Watch {
                paths,
                renames,
                roots,
            },
            cx,
        );
    }

    pub fn paths_for(&self, ids: &[i64]) -> Result<Vec<PathBuf>, String> {
        let Some(conn) = &self.conn else {
            return Ok(Vec::new());
        };
        store::paths_for(conn, ids)
            .map(|paths| paths.into_iter().map(Into::into).collect())
            .map_err(|e| e.to_string())
    }

    pub fn names_for(&self, ids: &[i64]) -> Vec<(String, String)> {
        self.conn
            .as_ref()
            .and_then(|conn| store::names_for(conn, ids).ok())
            .unwrap_or_default()
    }

    pub fn local_copies(&self, names: &[(&str, &str)]) -> Vec<Option<LocalCopy>> {
        let Some(projection) = self.projection() else {
            return vec![None; names.len()];
        };

        let rows = projection.find_locals(names);
        let ids: Vec<i64> = rows
            .iter()
            .flatten()
            .map(|&row| projection.db_id[row as usize])
            .collect();
        let paths = self
            .conn
            .as_ref()
            .and_then(|conn| store::paths_by_id(conn, &ids).ok())
            .unwrap_or_default();

        rows.into_iter()
            .map(|row| {
                let track_id = projection.db_id[row? as usize];
                Some(LocalCopy {
                    track_id,
                    path: paths.get(&track_id)?.into(),
                })
            })
            .collect()
    }

    pub fn keys_for(&self, ids: &[i64]) -> Result<Vec<TrackKey>, String> {
        let Some(conn) = &self.conn else {
            return Ok(Vec::new());
        };
        keys_from(conn, ids, false, |id| self.sub_for_id(id))
    }

    pub fn queue_keys_for(&self, ids: &[i64]) -> Result<Vec<TrackKey>, String> {
        let Some(conn) = &self.conn else {
            return Ok(Vec::new());
        };
        keys_from(conn, ids, true, |id| self.sub_for_id(id))
    }

    pub fn locators_for(&self, ids: &[i64]) -> Result<Vec<Locator>, String> {
        let Some(conn) = &self.conn else {
            return Ok(Vec::new());
        };

        let mut out = Vec::with_capacity(ids.len());
        for &id in ids {
            let Some(mut locator) = store::locators_for(conn, &[id])
                .map_err(|e| e.to_string())?
                .pop()
            else {
                continue;
            };

            if let Locator::Remote(remote) = &mut locator {
                let source = store::key_for_id(conn, id)
                    .ok()
                    .flatten()
                    .map(|key| key.source)
                    .unwrap_or_else(rox_library::cue::local);

                sources_registry::authorize(&source, remote);
            }

            out.push(locator);
        }

        Ok(out)
    }

    pub fn sub_for_id(&self, id: i64) -> u16 {
        let (Some(projection), Some(&row)) = (&self.projection, self.row_by_id.get(&id)) else {
            return 0;
        };
        projection.sub.get(row as usize).copied().unwrap_or(0)
    }

    /// Every track on the album this one is on, as the album grid groups them.
    pub fn album_ids(&self, id: i64) -> Vec<i64> {
        let (Some(projection), Some(&row)) = (&self.projection, self.row_by_id.get(&id)) else {
            return Vec::new();
        };
        let Some(units) = self.units(Cut::Album) else {
            return Vec::new();
        };

        (0..units.len() as u32)
            .map(|unit| units.rows(unit))
            .find(|rows| rows.contains(&row))
            .unwrap_or_default()
            .iter()
            .map(|&row| projection.db_id[row as usize])
            .collect()
    }

    /// The rows of the album by the album artist `artist` called `title`, in disc and track
    /// order: what the album grid's tile holds. Empty when the library has no such album.
    pub fn album_rows(&self, artist: &str, title: &str) -> Vec<u32> {
        let (Some(projection), Some(units)) = (&self.projection, self.units(Cut::Album)) else {
            return Vec::new();
        };

        units
            .album(projection, artist, title)
            .map(|unit| units.rows(unit).to_vec())
            .unwrap_or_default()
    }

    /// The rows filed under the album artist `name`. A name no album is filed under is looked
    /// up among the tracks' own artists.
    pub fn artist_rows(&self, name: &str) -> Vec<u32> {
        let Some(projection) = &self.projection else {
            return Vec::new();
        };

        [Cut::Artist, Cut::TrackArtist]
            .into_iter()
            .find_map(|cut| {
                let units = self.units(cut)?;
                let unit = units.artist(projection, name)?;
                Some(units.rows(unit).to_vec())
            })
            .unwrap_or_default()
    }

    /// The tracks tagged with the genre `name`, in the library's order.
    pub fn genre_rows(&self, name: &str) -> Vec<u32> {
        let Some(projection) = &self.projection else {
            return Vec::new();
        };
        let tags = projection.tags_holding(name);

        self.order
            .iter()
            .copied()
            .filter(|&row| tags[projection.genre[row as usize] as usize])
            .collect()
    }

    /// The genres all of `ids` have, in the order the first one's tag names them. Empty when one
    /// of them isn't a track the library lists.
    pub fn shared_genres(&self, ids: &[i64]) -> Vec<String> {
        let Some((projection, rows)) = self.listed_rows(ids) else {
            return Vec::new();
        };
        let Some(&first) = rows.first() else {
            return Vec::new();
        };

        let tag = |sym: u32| &projection.genres.strings[sym as usize];
        let tags: HashSet<u32> = rows
            .iter()
            .map(|&row| projection.genre[row as usize])
            .collect();
        let mut shared: Vec<String> = Vec::new();
        for part in rox_library::genre::split(tag(projection.genre[first as usize])) {
            let Some(name) = projection.genre_named(part) else {
                continue;
            };
            let all = tags
                .iter()
                .all(|&sym| rox_library::genre::has(tag(sym), name, projection.fold));
            if all && !shared.iter().any(|held| held == name) {
                shared.push(name.to_string());
            }
        }

        shared
    }

    /// The album all of `ids` are on, as its album artist and its title. `None` when they're on
    /// several or on none, or when one of them isn't a track the library lists.
    pub fn shared_album(&self, ids: &[i64]) -> Option<(String, String)> {
        let (projection, rows) = self.listed_rows(ids)?;
        let artist = shared(&rows, &projection.album_artist)?;
        let title = shared(&rows, &projection.album)?;

        let title = &projection.albums.strings[title as usize];
        let artist = &projection.album_artists.strings[artist as usize];
        (!title.is_empty()).then(|| (artist.clone(), title.clone()))
    }

    /// The artists all of `ids` are by: their album artists, or their own where the album artist
    /// is missing, differs, or only says it's a compilation. Empty when they share none.
    pub fn shared_artists(&self, ids: &[i64]) -> Vec<String> {
        let Some((projection, rows)) = self.listed_rows(ids) else {
            return Vec::new();
        };
        let album_artists =
            shared_names(&rows, &projection.album_artist, &projection.album_artists);
        let compiled = matches!(album_artists.as_slice(), [name] if name.eq_ignore_ascii_case(VARIOUS_ARTISTS));
        if !album_artists.is_empty() && !compiled {
            return album_artists;
        }

        match shared_names(&rows, &projection.artist, &projection.artists) {
            artists if artists.is_empty() => album_artists,
            artists => artists,
        }
    }

    /// The first of `shared_artists`.
    pub fn shared_artist(&self, ids: &[i64]) -> Option<String> {
        self.shared_artists(ids).into_iter().next()
    }

    fn listed_rows(&self, ids: &[i64]) -> Option<(&Projection, Vec<u32>)> {
        let projection = self.projection.as_deref()?;
        let rows = ids
            .iter()
            .map(|id| {
                let &row = self.row_by_id.get(id)?;
                projection.is_browsable(row).then_some(row)
            })
            .collect::<Option<Vec<u32>>>()?;

        Some((projection, rows))
    }

    pub fn local_ids(&self, ids: &[i64]) -> Vec<i64> {
        let Some(projection) = &self.projection else {
            return ids.to_vec();
        };

        ids.iter()
            .copied()
            .filter(|id| {
                let Some(&row) = self.row_by_id.get(id) else {
                    return !self.is_unknown(*id);
                };

                projection.source.get(row as usize).is_none_or(|&sym| {
                    projection.sources.strings[sym as usize] == rox_library::cue::LOCAL
                })
            })
            .collect()
    }

    /// Drops the ids the projection knows are local, radio or Subsonic rows. What's left is the
    /// plugin rows and anything only the database can answer for.
    pub fn plugin_ids(&self, ids: &[i64]) -> Vec<i64> {
        ids.iter()
            .copied()
            .filter(|&id| {
                !matches!(
                    self.known_origin(id),
                    Some(Origin::Local | Origin::Radio | Origin::Subsonic)
                )
            })
            .collect()
    }

    /// Whether the projection knows one of these is a plugin row.
    pub fn any_plugin(&self, ids: &[i64]) -> bool {
        ids.iter()
            .any(|&id| self.known_origin(id) == Some(Origin::Plugin))
    }

    fn known_origin(&self, id: i64) -> Option<Origin> {
        let projection = self.projection.as_ref()?;
        let &row = self.row_by_id.get(&id)?;
        let &sym = projection.source.get(row as usize)?;
        Some(Origin::of(&projection.sources.strings[sym as usize]))
    }

    pub fn is_unknown(&self, id: i64) -> bool {
        self.conn
            .as_ref()
            .and_then(|conn| store::key_for_id(conn, id).ok().flatten())
            .is_some_and(|key| &*key.source == unknown::SOURCE)
    }

    pub fn sort_names_for_id(&self, id: i64) -> SortNames {
        let (Some(projection), Some(&row)) = (&self.projection, self.row_by_id.get(&id)) else {
            return SortNames::default();
        };
        if projection.db_id.get(row as usize) != Some(&id) {
            return SortNames::default();
        }
        let v = projection.resolve(row);
        SortNames {
            title: v.title_sort.to_string(),
            artist: v.artist_sort.to_string(),
            album: v.album_sort.to_string(),
        }
    }

    /// The MusicBrainz artist ids in a track's tags, empty when it has none.
    pub fn artist_ids(&self, id: i64) -> String {
        self.conn
            .as_ref()
            .and_then(|conn| store::artist_ids(conn, id).ok())
            .unwrap_or_default()
    }

    pub fn meta_for_key(&self, key: &TrackKey) -> Option<store::TrackMeta> {
        self.resolve_key(key).map(|(_, meta)| meta)
    }

    /// Whether the library still holds `id`, browsable or not.
    pub fn has_row(&self, id: i64) -> bool {
        self.projection.as_ref().is_some_and(|projection| {
            self.row_by_id
                .get(&id)
                .is_some_and(|&row| projection.db_id.get(row as usize) == Some(&id))
        })
    }

    pub fn in_library(&self, id: i64) -> bool {
        let (Some(projection), Some(&row)) = (&self.projection, self.row_by_id.get(&id)) else {
            return false;
        };

        projection.is_browsable(row)
    }

    pub fn is_saved(&self, id: i64) -> bool {
        let (Some(projection), Some(&row)) = (&self.projection, self.row_by_id.get(&id)) else {
            return false;
        };

        projection.is_saved(row)
    }

    pub fn tempo_for_key(&self, key: &TrackKey) -> Option<f32> {
        let conn = self.conn.as_ref()?;
        store::tempo_for_key(conn, &key.source, key.path.to_str()?, key.sub)
            .ok()
            .flatten()
    }

    pub fn id_for_key(&self, key: &TrackKey) -> Option<i64> {
        let conn = self.conn.as_ref()?;
        store::queue_meta_for_key(conn, &key.source, key.path.to_str()?, key.sub)
            .ok()?
            .id
    }

    pub fn resolve_key(&self, key: &TrackKey) -> Option<(i64, store::TrackMeta)> {
        let conn = self.conn.as_ref()?;
        let path = key.path.to_str()?;
        let id = store::queue_meta_for_key(conn, &key.source, path, key.sub)
            .ok()?
            .id;
        if let Some(id) = id
            && let (Some(projection), Some(&row)) = (&self.projection, self.row_by_id.get(&id))
            && projection.db_id.get(row as usize) == Some(&id)
        {
            return Some((id, meta_from_row(&projection.resolve(row))));
        }

        (key.sub == 0)
            .then(|| {
                store::meta_row_for_path(conn, &key.source, path)
                    .ok()
                    .flatten()
            })
            .flatten()
    }

    /// `resolve_key` for a track whose id was known when it was queued, without a read of the
    /// database while the library still holds it.
    pub fn resolve_queued(
        &self,
        id: Option<i64>,
        key: &TrackKey,
    ) -> Option<(i64, store::TrackMeta)> {
        let Some(id) = id.filter(|&id| self.has_row(id)) else {
            return self.resolve_key(key);
        };

        let row = self.row_of(id)?;
        let projection = self.projection.as_ref()?;
        Some((id, meta_from_row(&projection.resolve(row))))
    }

    pub fn stored_row(&self, key: &TrackKey) -> Option<track_row::StoredTrack> {
        track_row::by_key(self.conn.as_ref()?, key).ok().flatten()
    }

    pub fn recent_listens(&self, since: i64, until: i64, limit: usize) -> Vec<listens::TrackPlays> {
        self.listen_query(|conn| listens::recent(conn, since, until, limit))
    }

    pub fn recent_page(
        &self,
        after: listens::Cursor,
        limit: usize,
        keep: impl FnMut(&listens::TrackPlays) -> bool,
    ) -> (Vec<listens::TrackPlays>, Option<listens::Cursor>) {
        self.conn
            .as_ref()
            .and_then(|conn| listens::recent_page(conn, after, limit, keep).ok())
            .unwrap_or_default()
    }

    pub fn listen_summary(&self, id: i64, since: i64) -> Option<listens::TrackSummary> {
        self.conn
            .as_ref()
            .and_then(|conn| listens::track_summary(conn, id, since).ok().flatten())
    }

    pub fn most_played(&self, limit: usize) -> Vec<listens::TrackPlays> {
        self.listen_query(|conn| listens::most_played(conn, limit))
    }

    pub fn top_tracks(&self, since: i64, until: i64, limit: usize) -> Vec<listens::TrackPlays> {
        self.listen_query(|conn| listens::top_tracks(conn, since, until, limit))
    }

    pub fn listen_rollup(
        &self,
        by: listens::Rollup,
        since: i64,
        until: i64,
        limit: usize,
    ) -> Vec<listens::NamePlays> {
        let fold = rox_core::settings::fold_case();
        self.listen_query(|conn| listens::rollup(conn, by, since, until, limit, fold))
    }

    pub fn listens_since(&self, since: i64) -> u64 {
        self.listens_between(since, i64::MAX)
    }

    pub fn listens_between(&self, since: i64, until: i64) -> u64 {
        self.conn
            .as_ref()
            .and_then(|conn| listens::count_between(conn, since, until).ok())
            .unwrap_or_default()
    }

    pub fn listens_tally(&self) -> listens::Tally {
        self.conn
            .as_ref()
            .and_then(|conn| listens::tally(conn).ok())
            .unwrap_or_default()
    }

    pub fn first_listen(&self) -> Option<i64> {
        self.conn
            .as_ref()
            .and_then(|conn| listens::earliest(conn).ok())
            .flatten()
    }

    pub fn listen_histogram(&self, edges: &[i64], until: i64) -> Vec<u64> {
        self.listen_query(|conn| listens::histogram(conn, edges, until))
    }

    pub fn ids_for_rollup(&self, by: listens::Rollup, name: &str, limit: usize) -> Vec<i64> {
        let fold = rox_core::settings::fold_case();
        let streams = crate::sources::streams();

        self.listen_query(|conn| {
            let found = listens::tracks_for_name(conn, by, name, limit, fold, &streams)?;
            Ok(found.map(|tracks| tracks.ids).unwrap_or_default())
        })
    }

    /// The local tracks released in a decade, 1990 for the 1990s.
    pub fn ids_for_decade(&self, decade: i32, limit: usize) -> Vec<i64> {
        self.listen_query(|conn| listens::ids_for_decade(conn, decade, limit))
    }

    pub fn ids_never_played(&self) -> Vec<i64> {
        self.listen_query(rox_library::listen_reach::never_played)
    }

    pub fn ids_played_once(&self) -> Vec<i64> {
        self.listen_query(rox_library::listen_reach::played_once)
    }

    /// The albums heard before `cutoff` and not since, by name.
    pub fn quiet_albums(&self, cutoff: i64) -> Vec<String> {
        self.listen_query(|conn| rox_library::listen_reach::quiet_albums(conn, cutoff))
    }

    fn listen_query<T>(
        &self,
        query: impl FnOnce(&Connection) -> rusqlite::Result<Vec<T>>,
    ) -> Vec<T> {
        self.conn
            .as_ref()
            .and_then(|conn| query(conn).ok())
            .unwrap_or_default()
    }

    /// A switched-off or missing plugin's playlists are hidden, as its tracks are.
    pub fn playlists(&self) -> Vec<playlists::Playlist> {
        let Some(listed) = self
            .conn
            .as_ref()
            .and_then(|conn| playlists::list(conn).ok())
        else {
            return Vec::new();
        };
        listed
            .into_iter()
            .filter(|playlist| {
                !playlist
                    .source
                    .as_deref()
                    .is_some_and(crate::plugins::hides)
            })
            .collect()
    }

    pub fn playlist_folders(&self) -> Folders {
        self.conn
            .as_ref()
            .and_then(|conn| playlist_folders::load(conn).ok())
            .unwrap_or_default()
    }

    pub fn playlist_tracks(&self, id: i64) -> Vec<playlists::PlaylistTrack> {
        self.conn
            .as_ref()
            .and_then(|conn| playlists::tracks(conn, id).ok())
            .unwrap_or_default()
    }

    pub fn playlist_ids(&self, id: i64) -> Vec<i64> {
        match self.playlist_stored(id) {
            playlists::Stored::Readable(def) => return self.smart_ids(&def),
            playlists::Stored::Newer(_) | playlists::Stored::Damaged(_) => return Vec::new(),
            playlists::Stored::Absent => {}
        }

        self.conn
            .as_ref()
            .and_then(|conn| playlists::ids(conn, id).ok())
            .unwrap_or_default()
    }

    pub fn playlist_export_rows(&self, id: i64) -> Vec<playlists::ExportTrack> {
        let Some(conn) = &self.conn else {
            return Vec::new();
        };
        let Some(projection) = &self.projection else {
            return playlists::export_rows(conn, id).unwrap_or_default();
        };

        let ids = self.playlist_ids(id);
        ids.iter()
            .filter_map(|&track_id| {
                let &row = self.row_by_id.get(&track_id)?;
                if projection.db_id.get(row as usize) != Some(&track_id) {
                    return None;
                }
                let view = projection.resolve(row);
                let path = store::paths_for(conn, &[track_id]).ok()?.pop()?;
                let key = TrackKey {
                    source: rox_library::cue::source_id(view.source),
                    path: PathBuf::from(path),
                    sub: view.sub,
                };
                Some(playlists::ExportTrack {
                    path: key.to_fragment(),
                    title: view.title.to_string(),
                    artist: view.artist.to_string(),
                    duration_secs: (view.duration_ms as i64 + 500) / 1000,
                })
            })
            .collect()
    }

    pub fn playlist_definition(&self, id: i64) -> Option<playlists::SmartDef> {
        self.conn
            .as_ref()
            .and_then(|conn| playlists::definition(conn, id).ok())
            .flatten()
    }

    pub fn playlist_stored(&self, id: i64) -> playlists::Stored {
        self.conn
            .as_ref()
            .and_then(|conn| playlists::stored(conn, id).ok())
            .unwrap_or(playlists::Stored::Absent)
    }

    pub fn smart_ids(&self, def: &playlists::SmartDef) -> Vec<i64> {
        match &self.projection {
            Some(projection) => def.ids(projection, self.order.clone()),
            None => Vec::new(),
        }
    }

    pub fn smart_rows(&self, def: &playlists::SmartDef) -> Vec<u32> {
        match &self.projection {
            Some(projection) => def.rows(projection, self.order.clone()),
            None => Vec::new(),
        }
    }

    /// `paths` keeps what earlier calls read: a path only changes under a reload, which ends in
    /// Updated, so a caller that clears it there reads each member's path once. A fresh read is
    /// 7.4 ms per 5,000 members.
    pub fn smart_tracks(
        &self,
        def: &playlists::SmartDef,
        paths: &mut HashMap<i64, String>,
    ) -> Vec<playlists::PlaylistTrack> {
        let Some(projection) = &self.projection else {
            return Vec::new();
        };
        let ids = self.smart_ids(def);

        let missing: Vec<i64> = ids
            .iter()
            .copied()
            .filter(|id| !paths.contains_key(id))
            .collect();
        if !missing.is_empty()
            && let Some(read) = self
                .conn
                .as_ref()
                .and_then(|conn| store::paths_by_id(conn, &missing).ok())
        {
            paths.extend(read);
        }

        ids.iter()
            .filter_map(|&track_id| {
                let &row = self.row_by_id.get(&track_id)?;
                if projection.db_id.get(row as usize) != Some(&track_id) {
                    return None;
                }
                let view = projection.resolve(row);
                let path = paths.get(&track_id).cloned().unwrap_or_default();
                Some(playlists::PlaylistTrack {
                    member_id: 0,
                    track_id,
                    title: view.title.to_string(),
                    artist: view.artist.to_string(),
                    album: view.album.to_string(),
                    album_artist: view.album_artist.to_string(),
                    year: view.year,
                    genre: view.genre.to_string(),
                    duration_ms: view.duration_ms,
                    codec: view.codec.to_string(),
                    bitrate_kbps: view.bitrate_kbps,
                    sample_rate_hz: view.sample_rate_hz,
                    bit_depth: view.bit_depth,
                    rating: view.rating,
                    path,
                    source: view.source.to_string(),
                })
            })
            .collect()
    }

    pub fn favourite_ids(&self) -> HashSet<i64> {
        self.conn
            .as_ref()
            .and_then(|conn| playlists::favourite_track_ids(conn).ok())
            .map(|ids| ids.into_iter().collect())
            .unwrap_or_default()
    }

    pub fn is_favourite(&self, track_id: i64) -> bool {
        self.conn
            .as_ref()
            .and_then(|conn| playlists::is_favourite(conn, track_id).ok())
            .unwrap_or(false)
    }

    pub fn set_favourites(&mut self, track_ids: &[i64], on: bool, cx: &mut Context<Self>) {
        let Some(conn) = self.conn.as_mut() else {
            return;
        };
        if track_ids.is_empty() {
            return;
        }

        match playlists::set_favourites(conn, track_ids, on, now_secs()) {
            Ok(()) => cx.emit(LibraryEvent::PlaylistsChanged),
            Err(e) => {
                let count = track_ids.len();
                self.write_failed(Failed::Favourite { count }, &e, cx);
            }
        }
    }

    pub fn bookmarks_for(&self, key: &TrackKey) -> Vec<Bookmark> {
        let Some(conn) = &self.conn else {
            return Vec::new();
        };
        let Some(id) = self.id_for_key(key) else {
            return Vec::new();
        };
        bookmarks::for_track(conn, id).unwrap_or_default()
    }

    pub fn all_bookmarks(&self) -> Vec<BookmarkRow> {
        let Some(conn) = &self.conn else {
            return Vec::new();
        };
        bookmarks::all(conn).unwrap_or_default()
    }

    pub fn bookmark(&self, id: i64) -> Option<Bookmark> {
        let conn = self.conn.as_ref()?;
        bookmarks::get(conn, id).ok().flatten()
    }

    pub fn add_bookmark(
        &mut self,
        key: &TrackKey,
        position_ms: u32,
        name: &str,
        color: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Option<i64> {
        let track_id = self.id_for_key(key)?;
        let conn = self.conn.as_ref()?;
        match bookmarks::add(conn, track_id, &key.to_fragment(), position_ms, name, color) {
            Ok(id) => {
                cx.emit(LibraryEvent::BookmarksChanged);
                Some(id)
            }
            Err(e) => {
                self.write_failed(Failed::BookmarkSave, &e, cx);
                None
            }
        }
    }

    pub fn rename_bookmark(&mut self, id: i64, name: &str, cx: &mut Context<Self>) {
        let Some(conn) = &self.conn else { return };
        match bookmarks::rename(conn, id, name) {
            Ok(_) => cx.emit(LibraryEvent::BookmarksChanged),
            Err(e) => self.write_failed(Failed::BookmarkSave, &e, cx),
        }
    }

    pub fn set_bookmark_color(&mut self, id: i64, color: Option<&str>, cx: &mut Context<Self>) {
        let Some(conn) = &self.conn else { return };
        match bookmarks::set_color(conn, id, color) {
            Ok(_) => cx.emit(LibraryEvent::BookmarksChanged),
            Err(e) => self.write_failed(Failed::BookmarkSave, &e, cx),
        }
    }

    pub fn move_bookmark(&mut self, id: i64, position_ms: u32, cx: &mut Context<Self>) {
        let Some(conn) = &self.conn else { return };
        match bookmarks::set_position(conn, id, position_ms) {
            Ok(_) => cx.emit(LibraryEvent::BookmarksChanged),
            Err(e) => self.write_failed(Failed::BookmarkSave, &e, cx),
        }
    }

    pub fn bookmark_count_for(&self, track_ids: &[i64]) -> u64 {
        let Some(conn) = &self.conn else { return 0 };
        bookmarks::count_for_tracks(conn, track_ids).unwrap_or(0)
    }

    pub fn remove_track_bookmarks(&mut self, track_ids: &[i64], cx: &mut Context<Self>) {
        let Some(conn) = &self.conn else { return };
        match bookmarks::remove_for_tracks(conn, track_ids) {
            Ok(0) => {}
            Ok(_) => cx.emit(LibraryEvent::BookmarksChanged),
            Err(e) => {
                let count = self.bookmark_count_for(track_ids) as usize;
                self.write_failed(Failed::BookmarkRemove { count }, &e, cx);
            }
        }
    }

    pub fn remove_bookmark(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(conn) = &self.conn else { return };
        match bookmarks::remove(conn, id) {
            Ok(_) => cx.emit(LibraryEvent::BookmarksChanged),
            Err(e) => self.write_failed(Failed::BookmarkRemove { count: 1 }, &e, cx),
        }
    }

    pub fn create_playlist(&mut self, name: &str, cx: &mut Context<Self>) -> Option<i64> {
        let conn = self.conn.as_ref()?;
        match playlists::create(conn, name, now_secs()) {
            Ok(id) => {
                cx.emit(LibraryEvent::PlaylistsChanged);
                Some(id)
            }
            Err(e) => {
                self.write_failed(Failed::PlaylistCreate { name }, &e, cx);
                None
            }
        }
    }

    pub fn create_smart_playlist(
        &mut self,
        name: &str,
        def: &playlists::SmartDef,
        folder: Option<i64>,
        cx: &mut Context<Self>,
    ) -> Option<i64> {
        let conn = self.conn.as_ref()?;
        match playlists::create_smart(conn, name, def, now_secs()) {
            Ok(id) => {
                cx.emit(LibraryEvent::PlaylistsChanged);
                self.file_new_playlist(id, folder, cx);
                Some(id)
            }
            Err(e) => {
                self.write_failed(Failed::PlaylistCreate { name }, &e, cx);
                None
            }
        }
    }

    pub fn set_playlist_definition(
        &mut self,
        id: i64,
        def: &playlists::SmartDef,
        cx: &mut Context<Self>,
    ) {
        // A service's playlist holds what its service says, never a query.
        if self.playlist_source(id).is_some() {
            return;
        }

        let Some(conn) = &self.conn else { return };
        match playlists::set_definition(conn, id, def, now_secs()) {
            Ok(_) => cx.emit(LibraryEvent::PlaylistsChanged),
            Err(e) => self.write_failed(Failed::PlaylistRules, &e, cx),
        }
    }

    pub fn rename_playlist(&mut self, id: i64, name: &str, cx: &mut Context<Self>) {
        if let Some(why) = self.playlist_edit_refused(id, MirrorEdit::Rename) {
            self.refuse_playlist(why, cx);
            return;
        }

        let _hold = match self.hold_mirrors([id]) {
            Ok(hold) => hold,
            Err(e) => {
                self.write_failed(Failed::PlaylistRename { name }, &e, cx);
                return;
            }
        };
        let Some(conn) = &self.conn else { return };
        let was = playlist_undo::name(conn, id).ok().flatten();
        if let Err(e) = playlists::rename(conn, id, name, now_secs()) {
            self.write_failed(Failed::PlaylistRename { name }, &e, cx);
            return;
        }

        if let Some(was) = was.filter(|was| was != name) {
            self.record_playlists(vec![Change::Rename {
                playlist_id: id,
                name: was,
            }]);
            self.send_playlist(id, MirrorEdit::Rename, cx);
        }
        cx.emit(LibraryEvent::PlaylistsChanged);
    }

    pub fn delete_playlist(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(why) = self.playlist_edit_refused(id, MirrorEdit::Delete) {
            self.refuse_playlist(why, cx);
            return;
        }

        // Read before the row goes: the delete is sent once it's gone from rox.
        let mirrored = self.playlist_source(id).map(|source| {
            let remote = self.conn.as_ref().and_then(|conn| {
                rox_library::source_playlists::remote(conn, id)
                    .ok()
                    .flatten()
            });
            let name = self
                .conn
                .as_ref()
                .and_then(|conn| playlist_undo::name(conn, id).ok().flatten())
                .unwrap_or_default();
            (source, remote, name)
        });

        // Named as being deleted before the row goes, so no refresh makes it again meanwhile.
        if let Some((source, remote, _)) = &mirrored {
            crate::plugin_playlists::deleting(source, id, remote.clone());
        }

        let Some(conn) = self.conn.as_mut() else {
            return;
        };
        if let Err(e) = playlists::delete(conn, id) {
            if let Some((source, remote, _)) = &mirrored {
                crate::plugin_playlists::not_deleting(source, id, remote.as_deref());
            }
            self.write_failed(Failed::PlaylistDelete, &e, cx);
            return;
        }

        self.playlist_undo.retain(|step| !step.names(id));
        cx.emit(LibraryEvent::PlaylistsChanged);

        if let Some((source, remote, name)) = mirrored {
            let edit = crate::plugin_playlists::Edit::Delete;
            let (library, db_path) = (cx.entity(), self.db_path());
            crate::plugin_playlists::push(library, db_path, &source, id, remote, &name, edit, cx);
        }
    }

    pub fn create_playlist_folder(
        &mut self,
        name: &str,
        parent: Option<i64>,
        cx: &mut Context<Self>,
    ) -> Option<i64> {
        let conn = self.conn.as_ref()?;
        match playlist_folders::create(conn, name, parent, now_secs()) {
            Ok(id) => {
                cx.emit(LibraryEvent::PlaylistsChanged);
                Some(id)
            }

            Err(e) => {
                self.write_failed(Failed::FolderCreate { name }, &e, cx);
                None
            }
        }
    }

    pub fn rename_playlist_folder(&mut self, id: i64, name: &str, cx: &mut Context<Self>) {
        let folders = self.playlist_folders();
        let Some(was) = folders.get(id).filter(|was| was.name != name) else {
            return;
        };

        let Some(conn) = &self.conn else { return };
        if let Err(e) = playlist_folders::rename(conn, id, name) {
            self.write_failed(Failed::FolderRename { name }, &e, cx);
            return;
        }

        self.record_playlists(vec![Change::RenameFolder {
            id,
            name: was.name.clone(),
        }]);
        cx.emit(LibraryEvent::PlaylistsChanged);
    }

    /// Deletes the folder. What it held moves up one level.
    pub fn delete_playlist_folder(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(conn) = &mut self.conn else { return };
        match playlist_folders::delete(conn, id) {
            Ok(Some(deleted)) => {
                self.record_playlists(vec![Change::RestoreFolder(deleted)]);
                cx.emit(LibraryEvent::PlaylistsChanged);
            }

            Ok(None) => {}

            Err(e) => self.write_failed(Failed::FolderDelete, &e, cx),
        }
    }

    /// Moves a playlist or a folder into `folder`, or to the top level. A move that can't be
    /// made, such as a folder into one under it, changes nothing.
    pub fn file_playlist_item(&mut self, item: Item, folder: Option<i64>, cx: &mut Context<Self>) {
        let was = self.playlist_folders().place(item);
        if was != folder && self.file_item(item, folder, cx) {
            self.record_playlists(vec![Change::File { item, folder: was }]);
        }
    }

    /// Files a playlist that was just made. Making one can't be undone, so its first place isn't
    /// a step: undoing that would only move the playlist out of the folder it was made in.
    pub fn file_new_playlist(&mut self, id: i64, folder: Option<i64>, cx: &mut Context<Self>) {
        if folder.is_some() {
            self.file_item(Item::Playlist(id), folder, cx);
        }
    }

    fn file_item(&mut self, item: Item, folder: Option<i64>, cx: &mut Context<Self>) -> bool {
        let Some(conn) = &mut self.conn else {
            return false;
        };
        match playlist_folders::file(conn, item, folder) {
            Ok(true) => {
                cx.emit(LibraryEvent::PlaylistsChanged);
                true
            }

            Ok(false) => false,

            Err(e) => {
                self.write_failed(Failed::FolderFile, &e, cx);
                false
            }
        }
    }

    pub fn add_to_playlist(&mut self, id: i64, track_ids: &[i64], cx: &mut Context<Self>) {
        if let Some(why) = self.playlist_refuses(id, track_ids) {
            self.refuse_playlist(why, cx);
            return;
        }

        let _hold = match self.hold_mirrors([id]) {
            Ok(hold) => hold,
            Err(e) => return self.add_failed(id, track_ids.len(), &e, cx),
        };
        let Some(conn) = self.conn.as_mut() else {
            return;
        };
        match playlists::add(conn, id, track_ids, now_secs()) {
            Ok(added) => {
                let sent = !added.is_empty();
                self.record_playlists(vec![Change::Delete(added)]);
                cx.emit(LibraryEvent::PlaylistsChanged);

                if sent {
                    self.send_sets([id], cx);
                }
            }
            Err(e) => self.add_failed(id, track_ids.len(), &e, cx),
        }
    }

    pub fn add_to_playlist_at(
        &mut self,
        id: i64,
        track_ids: &[i64],
        before: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        if let Some(why) = self.playlist_refuses(id, track_ids) {
            self.refuse_playlist(why, cx);
            return;
        }

        if let Some(before) = before
            && !self.members_current(&[], Some((id, before)))
        {
            return self.refuse_stale(cx);
        }

        let _hold = match self.hold_mirrors([id]) {
            Ok(hold) => hold,
            Err(e) => return self.add_failed(id, track_ids.len(), &e, cx),
        };
        if let Some(before) = before
            && !self.members_current(&[], Some((id, before)))
        {
            return self.refuse_stale(cx);
        }
        let Some(conn) = self.conn.as_mut() else {
            return;
        };

        let placed = playlist_undo::placements(conn, id).unwrap_or_default();
        let members = match playlists::add(conn, id, track_ids, now_secs()) {
            Ok(members) => members,
            Err(e) => {
                self.add_failed(id, track_ids.len(), &e, cx);
                return;
            }
        };
        if members.is_empty() {
            return;
        }

        // The tracks are in, at the end. A failed move leaves them there and says so.
        let place = match before {
            Some(_) => playlists::place_members(conn, id, &members, before, now_secs()),
            None => Ok(()),
        };

        self.record_playlists(vec![Change::Delete(members), Change::Place(placed)]);
        cx.emit(LibraryEvent::PlaylistsChanged);
        self.send_sets([id], cx);

        if let Err(e) = place {
            let name = self
                .conn
                .as_ref()
                .and_then(|conn| playlist_undo::name(conn, id).ok().flatten());
            let name = name.as_deref();
            self.write_failed(Failed::PlaylistPlace { name }, &e, cx);
        }
    }

    fn add_failed(&mut self, id: i64, count: usize, e: &rusqlite::Error, cx: &mut Context<Self>) {
        let name = self
            .conn
            .as_ref()
            .and_then(|conn| playlist_undo::name(conn, id).ok().flatten());
        let name = name.as_deref();
        self.write_failed(Failed::PlaylistAdd { count, name }, e, cx);
    }

    pub fn place_playlist_members(
        &mut self,
        playlist_id: i64,
        members: &[i64],
        before: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        let anchor = before.map(|before| (playlist_id, before));
        if !self.members_current(members, anchor) {
            return self.refuse_stale(cx);
        }

        if let Some(why) = self.playlist_move_refused(playlist_id, members) {
            self.refuse_playlist(why, cx);
            return;
        }

        let leaving = self
            .conn
            .as_ref()
            .and_then(|conn| playlist_undo::rows(conn, members).ok())
            .unwrap_or_default();
        let held = leaving.iter().map(|row| row.playlist_id);
        let _hold = match self.hold_mirrors(held.chain([playlist_id])) {
            Ok(hold) => hold,
            Err(e) => {
                self.write_failed(Failed::PlaylistMove, &e, cx);
                return;
            }
        };
        if !self.members_current(members, anchor) {
            return self.refuse_stale(cx);
        }
        let Some(conn) = self.conn.as_mut() else {
            return;
        };

        let mut ids: Vec<i64> = playlist_undo::placements(conn, playlist_id)
            .unwrap_or_default()
            .iter()
            .map(|place| place.member)
            .collect();
        let moving: Vec<i64> = members
            .iter()
            .copied()
            .filter(|member| !ids.contains(member))
            .collect();
        ids.extend(moving);
        let held = playlist_undo::rows(conn, &ids).unwrap_or_default();

        if let Err(e) = playlists::place_members(conn, playlist_id, members, before, now_secs()) {
            self.write_failed(Failed::PlaylistMove, &e, cx);
            return;
        }

        let kept: HashSet<i64> = playlist_undo::rows(conn, &ids)
            .unwrap_or_default()
            .iter()
            .map(|row| row.id)
            .collect();
        let touched: Vec<i64> = held.iter().map(|row| row.playlist_id).collect();
        let placed = held
            .iter()
            .map(|row| playlist_undo::Placement {
                member: row.id,
                playlist_id: row.playlist_id,
                position: row.position,
            })
            .collect();
        let deduped: Vec<_> = held
            .into_iter()
            .filter(|row| !kept.contains(&row.id))
            .collect();

        self.record_playlists(vec![Change::Insert(deduped), Change::Place(placed)]);
        cx.emit(LibraryEvent::PlaylistsChanged);
        self.send_sets(touched.into_iter().chain([playlist_id]), cx);
    }

    pub fn remove_playlist_members(&mut self, member_ids: &[i64], cx: &mut Context<Self>) {
        if !self.members_current(member_ids, None) {
            return self.refuse_stale(cx);
        }

        let Some(conn) = self.conn.as_mut() else {
            return;
        };

        let gone = playlist_undo::rows(conn, member_ids).unwrap_or_default();
        let touched: HashSet<i64> = gone.iter().map(|row| row.playlist_id).collect();
        let refused = touched
            .iter()
            .find_map(|&id| self.playlist_edit_refused(id, MirrorEdit::Items));
        if let Some(why) = refused {
            self.refuse_playlist(why, cx);
            return;
        }

        let count = member_ids.len();
        let _hold = match self.hold_mirrors(touched.iter().copied()) {
            Ok(hold) => hold,
            Err(e) => {
                self.write_failed(Failed::PlaylistRemove { count }, &e, cx);
                return;
            }
        };

        // A read that was writing when the check ran has committed by the time the hold's mark
        // is in, and none starts over a held playlist, so the rows stand from here.
        if !self.members_current(member_ids, None) {
            return self.refuse_stale(cx);
        }
        let Some(conn) = self.conn.as_mut() else {
            return;
        };
        if let Err(e) = playlists::remove_members(conn, member_ids, now_secs()) {
            self.write_failed(Failed::PlaylistRemove { count }, &e, cx);
            return;
        }

        self.record_playlists(vec![Change::Insert(gone)]);
        cx.emit(LibraryEvent::PlaylistsChanged);
        self.send_sets(touched, cx);
    }

    pub fn undo_playlists(&mut self, cx: &mut Context<Self>) -> bool {
        self.step_playlists(true, cx)
    }

    pub fn redo_playlists(&mut self, cx: &mut Context<Self>) -> bool {
        self.step_playlists(false, cx)
    }

    fn step_playlists(&mut self, back: bool, cx: &mut Context<Self>) -> bool {
        if self.conn.is_none() {
            return false;
        }

        loop {
            let step = match back {
                true => self.playlist_undo.take_undo(),
                false => self.playlist_undo.take_redo(),
            };
            let Some(taken) = step else {
                return false;
            };

            // Held before the steps a read rewrote are dropped: a read that writes after this
            // leaves the held mirrors alone, and one that wrote before has named them.
            let _hold = match self.hold_step(&taken) {
                Ok(hold) => hold,
                Err(e) => {
                    let failed = match back {
                        true => {
                            self.playlist_undo.restore_undo(taken);
                            Failed::PlaylistUndo
                        }
                        false => {
                            self.playlist_undo.restore_redo(taken);
                            Failed::PlaylistRedo
                        }
                    };
                    self.write_failed(failed, &e, cx);
                    return false;
                }
            };
            if self.forget_rewritten_with(&taken) {
                continue;
            }

            let PlaylistStep { step, mirrors } = taken;
            let again = |step| PlaylistStep {
                step,
                mirrors: mirrors.clone(),
            };

            if let Some(why) = self.step_refused(&step) {
                match back {
                    true => self.playlist_undo.restore_undo(again(step)),
                    false => self.playlist_undo.restore_redo(again(step)),
                }
                self.refuse_playlist(why, cx);
                return false;
            }
            let Some(conn) = self.conn.as_mut() else {
                return false;
            };

            // A step with nothing left to act on gives way to the next older one. A failed one
            // goes back on its stack for the next press to try again.
            let reverse = match playlist_undo::apply(conn, &step, now_secs()) {
                Ok(Some(reverse)) => reverse,
                Ok(None) => continue,
                Err(e) => {
                    match back {
                        true => self.playlist_undo.restore_undo(again(step)),
                        false => self.playlist_undo.restore_redo(again(step)),
                    }
                    let failed = match back {
                        true => Failed::PlaylistUndo,
                        false => Failed::PlaylistRedo,
                    };
                    self.write_failed(failed, &e, cx);
                    return false;
                }
            };

            self.send_step(&step, &reverse, cx);
            match back {
                true => self.playlist_undo.undone(again(reverse)),
                false => self.playlist_undo.redone(again(reverse)),
            }
            cx.emit(LibraryEvent::PlaylistsChanged);
            return true;
        }
    }

    fn record_playlists(&mut self, changes: Vec<Change>) {
        let changes: Vec<Change> = changes
            .into_iter()
            .filter(|change| match change {
                Change::Insert(rows) => !rows.is_empty(),
                Change::Delete(ids) => !ids.is_empty(),
                Change::Place(places) => !places.is_empty(),

                Change::Rename { .. }
                | Change::File { .. }
                | Change::RenameFolder { .. }
                | Change::DeleteFolder(_)
                | Change::RestoreFolder(_) => true,
            })
            .collect();
        if changes.is_empty() {
            return;
        }

        // A read that wrote before this edit was made can't have touched its rows, so what it
        // named goes before the step is kept.
        self.forget_rewritten();

        let step = playlist_undo::Step::new(changes);
        let mirrors = self.step_mirrors(&step);
        self.playlist_undo.record(
            PlaylistStep { step, mirrors },
            None,
            std::time::Instant::now(),
        );
    }

    pub fn import_playlist(
        &mut self,
        name: &str,
        base_dir: &Path,
        entries: &[String],
        cx: &mut Context<Self>,
    ) -> Option<i64> {
        let conn = self.conn.as_mut()?;
        let ids: Vec<i64> = entries
            .iter()
            .filter_map(|entry| resolve_m3u_entry(conn, base_dir, entry))
            .collect();
        let id = match playlists::create(conn, name, now_secs()) {
            Ok(id) => id,
            Err(e) => {
                self.write_failed(Failed::PlaylistImport { name }, &e, cx);
                return None;
            }
        };
        let filled = match ids.is_empty() {
            true => Ok(Vec::new()),
            false => playlists::add(conn, id, &ids, now_secs()),
        };

        // The playlist exists either way, so the panel hears of it.
        cx.emit(LibraryEvent::PlaylistsChanged);
        if let Err(e) = filled {
            self.write_failed(Failed::PlaylistImport { name }, &e, cx);
            return None;
        }
        Some(id)
    }

    pub fn apply_edit(
        &mut self,
        key: &TrackKey,
        changes: &[writer::Change],
        cx: &mut Context<Self>,
    ) {
        self.note_self_write([key.path.clone()]);
        if let Some((id, conn)) = self.id_for_key(key).zip(self.conn.as_ref())
            && let Err(e) = store::apply_changes(conn, id, changes)
        {
            self.write_failed(Failed::RecordEdit, &e, cx);
        }
        self.reload(Refresh::Reindex(vec![key.path.clone()]), cx);
    }

    pub fn apply_edits(&mut self, edits: &[writer::Edit], subs: &[u16], cx: &mut Context<Self>) {
        for (i, edit) in edits.iter().enumerate() {
            let key = TrackKey {
                source: rox_library::cue::local(),
                path: edit.path.clone(),
                sub: subs.get(i).copied().unwrap_or(0),
            };
            let Some(id) = self.id_for_key(&key) else {
                continue;
            };
            let Some(conn) = &self.conn else { return };
            if let Err(e) = store::apply_changes(conn, id, &edit.changes) {
                self.write_failed(Failed::RecordEdit, &e, cx);
            }
        }
        let paths: Vec<PathBuf> = edits.iter().map(|edit| edit.path.clone()).collect();
        self.settle_self_writes(&paths);
        self.reload(Refresh::Reindex(paths), cx);
    }

    pub fn remove_files(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        self.reload(Refresh::Prune(paths), cx);
    }

    pub fn rename_files(&mut self, moves: Vec<(PathBuf, PathBuf)>, cx: &mut Context<Self>) {
        if moves.is_empty() {
            return;
        }
        let mut failure = None;
        if let Some(conn) = self.conn.as_mut() {
            for (from, to) in &moves {
                if let Err(e) = store::rename_within(conn, from, to) {
                    failure = Some(e);
                    break;
                }
            }
            if failure.is_none()
                && let Err(e) = playlists::reattach(conn)
                    .and_then(|_| listens::reattach(conn))
                    .and_then(|_| bookmarks::reattach(conn))
            {
                failure = Some(e);
            }
        }
        if let Some(e) = failure {
            self.write_failed(Failed::RecordRename, &e, cx);
        }
        let paths: Vec<PathBuf> = moves.into_iter().map(|(_, to)| to).collect();
        self.reload(Refresh::Reindex(paths), cx);
    }

    pub fn rate(&mut self, id: i64, rating: u8, cx: &mut Context<Self>) {
        let Some(conn) = &self.conn else { return };

        if self.is_unknown(id) {
            return;
        }

        let group = links::members(conn, id).unwrap_or_else(|_| vec![id]);
        let sent = self.sent_to_plugins(&group, rating);

        if !self.write_rating(&group, rating, cx) {
            return;
        }
        cx.emit(LibraryEvent::Rated);
        cx.notify();

        crate::plugin_ratings::push(cx.entity(), sent, rating, cx);
    }

    fn write_rating(&mut self, group: &[i64], rating: u8, cx: &mut Context<Self>) -> bool {
        let Some(conn) = &self.conn else { return false };

        for &id in group {
            if let Err(e) = store::set_rating(conn, id, rating) {
                self.write_failed(Failed::Rate, &e, cx);
                return false;
            }
            if let (Some(projection), Some(&row)) = (&self.projection, self.row_by_id.get(&id))
                && projection.db_id.get(row as usize) == Some(&id)
            {
                projection.rating[row as usize].store(rating, Ordering::Relaxed);
            }
        }

        for &id in group {
            self.queue_rating_write(id, rating, cx);
        }

        true
    }

    fn sent_to_plugins(&self, group: &[i64], rating: u8) -> Vec<crate::plugin_ratings::Sent> {
        let Some(conn) = &self.conn else {
            return Vec::new();
        };

        self.plugin_ids(group)
            .into_iter()
            .filter_map(|id| {
                let before = stored_rating(conn, id)?;
                let key = self.keys_for(&[id]).ok()?.pop()?;
                if before == rating || !crate::plugins::has_ratings(&key.source) {
                    return None;
                }

                let title = self
                    .resolve_key(&key)
                    .map(|(_, meta)| meta.title)
                    .unwrap_or_default();

                Some(crate::plugin_ratings::Sent {
                    id,
                    source: key.source.to_string(),
                    key: key.path.to_str()?.to_string(),
                    title,
                    before,
                })
            })
            .collect()
    }

    /// Puts `now` on each row's linked group, on the members still holding `sent`. A member
    /// holding anything else keeps it.
    pub fn settle_ratings(&mut self, settled: &[(i64, u8, u8)], cx: &mut Context<Self>) {
        let mut moved = false;

        for &(id, sent, now) in settled {
            let Some(conn) = &self.conn else { return };
            if sent == now {
                continue;
            }

            let group: Vec<i64> = links::members(conn, id)
                .unwrap_or_else(|_| vec![id])
                .into_iter()
                .filter(|&member| stored_rating(conn, member) == Some(sent))
                .collect();
            if group.is_empty() {
                continue;
            }

            if !self.write_rating(&group, now, cx) {
                break;
            }
            moved = true;
        }

        if moved {
            cx.emit(LibraryEvent::Rated);
            cx.notify();
        }
    }

    pub fn rating_refused(&mut self, title: &str, reason: &str, cx: &mut Context<Self>) {
        let line = rox_i18n::t!(
            "tag-write-rating-failed",
            file = title.to_string(),
            reason = reason.to_string()
        );
        self.hold_failure("tag-write-rating-failed", line, cx);
    }

    pub fn record_play(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(projection) = &self.projection else {
            return;
        };

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| listens::stamp(since.as_secs() as i64));

        let mut played = false;
        for id in self.linked(id) {
            if let Some(&row) = self.row_by_id.get(&id) {
                // A source's figure can sit at the top of the range.
                let _ = projection.plays[row as usize].try_update(
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                    |n| n.checked_add(1),
                );
                projection.last_played[row as usize].fetch_max(now, Ordering::Relaxed);
                played = true;
            }
        }
        if played {
            cx.emit(LibraryEvent::Played);
        }
    }

    pub fn reload_plays(&mut self, cx: &mut Context<Self>) {
        let (Some(projection), Some(conn)) = (&self.projection, &self.conn) else {
            return;
        };
        let Ok(mut counts) = rox_library::listens::counts(conn) else {
            return;
        };
        if links::fold_counts(conn, &mut counts).is_err() {
            return;
        }
        let Ok(mut last) = listens::last_played(conn) else {
            return;
        };
        if links::fold_last_played(conn, &mut last).is_err() {
            return;
        }

        // A source's own count for a row goes over rox's.
        if rox_library::source_plays::overlay_both(conn, &mut counts, &mut last).is_err() {
            return;
        }

        for (id, &row) in &self.row_by_id {
            let count = counts.get(id).copied().unwrap_or(0);
            let last = last.get(id).map_or(0, |&at| listens::stamp(at));

            projection.plays[row as usize].store(count, Ordering::Relaxed);
            projection.last_played[row as usize].store(last, Ordering::Relaxed);
        }
        cx.emit(LibraryEvent::PlaysReloaded);
    }

    pub fn plays_of(&self, id: i64) -> u32 {
        match (&self.projection, self.row_by_id.get(&id)) {
            (Some(projection), Some(&row)) => {
                projection.plays[row as usize].load(Ordering::Relaxed)
            }
            _ => 0,
        }
    }

    pub fn plays_for(&self, ids: &[i64]) -> HashMap<i64, u32> {
        let Some(projection) = &self.projection else {
            return HashMap::new();
        };
        ids.iter()
            .filter_map(|&id| {
                let row = *self.row_by_id.get(&id)? as usize;
                Some((id, projection.plays[row].load(Ordering::Relaxed)))
            })
            .collect()
    }

    pub fn ratings_for(&self, ids: &[i64]) -> HashMap<i64, u8> {
        let Some(projection) = &self.projection else {
            return HashMap::new();
        };
        ids.iter()
            .filter_map(|&id| {
                let row = *self.row_by_id.get(&id)? as usize;
                Some((id, projection.rating[row].load(Ordering::Relaxed)))
            })
            .collect()
    }

    /// What the library holds of each of `ids` it has a row for.
    pub fn heard_for(&self, ids: &[i64]) -> HashMap<i64, Heard> {
        let Some(projection) = &self.projection else {
            return HashMap::new();
        };

        ids.iter()
            .filter_map(|&id| {
                let row = *self.row_by_id.get(&id)? as usize;
                let heard = Heard {
                    plays: projection.plays[row].load(Ordering::Relaxed),
                    last_played: projection.last_played[row].load(Ordering::Relaxed),
                    added: projection.added[row],
                    rating: projection.rating[row].load(Ordering::Relaxed),
                };

                Some((id, heard))
            })
            .collect()
    }

    fn queue_rating_write(&mut self, id: i64, rating: u8, cx: &mut Context<Self>) {
        self.pending_ratings.insert(id, rating);
        if self.rating_write_running {
            return;
        }
        self.rating_write_running = true;
        cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |this, _| {
                    let id = this.pending_ratings.keys().next().copied();
                    id.map(|id| (id, this.pending_ratings.remove(&id).unwrap()))
                });
                let Ok(Some((id, rating))) = next else { break };
                let Ok(Some(key)) = this.update(cx, |this, _| {
                    // A remote row's path is a server id, which would open as a relative file.
                    let key = this
                        .keys_for(&[id])
                        .ok()
                        .and_then(|mut keys| keys.pop())
                        .filter(|key| key.origin() == rox_library::cue::Origin::Local);
                    if let Some(key) = &key {
                        this.note_self_write([key.path.clone()]);
                    }
                    key
                }) else {
                    continue;
                };
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        let change = writer::Change {
                            field: writer::Field::Rating,
                            value: (rating > 0).then(|| rox_library::rating::display(rating)),
                        };

                        writer::commit_key(&key.path, key.sub, &[change], &[])
                            .map_err(|e| (key.path, e))
                    })
                    .await;
                if let Err((path, e)) = result {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string());
                    this.update(cx, |this, cx| {
                        let reason = crate::tag_errors::describe(&e);
                        log::warn!("library: writing a rating to {name} failed: {reason}");
                        let line = rox_i18n::t!(
                            "tag-write-rating-failed",
                            file = name,
                            reason = reason.to_string()
                        );
                        this.hold_failure("tag-write-rating-failed", line, cx);
                    })
                    .ok();
                }
            }
            this.update(cx, |this, _| this.rating_write_running = false)
                .ok();
        })
        .detach();
    }

    fn reload(&mut self, refresh: Refresh, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(match &refresh {
            Refresh::Load => rox_i18n::t!("library-busy-loading"),
            Refresh::Scan(_) => rox_i18n::t!("library-busy-scanning"),
            Refresh::Remove(_) => rox_i18n::t!("library-busy-removing"),
            Refresh::Reindex(_) => rox_i18n::t!("library-busy-refreshing"),
            Refresh::Prune(_) => rox_i18n::t!("library-busy-removing"),
            Refresh::Intake(_) => rox_i18n::t!("library-busy-refreshing"),
            Refresh::Watch { .. } => rox_i18n::t!("library-busy-syncing"),
        });
        let progress = Arc::new(ScanProgress {
            roots: match &refresh {
                Refresh::Scan(roots) => roots.clone(),
                _ => Vec::new(),
            },
            ..ScanProgress::default()
        });
        if matches!(refresh, Refresh::Scan(_)) {
            self.scan = Some(progress.clone());
            self.poll_scan(progress.clone(), cx);

            cx.emit(LibraryJob::ScanStarted);
            self.refresh_during_scan(cx);
        }

        let retry = match &refresh {
            Refresh::Watch { paths, renames, .. } => Some((paths.clone(), renames.clone())),
            _ => None,
        };

        let was_scan = matches!(refresh, Refresh::Scan(_));
        let full_scan = matches!(&refresh, Refresh::Scan(roots) if *roots == self.scan_roots);
        let was_watch = matches!(refresh, Refresh::Watch { .. });

        let patch = matches!(refresh, Refresh::Watch { .. } | Refresh::Reindex(_))
            .then_some(self.projection.as_ref())
            .flatten()
            .filter(|p| !p.is_empty() && p.dead_fraction() < COMPACT_DEAD_FRACTION)
            .map(|p| p.fold);
        let db_path = self.db_path.clone();
        let exclude = self.exclude.clone();
        let link = self.link_on;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let accounts = crate::sources::accounts_now();
                    load(
                        refresh,
                        LoadInputs {
                            db_path: &db_path,
                            exclude: &exclude,
                            progress: &progress,
                            patch,
                            link,
                            accounts: &accounts,
                        },
                    )
                })
                .await;
            this.update(cx, |this, cx| {
                this.land_refresh(
                    result,
                    Landing {
                        was_scan,
                        full_scan,
                        was_watch,
                        retry,
                    },
                    cx,
                )
            })
            .ok();
        })
        .detach();
        cx.emit(LibraryEvent::Updated);
        cx.notify();
    }

    fn land_refresh(&mut self, result: LoadResult, landing: Landing, cx: &mut Context<Self>) {
        let Landing {
            was_scan,
            full_scan,
            was_watch,
            retry,
        } = landing;
        self.busy = None;
        self.scan = None;
        let ok = result.is_ok();

        let mut owed = false;
        let mut hearts = false;
        match result {
            Ok((loaded, summary, watch, relinked)) => {
                match loaded {
                    Loaded::Full {
                        projection,
                        order,
                        row_by_id,
                    } => {
                        self.status = StatusLine::Scan {
                            total: projection.browse_len(),
                            summary: summary.clone(),
                            watch: watch.clone(),
                        };
                        self.swap_projection(*projection, order, row_by_id);
                    }
                    Loaded::Patch {
                        shard,
                        gone,
                        plays,
                        spans,
                    } => {
                        owed = !self.apply_patch(*shard, &gone, &plays, &spans);
                        let total = self.projection.as_ref().map_or(0, |p| p.browse_len());
                        self.status = StatusLine::Scan {
                            total,
                            summary: summary.clone(),
                            watch: watch.clone(),
                        };
                    }
                }

                if relinked.listens > 0 {
                    self.reload_plays(cx);
                }
                hearts = relinked.hearts;

                for &(id, rating) in &relinked.rated {
                    self.queue_rating_write(id, rating, cx);
                }

                let aborted = summary.as_ref().is_some_and(|s| s.aborted);
                if was_scan && !aborted {
                    let now = now_secs();
                    rox_core::settings::Settings::update(move |s| s.session.last_scan = now);
                }
                if full_scan && !aborted {
                    cx.emit(LibraryJob::ScanFinished);
                }
            }
            Err(e) => {
                self.status = Failed::Load.line(&e).into();
                if let Some((paths, renames)) = retry {
                    self.pending.extend(paths);
                    self.pending_renames.extend(renames);
                }
            }
        }

        let described = self.analyzed(crate::acoustic::acoustic_source().id());
        rox_core::settings::set_acoustic_described(described, cx);

        if hearts {
            cx.emit(LibraryEvent::PlaylistsChanged);
        }
        cx.emit(LibraryEvent::Updated);
        cx.notify();

        self.settle_removals(cx);
        if owed {
            self.reload(Refresh::Load, cx);
        }
        self.settle_owed_load(cx);
        if ok {
            self.pump_watch(cx);
        }

        if ok && was_watch && self.busy.is_none() {
            cx.emit(LibraryJob::WatchSettled);
        }
    }

    fn poll_scan(&self, progress: Arc<ScanProgress>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(SCAN_POLL).await;
                let live = this.update(cx, |this, cx| {
                    if this.busy.is_none() {
                        return false;
                    }
                    let total = progress.total.load(Ordering::Relaxed);

                    if total > 0 && !progress.cancel.load(Ordering::Relaxed) {
                        let scanned = progress.scanned.load(Ordering::Relaxed);
                        let busy = Some(rox_i18n::t!(
                            "library-busy-scanning-progress",
                            done = scanned as u64,
                            total = total as u64
                        ));
                        if this.busy != busy {
                            this.busy = busy;
                            this.status = progress.current.lock().unwrap().clone().into();
                            cx.notify();
                        }
                    }
                    true
                });
                if !matches!(live, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn refresh_during_scan(&self, cx: &mut Context<Self>) {
        let db_path = self.db_path.clone();
        let mut delay = if self.projection.as_ref().is_none_or(|p| p.is_empty()) {
            SCAN_REFRESH_EMPTY
        } else {
            SCAN_REFRESH_FIRST
        };
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(delay).await;
                if !matches!(this.read_with(cx, |this, _| this.scan.is_some()), Ok(true)) {
                    break;
                }
                let claimed = this.update(cx, |this, _| {
                    if this.interim_loading {
                        return false;
                    }
                    this.interim_loading = true;
                    true
                });
                match claimed {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(_) => break,
                }
                let db_path = db_path.clone();
                let loaded = cx
                    .background_executor()
                    .spawn(
                        async move { load_projection(&db_path, &crate::sources::accounts_now()) },
                    )
                    .await;
                let Ok((projection, order, row_by_id)) = loaded else {
                    this.update(cx, |this, _| this.interim_loading = false).ok();
                    continue;
                };
                if projection.is_empty() && delay == SCAN_REFRESH_EMPTY {
                    this.update(cx, |this, _| this.interim_loading = false).ok();
                    continue;
                }
                delay = if delay == SCAN_REFRESH_EMPTY {
                    SCAN_REFRESH_FIRST
                } else {
                    SCAN_REFRESH_STEADY
                };
                let live = this.update(cx, |this, cx| {
                    this.interim_loading = false;

                    if this.scan.is_none() {
                        return false;
                    }
                    this.swap_projection(projection, order, row_by_id);
                    cx.emit(LibraryEvent::Updated);
                    cx.notify();
                    true
                });
                if !matches!(live, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }
}

enum Loaded {
    Full {
        projection: Box<Projection>,
        order: Vec<u32>,
        row_by_id: HashMap<i64, u32>,
    },
    Patch {
        shard: Box<Builder>,
        gone: Vec<i64>,
        plays: HashMap<i64, listens::Played>,
        spans: HashMap<i64, rox_library::cue::Span>,
    },
}

#[derive(Default)]
struct Touched {
    changed: Vec<i64>,
    removed: Vec<i64>,
}

/// What a load reads besides the refresh it runs.
struct LoadInputs<'a> {
    db_path: &'a Path,
    exclude: &'a Exclusions,
    progress: &'a ScanProgress,
    /// Patch the projection in place, folding case or not, instead of building a new one.
    patch: Option<bool>,
    link: bool,
    accounts: &'a rox_core::settings::AccountsState,
}

fn load(refresh: Refresh, inputs: LoadInputs) -> LoadResult {
    let LoadInputs {
        db_path,
        exclude,
        progress,
        patch,
        link,
        accounts,
    } = inputs;

    let lyrics_dir = lyrics_dir();
    let mut watch = None;
    let mut touched = Touched::default();
    let mut relinked = Relinked::default();
    let summary = match refresh {
        Refresh::Load => {
            if let Ok(mut conn) = store::open(db_path) {
                relinked = relinking(&mut conn, relink_hearts);
                if link {
                    settle_links(&mut conn, &mut touched, &mut relinked);
                }
            }
            None
        }
        Refresh::Scan(roots) => {
            let mut conn = store::open(db_path)?;
            store::init_schema(&conn)?;
            let mut summary = ScanSummary::default();
            let mut done = 0;
            for root in roots {
                let root_total = AtomicUsize::new(0);
                let s = scanner::scan_with(
                    &mut conn,
                    &root,
                    exclude,
                    Some(&lyrics_dir),
                    |scanned, total, path| {
                        // Still listing folders, so there's no count to show yet.
                        if total == 0 {
                            return !progress.cancel.load(Ordering::Relaxed);
                        }

                        root_total.store(total, Ordering::Relaxed);
                        progress.tick(done + scanned, done + total, path)
                    },
                )?;
                done += root_total.load(Ordering::Relaxed);
                summary.indexed += s.indexed;
                summary.unchanged += s.unchanged;
                summary.untagged += s.untagged;
                summary.removed += s.removed;
                summary.unreachable += s.unreachable;
                if s.aborted {
                    summary.aborted = true;
                    break;
                }
            }
            held::settle_remote(&mut conn, &lyrics_dir)?;
            relinked = relinking(&mut conn, relink_unknown);
            if link {
                settle_links(&mut conn, &mut touched, &mut relinked);
            }
            Some(summary)
        }
        Refresh::Remove(root) => {
            let conn = store::open(db_path)?;
            store::init_schema(&conn)?;
            store::remove_under(&conn, &root)?;
            None
        }
        Refresh::Reindex(paths) => {
            let mut conn = store::open(db_path)?;
            store::init_schema(&conn)?;

            touched.changed = store::ids_for_paths(&conn, &paths)?;
            touched.changed.extend(cue_neighbours(&conn, &paths)?);
            scanner::reindex(&mut conn, &paths)?;
            touched.changed.extend(store::ids_for_paths(&conn, &paths)?);
            touched.changed.extend(cue_neighbours(&conn, &paths)?);
            settle_lyrics(&mut conn, &mut touched, &lyrics_dir)?;
            relinked = relinking(&mut conn, relink_unknown);
            if link {
                settle_links(&mut conn, &mut touched, &mut relinked);
            }
            None
        }
        Refresh::Prune(paths) => {
            let conn = store::open(db_path)?;
            store::init_schema(&conn)?;
            for path in &paths {
                store::remove_subtree(&conn, path)?;
            }
            None
        }
        Refresh::Intake(chain) => {
            let mut conn = store::open(db_path)?;
            store::init_schema(&conn)?;
            let changed = intake::set_again(&mut conn, &chain)?;
            log::info!("library: set the intake of {changed} tracks again");
            None
        }
        Refresh::Watch {
            paths,
            renames,
            roots,
        } => {
            let mut conn = store::open(db_path)?;
            store::init_schema(&conn)?;
            watch = Some(watch_sync(
                &mut conn,
                paths,
                renames,
                &roots,
                exclude,
                &mut touched,
            )?);
            settle_lyrics(&mut conn, &mut touched, &lyrics_dir)?;
            relinked = relinking(&mut conn, relink_unknown);
            if link {
                settle_links(&mut conn, &mut touched, &mut relinked);
            }
            None
        }
    };
    if let Ok(mut conn) = store::open(db_path) {
        touched.changed.extend(share_fields(&mut conn));
    }

    if let Some(fold) = patch {
        let conn = store::open(db_path)?;
        let removed: HashSet<i64> = touched.removed.iter().copied().collect();
        let mut changed: Vec<i64> = touched
            .changed
            .iter()
            .copied()
            .filter(|id| !removed.contains(id))
            .collect();
        changed.sort_unstable();
        changed.dedup();
        if changed.len() + removed.len() <= PATCH_MAX_ROWS {
            let shard = projection::shard_for_ids(&conn, &changed, fold)?;
            let present: HashSet<i64> = shard.ids().iter().copied().collect();
            let mut gone = touched.removed;
            gone.extend(changed.into_iter().filter(|id| !present.contains(id)));
            let plays = store::plays_for_ids(&conn, shard.ids())?;
            let spans = store::cue_spans_for_ids(&conn, shard.ids())?;
            return Ok((
                Loaded::Patch {
                    shard: Box::new(shard),
                    gone,
                    plays,
                    spans,
                },
                summary,
                watch,
                relinked,
            ));
        }
    }
    let (projection, order, row_by_id) = load_projection(db_path, accounts)?;
    Ok((
        Loaded::Full {
            projection: Box::new(projection),
            order,
            row_by_id,
        },
        summary,
        watch,
        relinked,
    ))
}

fn relink_unknown(conn: &mut Connection) -> usize {
    let local = crate::unknown::relink(conn).unwrap_or_else(|e| {
        log::warn!("library: moving unknown listens onto local copies: {e}");
        0
    });

    local + relink_hearts(conn)
}

fn relink_hearts(conn: &mut Connection) -> usize {
    crate::unknown::relink_hearts(conn).unwrap_or_else(|e| {
        log::warn!("library: moving unknown hearts onto plugin tracks: {e}");
        0
    })
}

#[derive(Default)]
struct Relinked {
    listens: usize,
    hearts: bool,
    rated: Vec<(i64, u8)>,
}

/// Fills what linked tracks lack from each other. Gives the tracks that changed.
fn share_fields(conn: &mut Connection) -> Vec<i64> {
    links::share::share(conn).unwrap_or_else(|e| {
        log::warn!("library: sharing tags between linked recordings: {e}");
        Vec::new()
    })
}

fn settle_links(conn: &mut Connection, touched: &mut Touched, relinked: &mut Relinked) {
    let change = match links::settle(conn) {
        Ok(change) => change,
        Err(e) => {
            log::warn!("library: linking recordings: {e}");
            return;
        }
    };
    if change.tracks.is_empty() {
        return;
    }

    relinked.hearts |= share_hearts(conn, &change.tracks);
    relinked.listens += change.tracks.len();
    touched.changed.extend(&change.tracks);
    relinked.rated = change.rated;
}

/// Looks up whether the touched tracks have lyrics. A track shows a linked one's sheet, so the
/// ones linked to them are touched too.
fn settle_lyrics(
    conn: &mut Connection,
    touched: &mut Touched,
    lyrics_dir: &Path,
) -> rusqlite::Result<()> {
    touched.changed.sort_unstable();
    touched.changed.dedup();
    held::settle(conn, &touched.changed, lyrics_dir)?;

    if touched.changed.len() <= PATCH_MAX_ROWS {
        for id in touched.changed.clone() {
            let group = links::members(conn, id)?;
            touched
                .changed
                .extend(group.into_iter().filter(|&other| other != id));
        }
    }
    Ok(())
}

fn stored_rating(conn: &Connection, id: i64) -> Option<u8> {
    conn.query_row("SELECT rating FROM tracks WHERE id = ?1", [id], |row| {
        row.get(0)
    })
    .ok()
}

fn share_hearts(conn: &mut Connection, tracks: &[i64]) -> bool {
    let now = now_secs();
    let mut seen: HashSet<i64> = HashSet::new();
    let mut added = false;

    for &id in tracks {
        if seen.contains(&id) {
            continue;
        }
        let group = links::members(conn, id).unwrap_or_else(|_| vec![id]);
        seen.extend(&group);

        let hearted: Vec<bool> = group
            .iter()
            .map(|&member| playlists::is_favourite(conn, member).unwrap_or(false))
            .collect();
        if !hearted.contains(&true) || !hearted.contains(&false) {
            continue;
        }

        added |= playlists::set_favourites(conn, &[id], true, now).is_ok();
    }

    added
}

fn relinking(conn: &mut Connection, pass: fn(&mut Connection) -> usize) -> Relinked {
    let before = hearted_unknown(conn);
    let listens = pass(conn);

    Relinked {
        listens,
        hearts: hearted_unknown(conn) < before,
        rated: Vec::new(),
    }
}

fn hearted_unknown(conn: &Connection) -> usize {
    rox_library::unknown::hearted(conn).map_or(0, |rows| rows.len())
}

fn cue_neighbours(conn: &Connection, paths: &[PathBuf]) -> Result<Vec<i64>, rusqlite::Error> {
    let mut dirs: Vec<&Path> = paths
        .iter()
        .filter(|path| scanner::is_cue(path))
        .filter_map(|path| path.parent())
        .collect();
    dirs.sort_unstable();
    dirs.dedup();
    let mut out = Vec::new();
    for dir in dirs {
        out.extend(store::ids_under(conn, dir)?);
    }
    Ok(out)
}

fn siblings(path: &Path) -> Vec<PathBuf> {
    let Some(dir) = path.parent() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| scanner::is_audio(path))
        .collect()
}

/// Renames first, so a moved row keeps its id. Renames and prunes only touch
/// paths strictly inside a root, so a root that reads gone never wipes the library.
fn watch_sync(
    conn: &mut Connection,
    mut paths: Vec<PathBuf>,
    renames: Vec<(PathBuf, PathBuf)>,
    roots: &[PathBuf],
    exclude: &Exclusions,
    touched: &mut Touched,
) -> Result<WatchSummary, rox_library::rusqlite::Error> {
    let root_of = |path: &Path| {
        roots
            .iter()
            .find(|root| path.starts_with(root) && path != root.as_path())
    };
    let under_root = |path: &Path| root_of(path).is_some();

    let excluded = |path: &Path| root_of(path).is_some_and(|root| exclude.covers(root, path));

    let mut summary = WatchSummary::default();

    for (from, to) in renames {
        if under_root(&from) && under_root(&to) {
            if excluded(&from) || excluded(&to) {
                paths.push(from);
                paths.push(to);
                continue;
            }

            touched.changed.extend(store::ids_under(conn, &from)?);
            summary.renamed += store::rename_within(conn, &from, &to)?;
            paths.extend([from, to].into_iter().filter(|p| lyrics::is_sidecar(p)));
        }
    }
    let mut changed = Vec::new();
    let mut removed = Vec::new();
    for path in paths {
        if excluded(&path) {
            removed.push(path);
            continue;
        }

        // The track's own file is as it was, so it needs no reread, only a look at its sheets.
        if lyrics::is_sidecar(&path) && under_root(&path) && !path.is_dir() {
            touched
                .changed
                .extend(store::ids_for_paths(conn, &held::tracks_of(&path))?);
            continue;
        }

        if path.exists() {
            if path.is_dir() {
                if let Some(root) = root_of(&path)
                    && !scanner::is_junk_dir(&path)
                {
                    changed.extend(scanner::audio_files_in(root, &path, exclude));
                }
            } else if scanner::is_relevant(&path) {
                changed.push(path);
            }
        } else if under_root(&path) {
            if scanner::is_cue(&path) {
                changed.extend(siblings(&path).into_iter().filter(|p| !excluded(p)));
            } else {
                removed.push(path);
            }
        }
    }
    if !changed.is_empty() {
        touched
            .changed
            .extend(store::ids_for_paths(conn, &changed)?);
        touched.changed.extend(cue_neighbours(conn, &changed)?);
        summary.updated += scanner::reindex(conn, &changed)?;
        touched
            .changed
            .extend(store::ids_for_paths(conn, &changed)?);
        touched.changed.extend(cue_neighbours(conn, &changed)?);
    }
    for path in &removed {
        touched.removed.extend(store::ids_under(conn, path)?);
        summary.removed += store::remove_subtree(conn, path)?;
    }
    Ok(summary)
}

#[allow(clippy::type_complexity)]
fn load_projection(
    db_path: &std::path::Path,
    accounts: &rox_core::settings::AccountsState,
) -> Result<(Projection, Vec<u32>, HashMap<i64, u32>), rox_library::rusqlite::Error> {
    let shards = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let mut projection =
        Projection::load_parallel(db_path, shards, rox_core::settings::fold_case())?;
    projection.nameless_last = rox_core::settings::nameless_last();

    crate::sources::publish_labels(accounts);
    projection.hide_sources(crate::sources::hidden_sources(accounts));
    let row_by_id: HashMap<i64, u32> = projection
        .db_id
        .iter()
        .enumerate()
        .map(|(row, &id)| (id, row as u32))
        .collect();
    let (picked_only, saved) = plugin_holds(db_path)?;
    projection.hide_rows(
        picked_only
            .iter()
            .filter_map(|id| row_by_id.get(id).copied()),
    );
    projection.mark_saved(saved.iter().filter_map(|id| row_by_id.get(id).copied()));
    let order = projection.sort_canonical();
    Ok((projection, order, row_by_id))
}

fn plugin_holds(
    db_path: &std::path::Path,
) -> Result<(Vec<i64>, Vec<i64>), rox_library::rusqlite::Error> {
    let conn = store::open(db_path)?;
    Ok((
        rox_library::members::picked_only_ids(&conn)?,
        rox_library::members::saved_ids(&conn)?,
    ))
}

/// The line a panel shows when it can't look up the tracks it was asked to play.
pub fn read_failed(reason: impl std::fmt::Display) -> SharedString {
    Failed::Load.line_with(reason.to_string())
}

/// The launch plan straight from settings, so it can be made before any Library exists. Nested
/// roots fold into the outermost.
fn launch_plan(settings: &rox_core::settings::Settings) -> LaunchPlan {
    let mut roots: Vec<PathBuf> = Vec::with_capacity(settings.library_roots.len());
    for root in &settings.library_roots {
        if roots.iter().any(|r| root.starts_with(r)) {
            continue;
        }
        roots.retain(|r| !r.starts_with(root));
        roots.push(root.clone());
    }

    let stale = now_secs().saturating_sub(settings.session.last_scan) > CATCH_UP_STALE;
    LaunchPlan {
        first: First::Launch { stale },
        accounts: settings.accounts.clone(),
        watch_on: settings.watch_library,
        roots,
        exclude: Arc::new(Exclusions::new(&settings.library_exclude)),
        link: settings.link_recordings,
    }
}

/// The launch's job, begun by `prestart` and taken over by `Library::new`.
struct Prestarted {
    db_path: PathBuf,
    settings: rox_core::settings::Settings,
    plan: Arc<LaunchPlan>,
    launched: async_channel::Receiver<Launched>,
}

static PRESTARTED: Mutex<Option<Prestarted>> = Mutex::new(None);

/// Begins the launch's open, writes and first load on a thread of its own, before the platform and
/// the window come up. Call it only once this process owns the data directory: it migrates and
/// writes. If no Library ever takes it over, the job runs to the end and its result is dropped.
pub fn prestart(settings: rox_core::settings::Settings) {
    let db_path = rox_core::settings::data_dir().join("library.db");
    *PRESTARTED.lock().unwrap() = prestart_at(db_path, settings, UNCLAIMED);
}

/// How long a prestart that found the file locked waits for a Library to take it over. Its result
/// keeps the hold, which would refuse every open for the rest of the process.
const UNCLAIMED: Duration = Duration::from_secs(10);

fn prestart_at(
    db_path: PathBuf,
    settings: rox_core::settings::Settings,
    unclaimed: Duration,
) -> Option<Prestarted> {
    let plan = Arc::new(launch_plan(&settings));
    let settling = store::settling(&db_path);
    let (done, launched) = async_channel::bounded(1);
    let reclaim = launched.clone();

    let job = plan.clone();
    let spawned = std::thread::Builder::new()
        .name("library-open".to_string())
        .spawn(move || {
            let launched = launch_attempt(settling, &job, false);
            let locked = matches!(launched, Launched::Locked(_));
            let _ = done.send_blocking(launched);

            if locked {
                std::thread::sleep(unclaimed);
                // Dropping it lets the hold go. A Library that comes later opens on its own.
                drop(reclaim.try_recv());
            }
        });
    spawned.ok()?;

    Some(Prestarted {
        db_path,
        settings,
        plan,
        launched,
    })
}

fn open_with_aliases(settling: &store::Settling) -> rusqlite::Result<Connection> {
    let conn = store::open_settling(settling)?;
    store::init_schema(&conn)?;
    if let Ok(aliases) = rox_library::genre_meta::aliases(&conn) {
        rox_library::genre::set_aliases(aliases);
    }
    Ok(conn)
}

/// One launch attempt, all of it off the UI thread: the open and its migrations, then the launch
/// writes, then the first load unless the launch scans. The hold settles the moment the schema is
/// current, so the restore and every other reader start then, not at the landing.
fn launch_attempt(settling: store::Settling, plan: &LaunchPlan, last: bool) -> Launched {
    let conn = match open_with_aliases(&settling) {
        Ok(conn) => conn,
        Err(e) if store::is_busy(&e) && !last => return Launched::Locked(settling),
        Err(e) => {
            settling.settle(false);
            return Launched::Failed(e);
        }
    };
    let path = settling.path().to_path_buf();
    settling.settle(true);

    // The launch writes go first, so a departed source's rows are gone before the load reads.
    let root = plan
        .roots
        .is_empty()
        .then(|| store::common_root(&conn).ok().flatten())
        .flatten();
    let tidied = store::open(&path).and_then(|mut conn| tidy_briefly(&mut conn, &plan.accounts));

    let roots: Vec<PathBuf> = plan.roots.iter().cloned().chain(root.clone()).collect();
    let load = (!plan.first.scans(plan.watch_on, &roots)).then(|| {
        let progress = ScanProgress::default();
        load(
            Refresh::Load,
            LoadInputs {
                db_path: &path,
                exclude: &plan.exclude,
                progress: &progress,
                patch: None,
                link: plan.link,
                accounts: &plan.accounts,
            },
        )
    });

    Launched::Opened(Box::new(Opening {
        conn,
        root,
        tidied,
        load,
    }))
}

/// Every attempt at the launch writes, the first and each retry, goes through here. It answers
/// how many rows of departed sources it removed.
fn tidy_briefly(
    conn: &mut Connection,
    accounts: &rox_core::settings::AccountsState,
) -> rusqlite::Result<usize> {
    briefly(conn, |conn| tidy_at_launch(conn, accounts))
}

fn briefly<T>(
    conn: &mut Connection,
    write: impl FnOnce(&mut Connection) -> rusqlite::Result<T>,
) -> rusqlite::Result<T> {
    conn.busy_timeout(LAUNCH_WAIT)?;
    write(conn)
}

/// The folder rox saves lyrics in, only to look in it, so it isn't made here.
fn lyrics_dir() -> PathBuf {
    rox_core::settings::data_dir_unmade().join("lyrics")
}

/// The writes a launch makes on a library that may already be tidy. Errors other than a lock
/// are ignored by the caller.
fn tidy_at_launch(
    conn: &mut Connection,
    accounts: &rox_core::settings::AccountsState,
) -> rusqlite::Result<usize> {
    let departed = crate::sources::depart_at_startup(conn, accounts);

    let ensured = playlists::ensure_favourites(conn, now_secs()).map(|_| ());
    let deduped = playlists::dedupe_favourites(conn, now_secs()).map(|_| ());
    let unsent = rox_library::source_playlists::fail_unsent(conn).map(|_| ());
    let swept = playlist_folders::sweep(conn).map(|_| ());
    let lyrics = held::settle_remote(conn, &lyrics_dir());
    ensured
        .and(deduped)
        .and(unsent)
        .and(swept)
        .and(lyrics)
        .and(departed)
}

/// A library step that failed, as the status line words it.
enum Failed<'a> {
    Open,
    GenreMerge { source: &'a str, target: &'a str },
    GenreUnmerge { target: &'a str },
    ClearVectors,
    ClearTempos,
    ClearListens,
    Link,
    Unlink,
    Apart,
    Original,
    RecordEdit,
    RecordRename,
    Rate,
    Load,
    Favourite { count: usize },
    BookmarkSave,
    BookmarkRemove { count: usize },
    PlaylistCreate { name: &'a str },
    PlaylistRename { name: &'a str },
    PlaylistRules,
    PlaylistDelete,
    PlaylistAdd { count: usize, name: Option<&'a str> },
    PlaylistPlace { name: Option<&'a str> },
    PlaylistMove,
    PlaylistRemove { count: usize },
    PlaylistImport { name: &'a str },
    PlaylistUndo,
    PlaylistRedo,
    FolderCreate { name: &'a str },
    FolderRename { name: &'a str },
    FolderDelete,
    FolderFile,
    StationSave { count: usize },
    StationRemove { count: usize },
}

impl Failed<'_> {
    fn key(&self) -> &'static str {
        match self {
            Failed::Open => "library-error-open",
            Failed::GenreMerge { .. } => "library-error-genre-merge",
            Failed::GenreUnmerge { .. } => "library-error-genre-unmerge",
            Failed::ClearVectors => "library-error-clear-vectors",
            Failed::ClearTempos => "library-error-clear-tempos",
            Failed::ClearListens => "library-error-clear-listens",
            Failed::Link => "library-error-link",
            Failed::Unlink => "library-error-unlink",
            Failed::Apart => "library-error-apart",
            Failed::Original => "library-error-original",
            Failed::RecordEdit => "library-error-record-edit",
            Failed::RecordRename => "library-error-record-rename",
            Failed::Rate => "library-error-rate",
            Failed::Load => "library-error-load",
            Failed::Favourite { .. } => "library-error-favourite",
            Failed::BookmarkSave => "library-error-bookmark-save",
            Failed::BookmarkRemove { .. } => "library-error-bookmark-remove",
            Failed::PlaylistCreate { .. } => "library-error-playlist-create",
            Failed::PlaylistRename { .. } => "library-error-playlist-rename",
            Failed::PlaylistRules => "library-error-playlist-rules",
            Failed::PlaylistDelete => "library-error-playlist-delete",
            Failed::PlaylistAdd { name: Some(_), .. } => "library-error-playlist-add",
            Failed::PlaylistAdd { name: None, .. } => "library-error-playlist-add-unnamed",
            Failed::PlaylistPlace { name: Some(_) } => "library-error-playlist-place",
            Failed::PlaylistPlace { name: None } => "library-error-playlist-place-unnamed",
            Failed::PlaylistMove => "library-error-playlist-move",
            Failed::PlaylistRemove { .. } => "library-error-playlist-remove",
            Failed::PlaylistImport { .. } => "library-error-playlist-import",
            Failed::PlaylistUndo => "library-error-playlist-undo",
            Failed::PlaylistRedo => "library-error-playlist-redo",
            Failed::FolderCreate { .. } => "library-error-playlist-folder-create",
            Failed::FolderRename { .. } => "library-error-playlist-folder-rename",
            Failed::FolderDelete => "library-error-playlist-folder-delete",
            Failed::FolderFile => "library-error-playlist-folder-file",
            Failed::StationSave { .. } => "library-error-station-save",
            Failed::StationRemove { .. } => "library-error-station-remove",
        }
    }

    /// What was tried, in English for the log whatever the UI speaks.
    fn attempt(&self) -> String {
        match self {
            Failed::Open => "opening the library".into(),
            Failed::GenreMerge { source, target } => {
                format!("merging genre {source:?} into {target:?}")
            }
            Failed::GenreUnmerge { target } => format!("unmerging the genres in {target:?}"),
            Failed::ClearVectors => "clearing the acoustic vectors".into(),
            Failed::ClearTempos => "clearing the tempos".into(),
            Failed::ClearListens => "clearing the imported listens".into(),
            Failed::Link => "linking tracks".into(),
            Failed::Unlink => "unlinking tracks".into(),
            Failed::Apart => "keeping a track apart from its copies".into(),
            Failed::Original => "choosing the original recording".into(),
            Failed::RecordEdit => "recording a tag edit".into(),
            Failed::RecordRename => "recording a file rename".into(),
            Failed::Rate => "saving a rating".into(),
            Failed::Load => "reading the library".into(),
            Failed::Favourite { count } => {
                format!("saving the favourite on {}", counted(*count, "track"))
            }
            Failed::BookmarkSave => "saving a bookmark".into(),
            Failed::BookmarkRemove { count } => format!("removing {}", counted(*count, "bookmark")),
            Failed::PlaylistCreate { name } => format!("creating playlist {name:?}"),
            Failed::PlaylistRename { name } => format!("renaming a playlist to {name:?}"),
            Failed::PlaylistRules => "saving a smart playlist's rules".into(),
            Failed::PlaylistDelete => "deleting a playlist".into(),
            Failed::PlaylistAdd { count, name } => {
                let tracks = counted(*count, "track");
                format!("adding {tracks} to playlist {:?}", name.unwrap_or("?"))
            }
            Failed::PlaylistPlace { name } => {
                format!("placing added tracks in playlist {:?}", name.unwrap_or("?"))
            }
            Failed::PlaylistMove => "moving tracks in a playlist".into(),
            Failed::PlaylistRemove { count } => {
                format!("removing {} from a playlist", counted(*count, "track"))
            }
            Failed::PlaylistImport { name } => format!("importing playlist {name:?}"),
            Failed::PlaylistUndo => "undoing a playlist change".into(),
            Failed::PlaylistRedo => "redoing a playlist change".into(),
            Failed::FolderCreate { name } => format!("creating playlist folder {name:?}"),
            Failed::FolderRename { name } => format!("renaming a playlist folder to {name:?}"),
            Failed::FolderDelete => "deleting a playlist folder".into(),
            Failed::FolderFile => "moving something into a playlist folder".into(),
            Failed::StationSave { count } => format!("saving {}", counted(*count, "station")),
            Failed::StationRemove { count } => format!("removing {}", counted(*count, "station")),
        }
    }

    fn line(&self, error: &rusqlite::Error) -> SharedString {
        self.line_with(reason(error).to_string())
    }

    fn line_with(&self, reason: String) -> SharedString {
        match self {
            Failed::GenreMerge { source, target } => rox_i18n::t!(
                self.key(),
                source = source.to_string(),
                target = target.to_string(),
                reason = reason
            ),

            Failed::GenreUnmerge { target } => {
                rox_i18n::t!(self.key(), target = target.to_string(), reason = reason)
            }

            Failed::PlaylistAdd { count, name } => rox_i18n::t!(
                self.key(),
                count = *count as u64,
                name = name.unwrap_or_default().to_string(),
                reason = reason
            ),

            Failed::PlaylistPlace { name: Some(name) } => {
                rox_i18n::t!(self.key(), name = name.to_string(), reason = reason)
            }

            Failed::Favourite { count }
            | Failed::BookmarkRemove { count }
            | Failed::PlaylistRemove { count }
            | Failed::StationSave { count }
            | Failed::StationRemove { count } => {
                rox_i18n::t!(self.key(), count = *count as u64, reason = reason)
            }

            Failed::PlaylistCreate { name }
            | Failed::PlaylistRename { name }
            | Failed::PlaylistImport { name }
            | Failed::FolderCreate { name }
            | Failed::FolderRename { name } => {
                rox_i18n::t!(self.key(), name = name.to_string(), reason = reason)
            }

            _ => rox_i18n::t!(self.key(), reason = reason),
        }
    }
}

fn counted(count: usize, noun: &str) -> String {
    match count {
        1 => format!("1 {noun}"),
        _ => format!("{count} {noun}s"),
    }
}

/// Why a library write failed, in the user's words where SQLite's code says enough.
fn reason(error: &rusqlite::Error) -> SharedString {
    use rusqlite::ErrorCode;

    let key = match error.sqlite_error_code() {
        Some(ErrorCode::DiskFull) => "library-reason-disk-full",
        Some(ErrorCode::ReadOnly | ErrorCode::CannotOpen | ErrorCode::PermissionDenied) => {
            "library-reason-read-only"
        }
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => "library-reason-damaged",
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => "library-reason-busy",
        _ => return error.to_string().into(),
    };
    rox_i18n::t!(key)
}

fn status_line(
    total: usize,
    albums: Option<usize>,
    summary: Option<&ScanSummary>,
    watch: Option<&WatchSummary>,
) -> String {
    let mut parts = Vec::new();
    fn part(parts: &mut Vec<String>, key: &str, n: usize) {
        if n > 0 {
            parts.push(rox_i18n::t!(key, count = n as u64).to_string());
        }
    }

    if let Some(s) = summary {
        part(&mut parts, "library-status-indexed", s.indexed);
        part(&mut parts, "library-status-unchanged", s.unchanged);
        part(&mut parts, "library-status-untagged", s.untagged);
        part(&mut parts, "library-status-removed", s.removed);
        part(&mut parts, "library-status-unreachable", s.unreachable);
        if s.aborted {
            parts.push(rox_i18n::t!("library-status-stopped-early").to_string());
        }
    }
    if let Some(w) = watch {
        part(&mut parts, "library-status-updated", w.updated);
        part(&mut parts, "library-status-removed", w.removed);
        part(&mut parts, "library-status-renamed", w.renamed);
    }
    let tracks = match albums {
        Some(albums) => rox_i18n::t!("status-count-albums", count = albums as u64),
        None => rox_i18n::t!("status-count-tracks", count = total as u64),
    };
    if parts.is_empty() {
        return tracks.to_string();
    }
    let joiner = rox_i18n::t!("library-status-joiner");
    rox_i18n::t!(
        "library-status-with-details",
        tracks = tracks.to_string(),
        details = parts.join(joiner.as_ref())
    )
    .to_string()
}

fn keys_from(
    conn: &Connection,
    ids: &[i64],
    unknown: bool,
    sub_for: impl Fn(i64) -> u16,
) -> Result<Vec<TrackKey>, String> {
    let found = store::keys_for_ids(conn, ids).map_err(|e| e.to_string())?;

    let mut keys = Vec::with_capacity(ids.len());
    for &id in ids {
        let row = found.get(&id);
        if let Some(row) = row.filter(|row| unknown || &*row.source != unknown::SOURCE) {
            keys.push(TrackKey {
                source: row.source.clone(),
                path: row.path.clone(),
                sub: sub_for(id),
            });
        }
    }
    Ok(keys)
}

pub fn browse(library: &Entity<Library>, cx: &mut App) {
    let rx = rox_core::desktop::prompt_for_paths(
        cx,
        "library: add folder",
        PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        },
    );
    let library = library.clone();
    cx.spawn(async move |cx| {
        if let Ok(Ok(Some(mut paths))) = rx.await
            && let Some(root) = paths.pop()
        {
            library
                .update(cx, |library, cx| library.add_root(root, cx))
                .ok();
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{
        Failed, First, LAUNCH_WAIT, Library, ListenAsk, Measure, Phase, Touched, briefly,
        count_coverage, keys_from, listen_stats, read_failed, reason, resolve_m3u_entry,
        watch_sync,
    };
    use rox_library::exclude::Exclusions;
    use rox_library::order::Cut;
    use rox_library::rusqlite;
    use rox_library::{playlists, store};

    /// A rooted test path as this platform writes one, and the file URI for it.
    fn absolute(path: &str) -> String {
        match cfg!(windows) {
            true => format!("C:{}", path.replace('/', "\\")),
            false => path.to_owned(),
        }
    }

    fn uri(path: &str) -> String {
        match cfg!(windows) {
            true => format!("file:///C:{path}"),
            false => format!("file://{path}"),
        }
    }

    #[test]
    fn the_coverage_counts_match_the_librarys_own_reads() {
        use rox_library::rusqlite::params;

        const MODEL: &str = "probe";
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let conn = store::open(&db).unwrap();
        store::init_schema(&conn).unwrap();

        // Every kind of gain and tempo, one described track, and title twins on different
        // albums, so a recording lookup has rows to ask about.
        let rows = [
            (Some(-6.0), 0, Some(120.0), 0),
            (Some(-3.0), 1, Some(90.0), 1),
            (None, 0, None, 2),
            (None, 0, None, 0),
        ];
        for (i, (gain, rg_source, bpm, bpm_source)) in rows.into_iter().enumerate() {
            conn.execute(
                "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                                     disc_no, track_no, duration_ms, codec, bitrate,
                                     sample_rate, bit_depth, size, mtime, rg_track_gain,
                                     rg_source, bpm, bpm_source)
                 VALUES (?1, 'Yesterday', 'The Beatles', '', ?1, '', 1965, 0, 1, 125000,
                         'flac', 900, 44100, 16, 1, 1, ?2, ?3, ?4, ?5)",
                params![
                    format!("/m/{i}/yesterday.flac"),
                    gain,
                    rg_source,
                    bpm,
                    bpm_source
                ],
            )
            .unwrap();
        }
        rox_library::embeddings::upsert(&conn, 1, MODEL, &[0.5; 4]).unwrap();

        let counted = count_coverage(&conn, MODEL, true).unwrap();
        assert_eq!(counted.gain.total(), 4);
        assert_eq!(counted.bpm.refused, 1);
        assert_eq!(counted.acoustic.embedded, 1);
        assert!(counted.recordings.unwrap() > 0);
        assert_eq!(
            count_coverage(&conn, MODEL, false).unwrap().recordings,
            None
        );

        // The synchronous reads, one per window.
        let library = Library::loaded_at(db);
        assert_eq!(counted.acoustic, library.acoustic_coverage(MODEL));
        assert_eq!(counted.gain, library.replaygain_breakdown());
        assert_eq!(counted.bpm, library.bpm_breakdown());
        assert_eq!(counted.recordings, Some(library.unidentified_recordings()));
    }

    #[test]
    fn the_listen_stats_match_the_librarys_own_reads() {
        use rox_library::listens::{self, Listen, NamePlays, Rollup, TrackPlays};

        const DAY: i64 = 86_400;
        let now = 1_800_000_000;
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let conn = store::open(&db).unwrap();
        store::init_schema(&conn).unwrap();

        // Listens spread over two years, across three artists and two genres.
        for i in 0..400i64 {
            let listen = Listen {
                track_id: 0,
                played_at: now - i * 2 * DAY + i,
                title: format!("t{}", i % 7),
                artist: ["A", "B", "C"][(i % 3) as usize].into(),
                album: format!("al{}", i % 5),
                genre: ["Rock", "Jazz"][(i % 2) as usize].into(),
                path: format!("/m/{}.flac", i % 7),
            };
            listens::append(&conn, &listen).unwrap();
        }

        let ask = ListenAsk {
            now,
            since: now - 30 * DAY,
            until: i64::MAX,
            chart: (0..=31).map(|day| now - 30 * DAY + day * DAY).collect(),
            names: 10,
            genres: 8,
            recents: 50,
            songs: 5,
            fold: true,
            measure: Measure::Plays,
            before: None,
            artist: None,
            streams: Vec::new(),
        };
        let stats = listen_stats(&conn, &ask, &chrono::Utc).unwrap();
        assert_eq!(stats.total, 400);
        assert!(
            stats.playlists.is_empty() && stats.stations.is_empty(),
            "plays have no playlist or station rollup"
        );
        assert!(stats.range_total > 0 && !stats.recents.is_empty());

        let names = |rows: &[NamePlays]| -> Vec<(String, u64)> {
            rows.iter().map(|r| (r.name.clone(), r.plays)).collect()
        };
        let tracks = |rows: &[TrackPlays]| -> Vec<(String, u64, i64)> {
            rows.iter()
                .map(|r| (r.title.clone(), r.plays, r.last_played))
                .collect()
        };

        // The Stats window's fields read synchronously, one query each.
        let library = Library::loaded_at(db);
        let (since, until) = (ask.since, ask.until);
        assert_eq!(stats.week, library.listens_since(now - 7 * DAY));
        assert_eq!(stats.month, library.listens_since(now - 30 * DAY));
        assert_eq!(stats.year, library.listens_since(now - 365 * DAY));
        assert_eq!(stats.total, library.listens_since(0));
        assert_eq!(stats.range_total, library.listens_between(since, until));
        assert_eq!(stats.imported, library.listens_tally().imported);
        assert_eq!(stats.bars, library.listen_histogram(&ask.chart, until));
        for (got, by, limit) in [
            (&stats.artists, Rollup::Artist, 10),
            (&stats.albums, Rollup::Album, 10),
            (&stats.genres, Rollup::Genre, 8),
        ] {
            let old = library.listen_rollup(by, since, until, limit);
            assert_eq!(names(got), names(&old));
        }
        assert_eq!(
            tracks(&stats.top_tracks),
            tracks(&library.top_tracks(since, until, 10))
        );
        assert_eq!(
            tracks(&stats.recents),
            tracks(&library.recent_listens(since, until, 50))
        );
    }

    const SCAN: Phase = Phase::Scanning {
        done: 40,
        total: 900,
        stopping: false,
    };

    #[test]
    fn the_index_is_cut_once_and_again_after_the_projection_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let conn = store::open(&db).unwrap();
        store::init_schema(&conn).unwrap();

        for (i, album) in ["Early", "Early", "Late"].into_iter().enumerate() {
            conn.execute(
                "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                                     disc_no, track_no, duration_ms, codec, bitrate,
                                     sample_rate, bit_depth, size, mtime)
                 VALUES (?1, 'Song', 'Band', 'Band', ?2, '', 1970, 1, ?3, 1000, 'flac', 900,
                         44100, 16, 1, 1)",
                rusqlite::params![format!("/m/{i}.flac"), album, i as i64 + 1],
            )
            .unwrap();
        }

        let mut library = Library::loaded_at(db);
        let index = library.index().unwrap();
        assert_eq!(library.units(Cut::Album).unwrap().len(), 2);
        assert_eq!(library.units(Cut::Artist).unwrap().len(), 1);
        assert!(std::sync::Arc::ptr_eq(&index, &library.index().unwrap()));
        assert!(std::sync::Arc::ptr_eq(
            &library.units(Cut::Album).unwrap(),
            &library.units(Cut::Album).unwrap()
        ));

        let settings = rox_core::settings::Settings::default();
        let (projection, order, row_by_id) =
            super::load_projection(&library.db_path, &settings.accounts).unwrap();
        library.swap_projection(projection, order, row_by_id);

        let again = library.index().unwrap();
        assert!(!std::sync::Arc::ptr_eq(&index, &again));
        assert!(std::sync::Arc::ptr_eq(again.order(), &library.order()));
    }

    fn sqlite_failure(code: std::ffi::c_int, message: &str) -> rusqlite::Error {
        rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), Some(message.into()))
    }

    #[test]
    fn library_failures_read_as_localised_lines() {
        rox_i18n::pin_thread_locale("en-CA");
        let reason = "forced";
        let error = sqlite_failure(rusqlite::ffi::SQLITE_ABORT, reason);

        let failures = [
            Failed::Open,
            Failed::GenreMerge {
                source: "Synthpop",
                target: "Synth-pop",
            },
            Failed::GenreUnmerge {
                target: "Synth-pop",
            },
            Failed::ClearVectors,
            Failed::ClearTempos,
            Failed::ClearListens,
            Failed::Link,
            Failed::Unlink,
            Failed::Apart,
            Failed::Original,
            Failed::RecordEdit,
            Failed::RecordRename,
            Failed::Rate,
            Failed::Load,
            Failed::PlaylistAdd {
                count: 3,
                name: Some("Road Trip"),
            },
            Failed::PlaylistPlace { name: None },
        ];
        for failed in &failures {
            let line = failed.line(&error);

            // The log gets English words, never the key.
            let attempt = failed.attempt();
            assert!(
                !attempt.is_empty() && !attempt.contains("library-"),
                "{attempt}"
            );

            // A missing key comes back bracketed, so this also proves the key exists.
            assert!(!line.contains('\u{27e6}'), "{line}");
            assert!(line.ends_with(reason), "{line}");
            assert!(line.len() > reason.len() + 2, "{line}");
        }

        // Panels that can't look up the tracks to play show the same line as a failed load.
        assert_eq!(read_failed(reason), Failed::Load.line(&error));

        let merge = failures[1].line(&error);
        assert!(
            merge.contains("Synthpop") && merge.contains("Synth-pop"),
            "{merge}"
        );

        for key in [
            "library-status-cleared-vectors",
            "library-status-cleared-tempos",
            "library-status-cleared-listens",
        ] {
            let line = rox_i18n::t!(key, count = 42u64);
            assert!(line.contains("42") && !line.contains('\u{27e6}'), "{line}");
        }
    }

    #[test]
    fn a_failure_reads_its_cause_in_plain_words() {
        rox_i18n::pin_thread_locale("en-CA");
        use rusqlite::ffi;

        let coded = [
            (ffi::SQLITE_FULL, "library-reason-disk-full"),
            (ffi::SQLITE_READONLY, "library-reason-read-only"),
            (ffi::SQLITE_CANTOPEN, "library-reason-read-only"),
            (ffi::SQLITE_CORRUPT, "library-reason-damaged"),
            (ffi::SQLITE_NOTADB, "library-reason-damaged"),
            (ffi::SQLITE_BUSY, "library-reason-busy"),
            (ffi::SQLITE_LOCKED, "library-reason-busy"),
        ];
        for (code, key) in coded {
            let line = reason(&sqlite_failure(code, "raw words"));
            assert_eq!(line, rox_i18n::t!(key), "{key}");
            assert!(!line.contains('\u{27e6}'), "{line}");
        }

        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        store::init_schema(&store::open(&db).unwrap()).unwrap();

        // Another writer holds the file and this one won't wait.
        let holder = store::open(&db).unwrap();
        holder.execute_batch("BEGIN IMMEDIATE").unwrap();
        let conn = store::open(&db).unwrap();
        conn.busy_timeout(Duration::ZERO).unwrap();
        let busy = playlists::ensure_favourites(&conn, 1).unwrap_err();
        assert_eq!(reason(&busy), rox_i18n::t!("library-reason-busy"));
        holder.execute_batch("ROLLBACK").unwrap();

        // A cause SQLite has no plain word for reads as SQLite put it.
        conn.execute_batch(
            "CREATE TEMP TRIGGER refuse BEFORE INSERT ON playlists
             BEGIN SELECT RAISE(ABORT, 'forced'); END;",
        )
        .unwrap();
        let forced = playlists::create(&conn, "Road Trip", 1).unwrap_err();
        assert_eq!(reason(&forced), "forced");
    }

    #[test]
    fn the_library_phase_tells_loading_scanning_empty_and_filled_apart() {
        assert_eq!(Phase::of(0, true, None, false, true), Phase::Loading);
        assert_eq!(Phase::of(0, true, None, false, false), Phase::Loading);
        assert_eq!(Phase::of(0, true, Some(SCAN), false, true), SCAN);
        assert_eq!(
            Phase::of(0, false, None, false, false),
            Phase::Empty { folders: false }
        );
        assert_eq!(
            Phase::of(0, false, None, false, true),
            Phase::Empty { folders: true }
        );
        assert_eq!(Phase::of(12, false, None, false, true), Phase::Filled);
    }

    #[test]
    fn a_library_that_didnt_open_is_never_called_empty() {
        for folders in [false, true] {
            assert_eq!(Phase::of(0, false, None, true, folders), Phase::Unopened);
        }
        assert_eq!(Phase::of(0, true, None, true, true), Phase::Loading);
        assert_eq!(Phase::of(0, true, Some(SCAN), true, true), SCAN);
        assert_eq!(Phase::of(12, false, None, true, true), Phase::Filled);
    }

    #[test]
    fn only_a_stale_watched_launch_or_a_fresh_library_scans_first() {
        let roots = [std::path::PathBuf::from("/m")];

        assert!(First::Launch { stale: true }.scans(true, &roots));
        assert!(!First::Launch { stale: true }.scans(false, &roots));
        assert!(!First::Launch { stale: false }.scans(true, &roots));
        assert!(First::Fresh.scans(false, &roots));
        assert!(!First::Fresh.scans(true, &[]));
    }

    // Through `briefly` with the favourites write alone: the departed-source prune reads the
    // accounts settings, which would make a data folder.
    #[test]
    fn the_launch_writes_step_aside_for_another_writer_then_land() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        store::init_schema(&store::open(&db).unwrap()).unwrap();

        let other = store::open(&db).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();

        let at = std::time::Instant::now();
        let favourites = |conn: &mut rox_library::rusqlite::Connection| {
            rox_library::playlists::ensure_favourites(conn, 100)
        };

        let held = briefly(&mut store::open(&db).unwrap(), favourites);
        assert!(held.is_err_and(|e| store::is_busy(&e)));
        assert!(at.elapsed() < LAUNCH_WAIT * 10, "waited {:?}", at.elapsed());

        other.execute_batch("COMMIT").unwrap();
        let mut conn = store::open(&db).unwrap();
        briefly(&mut conn, favourites).unwrap();
        assert!(
            rox_library::playlists::favourites_id(&conn)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn tracks_landing_mid_scan_fill_the_library_before_the_scan_ends() {
        assert_eq!(Phase::of(512, true, Some(SCAN), false, true), Phase::Filled);
        assert_eq!(Phase::of(512, true, None, false, true), Phase::Filled);
        assert!(SCAN.waiting() && Phase::Loading.waiting());
        assert!(!Phase::Filled.waiting() && !Phase::Empty { folders: true }.waiting());
    }

    #[test]
    fn a_play_context_keeps_an_unknown_row_as_its_own_key() {
        let mut conn = rox_library::rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &[plain_row("/m/Album/local.mp3")]).unwrap();
        let local =
            store::queue_meta_for_key(&conn, rox_library::cue::LOCAL, "/m/Album/local.mp3", 0)
                .unwrap()
                .id
                .unwrap();
        let unknown = rox_library::unknown::row(&conn, "Artist", "Song", "").unwrap();

        let browse = keys_from(&conn, &[local, unknown], false, |_| 0).unwrap();
        assert_eq!(browse.len(), 1, "an Unknown row has nothing to open");

        let queued = keys_from(&conn, &[local, unknown], true, |_| 0).unwrap();
        assert_eq!(queued.len(), 2);
        assert_eq!(&*queued[1].source, rox_library::unknown::SOURCE);
        assert_eq!(
            queued[1].origin(),
            rox_library::cue::Origin::Unknown,
            "the player reads this as a placeholder"
        );
    }

    #[test]
    fn watch_sync_reindexes_present_and_prunes_gone() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-watch-sync");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Album")).unwrap();
        let roots = vec![dir.clone()];

        let mut conn = store::open(&dir.join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();

        let one = dir.join("Album").join("1.mp3");
        let two = dir.join("Album").join("2.mp3");
        std::fs::write(&one, b"not audio").unwrap();
        std::fs::write(&two, b"not audio").unwrap();
        std::fs::write(dir.join("Album").join("cover.jpg"), b"jpeg").unwrap();
        let mut touched = Touched::default();
        watch_sync(
            &mut conn,
            vec![
                one.clone(),
                two.clone(),
                dir.join("Album").join("cover.jpg"),
            ],
            Vec::new(),
            &roots,
            &Exclusions::default(),
            &mut touched,
        )
        .unwrap();
        assert_eq!(store::count(&conn).unwrap(), 2);
        touched.changed.sort_unstable();
        touched.changed.dedup();
        assert_eq!(touched.changed.len(), 2);
        assert!(touched.removed.is_empty());

        let one_id = store::id_for_path(&conn, rox_library::cue::LOCAL, one.to_str().unwrap())
            .unwrap()
            .unwrap();
        let renamed = dir.join("Album").join("renamed.mp3");
        std::fs::rename(&one, &renamed).unwrap();
        let mut touched = Touched::default();
        let s = watch_sync(
            &mut conn,
            vec![one.clone(), renamed.clone()],
            vec![(one.clone(), renamed.clone())],
            &roots,
            &Exclusions::default(),
            &mut touched,
        )
        .unwrap();
        assert!(touched.changed.contains(&one_id));
        assert!(touched.removed.is_empty());
        assert_eq!(s.renamed, 1);
        assert_eq!(
            store::id_for_path(&conn, rox_library::cue::LOCAL, renamed.to_str().unwrap()).unwrap(),
            Some(one_id),
            "a correlated rename keeps the id"
        );
        assert!(
            store::id_for_path(&conn, rox_library::cue::LOCAL, one.to_str().unwrap())
                .unwrap()
                .is_none()
        );
        assert_eq!(store::count(&conn).unwrap(), 2);

        std::fs::remove_file(&two).unwrap();
        let mut touched = Touched::default();
        watch_sync(
            &mut conn,
            vec![two.clone()],
            Vec::new(),
            &roots,
            &Exclusions::default(),
            &mut touched,
        )
        .unwrap();
        assert_eq!(store::count(&conn).unwrap(), 1);
        assert_eq!(touched.removed.len(), 1);
        assert!(
            store::id_for_path(&conn, rox_library::cue::LOCAL, renamed.to_str().unwrap())
                .unwrap()
                .is_some()
        );

        std::fs::remove_dir_all(dir.join("Album")).unwrap();
        watch_sync(
            &mut conn,
            vec![dir.join("Album")],
            Vec::new(),
            &roots,
            &Exclusions::default(),
            &mut Touched::default(),
        )
        .unwrap();
        assert_eq!(store::count(&conn).unwrap(), 0);

        std::fs::create_dir_all(dir.join("Album")).unwrap();
        std::fs::write(&one, b"not audio").unwrap();
        watch_sync(
            &mut conn,
            vec![one.clone()],
            Vec::new(),
            &roots,
            &Exclusions::default(),
            &mut Touched::default(),
        )
        .unwrap();
        assert_eq!(store::count(&conn).unwrap(), 1);
        let _ = std::fs::remove_dir_all(&dir);
        watch_sync(
            &mut conn,
            vec![dir.clone()],
            Vec::new(),
            &roots,
            &Exclusions::default(),
            &mut Touched::default(),
        )
        .unwrap();
        assert_eq!(
            store::count(&conn).unwrap(),
            1,
            "a root that reads gone is never pruned"
        );
    }

    #[test]
    fn a_sheet_that_comes_moves_or_goes_touches_its_track() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("music");
        std::fs::create_dir_all(&dir).unwrap();
        let roots = vec![dir.clone()];
        let mut conn = store::open(&tmp.path().join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();
        let (one, two) = (dir.join("1.mp3"), dir.join("2.mp3"));
        for path in [&one, &two] {
            std::fs::write(path, b"not audio").unwrap();
        }
        rox_library::scanner::scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true)
            .unwrap();

        // The tracks the library says have lyrics once the watcher has seen `paths`.
        let mut sync = |paths: Vec<std::path::PathBuf>,
                        renames: Vec<(std::path::PathBuf, std::path::PathBuf)>|
         -> Vec<bool> {
            let mut touched = Touched::default();
            let exclude = Exclusions::default();
            watch_sync(&mut conn, paths, renames, &roots, &exclude, &mut touched).unwrap();
            super::settle_lyrics(&mut conn, &mut touched, tmp.path()).unwrap();

            [&one, &two]
                .iter()
                .map(|path| {
                    let subject = rox_library::lyrics::Subject::File(path.to_path_buf());
                    let ids = rox_library::lyrics::held::tracks(&conn, &subject).unwrap();
                    rox_library::lyrics::held::shown(&conn, ids[0]).unwrap() == 1
                })
                .collect()
        };

        let (first, second) = (dir.join("1.lrc"), dir.join("2.lrc"));
        std::fs::write(&first, "One").unwrap();
        assert_eq!(sync(vec![first.clone()], Vec::new()), [true, false]);

        std::fs::rename(&first, &second).unwrap();
        let moved = vec![(first.clone(), second.clone())];
        assert_eq!(sync(vec![first, second.clone()], moved), [false, true]);

        std::fs::remove_file(&second).unwrap();
        assert_eq!(sync(vec![second], Vec::new()), [false, false]);
    }

    #[test]
    fn watch_sync_renames_across_an_exclusion() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-watch-exclude-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Album")).unwrap();
        let roots = vec![dir.clone()];
        let exclude = Exclusions::new(&["*.bak".to_string()]);

        let mut conn = store::open(&dir.join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();

        let album = dir.join("Album");
        let backup = dir.join("Album.bak");
        for name in ["1.mp3", "2.mp3"] {
            std::fs::write(album.join(name), b"not audio").unwrap();
        }
        watch_sync(
            &mut conn,
            vec![album.clone()],
            Vec::new(),
            &roots,
            &exclude,
            &mut Touched::default(),
        )
        .unwrap();
        assert_eq!(store::count(&conn).unwrap(), 2);

        std::fs::rename(&album, &backup).unwrap();
        let mut touched = Touched::default();
        let s = watch_sync(
            &mut conn,
            Vec::new(),
            vec![(album.clone(), backup.clone())],
            &roots,
            &exclude,
            &mut touched,
        )
        .unwrap();
        assert_eq!(s.renamed, 0, "a rename into a pattern moves nothing");
        assert_eq!(s.removed, 2);
        assert_eq!(touched.removed.len(), 2);
        assert_eq!(store::count(&conn).unwrap(), 0);

        std::fs::write(backup.join("3.mp3"), b"not audio").unwrap();
        watch_sync(
            &mut conn,
            vec![backup.join("3.mp3")],
            Vec::new(),
            &roots,
            &exclude,
            &mut Touched::default(),
        )
        .unwrap();
        assert_eq!(store::count(&conn).unwrap(), 0);

        std::fs::rename(&backup, &album).unwrap();
        let s = watch_sync(
            &mut conn,
            Vec::new(),
            vec![(backup.clone(), album.clone())],
            &roots,
            &exclude,
            &mut Touched::default(),
        )
        .unwrap();
        assert_eq!(s.renamed, 0);
        assert_eq!(s.updated, 3);
        assert_eq!(store::count(&conn).unwrap(), 3);
        assert!(
            store::id_for_path(
                &conn,
                rox_library::cue::LOCAL,
                album.join("3.mp3").to_str().unwrap()
            )
            .unwrap()
            .is_some()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m3u_fragments_round_trip_a_cue_rip() {
        use rox_library::cue::TrackKey;
        use rox_library::m3u;
        use rox_library::playlists::ExportTrack;
        use std::path::{Path, PathBuf};

        let mut conn = rox_library::rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let image = &absolute("/m/Album/disc.flac");
        store::insert_batch(
            &mut conn,
            &[
                cue_row(image, 1, 0, Some(180_000)),
                cue_row(image, 2, 180_000, Some(400_000)),
                cue_row(image, 3, 400_000, None),
                plain_row(&absolute("/m/Album/loose.mp3")),
                plain_row(&absolute("/m/Album/track#2")),
            ],
        )
        .unwrap();

        let keys = [
            TrackKey {
                source: rox_library::cue::local(),
                path: PathBuf::from(image),
                sub: 1,
            },
            TrackKey {
                source: rox_library::cue::local(),
                path: PathBuf::from(image),
                sub: 3,
            },
            TrackKey::from(PathBuf::from(absolute("/m/Album/loose.mp3"))),
            TrackKey::from(PathBuf::from(absolute("/m/Album/track#2"))),
        ];
        let rows: Vec<ExportTrack> = keys
            .iter()
            .map(|key| ExportTrack {
                path: key.to_fragment(),
                title: "Song".into(),
                artist: "X".into(),
                duration_secs: 180,
            })
            .collect();
        let document = m3u::to_m3u8(&rows);
        assert!(document.contains(&absolute("/m/Album/disc.flac#1")));
        assert!(document.contains(&absolute("/m/Album/disc.flac#3")));

        let read: Vec<i64> = m3u::parse(&document)
            .iter()
            .filter_map(|entry| resolve_m3u_entry(&conn, Path::new(&absolute("/m/Album")), entry))
            .collect();
        let want: Vec<i64> = keys
            .iter()
            .map(|key| {
                store::queue_meta_for_key(&conn, &key.source, key.path.to_str().unwrap(), key.sub)
                    .unwrap()
                    .id
                    .expect("every fixture key is in the library")
            })
            .collect();
        assert_eq!(read, want, "each line comes back as the row it was");
        assert_ne!(read[0], read[1]);

        assert_eq!(
            resolve_m3u_entry(&conn, Path::new(&absolute("/m/Album")), "disc.flac#2"),
            store::queue_meta_for_key(&conn, rox_library::cue::LOCAL, image, 2)
                .unwrap()
                .id,
        );
        assert_eq!(
            resolve_m3u_entry(
                &conn,
                Path::new(&absolute("/m/Album")),
                &absolute("/m/gone.flac")
            ),
            None
        );
    }

    #[test]
    fn xspf_fragments_round_trip_a_cue_rip() {
        use rox_library::cue::TrackKey;
        use rox_library::playlists::ExportTrack;
        use rox_library::xspf;
        use std::path::{Path, PathBuf};

        let mut conn = rox_library::rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let image = &absolute("/m/Album/disc one.flac");
        store::insert_batch(
            &mut conn,
            &[
                cue_row(image, 1, 0, Some(180_000)),
                cue_row(image, 2, 180_000, Some(400_000)),
                plain_row(&absolute("/m/Album/loose.mp3")),
            ],
        )
        .unwrap();

        let keys = [
            TrackKey {
                source: rox_library::cue::local(),
                path: PathBuf::from(image),
                sub: 2,
            },
            TrackKey {
                source: rox_library::cue::local(),
                path: PathBuf::from(image),
                sub: 1,
            },
            TrackKey::from(PathBuf::from(absolute("/m/Album/loose.mp3"))),
        ];
        let rows: Vec<ExportTrack> = keys
            .iter()
            .map(|key| ExportTrack {
                path: key.to_fragment(),
                title: "Song".into(),
                artist: "X".into(),
                duration_secs: 180,
            })
            .collect();
        let document = xspf::to_xspf(&rows);
        assert!(
            document.contains(&format!(
                "<location>{}</location>",
                uri("/m/Album/disc%20one.flac#2")
            )),
            "{document}"
        );

        let read: Vec<i64> = xspf::parse(&document)
            .iter()
            .filter_map(|entry| resolve_m3u_entry(&conn, Path::new(&absolute("/m/Album")), entry))
            .collect();
        let want: Vec<i64> = keys
            .iter()
            .map(|key| {
                store::queue_meta_for_key(&conn, &key.source, key.path.to_str().unwrap(), key.sub)
                    .unwrap()
                    .id
                    .expect("every fixture key is in the library")
            })
            .collect();
        assert_eq!(read, want, "each location comes back as the row it was");
        assert_ne!(read[0], read[1]);
    }

    fn plain_row(path: &str) -> rox_library::TrackRow {
        rox_library::TrackRow {
            remote_url: String::new(),
            remote_live: false,
            title_sort: String::new(),
            artist_sort: String::new(),
            album_artist_sort: String::new(),
            album_sort: String::new(),
            path: path.to_string(),
            sub: 0,
            cue: None,
            title: "Song".into(),
            artist: "X".into(),
            album_artist: "X".into(),
            album: "Album".into(),
            genre: String::new(),
            comment: String::new(),
            composer: String::new(),
            recording_id: String::new(),
            isrc: String::new(),
            month: 0,
            day: 0,
            year: 0,
            disc_no: 0,
            track_no: 0,
            duration_ms: 180_000,
            codec: "flac".into(),
            bitrate_kbps: 0,
            sample_rate_hz: 0,
            bit_depth: 0,
            rating: 0,
            replay_gain: Default::default(),
            bpm: None,
            size: 0,
            mtime: 0,
            ..Default::default()
        }
    }

    fn cue_row(path: &str, sub: u16, start_ms: u32, end_ms: Option<u32>) -> rox_library::TrackRow {
        rox_library::TrackRow {
            remote_url: String::new(),
            remote_live: false,
            sub,
            track_no: sub,
            cue: Some(rox_library::CueSlice {
                cue_path: "/m/Album/disc.cue".into(),
                span: rox_library::cue::Span { start_ms, end_ms },
            }),
            ..plain_row(path)
        }
    }

    mod opening {
        use std::cell::RefCell;
        use std::path::Path;
        use std::rc::Rc;
        use std::sync::{Arc, OnceLock};

        use gpui::{AppContext as _, Entity, TestAppContext};
        use rox_core::settings::Settings;
        use rox_library::projection::Projection;
        use rox_library::rusqlite::Connection;
        use rox_library::store;
        use rox_library::watch::WatchBatch;

        use crate::catalog::{
            LOCK_RETRY, Library, LibraryEvent, Prestarted, UNCLAIMED, prestart_at,
        };

        fn library(
            db: &Path,
            cx: &mut TestAppContext,
        ) -> (Entity<Library>, Rc<RefCell<Vec<&'static str>>>) {
            let library = cx.new(|cx| Library::at(db.to_path_buf(), Settings::default(), cx));

            let seen = Rc::new(RefCell::new(Vec::new()));
            let log = seen.clone();
            cx.update(|cx| {
                cx.subscribe(&library, move |_, event, _| {
                    log.borrow_mut().push(match event {
                        LibraryEvent::Opened => "opened",
                        LibraryEvent::OpenFailed => "failed",
                        LibraryEvent::Updated => "updated",
                        _ => "other",
                    })
                })
                .detach()
            });
            (library, seen)
        }

        fn files(dir: &Path) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(dir)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }

        #[test]
        fn a_status_in_albums_swaps_only_the_total() {
            use crate::catalog::{WatchSummary, status_line};

            rox_i18n::pin_thread_locale("en-CA");
            let updated = WatchSummary {
                updated: 2,
                ..Default::default()
            };

            assert_eq!(status_line(30, None, None, None), "30 tracks");
            assert_eq!(status_line(30, Some(4), None, None), "4 albums");
            assert_eq!(
                status_line(30, Some(4), None, Some(&updated)),
                "4 albums (2 updated)"
            );
        }

        #[gpui::test]
        fn a_batch_of_writes_holds_the_watchers_news_until_its_done(cx: &mut TestAppContext) {
            let tmp = tempfile::tempdir().unwrap();
            let (library, seen) = library(&tmp.path().join("library.db"), cx);
            cx.run_until_parked();
            seen.borrow_mut().clear();

            let changed = |name: &str| WatchBatch {
                paths: vec![tmp.path().join(name)],
                renames: Vec::new(),
            };
            let hold = library.update(cx, |library, cx| {
                let hold = library.hold_watch(cx);
                library.note_changes(changed("ours.flac"), cx);
                library.note_changes(changed("theirs.flac"), cx);
                hold
            });
            cx.run_until_parked();
            assert!(seen.borrow().is_empty(), "nothing reloads during the batch");

            library.update(cx, |library, _| {
                library.settle_self_writes(&[tmp.path().join("ours.flac")]);
                assert_eq!(
                    library.pending.len(),
                    1,
                    "the other file is still to be read"
                );
            });

            drop(hold);
            cx.run_until_parked();
            library.update(cx, |library, _| assert!(library.pending.is_empty()));
            assert!(seen.borrow().contains(&"updated"));
        }

        #[gpui::test]
        fn an_album_and_an_artist_are_named_by_the_tracks_that_share_them(cx: &mut TestAppContext) {
            let tmp = tempfile::tempdir().unwrap();
            let (library, _) = library(&tmp.path().join("library.db"), cx);
            cx.run_until_parked();

            library.update(cx, |library, _| {
                let conn = Connection::open_in_memory().unwrap();
                store::init_schema(&conn).unwrap();
                conn.execute_batch(
                    "INSERT INTO tracks (id, source, path, title, artist, album_artist, album,
                                         genre, year, disc_no, track_no, duration_ms, size, mtime)
                     VALUES (1, 'local', '/m/1', 'T', 'Ann', 'Ann', 'Hits', '', 0, 2, 1, 0, 0, 0),
                            (2, 'local', '/m/2', 'T', 'Ann, Bob', 'Ann', 'Hits', '', 0, 1, 2, 0, 0, 0),
                            (3, 'local', '/m/3', 'T', 'Bob', 'Various Artists', 'Mix', '', 0, 1, 1, 0, 0, 0),
                            (4, 'local', '/m/4', 'T', 'Cy', 'Various Artists', 'Mix', '', 0, 1, 2, 0, 0, 0),
                            (5, 'local', '/m/5', 'T', '', '', '', '', 0, 0, 0, 0, 0, 0),
                            (6, 'plugin:demo', 'x/1', 'T', 'Dee', 'Dee', 'Far', '', 0, 1, 1, 0, 0, 0),
                            (7, 'plugin:demo', 'x/2', 'T', 'Dee', 'Dee', 'Far', '', 0, 1, 2, 0, 0, 0),
                            (8, 'local', '/m/8', 'T', 'Eve; Fay', 'Eve; Fay', 'Duo', '', 0, 1, 1, 0, 0, 0),
                            (9, 'local', '/m/9', 'T', 'Fay', 'Fay', 'Solo', '', 0, 1, 1, 0, 0, 0)",
                )
                .unwrap();
                let projection = Arc::new(Projection::load_serial(&conn, true).unwrap());
                library.row_by_id = projection
                    .db_id
                    .iter()
                    .enumerate()
                    .map(|(row, &id)| (id, row as u32))
                    .collect();
                library.order = Arc::new(projection.sort_canonical());
                library.index = OnceLock::new();
                library.projection = Some(projection);

                let ids = |rows: Vec<u32>| -> Vec<i64> {
                    let projection = library.projection().unwrap();
                    rows.iter()
                        .map(|&row| projection.db_id[row as usize])
                        .collect()
                };
                let album = |ids: &[i64]| library.shared_album(ids);
                let named = |artist: &str, title: &str| Some((artist.into(), title.into()));

                assert_eq!(ids(library.album_rows("Ann", "Hits")), [2, 1]);
                assert_eq!(album(&[1, 2]), named("Ann", "Hits"));
                assert_eq!(album(&[1, 3]), None);
                assert_eq!(album(&[5]), None, "a track on no album names none");
                assert_eq!(album(&[99]), None, "nor does one the library hasn't got");
                assert_eq!(album(&[]), None);

                assert_eq!(library.shared_artists(&[8]), ["Eve", "Fay"]);
                assert_eq!(library.shared_artists(&[8, 9]), ["Fay"]);
                assert!(library.shared_artists(&[1, 8]).is_empty());
                assert_eq!(ids(library.artist_rows("Fay")), [8, 9]);

                // An album only a plugin has is an album like another.
                assert_eq!(album(&[6]), named("Dee", "Far"));
                assert_eq!(ids(library.album_rows("Dee", "Far")), [6, 7]);

                let artist = |ids: &[i64]| library.shared_artist(ids);
                assert_eq!(artist(&[1, 2]).as_deref(), Some("Ann"));
                assert_eq!(artist(&[3]).as_deref(), Some("Bob"));
                assert_eq!(artist(&[3, 4]).as_deref(), Some("Various Artists"));
                assert_eq!(artist(&[1, 3]), None);
                assert_eq!(artist(&[5]), None);

                assert_eq!(ids(library.artist_rows("Ann")), [2, 1]);
                assert_eq!(ids(library.artist_rows("Cy")), [4], "a guest on a compilation");
            });
        }

        #[gpui::test]
        fn the_open_lands_once_and_brings_the_first_load(cx: &mut TestAppContext) {
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let (library, seen) = library(&db, cx);

            assert!(library.read_with(cx, |library, _| library.opening()));
            assert!(store::is_settling(&db), "held from the constructor on");
            assert!(store::open(&db).is_err_and(|e| store::is_busy(&e)));

            cx.run_until_parked();
            let seen = seen.borrow();
            assert_eq!(seen.iter().filter(|e| **e == "opened").count(), 1);
            let opened = seen.iter().position(|e| *e == "opened").unwrap();
            assert!(seen[opened..].contains(&"updated"), "{seen:?}");

            library.read_with(cx, |library, _| {
                assert!(!library.opening());
                assert!(library.opened());
                assert!(library.projection().is_some());
                assert!(library.busy().is_none());
            });
            assert!(store::open(&db).is_ok());
        }

        const LATE: std::time::Duration = std::time::Duration::from_millis(20);

        /// The job runs on a thread of its own, outside the test executor.
        fn finished(prestarted: &Prestarted) {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
            while prestarted.launched.is_empty() {
                assert!(
                    std::time::Instant::now() < deadline,
                    "the job never finished"
                );
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }

        fn lock_out(db: &Path) -> Connection {
            store::init_schema(&store::open(db).unwrap()).unwrap();

            // An exclusive locking mode keeps the lock past the transaction, readers included.
            let holder = Connection::open(db).unwrap();
            holder
                .pragma_update(None, "locking_mode", "EXCLUSIVE")
                .unwrap();
            holder.execute_batch("BEGIN EXCLUSIVE; COMMIT;").unwrap();
            holder
        }

        #[gpui::test]
        fn a_library_takes_over_the_job_begun_before_the_window(cx: &mut TestAppContext) {
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let prestarted = prestart_at(db.clone(), Settings::default(), UNCLAIMED).unwrap();
            finished(&prestarted);

            let library = cx.new(|cx| Library::adopt(prestarted, cx));
            assert!(library.read_with(cx, |library, _| library.opening()));

            cx.run_until_parked();
            library.read_with(cx, |library, _| {
                assert!(!library.opening());
                assert!(library.opened());
                assert!(library.projection().is_some());
                assert!(library.busy().is_none());
            });
            assert!(store::open(&db).is_ok());
        }

        #[gpui::test]
        fn a_prestart_that_fails_lands_as_a_failed_open(cx: &mut TestAppContext) {
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            std::fs::write(&db, vec![0x5a; 65536]).unwrap();

            let prestarted = prestart_at(db.clone(), Settings::default(), UNCLAIMED).unwrap();
            finished(&prestarted);
            assert!(!store::is_settling(&db), "a failed open lets the hold go");

            let library = cx.new(|cx| Library::adopt(prestarted, cx));
            cx.run_until_parked();
            library.read_with(cx, |library, _| {
                assert!(!library.opening());
                assert!(!library.opened());
                assert!(library.damaged());
                assert!(!library.status().is_empty());
            });
        }

        #[gpui::test]
        fn a_prestart_that_finds_the_file_locked_retries_once_adopted(cx: &mut TestAppContext) {
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let holder = lock_out(&db);

            let prestarted = prestart_at(db.clone(), Settings::default(), UNCLAIMED).unwrap();
            finished(&prestarted);
            assert!(store::is_settling(&db), "the locked result keeps the hold");

            let library = cx.new(|cx| Library::adopt(prestarted, cx));
            cx.run_until_parked();
            library.read_with(cx, |library, _| {
                assert!(library.opening());
                assert!(!library.status().is_empty(), "it says it's waiting");
            });

            drop(holder);
            cx.executor().advance_clock(LOCK_RETRY);
            cx.run_until_parked();
            library.read_with(cx, |library, _| {
                assert!(!library.opening());
                assert!(library.opened());
            });
        }

        #[test]
        fn a_prestart_nobody_takes_over_still_lets_its_hold_go() {
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");

            let prestarted = prestart_at(db.clone(), Settings::default(), UNCLAIMED).unwrap();
            finished(&prestarted);
            assert!(store::open(&db).is_ok());
            drop(prestarted);
        }

        /// Until the job has given its locked result up and finished.
        fn given_up(db: &Path, prestarted: &Prestarted) {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
            while store::is_settling(db) || prestarted.launched.sender_count() > 0 {
                assert!(std::time::Instant::now() < deadline, "never gave up");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }

        #[test]
        fn a_locked_prestart_nobody_takes_over_gives_its_hold_up() {
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let holder = lock_out(&db);

            let prestarted = prestart_at(db.clone(), Settings::default(), LATE).unwrap();
            given_up(&db, &prestarted);
            assert!(prestarted.launched.is_empty());

            drop(holder);
            assert!(store::open(&db).is_ok());
        }

        #[gpui::test]
        fn a_library_after_the_give_up_opens_on_its_own(cx: &mut TestAppContext) {
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let holder = lock_out(&db);

            let prestarted = prestart_at(db.clone(), Settings::default(), LATE).unwrap();
            given_up(&db, &prestarted);
            drop(holder);

            let library = cx.new(|cx| Library::adopt(prestarted, cx));
            cx.run_until_parked();
            library.read_with(cx, |library, _| {
                assert!(!library.opening());
                assert!(library.opened());
            });
        }

        #[gpui::test]
        fn a_file_locked_at_launch_opens_once_the_lock_goes(cx: &mut TestAppContext) {
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            store::init_schema(&store::open(&db).unwrap()).unwrap();

            // An exclusive locking mode keeps the lock past the transaction, readers included.
            let holder = Connection::open(&db).unwrap();
            holder
                .pragma_update(None, "locking_mode", "EXCLUSIVE")
                .unwrap();
            holder.execute_batch("BEGIN EXCLUSIVE; COMMIT;").unwrap();

            let (library, seen) = library(&db, cx);
            cx.run_until_parked();
            library.read_with(cx, |library, _| {
                assert!(library.opening());
                assert!(!library.opened());
                assert!(!library.status().is_empty(), "it says it's waiting");
            });
            assert!(seen.borrow().is_empty(), "{:?}", seen.borrow());

            drop(holder);
            cx.executor().advance_clock(LOCK_RETRY);
            cx.run_until_parked();
            library.read_with(cx, |library, _| {
                assert!(!library.opening());
                assert!(library.opened());
            });
            assert_eq!(seen.borrow().iter().filter(|e| **e == "opened").count(), 1);
        }

        #[gpui::test]
        fn a_file_that_isnt_a_database_fails_and_stays_put(cx: &mut TestAppContext) {
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let garbage = vec![0x5a; 64 * 1024];
            std::fs::write(&db, &garbage).unwrap();

            let (library, seen) = library(&db, cx);
            cx.run_until_parked();
            assert_eq!(*seen.borrow(), ["failed"]);
            library.read_with(cx, |library, _| {
                assert!(library.damaged());
                assert!(!library.opening());
                assert!(!library.opened());
            });

            assert_eq!(std::fs::read(&db).unwrap(), garbage);
            assert_eq!(files(tmp.path()), ["library.db"]);
        }

        #[gpui::test]
        fn a_step_that_fails_says_why_and_leaves_the_library_as_it_was(cx: &mut TestAppContext) {
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let conn = store::open(&db).unwrap();
            store::init_schema(&conn).unwrap();

            // Step 43 adds the intake column, which is already there.
            let before_intake = 42i64;
            conn.pragma_update(None, "user_version", before_intake)
                .unwrap();
            drop(conn);

            let (library, seen) = library(&db, cx);
            cx.run_until_parked();
            assert_eq!(*seen.borrow(), ["failed"]);
            library.read_with(cx, |library, _| {
                assert_eq!(library.phase(), super::super::Phase::Unopened);
                assert!(!library.damaged());
                let why = library.unopened().unwrap();
                assert!(why.contains("duplicate column"), "{why}");
            });

            let conn = store::open(&db).unwrap();
            let version: i64 = conn
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap();
            assert_eq!(version, before_intake);
        }

        #[gpui::test]
        fn starting_fresh_after_a_failed_open_opens_a_new_library(cx: &mut TestAppContext) {
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let garbage = vec![0x5a; 64 * 1024];
            std::fs::write(&db, &garbage).unwrap();

            let (library, seen) = library(&db, cx);
            cx.run_until_parked();
            library.update(cx, |library, cx| {
                library.start_fresh_with(Default::default(), cx)
            });
            cx.run_until_parked();

            assert_eq!(seen.borrow()[..2], ["failed", "opened"]);
            library.read_with(cx, |library, _| {
                assert!(!library.damaged());
                assert!(library.unopened().is_none());
                assert!(library.opened());
            });

            let kept: Vec<String> = files(tmp.path())
                .into_iter()
                .filter(|name| name.contains("-damaged-"))
                .collect();
            assert_eq!(kept.len(), 1, "{kept:?}");
            assert_eq!(std::fs::read(tmp.path().join(&kept[0])).unwrap(), garbage);
            assert!(store::open(&db).is_ok_and(|conn| store::init_schema(&conn).is_ok()));
        }
    }

    mod writes {
        use std::cell::RefCell;
        use std::path::Path;
        use std::rc::Rc;
        use std::time::Duration;

        use gpui::{AppContext as _, Entity, SharedString, TestAppContext};
        use rox_core::settings::Settings;

        use crate::catalog::{FAILURE_HOLD, Library, LibraryEvent, StatusLine};

        /// Two local tracks, so a write has rows to fail on. Returns the first one's id; the
        /// second is the next. They go in after the open: a first load with tracks in it reads
        /// the accounts from the real data folder.
        pub(super) fn seed(library: &Entity<Library>, cx: &mut TestAppContext) -> i64 {
            library.update(cx, |library, _| {
                let conn = library.conn.as_ref().unwrap();
                conn.execute_batch(
                    "INSERT INTO tracks (source, path, title, artist, album_artist, album, genre,
                                         year, track_no, duration_ms, size, mtime)
                     VALUES ('local', '/m/a.flac', 'A', 'B', 'B', 'C', '', 0, 1, 0, 10, 500),
                            ('local', '/m/b.flac', 'D', 'B', 'B', 'C', '', 0, 2, 0, 10, 500)",
                )
                .unwrap();
                conn.query_row("SELECT MIN(id) FROM tracks", [], |row| row.get(0))
                    .unwrap()
            })
        }

        pub(super) fn opened(
            db: &Path,
            cx: &mut TestAppContext,
        ) -> (Entity<Library>, Rc<RefCell<Vec<SharedString>>>) {
            let library = cx.new(|cx| Library::at(db.to_path_buf(), Settings::default(), cx));
            let failed = Rc::new(RefCell::new(Vec::new()));
            let seen = failed.clone();
            cx.update(|cx| {
                cx.subscribe(&library, move |_, event, _| {
                    if let LibraryEvent::WriteFailed(line) = event {
                        seen.borrow_mut().push(line.clone());
                    }
                })
                .detach()
            });
            cx.run_until_parked();
            (library, failed)
        }

        /// A TEMP trigger lives on the Library's own connection, so only its writes fail.
        pub(super) fn refuse(library: &Entity<Library>, sql: &str, cx: &mut TestAppContext) {
            library.update(cx, |library, _| {
                library.conn.as_ref().unwrap().execute_batch(sql).unwrap();
            });
        }

        fn status(library: &Entity<Library>, cx: &mut TestAppContext) -> SharedString {
            library.read_with(cx, |library, _| library.status())
        }

        #[gpui::test]
        fn a_failed_write_leads_the_status_over_the_scan_line_until_the_hold_ends(
            cx: &mut TestAppContext,
        ) {
            rox_i18n::pin_thread_locale("en-CA");
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let (library, failed) = opened(&db, cx);
            let id = seed(&library, cx);
            refuse(
                &library,
                "CREATE TEMP TRIGGER refuse BEFORE UPDATE ON tracks
                 BEGIN SELECT RAISE(ABORT, 'forced'); END;",
                cx,
            );
            library.update(cx, |library, cx| library.rate(id, 80, cx));
            let line = rox_i18n::t!("library-error-rate", reason = "forced");
            assert_eq!(status(&library, cx), line);
            assert!(library.read_with(cx, |library, _| library.failure_held()));
            assert_eq!(*failed.borrow(), std::slice::from_ref(&line));

            // What a refresh landing does to the status underneath.
            library.update(cx, |library, _| {
                library.status = StatusLine::Scan {
                    total: 1,
                    summary: None,
                    watch: None,
                };
            });
            assert_eq!(status(&library, cx), line);

            cx.executor().advance_clock(FAILURE_HOLD / 2);
            library.update(cx, |library, cx| library.rate(id, 60, cx));
            let twice = rox_i18n::t!(
                "library-error-repeated",
                line = line.to_string(),
                count = 2u64
            );
            assert_eq!(status(&library, cx), twice);
            assert_eq!(failed.borrow().len(), 1, "a repeat raises no second event");

            // The repeat started the hold again.
            cx.executor()
                .advance_clock(FAILURE_HOLD / 2 + Duration::from_millis(1));
            assert_eq!(status(&library, cx), twice);

            library.update(cx, |library, _| {
                library.locked = Some("held elsewhere".into())
            });
            assert_eq!(
                status(&library, cx),
                "held elsewhere",
                "the launch lock still leads"
            );
            library.update(cx, |library, _| library.locked = None);

            cx.executor().advance_clock(FAILURE_HOLD);
            let back = status(&library, cx);
            assert_ne!(back, twice);
            assert_eq!(back, crate::catalog::status_line(1, None, None, None));
            assert!(!library.read_with(cx, |library, _| library.failure_held()));
        }

        fn stored(library: &Entity<Library>, id: i64, cx: &mut TestAppContext) -> u8 {
            library.read_with(cx, |library, _| {
                super::super::stored_rating(library.conn.as_ref().unwrap(), id).unwrap()
            })
        }

        #[gpui::test]
        fn a_settle_moves_the_linked_group_and_leaves_a_member_that_moved_on(
            cx: &mut TestAppContext,
        ) {
            rox_i18n::pin_thread_locale("en-CA");
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let (library, failed) = opened(&db, cx);
            let local = seed(&library, cx);

            let plugin = library.update(cx, |library, _| {
                let conn = library.conn.as_mut().unwrap();
                conn.execute_batch(
                    "INSERT INTO tracks (source, path, title, artist, album_artist, album, genre,
                                         year, track_no, duration_ms, size, mtime)
                     VALUES ('plugin:demo', 't1', 'A', 'B', 'B', 'C', '', 0, 1, 0, 0, 500)",
                )
                .unwrap();
                let plugin = conn.last_insert_rowid();
                rox_library::links::link(conn, &[local, plugin]).unwrap();
                plugin
            });

            library.update(cx, |library, cx| library.rate(plugin, 40, cx));
            library.update(cx, |library, cx| library.rate(plugin, 70, cx));
            library.update(cx, |library, cx| {
                library.settle_ratings(&[(plugin, 70, 40)], cx)
            });
            assert_eq!(
                (stored(&library, plugin, cx), stored(&library, local, cx)),
                (40, 40),
                "a refusal puts the whole group back"
            );

            library.update(cx, |library, cx| library.rate(plugin, 70, cx));
            library.update(cx, |library, cx| {
                library.settle_ratings(&[(plugin, 70, 80)], cx)
            });
            assert_eq!(
                (stored(&library, plugin, cx), stored(&library, local, cx)),
                (80, 80),
                "a snapped answer moves the whole group"
            );

            library.update(cx, |library, cx| library.rate(plugin, 70, cx));
            library.update(cx, |library, _| {
                rox_library::store::set_rating(library.conn.as_ref().unwrap(), local, 100).unwrap();
            });
            library.update(cx, |library, cx| {
                library.settle_ratings(&[(plugin, 70, 40)], cx)
            });
            assert_eq!(
                (stored(&library, plugin, cx), stored(&library, local, cx)),
                (40, 100),
                "a member holding something else keeps it"
            );

            // /m/a.flac doesn't exist, so the local member's tag write shows as a failure.
            cx.run_until_parked();
            assert!(
                failed.borrow().iter().any(|line| line.contains("a.flac")),
                "{:?}",
                failed.borrow()
            );
        }

        #[gpui::test]
        fn a_different_failure_replaces_the_held_one_and_tells_again(cx: &mut TestAppContext) {
            rox_i18n::pin_thread_locale("en-CA");
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let (library, failed) = opened(&db, cx);
            let id = seed(&library, cx);

            refuse(
                &library,
                "CREATE TEMP TRIGGER refuse_rate BEFORE UPDATE ON tracks
                 BEGIN SELECT RAISE(ABORT, 'forced'); END;
                 CREATE TEMP TRIGGER refuse_link BEFORE INSERT ON track_links
                 BEGIN SELECT RAISE(ABORT, 'forced'); END;",
                cx,
            );
            library.update(cx, |library, cx| library.rate(id, 80, cx));
            library.update(cx, |library, cx| library.link_tracks(&[id, id + 1], cx));

            let link = rox_i18n::t!("library-error-link", reason = "forced");
            assert_eq!(status(&library, cx), link);
            assert_eq!(failed.borrow().len(), 2);
        }

        #[gpui::test]
        fn a_failed_heart_and_playlist_add_say_so(cx: &mut TestAppContext) {
            rox_i18n::pin_thread_locale("en-CA");
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let (library, failed) = opened(&db, cx);
            let id = seed(&library, cx);
            let trip = library
                .update(cx, |library, cx| library.create_playlist("Road Trip", cx))
                .unwrap();

            refuse(
                &library,
                "CREATE TEMP TRIGGER refuse BEFORE INSERT ON playlist_tracks
                 BEGIN SELECT RAISE(ABORT, 'forced'); END;",
                cx,
            );
            library.update(cx, |library, cx| library.set_favourites(&[id], true, cx));
            let heart = rox_i18n::t!("library-error-favourite", count = 1u64, reason = "forced");
            assert_eq!(status(&library, cx), heart);
            assert_eq!(heart, "Couldn't save the favourite: forced");

            library.update(cx, |library, cx| {
                library.add_to_playlist(trip, &[id, id + 1], cx)
            });
            assert_eq!(
                status(&library, cx),
                "Couldn't add 2 tracks to \"Road Trip\": forced"
            );
            assert_eq!(failed.borrow().len(), 2);
        }

        #[gpui::test]
        fn a_new_playlist_lands_in_its_folder_and_a_failed_move_says_so(cx: &mut TestAppContext) {
            rox_i18n::pin_thread_locale("en-CA");
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let (library, failed) = opened(&db, cx);

            let (mood, smart) = library.update(cx, |library, cx| {
                let mood = library.create_playlist_folder("Mood", None, cx).unwrap();
                let def = rox_library::playlists::SmartDef::default();
                let smart = library.create_smart_playlist("All", &def, Some(mood), cx);
                (
                    mood,
                    rox_library::playlist_folders::Item::Playlist(smart.unwrap()),
                )
            });
            let place = |cx: &mut TestAppContext| {
                library.read_with(cx, |library, _| library.playlist_folders().place(smart))
            };
            assert_eq!(place(cx), Some(mood));

            refuse(
                &library,
                "CREATE TEMP TRIGGER refuse BEFORE DELETE ON playlist_places
                 BEGIN SELECT RAISE(ABORT, 'forced'); END;",
                cx,
            );
            library.update(cx, |library, cx| {
                library.file_playlist_item(smart, None, cx);
            });
            assert_eq!(
                status(&library, cx),
                "Couldn't move it to the folder: forced"
            );
            assert_eq!(failed.borrow().len(), 1);
            assert_eq!(place(cx), Some(mood));
        }

        #[gpui::test]
        fn folder_changes_undo_in_turn_and_skip_a_deleted_playlist(cx: &mut TestAppContext) {
            use rox_library::playlist_folders::Item;

            rox_i18n::pin_thread_locale("en-CA");
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let (library, _) = opened(&db, cx);

            library.update(cx, |library, cx| {
                let mood = library.create_playlist_folder("Mood", None, cx).unwrap();
                let calm = library.create_playlist_folder("Calm", None, cx).unwrap();
                let rain = library.create_playlist("Rain", cx).unwrap();
                let glad = library.create_playlist("Glad", cx).unwrap();
                library.file_new_playlist(rain, Some(calm), cx);
                assert!(!library.undo_playlists(cx), "a new playlist's place stays");

                let path = |library: &Library| {
                    let folders = library.playlist_folders();
                    (
                        folders.playlist_path(rain, "Rain"),
                        folders.playlist_path(glad, "Glad"),
                    )
                };
                let is = |rain: &str, glad: &str| (rain.to_string(), glad.to_string());

                // A rename to the same name and a move to the same place aren't steps.
                library.rename_playlist_folder(calm, "Calm", cx);
                library.file_playlist_item(Item::Playlist(rain), Some(calm), cx);
                assert!(!library.undo_playlists(cx));

                library.file_playlist_item(Item::Folder(calm), Some(mood), cx);
                library.rename_playlist_folder(calm, "Quiet", cx);
                library.delete_playlist_folder(calm, cx);
                library.file_playlist_item(Item::Playlist(glad), Some(mood), cx);
                assert_eq!(path(library), is("Mood / Rain", "Mood / Glad"));

                for now in [
                    is("Mood / Rain", "Glad"),
                    is("Mood / Quiet / Rain", "Glad"),
                    is("Mood / Calm / Rain", "Glad"),
                    is("Calm / Rain", "Glad"),
                ] {
                    assert!(library.undo_playlists(cx));
                    assert_eq!(path(library), now);
                }
                assert!(!library.undo_playlists(cx));

                while library.redo_playlists(cx) {}
                assert_eq!(path(library), is("Mood / Rain", "Mood / Glad"));

                library.delete_playlist(glad, cx);
                assert!(library.undo_playlists(cx), "the move of Glad is skipped");
                assert_eq!(path(library).0, "Mood / Quiet / Rain");

                // Deleting a playlist the folder held leaves the folder's own step in place.
                library.redo_playlists(cx);
                library.delete_playlist(rain, cx);
                assert!(library.playlist_folders().get(calm).is_none());
                assert!(library.undo_playlists(cx));
                assert_eq!(library.playlist_folders().path(calm), "Mood / Quiet");
                assert!(library.playlist_folders().holds_nothing(calm));
            });
        }

        #[gpui::test]
        fn a_mirror_whose_plugin_takes_no_edit_stays_as_its_service_has_it(
            cx: &mut TestAppContext,
        ) {
            rox_i18n::pin_thread_locale("en-CA");
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let (library, _) = opened(&db, cx);
            let id = seed(&library, cx);

            let mirror = library.update(cx, |library, _| {
                let conn = library.conn.as_mut().unwrap();
                let listed = [("p1".to_string(), "Road Trip".to_string())];
                rox_library::source_playlists::put_listed(
                    conn,
                    "plugin:off",
                    &listed,
                    |_| false,
                    |_| false,
                    1,
                )
                .unwrap();
                rox_library::source_playlists::mirrors(conn, "plugin:off").unwrap()[0].id
            });
            let read_only = Some(crate::plugin_playlists::Edits::default());
            assert_eq!(
                library.read_with(cx, |library, _| library.mirror_edits(mirror)),
                read_only
            );

            library.update(cx, |library, cx| library.add_to_playlist(mirror, &[id], cx));
            assert_eq!(
                status(&library, cx),
                "\"Road Trip\" only holds tracks from plugin:off"
            );

            library.update(cx, |library, cx| {
                library.rename_playlist(mirror, "Elsewhere", cx)
            });
            assert_eq!(
                status(&library, cx),
                "\"Road Trip\" can't be changed that way from rox"
            );

            library.update(cx, |library, cx| {
                library.rename_playlist(mirror, "Elsewhere", cx);
                library.delete_playlist(mirror, cx);
                let def = rox_library::playlists::SmartDef::default();
                library.set_playlist_definition(mirror, &def, cx);
            });

            let listed = library.read_with(cx, |library, _| library.playlists());
            let kept = listed
                .iter()
                .find(|playlist| playlist.id == mirror)
                .unwrap();
            assert_eq!(kept.name, "Road Trip");
            assert_eq!(kept.tracks, 0);
            assert_eq!(kept.kind, rox_library::playlists::PlaylistKind::Static);
        }

        #[gpui::test]
        fn a_mirror_takes_no_track_from_another_source(cx: &mut TestAppContext) {
            rox_i18n::pin_thread_locale("en-CA");
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let (library, _) = opened(&db, cx);
            let id = seed(&library, cx);

            let mirror = library.update(cx, |library, _| {
                let conn = library.conn.as_mut().unwrap();
                rox_library::source_playlists::create(conn, "plugin:off", "Fresh", 1).unwrap()
            });

            let why = library.read_with(cx, |library, _| library.playlist_refuses(mirror, &[id]));
            assert_eq!(
                why.as_ref().map(|why| why.as_ref()),
                Some("\"Fresh\" only holds tracks from plugin:off")
            );
            let own = library
                .update(cx, |library, cx| library.create_playlist("Mine", cx))
                .unwrap();
            assert_eq!(
                library.read_with(cx, |library, _| library.playlist_refuses(own, &[id])),
                None
            );
        }

        #[gpui::test]
        fn tracks_added_but_not_placed_say_which_half_failed(cx: &mut TestAppContext) {
            rox_i18n::pin_thread_locale("en-CA");
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let (library, _) = opened(&db, cx);
            let id = seed(&library, cx);
            let trip = library
                .update(cx, |library, cx| library.create_playlist("Road Trip", cx))
                .unwrap();
            library.update(cx, |library, cx| library.add_to_playlist(trip, &[id], cx));
            let first = library.update(cx, |library, _| {
                library
                    .conn
                    .as_ref()
                    .unwrap()
                    .query_row("SELECT id FROM playlist_tracks", [], |row| row.get(0))
                    .unwrap()
            });

            refuse(
                &library,
                "CREATE TEMP TRIGGER refuse BEFORE UPDATE OF position ON playlist_tracks
                 BEGIN SELECT RAISE(ABORT, 'forced'); END;",
                cx,
            );
            library.update(cx, |library, cx| {
                library.add_to_playlist_at(trip, &[id + 1], Some(first), cx)
            });
            assert_eq!(
                status(&library, cx),
                "The tracks were added to \"Road Trip\", but couldn't be put where they were \
                 dropped: forced"
            );

            let count: i64 = library.update(cx, |library, _| {
                library
                    .conn
                    .as_ref()
                    .unwrap()
                    .query_row("SELECT COUNT(*) FROM playlist_tracks", [], |row| row.get(0))
                    .unwrap()
            });
            assert_eq!(count, 2, "the add landed");
        }

        fn members(library: &Entity<Library>, cx: &mut TestAppContext) -> Vec<i64> {
            library.update(cx, |library, _| {
                let conn = library.conn.as_ref().unwrap();
                let mut query = conn
                    .prepare("SELECT track_id FROM playlist_tracks ORDER BY position")
                    .unwrap();
                query
                    .query_map([], |row| row.get(0))
                    .unwrap()
                    .map(Result::unwrap)
                    .collect()
            })
        }

        #[gpui::test]
        fn a_failed_undo_stays_on_the_stack_for_the_next_press(cx: &mut TestAppContext) {
            rox_i18n::pin_thread_locale("en-CA");
            let tmp = tempfile::tempdir().unwrap();
            let db = tmp.path().join("library.db");
            let (library, failed) = opened(&db, cx);
            let id = seed(&library, cx);
            let trip = library
                .update(cx, |library, cx| library.create_playlist("Road Trip", cx))
                .unwrap();
            library.update(cx, |library, cx| library.add_to_playlist(trip, &[id], cx));
            library.update(cx, |library, cx| {
                library.add_to_playlist(trip, &[id + 1], cx)
            });
            let steps = |library: &Entity<Library>, cx: &mut TestAppContext| {
                library.update(cx, |library, _| {
                    let all = library.playlist_undo.steps_mut().count();
                    (all, library.playlist_undo.can_redo())
                })
            };
            assert_eq!(steps(&library, cx), (2, false));

            refuse(
                &library,
                "CREATE TEMP TRIGGER refuse BEFORE DELETE ON playlist_tracks
                 BEGIN SELECT RAISE(ABORT, 'forced'); END;",
                cx,
            );
            assert!(!library.update(cx, |library, cx| library.undo_playlists(cx)));
            let undo = rox_i18n::t!("library-error-playlist-undo", reason = "forced");
            assert_eq!(status(&library, cx), undo);
            assert_eq!(*failed.borrow(), [undo]);
            assert_eq!(
                steps(&library, cx),
                (2, false),
                "the stacks are as they were"
            );
            assert_eq!(members(&library, cx), [id, id + 1]);

            // The next press retries the newest step, and the older one is still there behind it.
            refuse(&library, "DROP TRIGGER refuse", cx);
            assert!(library.update(cx, |library, cx| library.undo_playlists(cx)));
            assert_eq!(members(&library, cx), [id]);
            assert!(library.update(cx, |library, cx| library.undo_playlists(cx)));
            assert!(members(&library, cx).is_empty());
            assert_eq!(failed.borrow().len(), 1);
        }
    }
}
