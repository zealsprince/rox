use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{
    AnyElement, AnyWindowHandle, App, AsyncApp, Bounds, ClickEvent, Context, Div, Entity,
    FocusHandle, Global, KeyDownEvent, ObjectFit, ScrollHandle, SharedString, Stateful,
    Subscription, Window, WindowHandle, div, img, prelude::*, px, size, svg,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::Scrollbar;
use gpui_component::{Root, Sizable, Size};
use rox_panel_api::spin::Spinner;

use rox_core::fmt::fmt_ms;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::cue::TrackKey;
use rox_library::genre;
use rox_library::genre_suggest::{self, Suggestion};
use rox_library::projection::Projection;
use rox_library::store;
use rox_library::text_tags::first_name;
use rox_library::writer::{self, Change, Field};
use rox_net::providers;
use rox_panel_api::panel::{self, AppState};
use rox_panel_api::source::{TrackSource, source_choices};
use rox_panel_api::suggest;
use rox_panel_kit::PlaceholderKey as _;
use rox_panel_kit::ui::{
    ConfirmText, MIN_SIZE, Seg, ask_confirm, checkbox, kbd_line, section, small_button,
    window_footer,
};
use rox_services::backdrop::WindowBackdrop;
use rox_services::catalog::LibraryEvent;
use rox_services::selection::SelectionEvent;
use rox_services::thumbs::Thumb;

const ROW_CAP: usize = 8;

const COVER: f32 = 88.;

const START_DIVISOR: u32 = 3;

const START_CAP_MS: u32 = 30_000;

const BAR_W: f32 = 56.;
const BAR_H: f32 = 3.;

const LOOKUP_TAGS: usize = 5;

#[derive(Default)]
struct OpenTagger(Option<WindowHandle<Root>>);

impl Global for OpenTagger {}

pub fn open(state: AppState, cx: &mut App) {
    if let Some(handle) = cx.try_global::<OpenTagger>().and_then(|o| o.0)
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    let bounds = Bounds::centered(None, size(px(720.), px(640.)), cx);
    let handle = rox_panel_api::panel::open_child_window(
        cx,
        || rox_i18n::t!("tag-genres-window-title"),
        bounds,
        Some(MIN_SIZE),
        move |window, cx| cx.new(|cx| GenreTagger::new(state, window, cx)),
    );
    cx.set_global(OpenTagger(Some(handle)));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pending {
    id: i64,
    row: u32,
    album: Option<u32>,
    folder: u32,
    sub: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Watching,
    Queue,
}

/// What a dialog is up for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Ask {
    Queue,
    Write { genre: String, album: bool },
}

/// The keys no button on the window shows.
fn pick_keys() -> Div {
    let rows = format!("1-{ROW_CAP}");
    // Ctrl on macOS as well.
    let held = |modifier: SharedString| Seg::Key(format!("{modifier}+{rows}").into());

    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap_x(tokens::SPACE_MD)
        .gap_y(tokens::SPACE_XS)
        .children([
            kbd_line([
                Seg::Key(rows.clone().into()),
                Seg::Text(rox_i18n::t!("tag-genres-key-pick")),
            ]),
            kbd_line([
                held(rox_i18n::t!("keymap-mod-shift")),
                Seg::Text(rox_i18n::t!("tag-genres-key-add")),
            ]),
            kbd_line([
                held(rox_i18n::t!("keymap-mod-ctrl")),
                Seg::Text(rox_i18n::t!("tag-genres-key-album")),
            ]),
        ])
}

fn write_failure(job: &Written, e: &writer::WriteError) -> SharedString {
    let name = job
        .key
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| job.key.path.display().to_string());
    let reason = rox_services::tag_errors::describe(e).to_string();

    rox_i18n::t!("tag-genres-write-error", name = name, error = reason)
}

#[derive(Clone, Debug)]
struct Written {
    walk: bool,
    pending: Pending,
    key: TrackKey,
    before: String,
}

pub struct GenreTagger {
    state: AppState,
    window: AnyWindowHandle,
    projection: Option<Arc<Projection>>,
    mode: Mode,
    /// The track shown outside the queue.
    source: TrackSource,
    items: Vec<Pending>,
    pos: usize,
    subject: Option<Pending>,
    key: Option<TrackKey>,
    before: String,
    suggestions: Vec<Suggestion>,
    loading: bool,
    generation: u64,
    input: Entity<InputState>,
    typed: String,
    error: Option<SharedString>,
    applying: bool,
    progress: (usize, usize),
    cancel: Arc<AtomicBool>,
    undo: Option<Vec<Written>>,
    album_too: bool,
    lookup: Vec<String>,
    looking_up: bool,
    auto_lookup: bool,
    lookup_note: Option<SharedString>,
    asking: Option<Ask>,
    scroll: ScrollHandle,
    focus: FocusHandle,
    dialog_focus: FocusHandle,
    backdrop: WindowBackdrop,
    _backdrop_changed: Subscription,
    _library_changed: Subscription,
    _player_changed: Subscription,
    _selection_changed: Subscription,
    _input_events: Vec<Subscription>,
}

impl GenreTagger {
    fn new(state: AppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
        let _player_changed = cx.observe_in(&state.player, window, |this, _, window, cx| {
            this.follow(window, cx);
            cx.notify();
        });
        let _selection_changed = cx.subscribe_in(
            &state.selection,
            window,
            |this: &mut Self, _, _: &SelectionEvent, window, cx| this.follow(window, cx),
        );
        let _library_changed = cx.subscribe_in(
            &state.library,
            window,
            |this: &mut Self, _, event: &LibraryEvent, window, cx| {
                if matches!(event, LibraryEvent::Updated) {
                    this.rebuild(window, cx);
                }
            },
        );
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx).placeholder_key(
                "tag-genres-input-placeholder",
                window,
                cx,
            );
            input.lsp.completion_provider = suggest::provider(&state.library, &Field::Genre, cx);
            input
        });
        let _input_events = vec![cx.subscribe_in(
            &input,
            window,
            |this: &mut Self, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.typed = input.read(cx).value().trim().to_string();
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let typed = this.typed.clone();
                    let album = this.album_too;
                    this.answer(typed, album, window, cx);
                }
                _ => {}
            },
        )];
        let mut this = GenreTagger {
            state,
            window: window.window_handle(),
            projection: None,
            mode: Mode::Watching,
            source: TrackSource::default(),
            items: Vec::new(),
            pos: 0,
            subject: None,
            key: None,
            before: String::new(),
            suggestions: Vec::new(),
            loading: false,
            generation: 0,
            input,
            typed: String::new(),
            error: None,
            applying: false,
            progress: (0, 0),
            cancel: Arc::new(AtomicBool::new(false)),
            undo: None,
            album_too: false,
            lookup: Vec::new(),
            looking_up: false,
            auto_lookup: true,
            lookup_note: None,
            asking: None,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            dialog_focus: cx.focus_handle(),
            backdrop: WindowBackdrop::default(),
            _backdrop_changed,
            _library_changed,
            _player_changed,
            _selection_changed,
            _input_events,
        };
        this.rebuild(window, cx);
        this
    }

    fn rebuild(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(projection) = self.state.library.read(cx).projection().cloned() else {
            self.projection = None;
            self.items.clear();
            self.subject = None;
            cx.notify();
            return;
        };
        let holding = self.items.get(self.pos).map(|p| p.id);
        let items = build_queue(&projection);
        let pos = holding
            .and_then(|id| items.iter().position(|p| p.id == id))
            .unwrap_or(self.pos.min(items.len().saturating_sub(1)));
        let first = self.projection.is_none();
        self.projection = Some(projection);
        self.items = items;
        self.pos = pos;
        match self.mode {
            Mode::Queue => {
                let moved = first || holding != self.items.get(pos).map(|p| p.id);
                if moved {
                    self.seat(window, cx);
                } else {
                    cx.notify();
                }
            }
            Mode::Watching => {
                let subject = self.watched(cx);
                if subject.map(|p| p.id) != self.subject.map(|p| p.id) {
                    self.seat(window, cx);
                } else {
                    self.subject = subject;
                    self.before = self.genre_of(subject);
                    cx.notify();
                }
            }
        }
    }

    fn watched(&self, cx: &App) -> Option<Pending> {
        let projection = self.projection.as_ref()?;
        let id = match self.source {
            TrackSource::Playing => {
                let key = self.state.player.read(cx).now_playing()?.key;
                self.state.library.read(cx).id_for_key(&key)?
            }

            TrackSource::Selected => *self.state.selection.read(cx).tracks().first()?,
        };
        let row = projection.db_id.iter().position(|&db| db == id)? as u32;
        Some(pending_at(projection, row))
    }

    fn genre_of(&self, subject: Option<Pending>) -> String {
        match (self.projection.as_ref(), subject) {
            (Some(projection), Some(p)) => projection.resolve(p.row).genre.to_string(),
            _ => String::new(),
        }
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode != Mode::Watching {
            return;
        }
        let subject = self.watched(cx);
        if subject.map(|p| p.id) != self.subject.map(|p| p.id) {
            self.seat(window, cx);
        }
    }

    fn pick_source(&mut self, source: TrackSource, cx: &mut Context<Self>) {
        self.source = source;
        cx.notify();

        // The click still has the window borrowed.
        let (this, handle) = (cx.entity(), self.window);
        cx.defer(move |cx| {
            handle
                .update(cx, |_, window, cx| {
                    this.update(cx, |this, cx| this.follow(window, cx));
                })
                .ok();
        });
    }

    fn seat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        // The question was about the track before this one.
        self.asking = None;
        self.suggestions.clear();
        self.loading = false;
        self.error = None;
        self.typed.clear();
        self.lookup.clear();
        self.looking_up = false;
        self.lookup_note = None;
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.subject = match self.mode {
            Mode::Queue => self.items.get(self.pos).copied(),
            Mode::Watching => self.watched(cx),
        };
        self.before = self.genre_of(self.subject);
        let Some(item) = self.subject else {
            self.key = None;
            cx.notify();
            return;
        };
        self.key = self
            .state
            .library
            .read(cx)
            .keys_for(&[item.id])
            .ok()
            .and_then(|mut keys| keys.pop());
        if !writer::writes_to_file(item.sub) {
            self.error = Some(rox_i18n::t!("tag-genres-unwritable"));
        }
        if self.mode == Mode::Queue {
            self.play(cx);
        }

        self.request(window, cx);
        if self.auto_lookup {
            self.look_up(window, cx);
        }
        cx.notify();
    }

    fn begin_queue(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.items.is_empty() {
            return;
        }
        self.mode = Mode::Queue;
        self.pos = self.pos.min(self.items.len() - 1);
        self.seat(window, cx);
    }

    fn stop_queue(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = Mode::Watching;
        self.seat(window, cx);
    }

    fn play(&mut self, cx: &mut Context<Self>) {
        let (Some(key), Some(item)) = (self.key.clone(), self.subject) else {
            return;
        };
        let start = self
            .projection
            .as_ref()
            .and_then(|p| p.duration_ms.get(item.row as usize).copied())
            .map(|ms| (ms / START_DIVISOR).min(START_CAP_MS))
            .unwrap_or(0);
        self.state.player.update(cx, |player, cx| {
            player.play_now_at(key, start as f64 / 1000.0, cx);
        });
    }

    fn request(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(projection), Some(item)) = (self.projection.clone(), self.subject) else {
            return;
        };
        let generation = self.generation;
        self.loading = true;
        let lookup = self.lookup.clone();
        let model = rox_services::acoustic::acoustic_source().id().to_string();
        let db_path = rox_core::settings::data_dir().join("library.db");
        cx.spawn_in(window, async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    let Ok(conn) = store::open(&db_path) else {
                        return Vec::new();
                    };
                    genre_suggest::suggest(&conn, &model, &projection, item.row, &lookup, ROW_CAP)
                })
                .await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.suggestions = found;
                this.loading = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn look_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.looking_up {
            return;
        }
        let (Some(projection), Some(item)) = (self.projection.as_ref(), self.subject) else {
            return;
        };
        let artist = first_name(projection.resolve(item.row).artist.trim()).to_string();
        if artist.is_empty() {
            self.lookup_note = Some(rox_i18n::t!("tag-genres-lookup-none", artist = artist));
            cx.notify();
            return;
        }
        if !providers::artist_online() {
            self.lookup_note = Some(rox_i18n::t!("tag-genres-lookup-off"));
            cx.notify();
            return;
        }
        if !providers::lastfm::has_key() {
            self.lookup_note = Some(rox_i18n::t!("lastfm-import-blocked-no-key"));
            cx.notify();
            return;
        }
        let generation = self.generation;
        self.looking_up = true;
        self.lookup_note = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn({
                    let artist = artist.clone();
                    async move { providers::lastfm::artist_info(&artist, "en") }
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                if this.generation != generation {
                    return;
                }
                this.looking_up = false;
                match result {
                    Ok(Some(info)) if !info.tags.is_empty() => {
                        let tags: Vec<String> = info
                            .tags
                            .iter()
                            .take(LOOKUP_TAGS)
                            .map(|tag| genre::capitalize(tag))
                            .collect();
                        this.lookup_note = Some(rox_i18n::t!(
                            "tag-genres-lookup-found",
                            artist = info.name,
                            tags = tags.join(", ")
                        ));
                        this.lookup = tags;
                        this.request(window, cx);
                    }
                    Ok(_) => {
                        this.lookup_note =
                            Some(rox_i18n::t!("tag-genres-lookup-none", artist = artist));
                    }
                    Err(e) => {
                        this.lookup_note = Some(e.into());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn skip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode != Mode::Queue || self.applying || self.items.is_empty() {
            return;
        }
        self.pos = (self.pos + 1).min(self.items.len() - 1);
        self.seat(window, cx);
    }

    fn pick(&mut self, n: usize, album: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(genre) = self.suggestions.get(n).map(|s| s.genre.clone()) else {
            return;
        };
        self.answer(genre, album, window, cx);
    }

    fn add_to_box(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let value = value.trim();
        if value.is_empty() {
            return;
        }
        let have =
            genre::split(&self.typed).any(|part| rox_i18n::fold(part) == rox_i18n::fold(value));
        let joined = if have {
            genre::canonical(&self.typed)
        } else {
            genre::join(genre::split(&self.typed).chain(std::iter::once(value)))
        };
        self.typed = joined.clone();
        self.input
            .update(cx, |input, cx| input.set_value(joined, window, cx));
        cx.notify();
    }

    fn targets(&self, album: bool) -> Vec<(bool, Pending)> {
        let Some(subject) = self.subject else {
            return Vec::new();
        };
        if !album {
            return vec![(self.mode == Mode::Queue, subject)];
        }
        match self.mode {
            Mode::Queue => album_peers(&self.items, self.pos)
                .into_iter()
                .filter_map(|i| self.items.get(i).map(|p| (true, *p)))
                .collect(),
            Mode::Watching => self
                .projection
                .as_ref()
                .map(|projection| {
                    album_rows(projection, subject)
                        .into_iter()
                        .map(|row| (false, pending_at(projection, row)))
                        .collect()
                })
                .unwrap_or_default(),
        }
    }

    fn siblings(&self) -> usize {
        self.targets(true).len().saturating_sub(1)
    }

    /// Writes `genre`, asking first outside the queue. Starting the queue already asked for its
    /// tracks.
    fn answer(&mut self, genre: String, album: bool, window: &mut Window, cx: &mut Context<Self>) {
        let writable = self
            .subject
            .is_some_and(|subject| writer::writes_to_file(subject.sub));
        if self.mode == Mode::Queue || !writable {
            self.apply(genre, album, window, cx);
            return;
        }

        let genre = genre::capitalize(&genre);
        if self.applying || genre.is_empty() {
            return;
        }

        self.asking = Some(Ask::Write { genre, album });
        cx.notify();
    }

    fn ask_queue(&mut self, cx: &mut Context<Self>) {
        self.asking = Some(Ask::Queue);
        cx.notify();
    }

    fn close_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Ask> {
        window.focus(&self.focus);
        cx.notify();
        self.asking.take()
    }

    fn confirm(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let text = match self.asking.as_ref()? {
            Ask::Queue => ConfirmText {
                title: rox_i18n::t!("tag-genres-queue-ask"),
                body: rox_i18n::t!("tag-genres-queue-ask-body"),
                yes: rox_i18n::t!("tag-genres-begin"),
            },

            Ask::Write { genre, album } => {
                let count = self
                    .targets(*album)
                    .iter()
                    .filter(|(_, p)| writer::writes_to_file(p.sub))
                    .count();
                ConfirmText {
                    title: rox_i18n::t!("tag-genres-write-ask", genre = genre.as_str()),
                    body: rox_i18n::t!("tag-genres-write-ask-body", count = count as u64),
                    yes: rox_i18n::t!("tag-genres-apply"),
                }
            }
        };

        let (stay, go) = (cx.entity().downgrade(), cx.entity().downgrade());
        Some(ask_confirm(
            &self.dialog_focus,
            text,
            move |window, cx| {
                stay.update(cx, |this, cx| {
                    this.close_ask(window, cx);
                })
                .ok();
            },
            move |window, cx| {
                go.update(cx, |this, cx| match this.close_ask(window, cx) {
                    Some(Ask::Queue) => this.begin_queue(window, cx),
                    Some(Ask::Write { genre, album }) => this.apply(genre, album, window, cx),
                    None => {}
                })
                .ok();
            },
            window,
            cx,
        ))
    }

    fn apply(&mut self, genre: String, album: bool, window: &mut Window, cx: &mut Context<Self>) {
        let genre = genre::capitalize(&genre);
        if self.applying || genre.is_empty() {
            return;
        }
        let Some(subject) = self.subject else { return };
        if !writer::writes_to_file(subject.sub) {
            self.error = Some(rox_i18n::t!("tag-genres-unwritable"));
            cx.notify();
            return;
        }

        let targets: Vec<(bool, Pending)> = self
            .targets(album)
            .into_iter()
            .filter(|(_, p)| writer::writes_to_file(p.sub))
            .collect();
        if targets.is_empty() {
            return;
        }
        let library = self.state.library.read(cx);
        let projection = self.projection.clone();
        let jobs: Vec<Written> = targets
            .into_iter()
            .filter_map(|(walk, pending)| {
                let key = library.keys_for(&[pending.id]).ok()?.pop()?;
                let before = projection
                    .as_ref()
                    .map(|p| p.resolve(pending.row).genre.to_string())
                    .unwrap_or_default();
                Some(Written {
                    walk,
                    pending,
                    key,
                    before,
                })
            })
            .collect();
        if jobs.is_empty() {
            self.error = Some(rox_i18n::t!("tag-genres-no-file"));
            cx.notify();
            return;
        }
        self.applying = true;
        self.error = None;
        cx.notify();
        self.commit(jobs, Some(genre), window, cx);
    }

    fn commit(
        &mut self,
        jobs: Vec<Written>,
        genre: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let taking_back = genre.is_none();
        self.progress = (0, jobs.len());
        let cancel = self.cancel.clone();

        let library = self.state.library.clone();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(_hold) = library.update(cx, |library, cx| library.hold_watch(cx)) else {
                return;
            };

            let mut written: Vec<(Written, Change)> = Vec::new();
            let mut failure: Option<SharedString> = None;
            let change_for = |job: &Written| Change {
                field: Field::Genre,
                value: match &genre {
                    Some(genre) => Some(genre.clone()),
                    None => (!job.before.is_empty()).then(|| job.before.clone()),
                },
            };

            // A cue track's genre is its sheet's REM GENRE, one line for every track, so its
            // jobs go to the sheet writer together.
            let (sheet_jobs, jobs): (Vec<Written>, Vec<Written>) = jobs
                .into_iter()
                .partition(|job| !writer::writes_to_file(job.key.sub));
            if !sheet_jobs.is_empty() {
                let asks: Vec<(Written, Change)> = sheet_jobs
                    .into_iter()
                    .map(|job| {
                        let change = change_for(&job);
                        (job, change)
                    })
                    .collect();
                let (asks, results) = cx
                    .background_executor()
                    .spawn(async move {
                        let edits: Vec<writer::CueEdit> = asks
                            .iter()
                            .map(|(job, change)| writer::CueEdit {
                                image: &job.key.path,
                                number: job.key.sub,
                                changes: std::slice::from_ref(change),
                            })
                            .collect();
                        let results = writer::commit_cue(&edits);
                        drop(edits);
                        (asks, results)
                    })
                    .await;
                let done = results.len();
                for ((job, change), result) in asks.into_iter().zip(results) {
                    match result {
                        Ok(_) => written.push((job, change)),
                        Err(e) => {
                            failure.get_or_insert_with(|| write_failure(&job, &e));
                        }
                    }
                }
                this.update(cx, |this, cx| {
                    this.progress.0 += done;
                    cx.notify();
                })
                .ok();
            }

            for job in jobs {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let change = change_for(&job);
                let result = cx
                    .background_executor()
                    .spawn({
                        let key = job.key.clone();
                        let change = change.clone();
                        async move { writer::commit_key(&key.path, key.sub, &[change], &[]) }
                    })
                    .await;
                this.update(cx, |this, cx| {
                    this.progress.0 += 1;
                    cx.notify();
                })
                .ok();
                match result {
                    Ok(()) => written.push((job, change)),
                    Err(e) => {
                        failure.get_or_insert_with(|| write_failure(&job, &e));
                    }
                }
            }

            if !written.is_empty() {
                let edits: Vec<writer::Edit> = written
                    .iter()
                    .map(|(job, change)| writer::Edit {
                        path: job.key.path.clone(),
                        changes: vec![change.clone()],
                        pictures: Vec::new(),
                    })
                    .collect();
                let subs: Vec<u16> = written.iter().map(|(job, _)| job.key.sub).collect();
                let app: &AsyncApp = cx;
                app.update(|cx| {
                    library.update(cx, |library, cx| library.apply_edits(&edits, &subs, cx));
                })
                .ok();
            }
            this.update_in(cx, |this, window, cx| {
                this.applying = false;
                this.error = failure;
                if written.is_empty() {
                    cx.notify();
                    return;
                }
                if taking_back {
                    let entries: Vec<Pending> = written
                        .iter()
                        .filter_map(|(job, _)| job.walk.then_some(job.pending))
                        .collect();
                    if !entries.is_empty() {
                        this.pos = reinsert(&mut this.items, &entries);
                    }
                    if this.mode == Mode::Queue {
                        this.seat(window, cx);
                    } else {
                        cx.notify();
                    }
                    return;
                }
                let applied: Vec<Pending> = written
                    .iter()
                    .filter_map(|(job, _)| job.walk.then_some(job.pending))
                    .collect();
                this.undo = Some(written.into_iter().map(|(job, _)| job).collect());
                if this.mode == Mode::Queue && !applied.is_empty() {
                    this.pos = after_apply(&mut this.items, &applied);
                    this.seat(window, cx);
                } else {
                    let gone: HashSet<i64> = this
                        .undo
                        .iter()
                        .flatten()
                        .map(|job| job.pending.id)
                        .collect();
                    this.items.retain(|p| !gone.contains(&p.id));
                    this.pos = this.pos.min(this.items.len().saturating_sub(1));
                    this.typed.clear();
                    this.input
                        .update(cx, |input, cx| input.set_value("", window, cx));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn undo_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.applying {
            return;
        }
        let Some(jobs) = self.undo.take() else { return };
        self.applying = true;
        self.error = None;
        cx.notify();
        self.commit(jobs, None, window, cx);
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if key == "escape" {
            self.input
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.typed.clear();
            cx.notify();
            return;
        }
        if !self.focus.is_focused(window) {
            return;
        }
        if key == "z" && mods.control {
            self.undo_last(window, cx);
            return;
        }
        if mods.alt || mods.platform {
            return;
        }
        // On Linux gpui reports Shift+1 as "!" with shift cleared.
        let (digit, shift) = match shifted_digit(key) {
            Some(n) => (Some(n), true),
            None => (
                key.chars()
                    .next()
                    .filter(|_| key.len() == 1)
                    .and_then(|c| c.to_digit(10)),
                mods.shift,
            ),
        };
        if let Some(n) = digit {
            if (1..=ROW_CAP as u32).contains(&n) {
                let i = n as usize - 1;
                if shift {
                    if let Some(value) = self.suggestions.get(i).map(|s| s.genre.clone()) {
                        self.add_to_box(&value, window, cx);
                    }
                    return;
                }

                let album = mods.control || self.album_too;
                self.pick(i, album, window, cx);
            }
            return;
        }
        if mods.control {
            return;
        }

        if key == "enter" {
            let typed = self.typed.clone();
            let album = self.album_too;
            self.answer(typed, album, window, cx);
            return;
        }
        if key == "l" {
            self.look_up(window, cx);
            return;
        }
        if matches!(key, "right" | "s") {
            self.skip(window, cx);
        }
    }

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let total = self.items.len() as u64;
        let count = div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(match self.mode {
                Mode::Queue if !self.items.is_empty() => rox_i18n::t!(
                    "tag-genres-progress",
                    at = (self.pos + 1) as u64,
                    total = total
                ),
                _ => rox_i18n::t!("tag-genres-untagged-count", count = total),
            });
        let row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_MD)
            .child(count);
        match self.mode {
            Mode::Watching => row
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(tokens::SPACE_XS)
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("tag-genres-follow")),
                        )
                        .child(source_choices(self.source, Self::pick_source, cx)),
                )
                .child(
                    small_button(
                        rox_i18n::t!("tag-genres-begin"),
                        icons::PLAY,
                        self.items.is_empty() || self.applying,
                        cx.listener(|this, _, _, cx| this.ask_queue(cx)),
                    )
                    // As tall as the button group beside it.
                    .text_sm()
                    .py(tokens::SPACE_XS),
                ),

            Mode::Queue => row
                .child(panel::transport_nudges(&self.state.player.clone(), cx))
                .child(small_button(
                    rox_i18n::t!("tag-genres-stop"),
                    icons::STOP,
                    self.applying,
                    cx.listener(|this, _, window, cx| this.stop_queue(window, cx)),
                )),
        }
        .into_any_element()
    }

    fn track_card(&self, cx: &mut Context<Self>) -> Div {
        let (Some(projection), Some(item)) = (self.projection.as_ref(), self.subject) else {
            return div();
        };
        let view = projection.resolve(item.row);
        let title: SharedString = view.title.to_string().into();
        let artist: SharedString = view.artist.to_string().into();
        let album: SharedString = view.album.to_string().into();
        let duration = fmt_ms(view.duration_ms);
        let thumb = self.key.as_ref().map(|key| {
            let path = key.path.clone();
            self.state
                .thumbs
                .update(cx, |thumbs, cx| thumbs.get(&path, cx))
        });
        let genre = if self.before.is_empty() {
            rox_i18n::t!("tag-genres-no-genre")
        } else {
            rox_i18n::t!("tag-genres-current-genre", genre = self.before.clone())
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_MD)
            .child(cover_tile(thumb))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .truncate()
                            .text_color(palette::text_bright())
                            .child(title),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(artist),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(palette::text_faint())
                            .child(if album.is_empty() {
                                duration.clone().into()
                            } else {
                                SharedString::from(format!("{album} - {duration}"))
                            }),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(if self.before.is_empty() {
                                palette::tone_warn()
                            } else {
                                palette::text_muted()
                            })
                            .child(genre),
                    ),
            )
    }

    fn lookup_row(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(small_button(
                rox_i18n::t!("tag-genres-lookup"),
                icons::GLOBE,
                self.looking_up || self.applying,
                cx.listener(|this, _, window, cx| this.look_up(window, cx)),
            ))
            .child(
                div()
                    .id("genre-auto-lookup")
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .text_xs()
                    .text_color(palette::text_muted())
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.auto_lookup = !this.auto_lookup;
                        if this.auto_lookup && this.lookup.is_empty() {
                            this.look_up(window, cx);
                        }
                        cx.notify();
                    }))
                    .child(checkbox(self.auto_lookup))
                    .child(rox_i18n::t!("tag-genres-auto-lookup")),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(palette::text_faint())
                    .map(|d| {
                        if self.looking_up {
                            d.child(rox_panel_api::spin::working(rox_i18n::t!(
                                "tag-genres-looking-up"
                            )))
                        } else if let Some(note) = self.lookup_note.clone() {
                            d.child(note)
                        } else {
                            d
                        }
                    }),
            )
    }

    fn table_head(&self) -> Div {
        let head = |label: SharedString| {
            div()
                .text_xs()
                .text_color(palette::text_faint())
                .child(label)
        };
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_SM)
            .pb(px(4.))
            .border_b_1()
            .border_color(palette::border())
            .child(div().flex_none().w(px(16.)))
            .child(
                head(rox_i18n::t!("tag-genres-col-genre"))
                    .flex_1()
                    .min_w_0(),
            )
            .child(
                head(rox_i18n::t!("tag-genres-col-match"))
                    .flex_none()
                    .w(px(52. + BAR_W + 6.)),
            )
            .child(head(rox_i18n::t!("tag-genres-col-why")).flex_1().min_w_0())
    }

    fn ranking(&self, cx: &mut Context<Self>) -> Div {
        let frame = div().flex_1().min_h_0().flex().flex_col();
        if self.loading {
            return frame.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .px(tokens::SPACE_SM)
                    .py(tokens::SPACE_SM)
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(Spinner::new().with_size(Size::Small))
                    .child(rox_i18n::t!("tag-genres-thinking")),
            );
        }
        if self.suggestions.is_empty() {
            return frame.child(
                div()
                    .px(tokens::SPACE_SM)
                    .py(tokens::SPACE_SM)
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("tag-genres-no-suggestions")),
            );
        }
        let mut rows = div()
            .id("genre-ranking")
            .size_full()
            .flex()
            .flex_col()
            .gap(px(2.))
            .pt(px(2.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        for (i, suggestion) in self.suggestions.iter().enumerate() {
            rows = rows.child(self.ranking_row(i, suggestion, cx));
        }
        frame.child(self.table_head()).child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(rows)
                .child(Scrollbar::vertical(&self.scroll)),
        )
    }

    fn ranking_row(
        &self,
        i: usize,
        suggestion: &Suggestion,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let genre = suggestion.genre.clone();
        let share = (suggestion.score.clamp(0., 1.) * 100.) as f64;
        div()
            .id(("genre-row", i))
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_SM)
            .py(px(4.))
            .rounded(tokens::RADIUS)
            .cursor_pointer()
            .hover(|d| d.bg(palette::bg_control_hover()))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                let genre = genre.clone();
                if event.modifiers().shift {
                    this.add_to_box(&genre, window, cx);
                    return;
                }
                let album = this.album_too;
                this.answer(genre, album, window, cx);
            }))
            .child(
                div()
                    .flex_none()
                    .w(px(16.))
                    .text_xs()
                    .text_color(palette::text_faint())
                    .child(format!("{}", i + 1)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(palette::text_bright())
                    .child(SharedString::from(suggestion.genre.clone())),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_none()
                            .w(px(52.))
                            .text_xs()
                            .text_right()
                            .text_color(palette::text_muted())
                            .child(rox_i18n::format::format_percent(share)),
                    )
                    .child(meter(suggestion.score)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(palette::text_faint())
                    .child(SharedString::from(why(suggestion))),
            )
    }

    fn album_switch(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let siblings = self.siblings();
        if siblings == 0 {
            return None;
        }
        Some(
            div()
                .id("genre-album-too")
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .text_xs()
                .text_color(palette::text_muted())
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.album_too = !this.album_too;
                    cx.notify();
                }))
                .child(checkbox(self.album_too))
                .child(rox_i18n::t!(
                    "tag-genres-album-too",
                    count = siblings as u64
                )),
        )
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let can_undo = self.undo.is_some() && !self.applying;
        let can_skip = self.mode == Mode::Queue && !self.applying && self.subject.is_some();
        window_footer()
            .child(div().flex_1().min_w_0().text_xs().map(|d| {
                if self.applying {
                    let (done, total) = self.progress;
                    return d
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(tokens::SPACE_SM)
                        .text_color(palette::text_muted())
                        .child(Spinner::new().with_size(Size::Small))
                        .child(rox_i18n::t!(
                            "tag-genres-writing",
                            done = done,
                            total = total
                        ))
                        .when(total > 1, |d| d.child(meter(done as f32 / total as f32)));
                }
                match self.error.clone() {
                    Some(error) => d.text_color(palette::tone_warn()).child(error),
                    None if self.suggestions.is_empty() => d,
                    None => d.child(pick_keys()),
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_none()
                    .gap(tokens::SPACE_SM)
                    .child(small_button(
                        rox_i18n::t!("tag-genres-undo"),
                        icons::ARROW_LEFT,
                        !can_undo,
                        cx.listener(|this, _, window, cx| this.undo_last(window, cx)),
                    ))
                    .child(small_button(
                        rox_i18n::t!("tag-genres-skip"),
                        icons::SKIP_FORWARD,
                        !can_skip,
                        cx.listener(|this, _, window, cx| this.skip(window, cx)),
                    )),
            )
    }

    fn body(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_MD)
            .child(self.track_card(cx).flex_none())
            .child(self.lookup_row(cx))
            .child(self.ranking(cx))
            .children(self.album_switch(cx))
            .child(self.answer_row(cx))
    }

    fn answer_row(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&self.input).small()),
            )
            .child(small_button(
                rox_i18n::t!("tag-genres-apply"),
                icons::CHECK,
                self.typed.is_empty() || self.applying,
                cx.listener(|this, _, window, cx| {
                    let typed = this.typed.clone();
                    let album = this.album_too;
                    this.answer(typed, album, window, cx);
                }),
            ))
    }

    fn empty(&self) -> Div {
        let message = if self.projection.is_none() {
            rox_i18n::t!("tag-genres-library-loading")
        } else if self.mode == Mode::Queue || self.items.is_empty() {
            rox_i18n::t!("tag-genres-empty")
        } else if self.source == TrackSource::Selected {
            rox_i18n::t!("tag-genres-idle-selected")
        } else {
            rox_i18n::t!("tag-genres-idle")
        };
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .px(tokens::SPACE_MD)
            .text_color(palette::text_muted())
            .child(div().max_w(px(420.)).text_center().child(message))
    }
}

impl Drop for GenreTagger {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn shifted_digit(key: &str) -> Option<u32> {
    let n = match key {
        "!" => 1,
        "@" => 2,
        "#" => 3,
        "$" => 4,
        "%" => 5,
        "^" => 6,
        "&" => 7,
        "*" => 8,
        "(" => 9,
        ")" => 0,
        _ => return None,
    };
    Some(n)
}

fn pending_at(projection: &Projection, row: u32) -> Pending {
    let i = row as usize;
    let album = projection.album[i];
    let named = !projection.albums.strings[album as usize].is_empty();
    Pending {
        id: projection.db_id[i],
        row,
        album: named.then_some(album),
        folder: projection.folder[i],
        sub: projection.sub[i],
    }
}

fn build_queue(projection: &Projection) -> Vec<Pending> {
    genre_suggest::untagged(projection)
        .into_iter()
        .map(|row| pending_at(projection, row))
        .collect()
}

fn album_peers(items: &[Pending], at: usize) -> Vec<usize> {
    let Some(here) = items.get(at) else {
        return Vec::new();
    };
    let Some(album) = here.album else {
        return vec![at];
    };
    items
        .iter()
        .enumerate()
        .filter(|(_, p)| p.album == Some(album) && p.folder == here.folder)
        .map(|(i, _)| i)
        .collect()
}

fn album_rows(projection: &Projection, subject: Pending) -> Vec<u32> {
    let Some(album) = subject.album else {
        return vec![subject.row];
    };
    (0..projection.len() as u32)
        .filter(|&row| {
            let i = row as usize;
            !projection.is_dead(row)
                && projection.album[i] == album
                && projection.folder[i] == subject.folder
        })
        .collect()
}

fn after_apply(items: &mut Vec<Pending>, applied: &[Pending]) -> usize {
    let gone: HashSet<i64> = applied.iter().map(|p| p.id).collect();
    let from = applied.iter().map(|p| p.row).min().unwrap_or(0);
    items.retain(|p| !gone.contains(&p.id));
    let last = items.len().saturating_sub(1);
    items
        .iter()
        .position(|p| p.row >= from)
        .unwrap_or(last)
        .min(last)
}

fn reinsert(items: &mut Vec<Pending>, entries: &[Pending]) -> usize {
    let mut sorted: Vec<Pending> = entries.to_vec();
    sorted.sort_by_key(|p| p.row);
    for pending in &sorted {
        if items.iter().any(|p| p.id == pending.id) {
            continue;
        }
        let at = items.partition_point(|p| p.row < pending.row);
        items.insert(at, *pending);
    }
    sorted
        .first()
        .and_then(|first| items.iter().position(|p| p.id == first.id))
        .unwrap_or(0)
}

fn meter(score: f32) -> Div {
    let fraction = score.clamp(0., 1.);
    div()
        .flex_none()
        .w(px(BAR_W))
        .h(px(BAR_H))
        .rounded(px(BAR_H / 2.))
        .bg(palette::bg_control_hover())
        .child(
            div()
                .w(px(BAR_W * fraction))
                .h(px(BAR_H))
                .rounded(px(BAR_H / 2.))
                .bg(palette::accent()),
        )
}

fn why(suggestion: &Suggestion) -> String {
    let mut parts: Vec<String> = Vec::new();
    if suggestion.album > 0 {
        parts.push(
            rox_i18n::t!("tag-genres-why-album", count = suggestion.album as u64).to_string(),
        );
    }
    if suggestion.artist > 0 {
        parts.push(
            rox_i18n::t!("tag-genres-why-artist", count = suggestion.artist as u64).to_string(),
        );
    }
    if suggestion.acoustic > 0 {
        parts.push(
            rox_i18n::t!(
                "tag-genres-why-acoustic",
                count = suggestion.acoustic as u64
            )
            .to_string(),
        );
    }
    if suggestion.lookup {
        parts.push(rox_i18n::t!("tag-genres-why-lookup").to_string());
    }
    parts.join(", ")
}

fn cover_tile(thumb: Option<Thumb>) -> Div {
    let side = px(COVER);
    let ready = match thumb {
        Some(Thumb::Ready(image)) => Some(image),
        _ => None,
    };
    div()
        .flex_none()
        .size(side)
        .rounded(tokens::RADIUS)
        .overflow_hidden()
        .bg(palette::bg_control())
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match ready {
            Some(image) => d.child(img(image).size_full().object_fit(ObjectFit::Cover)),
            None => d.child(
                svg()
                    .path(icons::MUSIC)
                    .size(px(24.))
                    .text_color(palette::text_faint()),
            ),
        })
}

impl Render for GenreTagger {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.state.player.entity_id();
        palette::note_focus(player, window.is_window_active(), cx);
        panel::window_body(player, || self.page(window, cx))
    }
}

impl GenreTagger {
    fn page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let confirm = self.confirm(window, cx);
        let header = self.header(cx);
        let body = if self.subject.is_some() {
            self.body(cx).into_any_element()
        } else {
            self.empty().into_any_element()
        };
        let page = div()
            .id("genre-tagger-page")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .p(tokens::SPACE_MD)
            .bg(palette::bg_elevated())
            .child(
                section(rox_i18n::t!("tag-genres-heading"), Some(header), body)
                    .flex_1()
                    .min_h_0(),
            );

        div()
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .flex()
            .flex_row()
            .bg(palette::bg_elevated())
            .text_color(palette::text_bright())
            .text_sm()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.on_key(event, window, cx);
            }))
            .children(self.backdrop.layer(&self.state.now_art, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(page)
                    .child(self.footer(cx)),
            )
            .children(confirm)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending(id: i64, album: Option<u32>, folder: u32) -> Pending {
        Pending {
            id,
            row: id as u32,
            album,
            folder,
            sub: 0,
        }
    }

    #[test]
    fn album_peers_group_on_name_and_folder() {
        let items = vec![
            pending(1, Some(7), 1),
            pending(2, Some(7), 1),
            pending(3, Some(7), 2),
            pending(4, Some(8), 1),
            pending(5, None, 1),
            pending(6, None, 1),
        ];
        assert_eq!(album_peers(&items, 0), vec![0, 1]);
        assert_eq!(album_peers(&items, 2), vec![2]);
        assert_eq!(album_peers(&items, 4), vec![4]);
        assert_eq!(album_peers(&items, 9), Vec::<usize>::new());
    }

    #[test]
    fn after_apply_lands_on_the_next_survivor() {
        let mut items = (1..=5).map(|i| pending(i, None, 0)).collect::<Vec<_>>();
        let pos = after_apply(&mut items, &[pending(2, None, 0)]);
        assert_eq!(pos, 1);
        assert_eq!(items[pos].id, 3);
    }

    #[test]
    fn after_apply_ignores_where_the_cursor_was() {
        let mut items = (1..=5).map(|i| pending(i, None, 0)).collect::<Vec<_>>();
        let pos = after_apply(&mut items, &[pending(1, None, 0), pending(4, None, 0)]);
        assert_eq!(pos, 0);
        assert_eq!(items[pos].id, 2);
    }

    #[test]
    fn after_apply_survives_a_rebuild_that_already_dropped_the_rows() {
        let mut items = vec![
            pending(1, None, 0),
            pending(4, None, 0),
            pending(5, None, 0),
        ];
        let pos = after_apply(&mut items, &[pending(2, None, 0), pending(3, None, 0)]);
        let ids: Vec<i64> = items.iter().map(|p| p.id).collect();
        assert_eq!(ids, vec![1, 4, 5]);
        assert_eq!(items[pos].id, 4);
    }

    #[test]
    fn after_apply_clamps_at_the_end() {
        let mut items = (1..=3).map(|i| pending(i, None, 0)).collect::<Vec<_>>();
        let pos = after_apply(&mut items, &[pending(3, None, 0)]);
        assert_eq!(pos, 1);
        let pos = after_apply(&mut items, &[pending(1, None, 0), pending(2, None, 0)]);
        assert_eq!(pos, 0);
        assert!(items.is_empty());
    }

    #[test]
    fn reinsert_restores_projection_order_and_the_cursor() {
        let mut items = vec![pending(1, None, 0), pending(4, None, 0)];
        let pos = reinsert(&mut items, &[pending(3, None, 0), pending(2, None, 0)]);
        assert_eq!(pos, 1);
        assert_eq!(items[pos].id, 2);
        let ids: Vec<i64> = items.iter().map(|p| p.id).collect();
        assert_eq!(ids, vec![1, 2, 3, 4]);
    }

    #[test]
    fn reinsert_leaves_a_row_the_walk_already_holds() {
        let mut items = vec![pending(1, None, 0), pending(2, None, 0)];
        let pos = reinsert(&mut items, &[pending(2, None, 0)]);
        assert_eq!(pos, 1);
        let ids: Vec<i64> = items.iter().map(|p| p.id).collect();
        assert_eq!(ids, vec![1, 2]);
    }
}
