//! Looks up lyrics for every track in the library that has none and saves the matches rox is
//! sure of, by the same rule and into the same place as the lookup when a track starts. It only
//! runs when the user starts it, and a track that has lyrics is never asked about.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{App, Entity, Global, SharedString};

use rox_core::settings::{data_dir_unmade, lyrics_dir};
use rox_library::lyrics::held::{self, Bare};
use rox_library::lyrics::{SaveError, Source, Subject};
use rox_library::rusqlite::{self, Connection};
use rox_library::text_tags::first_name;
use rox_library::{links, store};
use rox_net::providers::{LookupFailure, LyricsAnswer, TrackQuery};
use rox_services::catalog::Library;
use rox_services::enrichment;
use rox_services::lyrics::{self, LyricsTarget};
use rox_services::lyrics_lookup::{Found, judge};

mod asked;
pub mod single;
#[cfg(test)]
mod tests;

use asked::Asked;
pub use asked::KEPT_DAYS;

/// Seconds a track. LRCLIB allows a client that names itself about 90 requests a minute from one
/// address (lrclib.net/docs), and one a second leaves room for the lookups made while playing.
pub const PACE: f32 = 1.0;

/// LRCLIB asks a pass over a library to wait 200 to 500 ms between one answer and the next
/// request.
const GAP: Duration = Duration::from_millis(200);

const BACKOFF: [Duration; 3] = [
    Duration::from_secs(10),
    Duration::from_secs(30),
    Duration::from_secs(90),
];

/// A provider that wants to be left alone for longer than this ends the run.
const LONGEST_WAIT: Duration = Duration::from_secs(600);

const SAVE_FAILURES: usize = 10;

/// How often the library hears of the sheets saved. Each time costs every open panel a redraw.
const SETTLE: Duration = Duration::from_secs(30);

const CANCEL_SLICE: Duration = Duration::from_millis(100);

/// Shared by a run and the lookups of one track, so both together keep to `PACE`.
static PACER: Mutex<Pacer> = Mutex::new(Pacer {
    sent: None,
    answered: None,
    quiet_until: None,
});

#[derive(Default)]
pub struct Progress {
    done: AtomicUsize,
    total: AtomicUsize,
    found: AtomicUsize,
    failed: AtomicUsize,
    current: Mutex<String>,
    cancel: AtomicBool,
    pace: rox_core::pace::Pace,
}

impl Progress {
    pub fn done(&self) -> usize {
        self.done.load(Ordering::Relaxed)
    }

    pub fn total(&self) -> usize {
        self.total.load(Ordering::Relaxed)
    }

    pub fn found(&self) -> usize {
        self.found.load(Ordering::Relaxed)
    }

    pub fn failed(&self) -> usize {
        self.failed.load(Ordering::Relaxed)
    }

    pub fn current(&self) -> String {
        self.current.lock().unwrap().clone()
    }

    pub fn stopping(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn eta_secs(&self) -> Option<f64> {
        self.pace.eta_secs(self.done(), self.total())
    }

    fn keep_going(&self) -> bool {
        !self.cancel.load(Ordering::Relaxed)
    }
}

/// Why a run ended before its last track.
#[derive(Clone, Debug, PartialEq)]
enum Halt {
    /// Every provider was switched off.
    Off,
    Provider(String),
    Saving(String),
    Library(String),
}

impl Halt {
    fn reason(&self) -> SharedString {
        match self {
            Halt::Off => rox_i18n::t!("tasks-lyrics-no-provider"),
            Halt::Provider(error) => {
                rox_i18n::t!("tasks-lyrics-provider-down", error = error.clone())
            }
            Halt::Saving(error) => {
                rox_i18n::t!("tasks-lyrics-save-failed", error = error.clone())
            }
            Halt::Library(error) => error.clone().into(),
        }
    }
}

impl From<rusqlite::Error> for Halt {
    fn from(e: rusqlite::Error) -> Self {
        Halt::Library(e.to_string())
    }
}

#[derive(Default)]
struct Running(Option<Arc<Progress>>);

impl Global for Running {}

#[derive(Default)]
struct LastFailure(Option<SharedString>);

impl Global for LastFailure {}

pub fn progress(cx: &App) -> Option<Arc<Progress>> {
    cx.try_global::<Running>().and_then(|r| r.0.clone())
}

pub fn last_failure(cx: &App) -> Option<SharedString> {
    cx.try_global::<LastFailure>().and_then(|r| r.0.clone())
}

pub fn stop(cx: &mut App) {
    if let Some(progress) = progress(cx) {
        progress.cancel.store(true, Ordering::Relaxed);
    }
}

pub fn start(library: Entity<Library>, cx: &mut App) {
    if progress(cx).is_some() || !enrichment::lyrics_available() {
        return;
    }
    let progress = Arc::new(Progress::default());
    cx.set_global(Running(Some(progress.clone())));
    cx.set_global(LastFailure(None));
    crate::tasks_window::repaint_while_running(cx);
    cx.on_app_quit({
        let progress = progress.clone();
        move |_| {
            progress.cancel.store(true, Ordering::Relaxed);
            async {}
        }
    })
    .detach();

    let db_path = library.read(cx).db_path();
    let (saved, sheets) = async_channel::unbounded();
    let work = cx.background_executor().spawn({
        let progress = progress.clone();
        async move {
            let dir = lyrics_dir();
            let saved = |subject| {
                saved.try_send(subject).ok();
            };
            run(&db_path, &Desk::live(&dir, &saved), &progress)
        }
    });

    cx.spawn(async move |cx| {
        let mut owed: Vec<Subject> = Vec::new();
        let mut settled = Instant::now();
        while let Ok(subject) = sheets.recv().await {
            cx.update(|cx| {
                library.update(cx, |library, _| library.note_lyrics_write(&subject));
                crate::lyrics::show(&subject, cx);
            })
            .ok();
            owed.push(subject);

            if settled.elapsed() >= SETTLE {
                settle(&library, &std::mem::take(&mut owed), cx);
                settled = Instant::now();
            }
        }
        settle(&library, &owed, cx);

        let ended = work.await;
        cx.update(|cx| {
            cx.set_global(Running(None));
            log::info!(
                "lyrics: {} saved over {} tracks",
                progress.found(),
                progress.done()
            );

            if let Err(halt) = ended {
                log::error!("lyrics: {halt:?}");
                cx.set_global(LastFailure(Some(halt.reason())));
            }
        })
        .ok();
    })
    .detach();
}

fn settle(library: &Entity<Library>, owed: &[Subject], cx: &mut gpui::AsyncApp) {
    if !owed.is_empty() {
        library
            .update(cx, |library, cx| library.lyrics_saved_all(owed, cx))
            .ok();
    }
}

#[derive(Clone, Copy, Default)]
pub struct Coverage {
    /// Tracks a run would ask about.
    pub missing: u64,
    /// Tracks without lyrics that had no sure match, still too recent to ask about again.
    pub no_match: u64,
    pub total: u64,
}

/// `providers` is `enrichment::lyrics_providers`: a track is asked about again once they change.
pub fn coverage(conn: &Connection, providers: &[String]) -> rusqlite::Result<Coverage> {
    let bare = held::bare(conn)?;
    if bare.is_empty() {
        return Ok(Coverage {
            total: local_total(conn)?,
            ..Coverage::default()
        });
    }

    let asked = Asked::read(&data_dir_unmade().join("lyrics"), now_secs());
    let missing = bare
        .iter()
        .filter(|track| !asked.holds(&query(track), providers))
        .count();

    Ok(Coverage {
        missing: missing as u64,
        no_match: (bare.len() - missing) as u64,
        total: local_total(conn)?,
    })
}

fn local_total(conn: &Connection) -> rusqlite::Result<u64> {
    Ok(store::sources(conn)?
        .into_iter()
        .find(|(source, _)| source == rox_library::cue::LOCAL)
        .map_or(0, |(_, count)| count as u64))
}

/// What a run works with, apart from the library.
struct Desk<'a> {
    dir: &'a Path,
    interval: Duration,
    gap: Duration,
    pacer: &'a Mutex<Pacer>,
    backoff: [Duration; 3],
    providers: &'a dyn Fn() -> Vec<String>,
    ask: &'a dyn Fn(&TrackQuery) -> Result<LyricsAnswer, LookupFailure>,
    target: &'a dyn Fn(&Subject) -> Source,
    saved: &'a dyn Fn(Subject),
}

impl<'a> Desk<'a> {
    /// The providers the user switched on, and the place they save lyrics to.
    fn live(dir: &'a Path, saved: &'a dyn Fn(Subject)) -> Desk<'a> {
        Desk {
            dir,
            interval: Duration::from_secs_f32(PACE),
            gap: GAP,
            pacer: &PACER,
            backoff: BACKOFF,
            providers: &enrichment::lyrics_providers,
            ask: &enrichment::sweep_lyrics,
            target: &lyrics::save_target,
            saved,
        }
    }
}

fn run(db_path: &Path, desk: &Desk, progress: &Progress) -> Result<(), Halt> {
    let mut conn = store::open(db_path)?;
    let mut asked = Asked::open(desk.dir, now_secs());
    let providers = (desk.providers)();
    let work: Vec<i64> = held::bare(&conn)?
        .iter()
        .filter(|track| !asked.holds(&query(track), &providers))
        .map(|track| track.id)
        .collect();
    progress.total.store(work.len(), Ordering::Relaxed);
    progress.pace.begin();

    let mut failures = 0;
    let mut save_failures = 0;
    for id in work {
        if !progress.keep_going() {
            break;
        }

        let Some((target, linked)) = prepare(&mut conn, id, desk.dir)? else {
            progress.done.fetch_add(1, Ordering::Relaxed);
            continue;
        };
        *progress.current.lock().unwrap() = target.label();

        // With its drive unplugged, a track's own sheet can't be told from one it never had.
        let into = (desk.target)(&target.subject);
        if !target
            .file()
            .is_some_and(|file| file.is_file() && takes(file, &into))
        {
            progress.failed.fetch_add(1, Ordering::Relaxed);
            progress.done.fetch_add(1, Ordering::Relaxed);
            continue;
        }

        let providers = (desk.providers)();
        if providers.is_empty() {
            return Err(Halt::Off);
        }

        let heard = ask(&target.query, desk, progress)?;
        if !matches!(heard, Heard::Cancelled) {
            progress.done.fetch_add(1, Ordering::Relaxed);
        }

        match heard {
            Heard::Sure(text) => {
                failures = 0;

                match lyrics::save_if_bare(&target.subject, &linked, &into, &text, desk.dir) {
                    Ok(true) => {
                        save_failures = 0;
                        progress.found.fetch_add(1, Ordering::Relaxed);

                        let ids = held::tracks(&conn, &target.subject)?;
                        held::settle(&mut conn, &ids, desk.dir)?;
                        (desk.saved)(target.subject);
                    }

                    Ok(false) => {}

                    Err(e) => {
                        let error = rox_services::tag_errors::describe_lyrics(&e).to_string();
                        log::warn!("lyrics: saving failed: {error}");
                        progress.failed.fetch_add(1, Ordering::Relaxed);

                        // A file the tag writer won't touch says nothing of the next one.
                        if matches!(&e, SaveError::Tag(e) if e.refusal().is_some()) {
                            continue;
                        }

                        save_failures += 1;
                        if save_failures >= SAVE_FAILURES {
                            return Err(Halt::Saving(error));
                        }
                    }
                }
            }

            Heard::NoMatch => {
                failures = 0;
                asked.note(&target.query, &providers, now_secs());
            }

            Heard::Failed(error) => {
                log::warn!("lyrics: {error}");
                progress.failed.fetch_add(1, Ordering::Relaxed);

                let Some(wait) = desk.backoff.get(failures) else {
                    return Err(Halt::Provider(error));
                };
                failures += 1;
                if !pause(*wait, progress) {
                    break;
                }
            }

            Heard::Cancelled => break,
        }
    }

    Ok(())
}

/// The track as it is by the time its turn comes, hours into a run. None once it has lyrics, a
/// mark, or a linked track's sheet.
fn prepare(
    conn: &mut Connection,
    id: i64,
    dir: &Path,
) -> Result<Option<(LyricsTarget, Vec<Subject>)>, Halt> {
    let Some(track) = held::still_bare(conn, id)? else {
        return Ok(None);
    };

    let members = links::members(conn, id)?;
    let group: Vec<Subject> = store::paths_for(conn, &members)?
        .into_iter()
        .map(|path| Subject::File(path.into()))
        .collect();
    let Some(subject) = lyrics::sheet_holder(&group, dir) else {
        return Ok(None);
    };
    let linked: Vec<Subject> = group.into_iter().filter(|s| *s != subject).collect();

    let (sheet, marked) = lyrics::find_sheet(&subject, &linked, dir);
    if sheet.is_some() || marked {
        held::settle(conn, &members, dir)?;
        return Ok(None);
    }

    let target = LyricsTarget {
        subject,
        query: query(&track),
        plugin: None,
    };
    Ok(Some((target, linked)))
}

fn query(track: &Bare) -> TrackQuery {
    TrackQuery {
        artist: first_name(&track.artist).to_string(),
        title: track.title.clone(),
        album: track.album.clone(),
        duration_secs: (track.duration_ms > 0).then(|| f64::from(track.duration_ms) / 1000.0),
    }
}

/// Whether the file's format has a tag for lyrics, where that's where they're going.
fn takes(file: &Path, into: &Source) -> bool {
    *into != Source::Tag
        || file
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(store::extension_writable)
}

enum Heard {
    Sure(String),
    NoMatch,
    Failed(String),
    Cancelled,
}

fn ask(query: &TrackQuery, desk: &Desk, progress: &Progress) -> Result<Heard, Halt> {
    let mut waits = desk.backoff.iter();
    loop {
        let Some(answer) = ask_paced(query, desk, progress) else {
            return Ok(Heard::Cancelled);
        };

        let (error, asked_for) = match answer {
            Ok(LyricsAnswer { found, failed }) => {
                return Ok(match (judge(found), failed) {
                    (Found::Sure(text), _) => Heard::Sure(text),
                    (_, Some(error)) => Heard::Failed(error),
                    (Found::Unsure(_) | Found::Nothing, None) => Heard::NoMatch,
                });
            }

            Err(e) => match e {
                LookupFailure::Busy { wait, .. } => (e.to_string(), wait),
                _ => return Ok(Heard::Failed(e.to_string())),
            },
        };

        let Some(own) = waits.next() else {
            return Err(Halt::Provider(error));
        };
        let wait = asked_for.unwrap_or(*own);
        if wait > LONGEST_WAIT {
            return Err(Halt::Provider(error));
        }

        log::info!("lyrics: {error}, asking again in {}s", wait.as_secs());
        if !pause(jittered(wait), progress) {
            return Ok(Heard::Cancelled);
        }
    }
}

/// One request, in its turn. None when the run was stopped before it went out.
fn ask_paced(
    query: &TrackQuery,
    desk: &Desk,
    progress: &Progress,
) -> Option<Result<LyricsAnswer, LookupFailure>> {
    if !wait_turn(desk, progress) {
        return None;
    }
    let answer = (desk.ask)(query);

    let mut pacer = desk.pacer.lock().unwrap();
    let now = Instant::now();
    pacer.answered = Some(now);
    pacer.quiet_until = match &answer {
        Err(LookupFailure::Busy { wait, .. }) => now.checked_add(wait.unwrap_or(BACKOFF[0])),
        _ => None,
    };

    Some(answer)
}

/// Up to 30% longer, as LRCLIB asks, so clients turned away together don't come back together.
fn jittered(wait: Duration) -> Duration {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());

    wait + wait.mul_f64(f64::from(nanos % 1000) / 1000.0 * 0.3)
}

#[derive(Default)]
struct Pacer {
    sent: Option<Instant>,
    answered: Option<Instant>,
    /// When a provider that turned a request away will take the next. A run waits it out by
    /// itself, and a lookup of one track is refused until then.
    quiet_until: Option<Instant>,
}

impl Pacer {
    fn due(&self, desk: &Desk) -> Option<Instant> {
        let next = [
            self.sent.map(|at| at + desk.interval),
            self.answered.map(|at| at + desk.gap),
        ];

        next.into_iter().flatten().max()
    }
}

/// Takes the next slot for a request. Somebody else can take it during the wait, so it's looked
/// at again after each. False when the run was stopped.
fn wait_turn(desk: &Desk, progress: &Progress) -> bool {
    loop {
        let left = {
            let mut pacer = desk.pacer.lock().unwrap();
            let now = Instant::now();
            let left = pacer
                .due(desk)
                .map_or(Duration::ZERO, |due| due.saturating_duration_since(now));
            if left.is_zero() && progress.keep_going() {
                pacer.sent = Some(now);
                return true;
            }
            left
        };

        if !pause(left, progress) {
            return false;
        }
    }
}

fn pause(wait: Duration, progress: &Progress) -> bool {
    let until = Instant::now() + wait;
    loop {
        if !progress.keep_going() {
            return false;
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        std::thread::sleep(left.min(CANCEL_SLICE));
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
