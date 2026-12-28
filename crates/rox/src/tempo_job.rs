use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use gpui::{App, Entity, Global};

use rox_library::links::share;
use rox_library::store;

use rox_core::settings::Settings;
use rox_services::catalog::{Library, LibraryJob};

const PACE_FLOOR: usize = 16;

const BATCH: usize = 32;

#[derive(Default)]
pub struct Progress {
    done: AtomicUsize,
    total: AtomicUsize,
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

    pub fn failed(&self) -> usize {
        self.failed.load(Ordering::Relaxed)
    }

    pub fn current(&self) -> String {
        self.current.lock().unwrap().clone()
    }

    pub fn stopping(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn secs_per_track(&self) -> Option<f64> {
        self.pace.secs_per_track(self.done())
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

/// Safe inside the library's own update: nothing reads the entity until the spawned task.
pub fn start(library: Entity<Library>, retry_refused: bool, cx: &mut App) {
    let settings = Settings::load();
    if progress(cx).is_some() || !settings.tempo_analysis {
        return;
    }

    let workers = settings.tempo_workers.max(1);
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
    cx.spawn(async move |cx| {
        let Ok(db_path) = cx.update(|cx| library.read(cx).db_path()) else {
            return;
        };
        let written = cx
            .background_executor()
            .spawn({
                let progress = progress.clone();
                async move { run(&db_path, workers, retry_refused, &progress) }
            })
            .await;
        cx.update(|cx| {
            cx.set_global(Running(None));

            if progress.done() >= PACE_FLOOR
                && let Some(per) = progress.secs_per_track()
            {
                let pace = (per * workers as f64) as f32;
                Settings::update(move |s| s.session.tempo_pace = pace);
            }
            match written {
                Ok(0) => {}
                Ok(written) => {
                    log::info!("tempo: {written} tracks measured");

                    library.update(cx, |library, cx| library.reload_projection(cx));
                }
                Err(e) => {
                    log::error!("tempo: {e}");
                }
            }
        })
        .ok();
    })
    .detach();
}

pub fn follow(library: &Entity<Library>, cx: &mut App) {
    App::subscribe(cx, library, |library, event, cx| {
        if matches!(event, LibraryJob::WatchSettled) && Settings::load().tempo_auto {
            start(library, false, cx);
        }
    })
    .detach();
}

pub fn measure_pace(db_path: &Path, retry_refused: bool) -> Result<f32, String> {
    let conn = store::open(db_path).map_err(|e| e.to_string())?;
    let work = work_list(&conn, retry_refused)?;
    let picked = rox_core::pace::sample_indices(work.len(), rox_core::pace::PROBE_TRACKS);
    if picked.is_empty() {
        return Err(rox_i18n::t!("job-nothing-to-measure").to_string());
    }

    let started = Instant::now();
    let mut timed = 0usize;
    for index in picked {
        let track = &work[index];

        let _ = rox_acoustic::tempo::estimate(Path::new(&track.path), track.duration_ms);
        timed += 1;
    }
    Ok((started.elapsed().as_secs_f64() / timed as f64) as f32)
}

fn work_list(
    conn: &rox_library::rusqlite::Connection,
    retry_refused: bool,
) -> Result<Vec<store::BpmToMeasure>, String> {
    let missing = store::bpm_missing(conn, false).map_err(|e| e.to_string())?;
    if !retry_refused {
        return Ok(missing);
    }
    let untouched: std::collections::HashSet<i64> = missing.iter().map(|track| track.id).collect();
    let both = store::bpm_missing(conn, true).map_err(|e| e.to_string())?;
    Ok(both
        .into_iter()
        .filter(|track| !untouched.contains(&track.id))
        .collect())
}

fn run(
    db_path: &Path,
    workers: usize,
    retry_refused: bool,
    progress: &Progress,
) -> Result<usize, String> {
    let conn = store::open(db_path).map_err(|e| e.to_string())?;
    let work = work_list(&conn, retry_refused)?;
    progress.total.store(work.len(), Ordering::Relaxed);
    progress.pace.begin();

    // Linked copies of one recording go last, when the first of them has a tempo to share.
    let ids: Vec<i64> = work.iter().map(|track| track.id).collect();
    let waiting = share::can_wait(&conn, &ids).map_err(|e| e.to_string())?;
    let (copies, firsts): (Vec<_>, Vec<_>) = work
        .into_iter()
        .partition(|track| waiting.contains(&track.id));

    let (mut conn, mut written) = measure(conn, &firsts, workers, progress)?;
    if copies.is_empty() || !progress.keep_going() {
        return Ok(written);
    }

    share::share(&mut conn).map_err(|e| e.to_string())?;
    let left: Vec<_> = work_list(&conn, retry_refused)?
        .into_iter()
        .filter(|track| waiting.contains(&track.id))
        .collect();

    let shared = copies.len().saturating_sub(left.len());
    written += shared;
    progress.done.fetch_add(shared, Ordering::Relaxed);

    let (_, measured) = measure(conn, &left, workers, progress)?;
    Ok(written + measured)
}

fn measure(
    conn: rox_library::rusqlite::Connection,
    work: &[store::BpmToMeasure],
    workers: usize,
    progress: &Progress,
) -> Result<(rox_library::rusqlite::Connection, usize), String> {
    let conn = Mutex::new(conn);
    let written = AtomicUsize::new(0);

    let failure: Mutex<Option<String>> = Mutex::new(None);
    let cursor = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(workers.max(1))
        .min(work.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                let mut batch: Vec<(String, u16, f32)> = Vec::with_capacity(BATCH);

                let mut refused: Vec<(String, u16)> = Vec::with_capacity(BATCH);
                loop {
                    if !progress.keep_going() || failure.lock().unwrap().is_some() {
                        break;
                    }
                    let Some(track) = work.get(cursor.fetch_add(1, Ordering::Relaxed)) else {
                        break;
                    };
                    *progress.current.lock().unwrap() = track.path.clone();

                    match rox_acoustic::tempo::estimate(Path::new(&track.path), track.duration_ms) {
                        Ok(Some(bpm)) => batch.push((track.path.clone(), track.sub, bpm)),
                        Ok(None) => {
                            log::debug!("tempo: no answer for {}", track.path);
                            progress.failed.fetch_add(1, Ordering::Relaxed);
                            refused.push((track.path.clone(), track.sub));
                        }

                        Err(rox_acoustic::tempo::Unreadable) => {
                            log::debug!("tempo: nothing decoded for {}", track.path);
                            progress.failed.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    progress.done.fetch_add(1, Ordering::Relaxed);
                    if (batch.len() >= BATCH || refused.len() >= BATCH)
                        && let Err(e) = flush(&mut batch, &mut refused, &conn, &written)
                    {
                        *failure.lock().unwrap() = Some(e);
                        return;
                    }
                }

                if let Err(e) = flush(&mut batch, &mut refused, &conn, &written) {
                    *failure.lock().unwrap() = Some(e);
                }
            });
        }
    });
    if let Some(e) = failure.into_inner().unwrap() {
        return Err(e);
    }
    Ok((conn.into_inner().unwrap(), written.into_inner()))
}

fn flush(
    batch: &mut Vec<(String, u16, f32)>,
    refused: &mut Vec<(String, u16)>,
    conn: &Mutex<rox_library::rusqlite::Connection>,
    written: &AtomicUsize,
) -> Result<(), String> {
    if !batch.is_empty() {
        let rows: Vec<(&str, u16, f32)> = batch
            .iter()
            .map(|(path, sub, bpm)| (path.as_str(), *sub, *bpm))
            .collect();
        let took =
            store::set_measured_bpm(&mut conn.lock().unwrap(), &rows).map_err(|e| e.to_string())?;
        written.fetch_add(took, Ordering::Relaxed);
        batch.clear();
    }
    if !refused.is_empty() {
        let rows: Vec<(&str, u16)> = refused
            .iter()
            .map(|(path, sub)| (path.as_str(), *sub))
            .collect();
        store::set_refused_bpm(&mut conn.lock().unwrap(), &rows).map_err(|e| e.to_string())?;
        refused.clear();
    }
    Ok(())
}
