//! The recording lookup: fingerprint files that carry no MusicBrainz
//! recording id and ask AcoustID which recording each one is, so
//! [`rox_library::links`] can link a compilation's copy to its original
//! without the files having been through a tagger.
//!
//! Nothing here writes a file, which is what makes a bulk run legitimate
//! under ADR 14. The answer lands on the library row, and a wrong one is
//! undone by unlinking the track.
//!
//! The pass is built to ask for little. It only takes files that share a
//! title and artist with a track on another album, since no other file has
//! anything to link to. A miss is remembered, so a second run asks about new
//! and changed files only. One request a file: AcoustID answers with the
//! recording ids, so MusicBrainz is never called. A request that fails is
//! waited out and asked again, and the pass stops when the waits run out.
//!
//! One worker. [`rox_net::providers::acoustid`] holds the process to
//! AcoustID's three requests a second, and it needs an application key: the
//! build's, or the user's own from the Providers page.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::{App, Entity, Global};

use rox_library::links::{self, Unidentified};
use rox_library::store;
use rox_net::providers::acoustid;
use rox_services::catalog::Library;

/// Seconds a file, for the prompt's estimate. The fingerprint measured 0.16 s
/// on a FLAC and 0.31 s on an Opus file here, and the request can't go out
/// sooner than 0.35 s after the last one. The round trip is a guess.
pub const PACE: f32 = 0.6;

/// The least AcoustID score taken as an answer. Below it the best hit is as
/// likely a cover or another take, and a wrong id links two different
/// recordings without asking.
const MIN_SCORE: f32 = 0.9;

/// How long the pass waits before asking again after a request fails, one
/// entry a retry. A rate limit or a short outage clears inside this; past
/// the last wait the pass stops, and the next run picks up where it left
/// off.
const BACKOFF: [Duration; 3] = [
    Duration::from_secs(10),
    Duration::from_secs(30),
    Duration::from_secs(90),
];

/// Between cancel checks while it waits.
const CANCEL_SLICE: Duration = Duration::from_millis(100);

/// Why the pass can't run, in the order a user would fix them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unavailable {
    /// Ids nobody links are requests spent on nothing.
    LinkingOff,
    /// AcoustID is switched off on the Providers page, or no key exists.
    NoKey,
}

impl Unavailable {
    /// For logs and the control socket, which stay English.
    pub fn reason(self) -> &'static str {
        match self {
            Unavailable::LinkingOff => {
                "linking is switched off; turn on \"Link matching recordings\" on \
                 Settings > Library first"
            }
            Unavailable::NoKey => {
                "AcoustID is switched off or has no application key; see Settings > \
                 Providers"
            }
        }
    }
}

/// Reads settings for the key, so call it on a refresh or a click, not in a
/// paint.
pub fn unavailable(library: &Library) -> Option<Unavailable> {
    if !library.link_recordings() {
        return Some(Unavailable::LinkingOff);
    }
    if !rox_net::providers::acoustid_available() {
        return Some(Unavailable::NoKey);
    }

    None
}

/// How many files a pass would ask about.
pub fn backlog(library: &Library) -> u64 {
    library.unidentified_recordings()
}

#[derive(Default)]
pub struct Progress {
    done: AtomicUsize,
    total: AtomicUsize,
    found: AtomicUsize,
    /// Nothing is stored for these, so they come back on the next run.
    failed: AtomicUsize,
    current: Mutex<String>,
    cancel: AtomicBool,
    /// The run ended on AcoustID refusing the key.
    key_refused: AtomicBool,
    pace: rox_core::pace::Pace,
}

impl Progress {
    pub fn key_refused(&self) -> bool {
        self.key_refused.load(Ordering::Relaxed)
    }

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

#[derive(Default)]
struct Running(Option<Arc<Progress>>);

impl Global for Running {}

pub fn progress(cx: &App) -> Option<Arc<Progress>> {
    cx.try_global::<Running>().and_then(|r| r.0.clone())
}

pub fn stop(cx: &mut App) {
    if let Some(progress) = progress(cx) {
        progress.cancel.store(true, Ordering::Relaxed);
    }
}

/// A no-op while a pass runs, and when [`unavailable`] says why not.
pub fn start(library: Entity<Library>, cx: &mut App) {
    if progress(cx).is_some() || unavailable(library.read(cx)).is_some() {
        return;
    }
    let progress = Arc::new(Progress::default());
    cx.set_global(Running(Some(progress.clone())));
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
    cx.spawn(async move |cx| {
        let found = cx
            .background_executor()
            .spawn({
                let progress = progress.clone();
                async move { run(&db_path, &progress) }
            })
            .await;
        cx.update(|cx| {
            cx.set_global(Running(None));
            match found {
                Ok(0) => {}
                // The load links what the new ids match.
                Ok(found) => {
                    log::info!("recordings: {found} files identified");
                    library.update(cx, |library, cx| library.reload_projection(cx));
                }
                Err(e) => {
                    log::error!("recordings: {e}");
                    // What it stored before giving up still links.
                    library.update(cx, |library, cx| library.reload_projection(cx));
                }
            }
        })
        .ok();
    })
    .detach();
}

/// What one file came to.
enum Outcome {
    Found(String),
    /// A definite no: remembered, so the file isn't asked about again.
    Missed,
    /// The service kept failing through every retry. Nothing is stored.
    Failed(String),
    Cancelled,
}

fn run(db_path: &Path, progress: &Progress) -> Result<usize, String> {
    let conn = store::open(db_path).map_err(|e| e.to_string())?;
    let work = links::unidentified(&conn).map_err(|e| e.to_string())?;
    progress.total.store(work.len(), Ordering::Relaxed);
    progress.pace.begin();

    let mut found = 0usize;
    for file in work {
        if !progress.keep_going() {
            break;
        }
        *progress.current.lock().unwrap() = file.path.clone();

        match identify(&file, progress) {
            Outcome::Found(id) => {
                links::set_found(&conn, file.id, Some(&id)).map_err(|e| e.to_string())?;
                found += 1;
                progress.found.fetch_add(1, Ordering::Relaxed);
            }
            Outcome::Missed => {
                links::set_found(&conn, file.id, None).map_err(|e| e.to_string())?;
            }
            // The next file would meet the same service, so stop here.
            Outcome::Failed(e) => {
                log::warn!("recordings: {}: {e}", file.path);
                progress.failed.fetch_add(1, Ordering::Relaxed);
                progress
                    .key_refused
                    .store(refused_key(&e), Ordering::Relaxed);
                return Err(e);
            }
            Outcome::Cancelled => break,
        }
        progress.done.fetch_add(1, Ordering::Relaxed);
    }

    Ok(found)
}

fn identify(file: &Unidentified, progress: &Progress) -> Outcome {
    // A file that won't fingerprint never will: too short, or it won't decode.
    let fingerprint =
        match rox_playback::fingerprint::compute(Path::new(&file.path), || progress.keep_going()) {
            Ok(fingerprint) => fingerprint,
            Err(_) if !progress.keep_going() => return Outcome::Cancelled,
            Err(e) => {
                log::debug!("recordings: {}: no fingerprint: {e}", file.path);
                return Outcome::Missed;
            }
        };
    let duration_secs = fingerprint
        .duration_secs
        .unwrap_or(file.duration_ms.div_ceil(1000));

    // Never log the fingerprint itself.
    let mut waits = BACKOFF.iter();
    loop {
        let error = match acoustid::lookup(&fingerprint.encoded, duration_secs) {
            Ok(hits) => return best(&hits).map_or(Outcome::Missed, Outcome::Found),
            Err(e) => e,
        };
        // Waiting doesn't fix a key the service refuses.
        if refused_key(&error) {
            return Outcome::Failed(error);
        }
        let Some(wait) = waits.next() else {
            return Outcome::Failed(format!("gave up after {} retries: {error}", BACKOFF.len()));
        };

        log::info!("recordings: {error}, asking again in {}s", wait.as_secs());
        if !pause(*wait, progress) {
            return Outcome::Cancelled;
        }
    }
}

/// AcoustID's own words for a bad application key, and the client's for a
/// missing one.
fn refused_key(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    error.contains("invalid api key") || error.contains("no acoustid application key")
}

/// Sleep in slices so a stop lands. False when the pass was stopped.
fn pause(wait: Duration, progress: &Progress) -> bool {
    let until = Instant::now() + wait;
    while Instant::now() < until {
        if !progress.keep_going() {
            return false;
        }
        std::thread::sleep(CANCEL_SLICE);
    }

    progress.keep_going()
}

/// The top hit's recording, when AcoustID is sure enough of it. The hits
/// arrive best first.
fn best(hits: &[acoustid::Hit]) -> Option<String> {
    hits.first()
        .filter(|hit| hit.score >= MIN_SCORE)
        .map(|hit| hit.recording_id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(id: &str, score: f32) -> acoustid::Hit {
        acoustid::Hit {
            recording_id: id.into(),
            score,
            title: String::new(),
            artist: String::new(),
        }
    }

    #[test]
    fn only_a_confident_top_hit_is_an_answer() {
        assert_eq!(best(&[hit("a", 0.97), hit("b", 0.95)]), Some("a".into()));
        assert_eq!(best(&[hit("a", 0.6)]), None);
        assert_eq!(best(&[]), None);
    }

    #[test]
    fn a_refused_key_is_not_worth_waiting_on() {
        assert!(refused_key("invalid API key"));
        assert!(refused_key("no AcoustID application key"));
        assert!(!refused_key("rate limit exceeded"));
        assert!(!refused_key("the connection timed out"));
    }
}
