use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use gpui::{
    App, Context, Div, Entity, EntityId, Global, KeyDownEvent, SharedString, Task, Window, div,
    prelude::*, px,
};

use crate::{
    embeddings, lyrics_job, recordings_job, replaygain_job, romanize_job, sortnames_job, tempo_job,
};
use rox_core::settings::{AcousticSave, LyricsSave, ReplayGainSave, Settings};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::projection::Projection;
use rox_library::store;
use rox_panel_api::panel;
use rox_panel_kit::ScrubState;
use rox_panel_kit::ui::{self as settings_ui, dialog_button, dialog_card, dialog_icon_button};
use rox_services::catalog::Library;
use rox_services::library_io;

const SETTLE: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    Acoustic,
    ReplayGain,
    Tempo { retry_refused: bool },
    SortNames { scope: sortnames_job::Scope },
    Romanize,
    Recordings,
    Lyrics,
}

pub trait Host: 'static + Sized {
    fn prompt(&self) -> Option<&Prompt>;
    fn prompt_mut(&mut self) -> &mut Option<Prompt>;

    fn dialog_focus(&self) -> &gpui::FocusHandle;
    fn value_edit(&self) -> &panel::ValueEdit;

    fn pass_changed(&mut self, _cx: &mut Context<Self>) {}

    fn pass_refused(&mut self, _pass: Pass, _cx: &mut Context<Self>) {}
}

pub struct Prompt {
    pass: Pass,
    library: Entity<Library>,
    workers: usize,
    scrub: ScrubState,
    missing: u64,
    pace: f32,
    model: String,
    save: ReplayGainSave,
    acoustic_save: AcousticSave,
    lyrics_save: LyricsSave,
    probing: bool,
    error: Option<String>,
    sort_scopes: (u64, u64),
    kanji: u64,
    switched: bool,
    generation: u32,
}

impl Prompt {
    fn estimate(&self) -> Option<String> {
        rox_core::pace::estimate(self.pace, self.missing, self.workers)
    }

    fn persist(&self) {
        let workers = self.workers;
        match self.pass {
            Pass::Acoustic => Settings::update(move |s| s.acoustic_workers = workers),
            Pass::ReplayGain => Settings::update(move |s| s.replaygain_workers = workers),
            Pass::Tempo { .. } => Settings::update(move |s| s.tempo_workers = workers),
            Pass::SortNames { .. } => {}
            Pass::Romanize => {}

            // One worker: AcoustID's rate limit is the pace.
            Pass::Recordings => {}
            Pass::Lyrics => {}
        }
    }

    fn takes_workers(&self) -> bool {
        !matches!(
            self.pass,
            Pass::SortNames { .. } | Pass::Romanize | Pass::Recordings | Pass::Lyrics
        )
    }

    fn shortfall(&self) -> Option<SharedString> {
        match self.pass {
            Pass::Romanize if self.kanji > 0 && !romanize_job::dictionary_installed() => {
                Some(rox_i18n::t!(
                    "pass-romanize-skips-kanji",
                    kanji = self.kanji,
                    total = self.missing
                ))
            }
            Pass::Lyrics if !rox_services::enrichment::lyrics_available() => {
                Some(rox_i18n::t!("tasks-lyrics-no-provider"))
            }
            _ => None,
        }
    }
}

pub fn cores() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
}

/// Hosts with a count still out: a second click while it's out opens nothing more.
#[derive(Default)]
struct Raising(HashSet<EntityId>);

impl Global for Raising {}

pub fn raise<V: Host>(this: &mut V, pass: Pass, library: Entity<Library>, cx: &mut Context<V>) {
    raise_with(this, pass, library, false, cx);
}

/// A pass's backlog as the prompt shows it. Only Romanize counts kanji.
#[derive(Clone, Copy, Default)]
struct Counted {
    missing: u64,
    kanji: u64,
}

impl Counted {
    fn of(missing: u64) -> Self {
        Self { missing, kanji: 0 }
    }
}

/// The backlog of the passes that count one in the database, read off the UI thread. `tasks.start`
/// answers with the same count. None while the library opens, and for the passes that walk the
/// projection instead.
pub(crate) fn count_backlog(
    library: &Entity<Library>,
    pass: Pass,
    cx: &App,
) -> Option<Task<rox_library::rusqlite::Result<u64>>> {
    match pass {
        Pass::Acoustic => {
            let model = rox_services::acoustic::acoustic_source().id().to_string();
            library_io::read(library, cx, move |conn| {
                Ok(rox_library::embeddings::coverage(conn, &model)?.missing() as u64)
            })
        }
        Pass::ReplayGain => library_io::read(library, cx, |conn| {
            Ok(rox_library::store::replaygain_breakdown(conn)?.missing)
        }),
        Pass::Tempo { retry_refused } => library_io::read(library, cx, move |conn| {
            let split = rox_library::store::bpm_breakdown(conn)?;
            Ok(if retry_refused {
                split.refused
            } else {
                split.missing
            })
        }),
        Pass::Recordings => library_io::read(library, cx, rox_library::links::unidentified_count),
        Pass::Lyrics => {
            let providers = rox_services::enrichment::lyrics_providers();
            library_io::read(library, cx, move |conn| {
                Ok(lyrics_job::coverage(conn, &providers)?.missing)
            })
        }
        Pass::SortNames { .. } | Pass::Romanize => None,
    }
}

/// The passes whose backlog is counted open when it lands, read off the UI thread.
fn raise_with<V: Host>(
    this: &mut V,
    pass: Pass,
    library: Entity<Library>,
    switched: bool,
    cx: &mut Context<V>,
) {
    let counted = match pass {
        Pass::Acoustic
        | Pass::ReplayGain
        | Pass::Tempo { .. }
        | Pass::Recordings
        | Pass::Lyrics => count_backlog(&library, pass, cx).map(|read| {
            cx.background_executor()
                .spawn(async move { read.await.map(Counted::of) })
        }),

        // Not library_io, which refuses while the library opens: this prompt opens then too,
        // and `stale` reads the refused open as nothing stale.
        Pass::Romanize => {
            let library = library.read(cx);
            let projection = library.projection().cloned();
            let db_path = library.db_path();
            Some(
                cx.background_executor()
                    .spawn(async move { Ok(romanize_count(projection.as_deref(), &db_path)) }),
            )
        }

        // A walk over the distinct artists, about 5 ms in a debug build on 5,000 of them.
        Pass::SortNames { .. } => {
            return open(this, pass, library, Counted::default(), switched, cx);
        }
    };

    // Refused while the library opens, which blocks every pass's start anyway.
    let Some(counted) = counted else {
        return;
    };

    let host = cx.entity_id();
    if !cx.default_global::<Raising>().0.insert(host) {
        return;
    }

    cx.spawn(async move |this, cx| {
        let counted = counted.await;
        cx.update(|cx| cx.default_global::<Raising>().0.remove(&host))
            .ok();

        this.update(cx, |this, cx| match counted {
            Ok(counted) => open(this, pass, library, counted, switched, cx),
            Err(e) => log::warn!("pass prompt: counting the backlog failed: {e}"),
        })
        .ok();
    })
    .detach();
}

/// `counted` is the backlog for every pass but Sort Names, which walks its own.
fn open<V: Host>(
    this: &mut V,
    pass: Pass,
    library: Entity<Library>,
    counted: Counted,
    switched: bool,
    cx: &mut Context<V>,
) {
    let settings = Settings::load();
    let source = rox_services::acoustic::acoustic_source();
    let sort_scopes = match pass {
        Pass::SortNames { .. } => library
            .read(cx)
            .projection()
            .map(|projection| {
                let all = sortnames_job::backlog(projection, sortnames_job::Scope::All);
                let non_latin = all
                    .iter()
                    .filter(|name| !sortnames_job::is_latin(name))
                    .count();
                (non_latin as u64, all.len() as u64)
            })
            .unwrap_or_default(),
        _ => (0, 0),
    };
    let (missing, pace, workers) = match pass {
        Pass::Acoustic => (
            counted.missing,
            settings
                .session
                .acoustic_pace
                .get(source.id())
                .copied()
                .unwrap_or_default(),
            settings.acoustic_workers,
        ),
        Pass::ReplayGain => (
            counted.missing,
            settings.session.replaygain_pace,
            settings.replaygain_workers,
        ),
        Pass::Tempo { .. } => (
            counted.missing,
            settings.session.tempo_pace,
            settings.tempo_workers,
        ),

        Pass::SortNames { scope } => (
            match scope {
                sortnames_job::Scope::NonLatin => sort_scopes.0,
                sortnames_job::Scope::All => sort_scopes.1,
            },
            sortnames_job::PACE,
            1,
        ),
        Pass::Romanize => (counted.missing, settings.session.romanize_pace, 1),
        Pass::Recordings => (counted.missing, recordings_job::PACE, 1),
        Pass::Lyrics => (counted.missing, lyrics_job::PACE, 1),
    };
    *this.prompt_mut() = Some(Prompt {
        pass,
        library,
        workers: workers.clamp(1, cores()),
        scrub: ScrubState::default(),
        missing,
        pace,
        model: source.label(),
        save: settings.replay_gain.save,
        acoustic_save: settings.acoustic_save,
        lyrics_save: settings.accounts.providers.lyrics_save,
        probing: false,
        error: None,
        sort_scopes,
        kanji: counted.kanji,
        switched,
        generation: 0,
    });
    cx.notify();
}

pub fn raise_for_switch<V: Host>(
    this: &mut V,
    pass: Pass,
    library: Entity<Library>,
    cx: &mut Context<V>,
) {
    raise_with(this, pass, library, true, cx);
}

fn cancel<V: Host>(this: &mut V, cx: &mut Context<V>) {
    if let Some(prompt) = this.prompt_mut().take() {
        prompt.persist();
        if prompt.switched {
            this.pass_refused(prompt.pass, cx);
        }
        this.pass_changed(cx);
    }
    cx.notify();
}

fn start<V: Host>(this: &mut V, cx: &mut Context<V>) {
    let Some(prompt) = this.prompt_mut().take() else {
        return;
    };
    // The debounced write may still be pending, and the pass reads the file.
    prompt.persist();
    match prompt.pass {
        Pass::Acoustic => embeddings::start(prompt.library.clone(), cx),
        Pass::ReplayGain => replaygain_job::start(prompt.library.clone(), cx),
        Pass::Tempo { retry_refused } => {
            tempo_job::start(prompt.library.clone(), retry_refused, cx)
        }
        Pass::SortNames { scope } => sortnames_job::start(prompt.library.clone(), scope, cx),
        Pass::Romanize => romanize_job::start(prompt.library.clone(), cx),
        Pass::Recordings => recordings_job::start(prompt.library.clone(), cx),
        Pass::Lyrics => lyrics_job::start(prompt.library.clone(), cx),
    }
    this.pass_changed(cx);

    crate::tasks_window::open(cx);
    cx.notify();
}

fn probe<V: Host>(this: &mut V, cx: &mut Context<V>) {
    let Some(prompt) = this.prompt_mut() else {
        return;
    };
    if prompt.probing {
        return;
    }
    prompt.probing = true;
    prompt.error = None;
    let pass = prompt.pass;
    let db_path = prompt.library.read(cx).db_path();
    cx.notify();
    let source = matches!(pass, Pass::Acoustic).then(rox_services::acoustic::acoustic_source);

    let projection = matches!(pass, Pass::Romanize)
        .then(|| prompt.library.read(cx).projection().cloned())
        .flatten();
    cx.spawn(async move |this, cx| {
        let measured = cx
            .background_executor()
            .spawn(async move {
                match (pass, source) {
                    (Pass::Acoustic, Some(source)) => rox_acoustic::measure_pace(&source, &db_path)
                        .map(|pace| {
                            let missing = acoustic_backlog(&db_path, source.id());
                            Measured::Acoustic(source.id().to_string(), pace, missing)
                        }),
                    (Pass::Acoustic, None) => Err("no extractor to time".to_string()),
                    (Pass::ReplayGain, _) => {
                        replaygain_job::measure_pace(&db_path).map(Measured::ReplayGain)
                    }

                    (Pass::Tempo { retry_refused }, _) => {
                        tempo_job::measure_pace(&db_path, retry_refused).map(Measured::Tempo)
                    }

                    (Pass::SortNames { .. }, _) => Err(
                        "the sort-name pass is paced by MusicBrainz's rate limit, so there's \
                         nothing to time here"
                            .to_string(),
                    ),
                    (Pass::Romanize, _) => {
                        let sample = romanize_sample(projection.as_deref(), &db_path);
                        romanize_job::measure_pace(sample).map(Measured::Romanize)
                    }

                    (Pass::Recordings, _) => Err(
                        "the recording lookup is paced by AcoustID's rate limit, so there's \
                         nothing to time here"
                            .to_string(),
                    ),

                    (Pass::Lyrics, _) => Err(
                        "the lyrics lookup is paced by LRCLIB's rate limit, so there's nothing \
                         to time here"
                            .to_string(),
                    ),
                }
            })
            .await;
        this.update(cx, |this, cx| {
            let Some(prompt) = this.prompt_mut() else {
                remember(&measured);
                return;
            };
            prompt.probing = false;
            match &measured {
                Ok(measured) => {
                    prompt.pace = measured.pace();

                    if let (Pass::Acoustic, Measured::Acoustic(_, _, missing)) =
                        (prompt.pass, measured)
                    {
                        prompt.missing = *missing;
                    }
                }
                Err(e) => {
                    log::warn!("pace probe: {e}");
                    prompt.error = Some(e.clone());
                }
            }
            remember(&measured);
            this.pass_changed(cx);
            cx.notify();
        })
        .ok();
    })
    .detach();
}

/// The acoustic backlog after a pace probe, counted beside it off the UI thread. A database
/// that won't open or count reads as no backlog, as the count on the UI connection did.
fn acoustic_backlog(db_path: &Path, model: &str) -> u64 {
    let counted =
        store::open(db_path).and_then(|conn| rox_library::embeddings::coverage(&conn, model));

    match counted {
        Ok(coverage) => coverage.missing() as u64,
        Err(e) => {
            log::warn!("pace probe: counting the acoustic backlog failed: {e}");
            0
        }
    }
}

fn romanize_count(projection: Option<&Projection>, db_path: &Path) -> Counted {
    let Some(projection) = projection else {
        return Counted::default();
    };

    let backlog = romanize_job::backlog(projection, &romanize_job::stale(db_path));
    Counted {
        missing: backlog.items.len() as u64,
        kanji: backlog.kanji(),
    }
}

/// The first hundred values the Romanize pass would read, which its pace probe times.
fn romanize_sample(projection: Option<&Projection>, db_path: &Path) -> Vec<romanize_job::Item> {
    let Some(projection) = projection else {
        return Vec::new();
    };

    let stale = romanize_job::stale(db_path);
    let mut items = romanize_job::backlog(projection, &stale).items;
    items.truncate(100);
    items
}

/// The acoustic probe also carries the backlog left once its sample was described.
enum Measured {
    Acoustic(String, f32, u64),
    ReplayGain(f32),
    Tempo(f32),
    Romanize(f32),
}

impl Measured {
    fn pace(&self) -> f32 {
        match self {
            Measured::Acoustic(_, pace, _)
            | Measured::ReplayGain(pace)
            | Measured::Tempo(pace)
            | Measured::Romanize(pace) => *pace,
        }
    }
}

fn remember(measured: &Result<Measured, String>) {
    let Ok(measured) = measured else {
        return;
    };
    let pace = measured.pace();
    match measured {
        Measured::Acoustic(id, _, _) => {
            let id = id.clone();
            Settings::update(move |s| {
                s.session.acoustic_pace.insert(id.clone(), pace);
            });
        }
        Measured::ReplayGain(_) => Settings::update(move |s| s.session.replaygain_pace = pace),
        Measured::Tempo(_) => Settings::update(move |s| s.session.tempo_pace = pace),
        Measured::Romanize(_) => Settings::update(move |s| s.session.romanize_pace = pace),
    }
}

struct Copy {
    title: SharedString,
    body: SharedString,
    action: SharedString,
}

fn copy(prompt: &Prompt) -> Copy {
    match prompt.pass {
        Pass::Acoustic => {
            let lands = match prompt.acoustic_save {
                AcousticSave::Database => rox_i18n::t!("pass-acoustic-lands-database"),
                AcousticSave::Tags => rox_i18n::t!("pass-acoustic-lands-tags"),
            };
            Copy {
                title: rox_i18n::t!("pass-acoustic-title", count = prompt.missing),
                body: rox_i18n::t!(
                    "pass-acoustic-body",
                    model = prompt.model.clone(),
                    lands = lands.to_string(),
                ),
                action: rox_i18n::t!("pass-analyze"),
            }
        }
        Pass::ReplayGain => {
            let lands = match prompt.save {
                ReplayGainSave::Database => rox_i18n::t!("pass-replaygain-lands-database"),
                ReplayGainSave::Tags => rox_i18n::t!("pass-replaygain-lands-tags"),
            };
            Copy {
                title: rox_i18n::t!("pass-replaygain-title", count = prompt.missing),
                body: rox_i18n::t!("pass-replaygain-body", lands = lands.to_string()),
                action: rox_i18n::t!("pass-measure"),
            }
        }
        Pass::Tempo {
            retry_refused: true,
        } => Copy {
            title: rox_i18n::t!("pass-tempo-retry-title", count = prompt.missing),
            body: rox_i18n::t!("pass-tempo-retry-body"),
            action: rox_i18n::t!("pass-analyze"),
        },
        Pass::Tempo { .. } => Copy {
            title: rox_i18n::t!("pass-tempo-title", count = prompt.missing),
            body: rox_i18n::t!("pass-tempo-body"),
            action: rox_i18n::t!("pass-analyze"),
        },
        Pass::SortNames { .. } => Copy {
            title: rox_i18n::t!("pass-sortnames-title", count = prompt.missing),
            body: rox_i18n::t!("pass-sortnames-body"),
            action: rox_i18n::t!("pass-fill"),
        },
        Pass::Romanize => Copy {
            title: rox_i18n::t!("pass-romanize-title", count = prompt.missing),
            body: rox_i18n::t!("pass-romanize-body"),
            action: rox_i18n::t!("pass-romanize"),
        },
        Pass::Recordings => Copy {
            title: rox_i18n::t!("pass-recordings-title", count = prompt.missing),
            body: rox_i18n::t!("pass-recordings-body"),
            action: rox_i18n::t!("pass-identify"),
        },
        Pass::Lyrics => {
            let lands = match prompt.lyrics_save {
                LyricsSave::Store => rox_i18n::t!("pass-lyrics-lands-store"),
                LyricsSave::Sidecar => rox_i18n::t!("pass-lyrics-lands-sidecar"),
                LyricsSave::Tag => rox_i18n::t!("pass-lyrics-lands-tag"),
            };
            Copy {
                title: rox_i18n::t!("pass-lyrics-title", count = prompt.missing),
                body: rox_i18n::t!(
                    "pass-lyrics-body",
                    lands = lands.to_string(),
                    days = lyrics_job::KEPT_DAYS
                ),
                action: rox_i18n::t!("pass-download"),
            }
        }
    }
}

pub fn overlay<V: Host>(this: &V, window: &mut Window, cx: &mut Context<V>) -> Option<Div> {
    let prompt = this.prompt()?;
    let cores = cores();
    let copy = copy(prompt);
    let estimate = prompt.estimate();
    let shortfall = prompt.shortfall();
    let timing = match (&estimate, prompt.probing, &prompt.error) {
        (_, true, _) => rox_i18n::t!("pass-timing"),
        (Some(estimate), _, _) => rox_i18n::t!(
            "pass-estimate-at",
            estimate = estimate.clone(),
            workers_phrase = rox_core::pace::workers_phrase(prompt.workers),
        ),
        (None, _, Some(error)) => rox_i18n::t!("pass-timing-failed", error = error.clone()),
        (None, _, None) => rox_i18n::t!("pass-no-estimate"),
    };
    let failed = estimate.is_none() && !prompt.probing && prompt.error.is_some();

    let probing = prompt.probing;
    let probe_button = estimate.is_none().then(|| {
        dialog_icon_button(
            if probing {
                rox_i18n::t!("pass-estimating")
            } else {
                rox_i18n::t!("pass-estimate-button")
            },
            icons::GAUGE,
            probing,
            cx.listener(|this: &mut V, _, _, cx| probe(this, cx)),
        )
    });
    if !this.dialog_focus().contains_focused(window, cx) {
        window.focus(this.dialog_focus());
    }
    Some(
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .track_focus(this.dialog_focus())
            .on_key_down(
                cx.listener(|this: &mut V, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.modifiers.modified() {
                        return;
                    }
                    match event.keystroke.key.as_str() {
                        "escape" => cancel(this, cx),
                        "enter" if this.dialog_focus().is_focused(window) => start(this, cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                }),
            )
            .p(tokens::SPACE_MD)
            .bg(gpui::rgba(0x00000066))
            .child(
                dialog_card(
                    "pass-prompt-body",
                    div()
                        .flex()
                        .flex_col()
                        .gap(tokens::SPACE_MD)
                        .child(div().child(copy.title))
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(copy.body),
                        )
                        .children(prompt.takes_workers().then(|| {
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(tokens::SPACE_MD)
                                .child(
                                    div()
                                        .flex_none()
                                        .text_xs()
                                        .child(rox_i18n::t!("pass-workers")),
                                )
                                .child(div().flex_1().child(settings_ui::scalar_sized(
                                    &prompt.scrub,
                                    this.value_edit(),
                                    prompt.workers.min(cores) as f32,
                                    settings_ui::span(1.0, cores as f32, "").hard(),
                                    panel::SliderWidth::Fill,
                                    set_workers::<V>,
                                    cx,
                                )))
                        }))
                        .children(scope_row(prompt, cx)),
                    div()
                        .flex()
                        .flex_col()
                        .gap(tokens::SPACE_SM)
                        .child(
                            div()
                                .text_xs()
                                .text_color(if failed {
                                    palette::tone_warn()
                                } else {
                                    palette::text_muted()
                                })
                                .map(|d| match probing {
                                    true => d.child(rox_panel_api::spin::working(timing)),
                                    false => d.child(timing),
                                }),
                        )
                        .children(shortfall.map(|note| {
                            div().text_xs().text_color(palette::tone_warn()).child(note)
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(tokens::SPACE_SM)
                                .child(div().flex_none().children(probe_button))
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .flex_none()
                                        .items_center()
                                        .gap(tokens::SPACE_SM)
                                        .child(dialog_button(
                                            rox_i18n::t!("settings-common-cancel"),
                                            false,
                                            cx.listener(|this: &mut V, _, _, cx| cancel(this, cx)),
                                        ))
                                        .child(dialog_button(
                                            copy.action,
                                            true,
                                            cx.listener(|this: &mut V, _, _, cx| start(this, cx)),
                                        )),
                                ),
                        ),
                )
                .w(px(400.)),
            ),
    )
}

fn scope_row<V: Host>(prompt: &Prompt, cx: &mut Context<V>) -> Option<gpui::Stateful<Div>> {
    let Pass::SortNames { scope } = prompt.pass else {
        return None;
    };
    let on = scope == sortnames_job::Scope::All;
    Some(
        div()
            .id("pass-scope")
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .cursor_pointer()
            .on_click(cx.listener(|this: &mut V, _, _, cx| {
                let Some(prompt) = this.prompt_mut() else {
                    return;
                };
                let Pass::SortNames { scope } = &mut prompt.pass else {
                    return;
                };
                *scope = match scope {
                    sortnames_job::Scope::NonLatin => sortnames_job::Scope::All,
                    sortnames_job::Scope::All => sortnames_job::Scope::NonLatin,
                };
                prompt.missing = match scope {
                    sortnames_job::Scope::NonLatin => prompt.sort_scopes.0,
                    sortnames_job::Scope::All => prompt.sort_scopes.1,
                };
                cx.notify();
            }))
            .child(settings_ui::checkbox(on))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .child(rox_i18n::t!("pass-sortnames-scope-all")),
            ),
    )
}

fn set_workers<V: Host>(this: &mut V, value: f32, cx: &mut Context<V>) {
    let Some(prompt) = this.prompt_mut() else {
        return;
    };
    prompt.workers = (value.round() as usize).clamp(1, cores());
    prompt.generation += 1;
    let generation = prompt.generation;
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(SETTLE).await;
        this.update(cx, |this, _| {
            if let Some(prompt) = this.prompt()
                && prompt.generation == generation
            {
                prompt.persist();
            }
        })
        .ok();
    })
    .detach();
    cx.notify();
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use rox_library::store;

    use super::*;

    struct TestHost {
        prompt: Option<Prompt>,
        focus: gpui::FocusHandle,
        value_edit: panel::ValueEdit,
    }

    impl Host for TestHost {
        fn prompt(&self) -> Option<&Prompt> {
            self.prompt.as_ref()
        }

        fn prompt_mut(&mut self) -> &mut Option<Prompt> {
            &mut self.prompt
        }

        fn dialog_focus(&self) -> &gpui::FocusHandle {
            &self.focus
        }

        fn value_edit(&self) -> &panel::ValueEdit {
            &self.value_edit
        }
    }

    // Only the moment before the count lands: the prompt itself loads the real settings.
    #[gpui::test]
    fn a_second_click_while_the_count_is_out_opens_nothing_more(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        store::init_schema(&store::open(&db).unwrap()).unwrap();
        let library = cx.new(|cx| Library::at(db.clone(), Settings::default(), cx));
        cx.run_until_parked();

        let host = cx.new(|cx| TestHost {
            prompt: None,
            focus: cx.focus_handle(),
            value_edit: panel::ValueEdit::default(),
        });
        host.update(cx, |this, cx| {
            raise(this, Pass::ReplayGain, library.clone(), cx);
            raise(this, Pass::ReplayGain, library.clone(), cx);
            assert!(this.prompt.is_none(), "the prompt waits for its count");
        });

        let id = host.entity_id();
        cx.update(|cx| {
            let raising = &cx.global::<Raising>().0;
            assert_eq!(raising.len(), 1);
            assert!(raising.contains(&id));
        });
    }

    // The prompt stays unopened: opening it loads and writes the real settings.
    #[gpui::test]
    fn romanize_waits_for_its_count_like_the_database_passes(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        store::init_schema(&store::open(&db).unwrap()).unwrap();
        let library = cx.new(|cx| Library::at(db.clone(), Settings::default(), cx));
        cx.run_until_parked();

        let host = cx.new(|cx| TestHost {
            prompt: None,
            focus: cx.focus_handle(),
            value_edit: panel::ValueEdit::default(),
        });
        host.update(cx, |this, cx| {
            raise(this, Pass::Romanize, library.clone(), cx);
            raise(this, Pass::Romanize, library.clone(), cx);
            assert!(this.prompt.is_none(), "the prompt waits for its count");
        });

        let id = host.entity_id();
        cx.update(|cx| assert!(cx.global::<Raising>().0.contains(&id)));
    }

    #[test]
    fn the_romanize_count_is_the_pass_coverage() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let conn = store::open(&db).unwrap();
        store::init_schema(&conn).unwrap();
        for (n, title) in ["レモン", "東京の空", "Zebra"].iter().enumerate() {
            conn.execute(
                "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                                     disc_no, track_no, duration_ms, codec, bitrate,
                                     sample_rate, bit_depth, size, mtime)
                 VALUES (?1, ?2, '', '', '', '', 0, 0, 1, 1000, 'flac', 0, 0, 0, 1, 1)",
                (format!("/m/{n}.flac"), title),
            )
            .unwrap();
        }
        let projection = Projection::load_serial(&conn, false).unwrap();

        let counted = romanize_count(Some(&projection), &db);
        let coverage = romanize_job::coverage(Some(&projection), &romanize_job::stale(&db));
        assert!(counted.missing > 0, "the titles have no sort names");
        assert!(counted.kanji > 0, "東京の空 reads as Japanese");
        assert_eq!(
            (counted.missing, counted.kanji),
            (coverage.missing, coverage.kanji)
        );
    }

    #[test]
    fn no_projection_counts_no_romanize_backlog() {
        let tmp = tempfile::tempdir().unwrap();
        let counted = romanize_count(None, &tmp.path().join("library.db"));
        assert_eq!((counted.missing, counted.kanji), (0, 0));
    }

    #[test]
    fn the_acoustic_backlog_counts_the_model_and_reads_none_from_a_dead_database() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let conn = store::open(&db).unwrap();
        store::init_schema(&conn).unwrap();
        for n in 0..3 {
            conn.execute(
                "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                                     disc_no, track_no, duration_ms, codec, bitrate,
                                     sample_rate, bit_depth, size, mtime)
                 VALUES (?1, 't', '', '', '', '', 0, 0, 1, 1000, 'flac', 0, 0, 0, 1, 1)",
                [format!("/m/{n}.flac")],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO embeddings (track_id, model, dim, vec)
             SELECT id, 'one', 1, x'00' FROM tracks LIMIT 1",
            [],
        )
        .unwrap();

        assert_eq!(acoustic_backlog(&db, "one"), 2);
        assert_eq!(
            acoustic_backlog(&db, "other"),
            3,
            "another model's vectors don't count"
        );
        assert_eq!(
            acoustic_backlog(&tmp.path().join("gone").join("library.db"), "one"),
            0,
            "the UI connection's count read a failure as no backlog too"
        );
    }

    #[test]
    fn no_projection_gives_an_empty_romanize_sample() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(romanize_sample(None, &tmp.path().join("library.db")).is_empty());
    }
}
