use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, EntityId, FocusHandle, Global, ScrollHandle,
    SharedString, Stateful, Subscription, WeakEntity, Window, WindowHandle, div, prelude::*, px,
    relative, size,
};
use gpui_component::Root;
use gpui_component::scroll::Scrollbar;

use crate::lastfm::{import, plays_import};
use crate::{
    bake, convert, embeddings, lyrics_job, pass_prompt, recordings_job, replaygain_job,
    romanize_job, sortnames_job, tempo_job,
};
use rox_core::settings::{LayoutSize, Settings};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::projection::Projection;
use rox_library::rusqlite::{self, Connection};
use rox_panel_api::library_read::LibraryRead;
use rox_panel_api::panel;
use rox_panel_kit::ui as settings_ui;
use rox_services::catalog::{Coverage, Library, LibraryEvent, ScanStatus, count_coverage};
use rox_services::plugin_actions;

const TICK: Duration = Duration::from_millis(500);

pub fn repaint_while_running(cx: &mut App) {
    crate::integrations::taskbar::watch(cx);
    if cx.try_global::<Ticking>().is_some_and(|t| t.0) {
        return;
    }
    cx.set_global(Ticking(true));
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(TICK).await;
            let live = cx.update(|cx| {
                cx.refresh_windows();
                embeddings::progress(cx).is_some()
                    || replaygain_job::progress(cx).is_some()
                    || tempo_job::progress(cx).is_some()
                    || sortnames_job::progress(cx).is_some()
                    || romanize_job::progress(cx).is_some()
                    || recordings_job::progress(cx).is_some()
                    || lyrics_job::progress(cx).is_some()
                    || import::progress(cx).is_some()
                    || plays_import::progress(cx).is_some()
                    || convert::progress(cx).is_some()
                    || bake::progress(cx).is_some()
                    || !plugin_actions::jobs().is_empty()
            });
            if !matches!(live, Ok(true)) {
                cx.update(|cx| cx.set_global(Ticking(false))).ok();
                break;
            }
        }
    })
    .detach();
}

#[derive(Default)]
struct Ticking(bool);

impl Global for Ticking {}

pub fn control<P: 'static>(cx: &mut Context<P>) -> Stateful<Div> {
    let mut live: Vec<(&'static str, String)> = Vec::new();
    if let Some(job) = embeddings::progress(cx) {
        live.push((
            Job::Acoustic.icon(),
            rox_i18n::t!("tasks-analyzing", progress = share(job.done(), job.total())).to_string(),
        ));
    }
    if let Some(job) = replaygain_job::progress(cx) {
        live.push((
            Job::ReplayGain.icon(),
            rox_i18n::t!("tasks-measuring", progress = share(job.done(), job.total())).to_string(),
        ));
    }
    if let Some(job) = tempo_job::progress(cx) {
        live.push((
            Job::Tempo.icon(),
            rox_i18n::t!("tasks-timing", progress = share(job.done(), job.total())).to_string(),
        ));
    }
    if let Some(job) = sortnames_job::progress(cx) {
        live.push((
            Job::SortNames.icon(),
            rox_i18n::t!("tasks-filling", progress = share(job.done(), job.total())).to_string(),
        ));
    }
    if let Some(job) = romanize_job::progress(cx) {
        live.push((
            Job::Romanize.icon(),
            rox_i18n::t!(
                "tasks-romanizing",
                progress = share(job.done(), job.total())
            )
            .to_string(),
        ));
    }
    if let Some(job) = recordings_job::progress(cx) {
        live.push((
            Job::Recordings.icon(),
            rox_i18n::t!(
                "tasks-identifying",
                progress = share(job.done(), job.total())
            )
            .to_string(),
        ));
    }
    if let Some(job) = lyrics_job::progress(cx) {
        live.push((
            Job::Lyrics.icon(),
            rox_i18n::t!(
                "tasks-lyrics-running",
                progress = share(job.done(), job.total())
            )
            .to_string(),
        ));
    }
    if let Some(job) = import::progress(cx) {
        live.push((
            Job::LovedImport.icon(),
            rox_i18n::t!("tasks-importing", progress = share(job.done(), job.total())).to_string(),
        ));
    }
    if let Some(job) = plays_import::progress(cx) {
        live.push((
            Job::PlaysImport.icon(),
            rox_i18n::t!("tasks-importing", progress = share(job.done(), job.total())).to_string(),
        ));
    }
    if let Some(job) = convert::progress(cx) {
        live.push((
            Job::Convert.icon(),
            rox_i18n::t!(
                "tasks-converting",
                progress = share(job.done(), job.total())
            )
            .to_string(),
        ));
    }
    if let Some(job) = bake::progress(cx) {
        live.push((
            Job::Bake.icon(),
            rox_i18n::t!("tasks-embedding", progress = share(job.done(), job.total())).to_string(),
        ));
    }
    for job in plugin_actions::jobs() {
        let progress = share(job.done() as usize, job.total() as usize);
        live.push((
            Job::Plugin(job.serial).icon(),
            rox_i18n::t!(
                "tasks-plugin-job",
                action = job.label.clone(),
                progress = progress
            )
            .to_string(),
        ));
    }
    let running = match live.len() {
        0 => None,
        1 => live.pop(),
        several => Some((
            icons::LIST_CHECKS,
            rox_i18n::t!("tasks-chip-count", count = several as u64).to_string(),
        )),
    };
    let open = cx.listener(|_, _, _, cx| open(cx));
    let tip = panel::Tip::keyed("tasks", rox_i18n::t!("tasks-tip"));
    let Some((path, label)) = running else {
        return tip.apply(
            div()
                .flex_none()
                .p(tokens::ICON_PAD)
                .rounded(tokens::RADIUS)
                .hover(|d| d.bg(palette::bg_control()))
                .cursor_pointer()
                .child(icon(icons::LIST_CHECKS))
                .on_mouse_down(gpui::MouseButton::Left, open),
        );
    };
    tip.apply(
        div()
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .gap(tokens::SPACE_XS)
            .px(tokens::SPACE_SM)
            .py(px(2.))
            .rounded_full()
            .bg(palette::bg_control())
            .text_xs()
            .text_color(palette::text_muted())
            .cursor_pointer()
            .hover(|d| d.bg(palette::bg_control_hover()))
            .child(icon(path))
            .child(SharedString::from(label))
            .on_mouse_down(gpui::MouseButton::Left, open),
    )
}

fn priced(pace: f32, missing: u64, workers: usize) -> Option<String> {
    let estimate = rox_core::pace::estimate(pace, missing, workers)?;
    Some(
        rox_i18n::t!(
            "tasks-estimate-at",
            estimate = estimate,
            workers = rox_core::pace::workers_phrase(workers)
        )
        .to_string(),
    )
}

fn share(done: usize, total: usize) -> String {
    if total == 0 {
        return "...".into();
    }
    rox_i18n::format::format_percent((done.min(total) * 100 / total).min(100) as f64)
}

const MIN: gpui::Size<gpui::Pixels> = gpui::Size {
    width: px(420.),
    height: px(320.),
};

struct OpenTasks(WindowHandle<Root>);

impl Global for OpenTasks {}

/// Deferred: callers are mid-update, and reading the front workspace then would panic.
pub fn open(cx: &mut App) {
    cx.defer(open_now);
}

fn open_now(cx: &mut App) {
    if let Some(open) = cx.try_global::<OpenTasks>() {
        let handle = open.0;
        if handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return;
        }
    }

    let front = rox_panel_api::windows::front_workspace(cx).map(|(_, state)| state);
    let player = front.as_ref().map(|state| state.player.entity_id());
    let library = front.map(|state| state.library);
    let (width, height) = Settings::load()
        .windows
        .tasks
        .filter(|s| s.width >= f32::from(MIN.width) && s.height >= f32::from(MIN.height))
        .map(|s| (s.width, s.height))
        .unwrap_or((640., 480.));
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let handle = panel::open_child_window(
        cx,
        || rox_i18n::t!("tasks-window-title"),
        bounds,
        Some(MIN),
        move |window, cx| cx.new(|cx| TasksWindow::new(player, library.clone(), window, cx)),
    );
    cx.set_global(OpenTasks(handle));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Job {
    Scan,
    Acoustic,
    ReplayGain,
    Tempo,
    SortNames,
    Romanize,
    Recordings,
    Lyrics,
    LovedImport,
    PlaysImport,
    Convert,
    Bake,
    Plugin(u64),
}

const JOBS: [Job; 8] = [
    Job::Scan,
    Job::Acoustic,
    Job::ReplayGain,
    Job::Tempo,
    Job::SortNames,
    Job::Romanize,
    Job::Recordings,
    Job::Lyrics,
];

/// Rows that only show while they run or while their last result stands, above the fixed ones.
const LATER: [Job; 4] = [Job::LovedImport, Job::PlaysImport, Job::Convert, Job::Bake];

impl Job {
    /// Rows whose facts come from the database read rather than the projection.
    fn counted(self) -> bool {
        matches!(
            self,
            Job::Acoustic | Job::ReplayGain | Job::Tempo | Job::Recordings | Job::Lyrics
        )
    }

    fn label(self) -> SharedString {
        match self {
            Job::Scan => rox_i18n::t!("tasks-job-scan"),
            Job::Acoustic => rox_i18n::t!("tasks-job-acoustic"),
            Job::ReplayGain => rox_i18n::t!("tasks-job-replaygain"),
            Job::Tempo => rox_i18n::t!("tasks-job-tempo"),
            Job::SortNames => rox_i18n::t!("tasks-job-sortnames"),
            Job::Romanize => rox_i18n::t!("tasks-job-romanize"),
            Job::Recordings => rox_i18n::t!("tasks-job-recordings"),
            Job::Lyrics => rox_i18n::t!("tasks-job-lyrics"),
            Job::LovedImport => rox_i18n::t!("tasks-job-loved-import"),
            Job::PlaysImport => rox_i18n::t!("tasks-job-plays-import"),
            Job::Convert => rox_i18n::t!("tasks-job-convert"),
            Job::Bake => rox_i18n::t!("bake-title"),
            Job::Plugin(serial) => plugin_actions::job(serial)
                .map(|job| format!("{}: {}", job.plugin, job.label).into())
                .unwrap_or_default(),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Job::Scan => icons::REFRESH_CW,
            Job::Acoustic => icons::FLASK,
            Job::ReplayGain => icons::GAUGE,
            Job::Tempo => icons::CLOCK,
            Job::SortNames => icons::ALIGN_LEFT,
            Job::Romanize => icons::GLOBE,
            Job::Recordings => icons::LINK,
            Job::Lyrics => icons::MIC,
            Job::LovedImport => icons::HEART,
            Job::PlaysImport => icons::PLAY,
            Job::Convert => icons::AUDIO_LINES,
            Job::Bake => icons::UPLOAD,
            Job::Plugin(_) => icons::PLUG,
        }
    }

    fn start_label(self) -> Option<(SharedString, &'static str)> {
        match self {
            Job::Scan => Some((rox_i18n::t!("tasks-start-rescan"), icons::REFRESH_CW)),
            Job::Acoustic => Some((rox_i18n::t!("tasks-start-analyze-missing"), icons::FLASK)),
            Job::ReplayGain => Some((rox_i18n::t!("tasks-start-measure-missing"), icons::GAUGE)),
            Job::Tempo => Some((rox_i18n::t!("tasks-start-analyze-missing"), icons::CLOCK)),
            Job::SortNames => Some((rox_i18n::t!("tasks-start-fill-missing"), icons::ALIGN_LEFT)),
            Job::Romanize => Some((rox_i18n::t!("tasks-start-romanize"), icons::GLOBE)),
            Job::Recordings => Some((rox_i18n::t!("tasks-start-identify"), icons::LINK)),
            Job::Lyrics => Some((
                rox_i18n::t!("tasks-start-download-missing"),
                icons::DOWNLOAD,
            )),
            Job::LovedImport | Job::PlaysImport => None,
            Job::Convert => None,
            Job::Bake => None,
            Job::Plugin(_) => None,
        }
    }

    fn stop(self, library: Option<&Entity<Library>>, cx: &mut App) {
        match self {
            Job::Scan => {
                if let Some(library) = library {
                    library.update(cx, |library, cx| library.abort_scan(cx));
                }
            }
            Job::Acoustic => embeddings::stop(cx),
            Job::ReplayGain => replaygain_job::stop(cx),
            Job::Tempo => tempo_job::stop(cx),
            Job::SortNames => sortnames_job::stop(cx),
            Job::Romanize => romanize_job::stop(cx),
            Job::Recordings => recordings_job::stop(cx),
            Job::Lyrics => lyrics_job::stop(cx),
            Job::LovedImport => import::stop(cx),
            Job::PlaysImport => plays_import::stop(cx),
            Job::Convert => convert::stop(cx),
            Job::Bake => bake::stop(cx),

            Job::Plugin(serial) => {
                if let Some(job) = plugin_actions::job(serial) {
                    job.stop();
                }
            }
        }
    }
}

struct Snapshot {
    done: usize,
    total: usize,
    failed: usize,
    current: String,
    current_is_path: bool,
    eta: Option<f64>,
    stopping: bool,
    opaque: bool,
}

impl Snapshot {
    fn acoustic(job: &rox_acoustic::Progress) -> Snapshot {
        Snapshot {
            done: job.done(),
            total: job.total(),
            failed: job.failed(),
            current: job.current(),
            current_is_path: true,
            eta: job.eta_secs(),
            stopping: job.stopping(),
            opaque: false,
        }
    }

    fn import(job: &import::Progress) -> Snapshot {
        Snapshot {
            done: job.done(),
            total: job.total(),
            failed: 0,
            current: job.current(),
            current_is_path: false,
            eta: job.eta_secs(),
            stopping: job.stopping(),
            opaque: false,
        }
    }

    fn plays_import(job: &plays_import::Progress) -> Snapshot {
        Snapshot {
            done: job.done(),
            total: job.total(),
            failed: job.unmatched(),
            current: job.current(),
            current_is_path: false,
            eta: job.eta_secs(),
            stopping: job.stopping(),
            opaque: false,
        }
    }

    fn convert(job: &convert::Progress) -> Snapshot {
        Snapshot {
            done: job.done(),
            total: job.total(),
            failed: job.failed(),
            current: job.current(),
            current_is_path: true,
            eta: job.eta_secs(),
            stopping: job.stopping(),
            opaque: false,
        }
    }

    fn plugin(job: &plugin_actions::Job) -> Snapshot {
        Snapshot {
            done: job.done() as usize,
            total: job.total() as usize,
            failed: 0,
            current: job.text(),
            current_is_path: false,
            eta: None,
            stopping: job.stopping(),
            opaque: true,
        }
    }

    fn bake(job: &bake::Progress) -> Snapshot {
        Snapshot {
            done: job.done(),
            total: job.total(),
            failed: job.failed(),
            current: job.current(),
            current_is_path: true,
            eta: job.eta_secs(),
            stopping: job.stopping(),
            opaque: false,
        }
    }

    fn tempo(job: &tempo_job::Progress) -> Snapshot {
        Snapshot {
            done: job.done(),
            total: job.total(),
            failed: job.failed(),
            current: job.current(),
            current_is_path: true,
            eta: job.eta_secs(),
            stopping: job.stopping(),
            opaque: false,
        }
    }

    fn sortnames(job: &sortnames_job::Progress) -> Snapshot {
        Snapshot {
            done: job.done(),
            total: job.total(),
            failed: job.failed(),
            current: job.current(),
            current_is_path: false,
            eta: job.eta_secs(),
            stopping: job.stopping(),
            opaque: false,
        }
    }

    fn romanize(job: &romanize_job::Progress) -> Snapshot {
        Snapshot {
            done: job.done(),
            total: job.total(),
            failed: job.failed(),
            current: job.current(),
            current_is_path: false,
            eta: job.eta_secs(),
            stopping: job.stopping(),
            opaque: false,
        }
    }

    fn recordings(job: &recordings_job::Progress) -> Snapshot {
        Snapshot {
            done: job.done(),
            total: job.total(),
            failed: job.failed(),
            current: job.current(),
            current_is_path: true,
            eta: job.eta_secs(),
            stopping: job.stopping(),
            opaque: false,
        }
    }

    fn lyrics(job: &lyrics_job::Progress) -> Snapshot {
        Snapshot {
            done: job.done(),
            total: job.total(),
            failed: job.failed(),
            current: job.current(),
            current_is_path: false,
            eta: job.eta_secs(),
            stopping: job.stopping(),
            opaque: false,
        }
    }

    fn replaygain(job: &replaygain_job::Progress) -> Snapshot {
        Snapshot {
            done: job.done(),
            total: job.total(),
            failed: job.failed(),
            current: job.current(),
            current_is_path: true,
            eta: job.eta_secs(),
            stopping: job.stopping(),
            opaque: false,
        }
    }

    fn scan(scan: ScanStatus) -> Snapshot {
        Snapshot {
            done: scan.done,
            total: scan.total,
            failed: 0,
            current: scan.current,
            current_is_path: true,
            eta: scan.eta,
            stopping: scan.stopping,
            opaque: false,
        }
    }
}

pub(crate) fn aggregate(cx: &mut App) -> Option<(usize, usize)> {
    let library = rox_panel_api::windows::front_workspace(cx).map(|(_, state)| state.library);

    // Every row the window can show, read the way the window reads it, so a job can't
    // show progress there and be missing from the taskbar's sum.
    let running: Vec<Snapshot> = every_job()
        .filter_map(|job| snapshot(job, library.as_ref(), cx))
        .collect();

    if running.is_empty() {
        return None;
    }

    Some(running.iter().fold((0, 0), |(done, total), job| {
        (done + job.done.min(job.total), total + job.total)
    }))
}

fn every_job() -> impl Iterator<Item = Job> {
    let plugins: Vec<Job> = plugin_actions::jobs()
        .iter()
        .map(|job| Job::Plugin(job.serial))
        .collect();

    JOBS.into_iter().chain(LATER).chain(plugins)
}

/// Where a job is right now, or None when it isn't running.
fn snapshot(job: Job, library: Option<&Entity<Library>>, cx: &App) -> Option<Snapshot> {
    match job {
        Job::Scan => library
            .and_then(|library| library.read(cx).scan_status())
            .map(Snapshot::scan),
        Job::Acoustic => embeddings::progress(cx).as_deref().map(Snapshot::acoustic),
        Job::ReplayGain => replaygain_job::progress(cx)
            .as_deref()
            .map(Snapshot::replaygain),
        Job::Tempo => tempo_job::progress(cx).as_deref().map(Snapshot::tempo),
        Job::SortNames => sortnames_job::progress(cx)
            .as_deref()
            .map(Snapshot::sortnames),
        Job::Romanize => romanize_job::progress(cx)
            .as_deref()
            .map(Snapshot::romanize),
        Job::Recordings => recordings_job::progress(cx)
            .as_deref()
            .map(Snapshot::recordings),
        Job::Lyrics => lyrics_job::progress(cx).as_deref().map(Snapshot::lyrics),
        Job::LovedImport => import::progress(cx).as_deref().map(Snapshot::import),
        Job::PlaysImport => plays_import::progress(cx)
            .as_deref()
            .map(Snapshot::plays_import),
        Job::Convert => convert::progress(cx).as_deref().map(Snapshot::convert),
        Job::Bake => bake::progress(cx).as_deref().map(Snapshot::bake),
        Job::Plugin(serial) => plugin_actions::job(serial).map(|job| Snapshot::plugin(&job)),
    }
}

/// A finished job whose result card is still up.
fn lingers(job: Job, cx: &App) -> bool {
    match job {
        Job::LovedImport => import::last(cx).is_some(),
        Job::PlaysImport => plays_import::last(cx).is_some(),
        Job::Convert => convert::last(cx).is_some(),
        Job::Bake => bake::last(cx).is_some(),
        _ => false,
    }
}

#[derive(Clone)]
struct Finished {
    done: usize,
    failed: usize,
    stopped: bool,
}

impl Finished {
    fn line(&self) -> String {
        let mut line = if self.stopped {
            rox_i18n::t!("tasks-last-run-stopped", count = self.done as u64).to_string()
        } else {
            rox_i18n::t!("tasks-last-run-finished", count = self.done as u64).to_string()
        };
        if self.failed > 0 {
            line.push_str(&format!(
                " {}",
                rox_i18n::t!("tasks-failed-suffix", count = self.failed as u64)
            ));
        }
        line
    }
}

struct Blocked(Option<SharedString>);

#[derive(Default)]
struct Live {
    acoustic: Option<Arc<rox_acoustic::Progress>>,
    replaygain: Option<Arc<replaygain_job::Progress>>,
    tempo: Option<Arc<tempo_job::Progress>>,
    sortnames: Option<Arc<sortnames_job::Progress>>,
    romanize: Option<Arc<romanize_job::Progress>>,
    recordings: Option<Arc<recordings_job::Progress>>,
    lyrics: Option<Arc<lyrics_job::Progress>>,
}

/// What the Tasks window and `tasks.status` count off the UI thread: the coverage counts and
/// the sort name and romanization walks over the projection, about 100 ms on 50,000 tracks.
#[derive(Clone, Copy, Default)]
pub(crate) struct TaskCounts {
    pub coverage: Coverage,
    pub sort: sortnames_job::Coverage,
    pub romanize: romanize_job::Coverage,
    pub lyrics: lyrics_job::Coverage,
}

pub(crate) fn count_tasks(
    conn: &Connection,
    model: &str,
    projection: Option<&Projection>,
    lyrics_providers: &[String],
) -> rusqlite::Result<TaskCounts> {
    let romanize = match projection {
        Some(projection) => romanize_job::coverage(Some(projection), &romanize_job::stale_in(conn)),
        None => Default::default(),
    };

    Ok(TaskCounts {
        coverage: count_coverage(conn, model, true)?,
        sort: sortnames_job::coverage(projection),
        romanize,
        lyrics: lyrics_job::coverage(conn, lyrics_providers)?,
    })
}

#[derive(Default)]
struct Facts {
    roots: usize,
    last_scan: i64,
    acoustic_label: String,
    acoustic: rox_library::embeddings::Coverage,
    acoustic_on: bool,
    acoustic_estimate: Option<String>,
    rg_missing: u64,
    rg_total: u64,
    rg_estimate: Option<String>,
    bpm: rox_library::store::BpmCoverage,
    tempo_on: bool,
    tempo_estimate: Option<String>,
    sort_missing: u64,
    sort_total: u64,
    sort_non_latin: u64,
    sort_estimate: Option<String>,
    romanize_missing: u64,
    romanize_total: u64,
    romanize_kanji: u64,
    romanize_estimate: Option<String>,
    recordings_missing: u64,
    recordings_estimate: Option<String>,
    recordings_unavailable: Option<recordings_job::Unavailable>,
    lyrics: lyrics_job::Coverage,
    lyrics_estimate: Option<String>,
    lyrics_providers: Vec<String>,
}

struct TasksWindow {
    player: Option<EntityId>,
    library: Option<WeakEntity<Library>>,
    _subs: Vec<Subscription>,
    live: Live,
    acoustic_done: Option<Finished>,
    replaygain_done: Option<Finished>,
    tempo_done: Option<Finished>,
    sortnames_done: Option<Finished>,
    romanize_done: Option<Finished>,
    romanize_skipped: usize,
    recordings_done: Option<Finished>,
    recordings_found: usize,
    recordings_key_refused: bool,
    lyrics_done: Option<Finished>,
    lyrics_found: usize,
    facts: Facts,
    counts: TaskCounts,
    counts_read: LibraryRead,
    prompt: Option<pass_prompt::Prompt>,
    value_edit: panel::ValueEdit,
    dialog_focus: FocusHandle,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl pass_prompt::Host for TasksWindow {
    fn prompt(&self) -> Option<&pass_prompt::Prompt> {
        self.prompt.as_ref()
    }

    fn prompt_mut(&mut self) -> &mut Option<pass_prompt::Prompt> {
        &mut self.prompt
    }

    fn value_edit(&self) -> &panel::ValueEdit {
        &self.value_edit
    }

    fn dialog_focus(&self) -> &FocusHandle {
        &self.dialog_focus
    }

    fn pass_changed(&mut self, cx: &mut Context<Self>) {
        self.read_facts(cx);
        cx.notify();
    }
}

impl TasksWindow {
    fn new(
        player: Option<EntityId>,
        library: Option<Entity<Library>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        rox_panel_api::windows::on_close(window, cx, |window, _| {
            let frame = window.window_bounds().get_bounds();
            Settings::update(move |s| {
                s.windows.tasks = Some(LayoutSize {
                    width: frame.size.width.into(),
                    height: frame.size.height.into(),
                    ..Default::default()
                });
            });
            true
        });

        let subs = library
            .as_ref()
            .map(|library| {
                vec![
                    cx.observe(library, |_, _, cx| cx.notify()),
                    cx.subscribe(library, |this, _, event, cx| {
                        if matches!(event, LibraryEvent::Updated) {
                            this.read_facts(cx);
                            cx.notify();
                        }
                    }),
                ]
            })
            .unwrap_or_default();
        let mut subs = subs;

        subs.push(cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.read_facts(cx);
                cx.notify();
            }
        }));
        let focus = cx.focus_handle();
        window.focus(&focus);
        let mut this = Self::built(player, library, subs, focus, cx);
        this.read_facts(cx);
        this.sample(cx);
        this
    }

    fn built(
        player: Option<EntityId>,
        library: Option<Entity<Library>>,
        subs: Vec<Subscription>,
        focus: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        TasksWindow {
            player,
            library: library.map(|library| library.downgrade()),
            _subs: subs,
            live: Live::default(),
            acoustic_done: None,
            replaygain_done: None,
            tempo_done: None,
            sortnames_done: None,
            romanize_done: None,
            romanize_skipped: 0,
            recordings_done: None,
            recordings_found: 0,
            recordings_key_refused: false,
            lyrics_done: None,
            lyrics_found: 0,
            facts: Facts::default(),
            counts: TaskCounts::default(),
            counts_read: LibraryRead::default(),
            prompt: None,
            value_edit: panel::ValueEdit::default(),
            dialog_focus: cx.focus_handle(),
            focus,
            scroll: ScrollHandle::new(),
        }
    }

    fn library(&self) -> Option<Entity<Library>> {
        self.library.as_ref().and_then(|library| library.upgrade())
    }

    /// On every library update and window activation. The counts land when the read does.
    fn read_facts(&mut self, cx: &mut Context<Self>) {
        let Some(library) = self.library() else {
            return;
        };

        self.build_facts(cx);
        self.count(&library, cx);
    }

    fn count(&mut self, library: &Entity<Library>, cx: &mut Context<Self>) {
        let model = rox_services::acoustic::acoustic_source().id().to_string();
        let projection = library.read(cx).projection().cloned();
        let lyrics_providers = self.facts.lyrics_providers.clone();
        self.counts_read.read(
            library,
            "tasks",
            cx,
            |this| &mut this.counts_read,
            move |conn| count_tasks(conn, &model, projection.as_deref(), &lyrics_providers),
            |this, counts, cx| {
                this.counts = counts;
                this.build_facts(cx);
            },
        );
    }

    fn build_facts(&mut self, cx: &mut Context<Self>) {
        let Some(library) = self.library() else {
            return;
        };
        let settings = Settings::load();
        let source = rox_services::acoustic::acoustic_source();
        let library = library.read(cx);
        let TaskCounts {
            coverage:
                Coverage {
                    acoustic,
                    gain: gains,
                    bpm,
                    recordings,
                },
            sort,
            romanize,
            lyrics,
        } = self.counts;
        let recordings = recordings.unwrap_or(0);
        self.facts =
            Facts {
                roots: library.roots().len(),
                last_scan: settings.session.last_scan,
                acoustic_label: source.label(),
                acoustic,
                acoustic_on: settings.acoustic_analysis,
                acoustic_estimate: settings.session.acoustic_pace.get(source.id()).and_then(
                    |pace| priced(*pace, acoustic.missing() as u64, settings.acoustic_workers),
                ),
                rg_missing: gains.missing,
                rg_total: gains.total(),
                rg_estimate: priced(
                    settings.session.replaygain_pace,
                    gains.missing,
                    settings.replaygain_workers,
                ),
                bpm,
                tempo_on: settings.tempo_analysis,
                tempo_estimate: priced(
                    settings.session.tempo_pace,
                    bpm.missing,
                    settings.tempo_workers,
                ),
                sort_missing: sort.missing,
                sort_total: sort.total,
                sort_non_latin: sort.non_latin,
                sort_estimate: priced(sortnames_job::PACE, sort.non_latin, 1),
                romanize_missing: romanize.missing,
                romanize_total: romanize.total,
                romanize_kanji: romanize.kanji,
                romanize_estimate: priced(settings.session.romanize_pace, romanize.missing, 1),
                recordings_missing: recordings,
                recordings_estimate: priced(recordings_job::PACE, recordings, 1),
                recordings_unavailable: recordings_job::unavailable(library),
                lyrics,
                lyrics_estimate: priced(lyrics_job::PACE, lyrics.missing, 1),
                lyrics_providers: rox_services::enrichment::lyrics_providers(),
            };
    }

    fn sample(&mut self, cx: &mut Context<Self>) {
        let mut ended = false;
        if let Some(job) = self.live.acoustic.take()
            && embeddings::progress(cx).is_none()
        {
            self.acoustic_done = Some(Finished {
                done: job.done(),
                failed: job.failed(),
                stopped: job.stopping(),
            });
            ended = true;
        }
        if let Some(job) = self.live.replaygain.take()
            && replaygain_job::progress(cx).is_none()
        {
            self.replaygain_done = Some(Finished {
                done: job.done(),
                failed: job.failed(),
                stopped: job.stopping(),
            });
            ended = true;
        }
        if let Some(job) = self.live.tempo.take()
            && tempo_job::progress(cx).is_none()
        {
            self.tempo_done = Some(Finished {
                done: job.done(),
                failed: job.failed(),
                stopped: job.stopping(),
            });
            ended = true;
        }
        if let Some(job) = self.live.sortnames.take()
            && sortnames_job::progress(cx).is_none()
        {
            self.sortnames_done = Some(Finished {
                done: job.done(),
                failed: job.failed(),
                stopped: job.stopping(),
            });
            ended = true;
        }
        if let Some(job) = self.live.romanize.take()
            && romanize_job::progress(cx).is_none()
        {
            self.romanize_done = Some(Finished {
                done: job.done(),
                failed: job.failed(),
                stopped: job.stopping(),
            });
            self.romanize_skipped = job.skipped();
            ended = true;
        }
        if let Some(job) = self.live.recordings.take()
            && recordings_job::progress(cx).is_none()
        {
            self.recordings_done = Some(Finished {
                done: job.done(),
                failed: job.failed(),
                stopped: job.stopping(),
            });
            self.recordings_found = job.found();
            self.recordings_key_refused = job.key_refused();
            ended = true;
        }
        if let Some(job) = self.live.lyrics.take()
            && lyrics_job::progress(cx).is_none()
        {
            self.lyrics_done = Some(Finished {
                done: job.done(),
                failed: job.failed(),
                stopped: job.stopping(),
            });
            self.lyrics_found = job.found();
            ended = true;
        }
        self.live.acoustic = embeddings::progress(cx);
        self.live.replaygain = replaygain_job::progress(cx);
        self.live.tempo = tempo_job::progress(cx);
        self.live.sortnames = sortnames_job::progress(cx);
        self.live.romanize = romanize_job::progress(cx);
        self.live.recordings = recordings_job::progress(cx);
        self.live.lyrics = lyrics_job::progress(cx);

        if self.live.acoustic.is_some() {
            self.acoustic_done = None;
        }
        if self.live.replaygain.is_some() {
            self.replaygain_done = None;
        }
        if self.live.tempo.is_some() {
            self.tempo_done = None;
        }
        if self.live.sortnames.is_some() {
            self.sortnames_done = None;
        }
        if self.live.romanize.is_some() {
            self.romanize_done = None;
        }
        if self.live.recordings.is_some() {
            self.recordings_done = None;
        }
        if self.live.lyrics.is_some() {
            self.lyrics_done = None;
        }
        if ended {
            self.read_facts(cx);
        }
    }

    // render samples first, so the live handles and the globals agree by the time a row asks.
    fn running(&self, job: Job, cx: &App) -> Option<Snapshot> {
        snapshot(job, self.library().as_ref(), cx)
    }

    fn dynamic(&self, cx: &App) -> Vec<Job> {
        every_job()
            .filter(|job| !JOBS.contains(job))
            .filter(|job| snapshot(*job, None, cx).is_some() || lingers(*job, cx))
            .collect()
    }

    fn idle_lines(&self, job: Job, cx: &App) -> Vec<String> {
        if job.counted() && !self.counts_read.landed() {
            return vec![rox_i18n::t!("library-wait-loading").to_string()];
        }

        let mut lines = Vec::new();
        match job {
            Job::Scan => {
                let status = self
                    .library()
                    .map(|library| library.read(cx).status().to_string())
                    .unwrap_or_default();
                if !status.is_empty() {
                    lines.push(status);
                }
                if self.facts.roots == 0 {
                    lines.push(rox_i18n::t!("tasks-scan-no-folders").to_string());
                } else {
                    let folders =
                        rox_i18n::t!("tasks-scan-folder-count", count = self.facts.roots as u64)
                            .to_string();
                    lines.push(match self.since_scan() {
                        Some(ago) => rox_i18n::t!(
                            "tasks-scan-last-scanned",
                            folders = folders.clone(),
                            ago = ago
                        )
                        .to_string(),
                        None => {
                            rox_i18n::t!("tasks-scan-never-scanned", folders = folders).to_string()
                        }
                    });
                }
            }
            Job::Acoustic => {
                let coverage = self.facts.acoustic;
                let label = &self.facts.acoustic_label;
                if !self.facts.acoustic_on {
                    lines.push(rox_i18n::t!("tasks-acoustic-off").to_string());
                } else if coverage.total == 0 {
                    lines.push(rox_i18n::t!("tasks-nothing-to-analyze").to_string());
                } else if coverage.missing() == 0 {
                    lines.push(
                        rox_i18n::t!(
                            "tasks-acoustic-all-described",
                            count = coverage.total as u64,
                            label = label.clone()
                        )
                        .to_string(),
                    );
                } else {
                    let mut line = rox_i18n::t!(
                        "tasks-acoustic-partial",
                        label = label.clone(),
                        embedded = coverage.embedded as u64,
                        total = coverage.total as u64
                    )
                    .to_string();
                    if let Some(estimate) = &self.facts.acoustic_estimate {
                        line.push_str(&rox_i18n::t!(
                            "tasks-rest-takes",
                            estimate = estimate.clone()
                        ));
                    }
                    lines.push(line);
                }
                if let Some(reason) = embeddings::last_failure(cx) {
                    lines
                        .push(rox_i18n::t!("tasks-last-pass-stopped", reason = reason).to_string());
                }
                if let Some(done) = &self.acoustic_done {
                    lines.push(done.line());
                }
            }
            Job::ReplayGain => {
                if self.facts.rg_total == 0 {
                    lines.push(rox_i18n::t!("tasks-nothing-to-measure").to_string());
                } else if self.facts.rg_missing == 0 {
                    lines.push(
                        rox_i18n::t!("tasks-rg-all-gain", count = self.facts.rg_total).to_string(),
                    );
                } else {
                    let mut line = rox_i18n::t!(
                        "tasks-rg-partial",
                        missing = self.facts.rg_missing,
                        total = self.facts.rg_total
                    )
                    .to_string();
                    if let Some(estimate) = &self.facts.rg_estimate {
                        line.push_str(&rox_i18n::t!(
                            "tasks-measuring-takes",
                            estimate = estimate.clone()
                        ));
                    }
                    lines.push(line);
                }
                if let Some(done) = &self.replaygain_done {
                    lines.push(done.line());
                }
            }
            Job::Tempo => {
                let bpm = self.facts.bpm;
                if !self.facts.tempo_on {
                    lines.push(rox_i18n::t!("tasks-tempo-off").to_string());
                } else if bpm.total() == 0 {
                    lines.push(rox_i18n::t!("tasks-nothing-to-analyze").to_string());
                } else if bpm.missing == 0 {
                    lines.push(if bpm.refused > 0 {
                        rox_i18n::t!("tasks-tempo-counted", count = bpm.covered()).to_string()
                    } else {
                        rox_i18n::t!("tasks-tempo-all", count = bpm.total()).to_string()
                    });
                } else {
                    let mut line = rox_i18n::t!(
                        "tasks-tempo-partial",
                        missing = bpm.missing,
                        total = bpm.total()
                    )
                    .to_string();
                    if let Some(estimate) = &self.facts.tempo_estimate {
                        line.push_str(&rox_i18n::t!(
                            "tasks-working-out-takes",
                            estimate = estimate.clone()
                        ));
                    }
                    lines.push(line);
                }

                if self.facts.tempo_on && bpm.refused > 0 {
                    lines
                        .push(rox_i18n::t!("tasks-tempo-refused", count = bpm.refused).to_string());
                }
                if let Some(done) = &self.tempo_done {
                    lines.push(done.line());
                }
            }
            Job::SortNames => {
                if self.facts.sort_total == 0 {
                    lines.push(rox_i18n::t!("tasks-sortnames-nothing").to_string());
                } else if self.facts.sort_missing == 0 {
                    lines.push(
                        rox_i18n::t!("tasks-sortnames-all", count = self.facts.sort_total)
                            .to_string(),
                    );
                } else {
                    let mut line = rox_i18n::t!(
                        "tasks-sortnames-partial",
                        missing = self.facts.sort_missing,
                        total = self.facts.sort_total
                    )
                    .to_string();
                    if let Some(estimate) = &self.facts.sort_estimate {
                        line.push_str(&rox_i18n::t!(
                            "tasks-sortnames-non-latin",
                            count = self.facts.sort_non_latin,
                            estimate = estimate.clone()
                        ));
                    }
                    lines.push(line);
                }
                if let Some(done) = &self.sortnames_done {
                    lines.push(done.line());
                }
            }
            Job::Recordings => {
                lines.push(
                    match (
                        self.facts.recordings_missing,
                        &self.facts.recordings_estimate,
                    ) {
                        (0, _) => rox_i18n::t!("tasks-recordings-none").to_string(),
                        (missing, Some(estimate)) => rox_i18n::t!(
                            "tasks-recordings-pending-estimate",
                            count = missing,
                            estimate = estimate.clone()
                        )
                        .to_string(),
                        (missing, None) => {
                            rox_i18n::t!("tasks-recordings-pending", count = missing).to_string()
                        }
                    },
                );
                if let Some(done) = &self.recordings_done {
                    lines.push(done.line());
                    if self.recordings_key_refused {
                        lines.push(rox_i18n::t!("tasks-recordings-key-refused").to_string());
                    }
                    lines.push(
                        rox_i18n::t!(
                            "tasks-recordings-found",
                            count = self.recordings_found as u64
                        )
                        .to_string(),
                    );
                }
            }
            Job::Lyrics => {
                let coverage = self.facts.lyrics;
                if coverage.total == 0 {
                    lines.push(rox_i18n::t!("tasks-sortnames-nothing").to_string());
                } else if coverage.missing == 0 {
                    lines.push(rox_i18n::t!("tasks-lyrics-none").to_string());
                } else {
                    let mut line = rox_i18n::t!(
                        "tasks-lyrics-partial",
                        missing = coverage.missing,
                        total = coverage.total
                    )
                    .to_string();
                    if let Some(estimate) = &self.facts.lyrics_estimate {
                        line.push_str(&rox_i18n::t!(
                            "tasks-lyrics-takes",
                            estimate = estimate.clone()
                        ));
                    }
                    lines.push(line);
                }
                if coverage.no_match > 0 {
                    lines.push(
                        rox_i18n::t!(
                            "tasks-lyrics-no-match",
                            count = coverage.no_match,
                            days = lyrics_job::KEPT_DAYS
                        )
                        .to_string(),
                    );
                }
                if let Some(reason) = lyrics_job::last_failure(cx) {
                    lines.push(
                        rox_i18n::t!("tasks-last-pass-stopped", reason = reason.to_string())
                            .to_string(),
                    );
                }
                if let Some(done) = &self.lyrics_done {
                    lines.push(done.line());
                    lines.push(
                        rox_i18n::t!("tasks-lyrics-found", count = self.lyrics_found as u64)
                            .to_string(),
                    );
                }
            }
            Job::Romanize => {
                if self.facts.romanize_total == 0 {
                    lines.push(rox_i18n::t!("tasks-romanize-nothing").to_string());
                } else if self.facts.romanize_missing == 0 {
                    lines.push(
                        rox_i18n::t!("tasks-romanize-all", count = self.facts.romanize_total)
                            .to_string(),
                    );
                } else {
                    let mut line = rox_i18n::t!(
                        "tasks-romanize-partial",
                        missing = self.facts.romanize_missing,
                        total = self.facts.romanize_total
                    )
                    .to_string();
                    if let Some(estimate) = &self.facts.romanize_estimate {
                        line.push_str(&rox_i18n::t!(
                            "tasks-reading-takes",
                            estimate = estimate.clone()
                        ));
                    }
                    lines.push(line);
                }
                if self.facts.romanize_kanji > 0
                    && self.facts.romanize_missing > 0
                    && !romanize_job::dictionary_installed()
                {
                    lines.push(
                        rox_i18n::t!("tasks-romanize-skipping", kanji = self.facts.romanize_kanji)
                            .to_string(),
                    );
                }
                if let Some(done) = &self.romanize_done {
                    lines.push(done.line());
                    if self.romanize_skipped > 0 {
                        lines.push(
                            rox_i18n::t!(
                                "tasks-romanize-skipped",
                                count = self.romanize_skipped as u64
                            )
                            .to_string(),
                        );
                    }
                }
            }
            Job::LovedImport => match import::last(cx) {
                Some(Ok(summary)) => lines.push(summary.line()),
                Some(Err(e)) => lines
                    .push(rox_i18n::t!("tasks-import-failed", error = e.to_string()).to_string()),
                None => lines.push(rox_i18n::t!("tasks-import-reading").to_string()),
            },
            Job::PlaysImport => match plays_import::last(cx) {
                Some(Ok(summary)) => {
                    lines.push(summary.line());
                    if summary.unmatched > 0 {
                        lines.push(
                            rox_i18n::t!(
                                "tasks-import-unmatched",
                                count = summary.unmatched as u64
                            )
                            .to_string(),
                        );
                    }
                }
                Some(Err(e)) => lines
                    .push(rox_i18n::t!("tasks-import-failed", error = e.to_string()).to_string()),
                None => lines.push(rox_i18n::t!("tasks-import-reading").to_string()),
            },
            Job::Convert => {
                match convert::last(cx) {
                    Some(summary) => lines.push(summary.line()),
                    None => lines.push(rox_i18n::t!("tasks-convert-starting").to_string()),
                }
                if let Some(reason) = convert::last_failure(cx) {
                    lines.push(reason);
                }
            }
            Job::Bake => {
                match bake::last(cx) {
                    Some(summary) => lines.push(summary.line()),
                    None => lines.push(rox_i18n::t!("tasks-bake-writing").to_string()),
                }
                if let Some(reason) = bake::last_failure(cx) {
                    lines.push(reason);
                }
            }

            Job::Plugin(_) => {}
        }
        lines
    }

    fn since_scan(&self) -> Option<String> {
        if self.facts.last_scan <= 0 {
            return None;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        Some(rox_core::pace::human(
            now.saturating_sub(self.facts.last_scan).max(0) as f64,
        ))
    }

    fn blocked(&self, job: Job, cx: &App) -> Option<Blocked> {
        job.start_label()?;
        let library = self.library()?;

        if library.read(cx).busy().is_some() {
            return Some(Blocked(Some(if library.read(cx).scanning() {
                rox_i18n::t!("tasks-library-scanning")
            } else {
                rox_i18n::t!("tasks-library-busy")
            })));
        }
        if job.counted() && !self.counts_read.landed() {
            return Some(Blocked(None));
        }

        match job {
            Job::Scan => (!library.read(cx).can_rescan()).then_some(Blocked(None)),
            Job::Acoustic => {
                if !self.facts.acoustic_on || self.facts.acoustic.missing() == 0 {
                    Some(Blocked(None))
                } else {
                    embeddings::models::progress(cx)
                        .map(|_| Blocked(Some(rox_i18n::t!("tasks-model-downloading"))))
                }
            }
            Job::ReplayGain => (self.facts.rg_missing == 0).then_some(Blocked(None)),
            Job::Tempo => {
                (!self.facts.tempo_on || self.facts.bpm.missing == 0).then_some(Blocked(None))
            }
            Job::SortNames => (self.facts.sort_missing == 0).then_some(Blocked(None)),
            Job::Romanize => (self.facts.romanize_missing == 0).then_some(Blocked(None)),
            Job::Recordings => match self.facts.recordings_unavailable {
                Some(recordings_job::Unavailable::LinkingOff) => {
                    Some(Blocked(Some(rox_i18n::t!("tasks-recordings-linking-off"))))
                }
                Some(recordings_job::Unavailable::NoKey) => {
                    Some(Blocked(Some(rox_i18n::t!("tasks-recordings-no-key"))))
                }
                None => (self.facts.recordings_missing == 0).then_some(Blocked(None)),
            },
            Job::Lyrics if self.facts.lyrics_providers.is_empty() => {
                Some(Blocked(Some(rox_i18n::t!("tasks-lyrics-no-provider"))))
            }
            Job::Lyrics => (self.facts.lyrics.missing == 0).then_some(Blocked(None)),
            Job::LovedImport | Job::PlaysImport | Job::Convert | Job::Bake | Job::Plugin(_) => None,
        }
    }

    fn row(&self, job: Job, cx: &mut Context<Self>) -> Div {
        let running = self.running(job, cx);
        let blocked = running.is_none().then(|| self.blocked(job, cx)).flatten();
        card()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(icon(job.icon()))
                    .child(div().flex_1().child(job.label()))
                    .children(self.button(job, running.as_ref(), blocked.is_some(), cx))
                    .children(self.dismiss(job, running.is_some(), cx)),
            )
            .map(|d| match &running {
                Some(snapshot) => d.children(self.running_lines(snapshot)),
                None => d
                    .children(self.idle_lines(job, cx).into_iter().map(muted))
                    .children(
                        blocked
                            .and_then(|blocked| blocked.0)
                            .map(|why| muted(why.to_string())),
                    ),
            })
    }

    fn running_lines(&self, snapshot: &Snapshot) -> Vec<Div> {
        let counted = snapshot.done.min(snapshot.total);
        let fraction = if snapshot.total == 0 {
            0.0
        } else {
            counted as f32 / snapshot.total as f32
        };
        let mut line = match (snapshot.opaque, snapshot.total) {
            (true, 0) => String::new(),
            (true, _) => share(counted, snapshot.total),
            (false, 0) => rox_i18n::t!("tasks-working-out-missing").to_string(),
            (false, _) => rox_i18n::t!(
                "tasks-count-of-total",
                done = counted as u64,
                total = snapshot.total as u64
            )
            .to_string(),
        };
        if let Some(eta) = snapshot.eta {
            line.push_str(&rox_i18n::t!(
                "tasks-time-left",
                left = rox_core::pace::human(eta)
            ));
        }
        if snapshot.failed > 0 {
            line.push_str(&format!(
                " {}",
                rox_i18n::t!("tasks-failed-suffix", count = snapshot.failed as u64)
            ));
        }
        let mut lines = vec![bar(fraction)];
        lines.extend((!line.is_empty()).then(|| {
            match snapshot.total {
                // Nothing counted yet, so the bar can't move: the mark says the job is alive.
                0 => div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_panel_api::spin::working(line)),
                _ => muted(line),
            }
        }));
        let current = if snapshot.current_is_path {
            std::path::Path::new(&snapshot.current)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
        } else {
            Some(snapshot.current.clone()).filter(|line| !line.is_empty())
        };
        lines.extend(current.map(muted));
        lines
    }

    fn button(
        &self,
        job: Job,
        running: Option<&Snapshot>,
        blocked: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let live = self.library();
        if let Some(snapshot) = running {
            let stopping = snapshot.stopping;
            let library = live.clone();

            let inert = stopping || (library.is_none() && job == Job::Scan);
            return Some(
                settings_ui::small_button(
                    if stopping {
                        rox_i18n::t!("tasks-stopping")
                    } else {
                        rox_i18n::t!("tasks-stop")
                    },
                    icons::STOP,
                    inert,
                    cx.listener(move |_, _, _, cx| job.stop(library.as_ref(), cx)),
                )
                .into_any_element(),
            );
        }
        let (label, icon) = job.start_label()?;
        Some(
            settings_ui::small_button(
                label,
                icon,
                blocked || live.is_none(),
                cx.listener(move |this: &mut Self, _, _, cx| this.start(job, cx)),
            )
            .into_any_element(),
        )
    }

    fn dismiss(&self, job: Job, running: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        if running || job.start_label().is_some() {
            return None;
        }
        Some(
            settings_ui::icon_button(
                icons::CLOSE,
                false,
                cx.listener(move |_, _, _, cx| match job {
                    Job::LovedImport => import::dismiss(cx),
                    Job::PlaysImport => plays_import::dismiss(cx),
                    Job::Convert => convert::dismiss(cx),
                    Job::Bake => bake::dismiss(cx),
                    _ => {}
                }),
            )
            .into_any_element(),
        )
    }

    fn start(&mut self, job: Job, cx: &mut Context<Self>) {
        let Some(library) = self.library() else {
            return;
        };
        match job {
            Job::Scan => library.update(cx, |library, cx| library.rescan(cx)),
            Job::Acoustic => pass_prompt::raise(self, pass_prompt::Pass::Acoustic, library, cx),
            Job::ReplayGain => pass_prompt::raise(self, pass_prompt::Pass::ReplayGain, library, cx),
            Job::Tempo => pass_prompt::raise(
                self,
                pass_prompt::Pass::Tempo {
                    retry_refused: false,
                },
                library,
                cx,
            ),
            Job::SortNames => pass_prompt::raise(
                self,
                pass_prompt::Pass::SortNames {
                    scope: sortnames_job::Scope::default(),
                },
                library,
                cx,
            ),
            Job::Romanize => pass_prompt::raise(self, pass_prompt::Pass::Romanize, library, cx),
            Job::Recordings => pass_prompt::raise(self, pass_prompt::Pass::Recordings, library, cx),
            Job::Lyrics => pass_prompt::raise(self, pass_prompt::Pass::Lyrics, library, cx),
            Job::LovedImport | Job::PlaysImport | Job::Convert | Job::Bake | Job::Plugin(_) => {}
        }
    }

    fn body(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let dynamic = self.dynamic(cx);
        div()
            .id("tasks")
            .size_full()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_MD)
            .p(tokens::SPACE_MD)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(dynamic.iter().map(|job| self.row(*job, cx)))
            .when(!dynamic.is_empty(), |d| {
                d.child(div().flex_none().h(px(1.)).bg(palette::border()))
            })
            .children(JOBS.map(|job| self.row(job, cx)))
            .when(self.library().is_none(), |d| {
                d.child(muted(rox_i18n::t!("tasks-no-library-window").to_string()))
            })
    }
}

impl Render for TasksWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.player.unwrap_or_else(|| cx.entity().entity_id());
        palette::note_focus(player, window.is_window_active(), cx);
        self.sample(cx);
        panel::window_body(player, || {
            div()
                .size_full()
                .track_focus(&self.focus)
                .flex()
                .flex_col()
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .relative()
                        .child(self.body(cx))
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .child(Scrollbar::vertical(&self.scroll)),
                        ),
                )
                .children(pass_prompt::overlay(self, window, cx))
                .into_any_element()
        })
    }
}

fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(tokens::SPACE_SM)
        .p(tokens::SPACE_MD)
        .rounded(tokens::RADIUS)
        .bg(palette::bg_control())
        .border_1()
        .border_color(palette::border())
}

fn bar(fraction: f32) -> Div {
    div()
        .h(px(4.))
        .w_full()
        .rounded(px(2.))
        .bg(palette::bg_root())
        .child(
            div()
                .h_full()
                .rounded(px(2.))
                .w(relative(fraction.clamp(0.0, 1.0)))
                .bg(palette::accent()),
        )
}

fn muted(text: String) -> Div {
    div()
        .text_xs()
        .text_color(palette::text_muted())
        .child(SharedString::from(text))
}

fn icon(path: &'static str) -> impl IntoElement {
    gpui::svg()
        .path(path)
        .size(px(14.))
        .flex_none()
        .text_color(palette::text_muted())
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use rox_library::store;

    use super::*;

    #[gpui::test]
    fn the_counted_rows_wait_for_the_read_and_the_rest_do_not(cx: &mut TestAppContext) {
        cx.update(gpui_component::theme::init);
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        store::init_schema(&store::open(&db).unwrap()).unwrap();
        let library = cx.new(|cx| Library::at(db.clone(), Settings::default(), cx));
        cx.run_until_parked();
        let wait = vec![rox_i18n::t!("library-wait-loading").to_string()];

        // Built without the facts the constructor reads, which load the real settings.
        let window = cx.add_window(|_, cx| {
            let focus = cx.focus_handle();
            let mut this = TasksWindow::built(None, Some(library.clone()), Vec::new(), focus, cx);
            this.count(&library, cx);
            this
        });
        window
            .update(cx, |this, _, cx| {
                assert!(
                    !this.counts_read.landed(),
                    "the count is out, nothing landed yet"
                );
                for job in [
                    Job::Acoustic,
                    Job::ReplayGain,
                    Job::Tempo,
                    Job::Recordings,
                    Job::Lyrics,
                ] {
                    assert_eq!(this.idle_lines(job, cx), wait, "{}", job.label());
                    assert!(
                        this.blocked(job, cx).is_some(),
                        "{} can't start",
                        job.label()
                    );
                }
                assert_ne!(this.idle_lines(Job::SortNames, cx), wait);
                assert_ne!(this.idle_lines(Job::Romanize, cx), wait);
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_plays_import_counts_toward_the_taskbar(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert_eq!(aggregate(cx), None);

            plays_import::pretend_running(3, 10, cx);

            assert_eq!(aggregate(cx), Some((3, 10)));
        });
    }
}
