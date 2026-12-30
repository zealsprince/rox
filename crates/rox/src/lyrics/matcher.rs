use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyWeakEntity, App, Axis, Bounds, Context, Div, Entity, FocusHandle, MouseButton,
    MouseDownEvent, ScrollHandle, SharedString, Subscription, Task, Window, div, prelude::*, px,
    size,
};
use gpui_component::Sizable as _;
use gpui_component::input::{Input, InputEvent, InputState};

use rox_core::fmt::fmt_ms;
use rox_library::lyrics::{self, Subject};

use crate::matching::{Phase, confidence_badge, confidence_bar, note, open_or_focus};
use rox_core::settings::lyrics_dir;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_net::providers::{LyricsCandidate, LyricsTiming, TrackQuery};
use rox_panel_api::actions::{FocusSearch, SeekBackward, SeekForward, TogglePlayback};
use rox_panel_api::panel::AppState;
use rox_panel_api::source::TrackSource;
use rox_panel_kit::PlaceholderKey as _;
use rox_panel_kit::ui::{self as settings_ui, SECTION_GAP, footer_buttons, section, window_footer};
use rox_panels::lyrics::{LyricsConfig, LyricsPanel};
use rox_services::backdrop::{NowPlayingArt, WindowBackdrop};
use rox_services::catalog::Library;
use rox_services::lyrics::{
    LyricsTarget, PluginLyrics, ask_own, playing_shared_subject, save_target,
};
use rox_services::player::{Player, fmt_time, observe_clock, song_clock};

const DEFAULT_SIZE: (f32, f32) = (720., 560.);

const SEARCH_DEBOUNCE: Duration = Duration::from_millis(350);

/// How long Raw Text stays where the wheel left it before it follows the song again.
const BROWSE_HOLD: Duration = Duration::from_secs(4);

rox_panel_kit::window_registry!(OpenMatchers, Subject);

pub fn open(state: AppState, target: LyricsTarget, from: AnyWeakEntity, cx: &mut App) {
    // The Lyrics panel asks from inside its own update, and reading it there panics.
    cx.defer(move |cx| open_now(state, target, from, cx));
}

fn open_now(state: AppState, target: LyricsTarget, from: AnyWeakEntity, cx: &mut App) {
    // The preview takes the look of the panel that asked. It stays on the playing track and
    // never folds away, whatever that panel does.
    let mut look = from
        .upgrade()
        .and_then(|panel| panel.downcast::<LyricsPanel>().ok())
        .map(|panel| panel.read(cx).config().clone())
        .unwrap_or_default();
    look.source = TrackSource::Playing;
    look.hide_empty = false;

    open_or_focus::<OpenMatchers>(
        target.subject.clone(),
        move |cx| {
            let bounds = Bounds::centered(None, size(px(DEFAULT_SIZE.0), px(DEFAULT_SIZE.1)), cx);
            rox_panel_api::panel::open_child_window(
                cx,
                || rox_i18n::t!("lyrics-matcher-window-title"),
                bounds,
                Some(settings_ui::MIN_SIZE),
                move |window, cx| cx.new(|cx| LyricsMatch::new(state, target, look, window, cx)),
            )
        },
        cx,
    );
}

struct LyricsMatch {
    library: Entity<Library>,
    player: Entity<Player>,
    subject: Subject,
    /// The track being matched is the one playing, so a timed line in the preview can seek it.
    playing: bool,
    duration_ms: u32,
    base: TrackQuery,
    artist_input: Entity<InputState>,
    title_input: Entity<InputState>,
    plugin: Option<PluginLyrics>,
    mine: Option<Option<LyricsCandidate>>,
    search_task: Option<Task<()>>,
    phase: Phase<LyricsCandidate>,
    selected: Option<usize>,
    saving: bool,
    error: Option<SharedString>,
    /// A Lyrics panel on the playing track, shown while that's the track being matched. It
    /// draws the picked match in place of the saved sheet, so the match follows the song.
    sheet: Entity<LyricsPanel>,
    /// The picked match as words alone, for a track that isn't playing.
    words: Vec<SharedString>,
    /// Shows the match as the file would hold it, stamps and headers included.
    raw: bool,
    /// When each row of the picked match is sung, in time order.
    stamps: Vec<(usize, f64)>,
    /// The row of Raw Text being sung.
    sung: Option<usize>,
    /// Set while Raw Text is where the wheel left it.
    browsing_until: Option<Instant>,
    focus: FocusHandle,
    preview_scroll: ScrollHandle,
    now_art: Entity<NowPlayingArt>,
    backdrop: WindowBackdrop,
    _input_events: Vec<Subscription>,
    _backdrop_changed: Subscription,
    _player_changed: Subscription,
}

impl LyricsMatch {
    fn new(
        state: AppState,
        target: LyricsTarget,
        look: LyricsConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let LyricsTarget {
            subject,
            query,
            plugin,
        } = target;
        let duration_ms = query
            .duration_secs
            .map(|secs| (secs * 1000.0) as u32)
            .unwrap_or(0);

        let artist_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key("head-piece-artist", window, cx)
                .default_value(query.artist.clone())
        });
        let title_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key("info-item-title", window, cx)
                .default_value(query.title.clone())
        });
        let _input_events = [&artist_input, &title_input]
            .map(|input| {
                cx.subscribe_in(
                    input,
                    window,
                    |this, _, event: &InputEvent, _, cx| match event {
                        InputEvent::Change => this.search_soon(true, cx),
                        InputEvent::PressEnter { .. } => this.search_soon(false, cx),
                        _ => {}
                    },
                )
            })
            .into_iter()
            .collect::<Vec<_>>();
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
        let _player_changed = observe_clock(&state.player, cx, |this: &mut Self, _, cx| {
            this.tick(cx);
        });

        let sheet = cx.new(|cx| LyricsPanel::new(state.clone(), look, cx));

        // Focus starts on the window, so the playback keys work before a field is clicked.
        let focus = cx.focus_handle();
        focus.focus(window);

        let mut this = LyricsMatch {
            library: state.library,
            player: state.player,
            subject,
            playing: false,
            duration_ms,
            base: query,
            artist_input,
            title_input,
            plugin,
            mine: None,
            search_task: None,
            phase: Phase::Searching,
            selected: None,
            saving: false,
            error: None,
            sheet,
            words: Vec::new(),
            raw: false,
            stamps: Vec::new(),
            sung: None,
            browsing_until: None,
            focus,
            preview_scroll: ScrollHandle::new(),
            now_art: state.now_art,
            backdrop: WindowBackdrop::default(),
            _input_events,
            _backdrop_changed,
            _player_changed,
        };
        this.playing = this.is_playing(cx);
        this.search_soon(false, cx);
        this
    }

    /// Never for a station, whose stream can't seek to a time in the song.
    fn is_playing(&self, cx: &App) -> bool {
        let player = self.player.read(cx);
        if player.now_playing().is_none_or(|now| now.live) {
            return false;
        }

        playing_shared_subject(&self.library, player, cx).as_ref() == Some(&self.subject)
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let playing = self.is_playing(cx);
        let sung = self.sung_row(playing, cx);
        if playing == self.playing && sung == self.sung {
            return;
        }

        self.playing = playing;
        if sung != self.sung {
            self.sung = sung;
            self.follow();
        }
        cx.notify();
    }

    fn sung_row(&self, playing: bool, cx: &App) -> Option<usize> {
        if !playing || !self.raw {
            return None;
        }
        let now = self.player.read(cx).now_playing()?;

        lyrics::row_at(
            &self.stamps,
            song_clock(now.position_secs, now.song_start_secs),
        )
    }

    /// Centers Raw Text on the row being sung, unless the wheel moved it a moment ago.
    fn follow(&mut self) {
        if self
            .browsing_until
            .is_some_and(|until| Instant::now() < until)
        {
            return;
        }
        self.browsing_until = None;

        let Some(row) = self
            .sung
            .and_then(|ix| self.preview_scroll.bounds_for_item(ix))
        else {
            return;
        };
        let top = row.top() - self.preview_scroll.bounds().top();
        if let Some(target) = rox_panel_kit::glide_target_at(
            &self.preview_scroll,
            Axis::Vertical,
            top,
            row.size.height,
        ) {
            rox_panel_kit::glide_snap_axis(&self.preview_scroll, Axis::Vertical, target);
        }
    }

    fn seek(&self, at: f64, cx: &App) {
        // Asked again, since the next track may have started since the last paint.
        if self.is_playing(cx) {
            self.player.read(cx).seek_to(at);
        }
    }

    fn query(&self, cx: &App) -> TrackQuery {
        TrackQuery {
            artist: self.artist_input.read(cx).value().trim().to_string(),
            title: self.title_input.read(cx).value().trim().to_string(),
            ..self.base.clone()
        }
    }

    fn search_soon(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let query = self.query(cx);
        self.pick(None, cx);

        if self.plugin.is_none() && (query.artist.is_empty() || query.title.is_empty()) {
            self.search_task = None;
            self.phase = Phase::Failed(rox_i18n::t!("lyrics-matcher-no-query"));
            cx.notify();
            return;
        }

        self.phase = Phase::Searching;
        cx.notify();

        let plugin = match self.mine {
            Some(_) => None,
            None => self.plugin.clone(),
        };
        let kept = self.mine.clone();
        self.search_task = Some(cx.spawn(async move |this, cx| {
            if debounce {
                cx.background_executor().timer(SEARCH_DEBOUNCE).await;
            }

            let (mine, online) = cx
                .background_executor()
                .spawn(async move {
                    let mine = match &plugin {
                        Some(plugin) => ask_own(plugin, &query),
                        None => kept.flatten(),
                    };
                    (mine, search_online(&query))
                })
                .await;

            this.update(cx, |this, cx| {
                this.mine = Some(mine.clone());
                this.fill(merge(mine, online), cx);
                cx.notify();
            })
            .ok();
        }));
    }

    fn fill(&mut self, result: Result<Vec<LyricsCandidate>, String>, cx: &mut Context<Self>) {
        match result {
            Ok(found) => {
                let first = (!found.is_empty()).then_some(0);
                self.phase = Phase::Ready(found);
                self.pick(first, cx);
            }
            Err(e) => {
                log::warn!("lyrics search: {e}");
                self.phase = Phase::Failed(rox_i18n::t!("lyrics-matcher-search-failed", error = e));
            }
        }
    }

    /// Selects a match and hands its text to the preview.
    fn pick(&mut self, ix: Option<usize>, cx: &mut Context<Self>) {
        self.selected = ix;
        self.preview_scroll.set_offset(Default::default());

        let text = match (&self.phase, ix) {
            (Phase::Ready(found), Some(ix)) => found.get(ix).map(|c| c.text.clone()),
            _ => None,
        };
        self.words = text.as_ref().map_or_else(Vec::new, |text| words_of(text));
        self.stamps = text.as_deref().map_or_else(Vec::new, lyrics::stamp_rows);
        self.sung = self.sung_row(self.playing, cx);
        self.browsing_until = None;

        let subject = self.subject.clone();
        self.sheet.update(cx, |sheet, cx| {
            sheet.set_preview(&subject, text.as_deref(), cx)
        });
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let Phase::Ready(found) = &self.phase else {
            return;
        };
        let Some(text) = self
            .selected
            .and_then(|ix| found.get(ix))
            .map(|c| c.text.clone())
        else {
            return;
        };
        let subject = self.subject.clone();
        self.saving = true;
        self.error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let saved = cx
                .background_executor()
                .spawn({
                    let subject = subject.clone();
                    async move {
                        let dir = lyrics_dir();
                        let found = lyrics::load(&subject, Some(&dir));
                        let target = lyrics::home(found.as_ref(), save_target(&subject));

                        lyrics::save(&subject, &target, &text, Some(&dir))
                    }
                })
                .await;
            this.update_in(cx, |this, window, cx| match saved {
                Ok(()) => {
                    crate::lyrics::saved(&subject, &this.library, cx);
                    window.remove_window();
                }
                Err(e) => {
                    this.saving = false;
                    this.error = Some(rox_services::tag_errors::describe_lyrics(&e));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn search_fields(&self) -> Div {
        let field = |label: SharedString, input: &Entity<InputState>| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(label),
                )
                .child(Input::new(input).small())
        };
        div()
            .flex()
            .flex_row()
            .gap(tokens::SPACE_SM)
            .key_context("SearchInput")
            .child(field(rox_i18n::t!("head-piece-artist"), &self.artist_input))
            .child(field(rox_i18n::t!("info-item-title"), &self.title_input))
    }

    fn candidate_list(&self, found: &[LyricsCandidate], cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col().gap(tokens::SPACE_XS);
        for (ix, candidate) in found.iter().enumerate() {
            let selected = self.selected == Some(ix);
            let subtitle = {
                let mut parts = vec![candidate.artist.clone()];
                if !candidate.album.is_empty() {
                    parts.push(candidate.album.clone());
                }
                if let Some(secs) = candidate.duration_secs {
                    parts.push(fmt_time(secs));
                }
                parts.retain(|p| !p.is_empty());
                parts.join("  ")
            };
            body = body.child(
                div()
                    .id(("candidate", ix))
                    .flex()
                    .flex_col()
                    .gap(tokens::SPACE_XS)
                    .p(tokens::SPACE_SM)
                    .rounded(tokens::RADIUS)
                    .border_1()
                    .border_color(if selected {
                        palette::accent()
                    } else {
                        palette::border()
                    })
                    .when(selected, |d| d.bg(palette::bg_control_active()))
                    .cursor_pointer()
                    .hover(|d| d.bg(palette::bg_menu_hover()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pick(Some(ix), cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(palette::text_bright())
                                    .child(SharedString::from(candidate.title.clone())),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(palette::text_muted())
                                    .child(match candidate.timing() {
                                        LyricsTiming::Word => rox_i18n::t!(
                                            "lyrics-matcher-word-synced-tag",
                                            provider = candidate.provider.as_ref()
                                        ),

                                        LyricsTiming::Line => rox_i18n::t!(
                                            "lyrics-matcher-synced-tag",
                                            provider = candidate.provider.as_ref()
                                        ),

                                        LyricsTiming::Plain => {
                                            SharedString::from(candidate.provider.to_string())
                                        }
                                    }),
                            )
                            .child(confidence_badge(candidate.confidence)),
                    )
                    .when(!subtitle.is_empty(), |d| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .truncate()
                                .child(SharedString::from(subtitle)),
                        )
                    })
                    .child(confidence_bar(candidate.confidence)),
            );
        }
        body
    }

    fn raw_rows(&self, text: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        text.lines()
            .zip(row_times(text))
            .enumerate()
            .map(|(ix, (line, at))| {
                if line.trim().is_empty() {
                    return div().h(px(10.)).into_any_element();
                }

                let row = div()
                    .id(("preview-row", ix))
                    .when(self.sung.is_some(), |d| {
                        d.text_color(match self.sung == Some(ix) {
                            true => palette::text_bright(),
                            false => palette::text_muted(),
                        })
                    })
                    .child(SharedString::from(line.to_string()));

                row.when_some(at.filter(|_| self.playing), |d, at| {
                    d.cursor_pointer()
                        .hover(|d| d.text_color(palette::text_bright()))
                        .on_click(cx.listener(move |this, _, _, cx| this.seek(at, cx)))
                })
                .into_any_element()
            })
            .collect()
    }

    fn preview(&self, found: &[LyricsCandidate], cx: &mut Context<Self>) -> Div {
        let text = self
            .selected
            .and_then(|ix| found.get(ix))
            .map(|c| c.text.clone());
        let scrolling = || {
            div()
                .id("lyrics-preview")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.preview_scroll)
                .p(tokens::SPACE_MD)
                .text_color(palette::text())
        };
        let body = match text {
            Some(text) if self.raw => scrolling()
                .on_scroll_wheel(cx.listener(|this, _, _, _| {
                    this.browsing_until = Some(Instant::now() + BROWSE_HOLD);
                }))
                .children(self.raw_rows(&text, cx))
                .into_any_element(),

            // The panel is on the playing track, so it only stands in while that's this one.
            Some(_) if self.playing => div()
                .size_full()
                .child(self.sheet.clone())
                .into_any_element(),

            Some(_) => scrolling()
                .text_center()
                .children(self.words.iter().map(|row| match row.is_empty() {
                    true => div().h(px(10.)),
                    false => div().child(row.clone()),
                }))
                .into_any_element(),

            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(palette::text_faint())
                .child(rox_i18n::t!("lyrics-matcher-pick-preview"))
                .into_any_element(),
        };
        div()
            .flex_1()
            .min_w_0()
            .rounded(tokens::RADIUS)
            .border_1()
            .border_color(palette::border())
            .bg(palette::bg_root())
            .overflow_hidden()
            .child(body)
    }

    fn raw_switch(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .id("lyrics-preview-raw")
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(tokens::SPACE_XS)
            .text_xs()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.raw = !this.raw;
                    this.preview_scroll.set_offset(Default::default());
                    this.browsing_until = None;
                    this.sung = this.sung_row(this.playing, cx);
                    // The rows have no place until they're drawn, so gpui brings this one
                    // into view at the next paint. The song's next row centers it.
                    if let Some(row) = this.sung {
                        this.preview_scroll.scroll_to_item(row);
                    }
                    cx.notify();
                }),
            )
            .child(settings_ui::checkbox(self.raw))
            .child(
                div()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("lyrics-matcher-raw")),
            )
    }

    fn blocker(&self) -> Option<SharedString> {
        if !matches!(self.phase, Phase::Ready(ref f) if !f.is_empty()) {
            return Some(match self.phase {
                Phase::Searching => rox_i18n::t!("lyrics-matcher-searching"),
                _ => rox_i18n::t!("lyrics-matcher-blocked-no-match"),
            });
        }
        if self.selected.is_none() {
            return Some(rox_i18n::t!("lyrics-matcher-blocked-pick"));
        }
        if self.saving {
            return Some(rox_i18n::t!("lyrics-matcher-blocked-saving"));
        }
        None
    }

    fn waiting(&self) -> bool {
        matches!(self.phase, Phase::Searching) || self.saving
    }

    fn footer(&self, can_apply: bool, cx: &mut Context<Self>) -> Div {
        let hint = match self.blocker() {
            Some(reason) if self.waiting() => div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_panel_api::spin::working(reason)),
            Some(reason) => div()
                .text_xs()
                .text_color(palette::tone_warn())
                .child(reason),
            None => div(),
        };
        window_footer().child(hint).child(
            footer_buttons()
                .child(settings_ui::small_button(
                    rox_i18n::t!("dialog-apply"),
                    icons::CHECK,
                    !can_apply,
                    cx.listener(|this, _, window, cx| this.apply(window, cx)),
                ))
                .child(settings_ui::small_button(
                    rox_i18n::t!("settings-common-cancel"),
                    icons::CLOSE,
                    self.saving,
                    cx.listener(|_, _, window, _| window.remove_window()),
                )),
        )
    }
}

impl Render for LyricsMatch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let can_apply = self.blocker().is_none();
        let count = match &self.phase {
            Phase::Ready(found) if !found.is_empty() => Some(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_MD)
                    .child(self.raw_switch(cx))
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette::text())
                            .child(rox_i18n::t!(
                                "lyrics-matcher-match-count",
                                count = found.len() as u64
                            )),
                    )
                    .into_any_element(),
            ),
            _ => None,
        };

        let duration = (self.duration_ms > 0).then(|| {
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(fmt_ms(self.duration_ms))
                .into_any_element()
        });

        let content = match &self.phase {
            Phase::Searching => {
                rox_panel_api::spin::wait_face(rox_i18n::t!("lyrics-matcher-searching"))
            }
            Phase::Failed(e) => rox_panel_api::openers::console_notice(e.clone()),
            Phase::Ready(found) if found.is_empty() => {
                note(rox_i18n::t!("lyrics-matcher-no-matches"))
            }
            Phase::Ready(found) => div()
                .flex()
                .flex_row()
                .gap(tokens::SPACE_MD)
                .h_full()
                .child(
                    div()
                        .id("candidate-list")
                        .w(px(280.))
                        .flex_none()
                        .h_full()
                        .overflow_y_scroll()
                        .child(self.candidate_list(found, cx)),
                )
                .child(self.preview(found, cx)),
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            // The playback keys are bound in a workspace, and a field keeps its own typing.
            .key_context("Workspace")
            .on_action(cx.listener(|this, _: &TogglePlayback, _, cx| {
                this.player.read(cx).toggle_pause();
            }))
            .on_action(cx.listener(|this, _: &SeekBackward, _, cx| {
                this.player.read(cx).seek_by(-5.0);
            }))
            .on_action(cx.listener(|this, _: &SeekForward, _, cx| {
                this.player.read(cx).seek_by(5.0);
            }))
            // The app-wide handler would raise the main window's search, away from this one.
            .on_action(|_: &FocusSearch, _, _| {})
            .bg(palette::bg_elevated())
            .text_color(palette::text_bright())
            .text_sm()
            .children(self.backdrop.layer(&self.now_art, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .bg(palette::bg_elevated())
                    .gap(SECTION_GAP)
                    .p(tokens::SPACE_MD)
                    .child(section(
                        rox_i18n::t!("query-search"),
                        duration,
                        self.search_fields(),
                    ))
                    .when_some(self.error.clone(), |d, error| {
                        d.child(div().text_color(palette::text_muted()).child(error))
                    })
                    .child(
                        section(
                            rox_i18n::t!("matcher-section-matches"),
                            count,
                            div().flex_1().min_h_0().child(content),
                        )
                        .flex_1()
                        .min_h_0(),
                    ),
            )
            .child(self.footer(can_apply, cx))
    }
}

/// When each row of a sheet is sung. A row sung more than once gets its first time.
fn row_times(text: &str) -> Vec<Option<f64>> {
    let mut times = vec![None; text.lines().count()];
    for (row, at) in lyrics::stamp_rows(text) {
        times[row].get_or_insert(at);
    }

    times
}

/// A sheet's words, one row each, with an empty row between verses.
fn words_of(text: &str) -> Vec<SharedString> {
    lyrics::Lyrics::from_text(text.to_string(), lyrics::Source::Tag)
        .plain()
        .lines()
        .map(|row| SharedString::from(row.trim().to_string()))
        .collect()
}

fn search_online(query: &TrackQuery) -> Result<Vec<LyricsCandidate>, String> {
    match query.artist.is_empty() || query.title.is_empty() {
        true => Ok(Vec::new()),
        false => rox_services::enrichment::search_lyrics(query),
    }
}

fn merge(
    mine: Option<LyricsCandidate>,
    online: Result<Vec<LyricsCandidate>, String>,
) -> Result<Vec<LyricsCandidate>, String> {
    match (mine, online) {
        (Some(mine), Ok(mut found)) => {
            found.insert(0, mine);
            Ok(found)
        }

        (Some(mine), Err(e)) => {
            log::warn!("lyrics search: {e}");
            Ok(vec![mine])
        }

        (None, online) => online,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_timed_rows_have_a_time() {
        let text = "[ar:Someone]\n[00:12.50]First\n\n[00:15.00]Second\nNo time";

        assert_eq!(row_times(text), [None, Some(12.5), None, Some(15.0), None]);
        assert_eq!(row_times("Just\nwords"), [None, None]);
    }

    #[test]
    fn a_repeated_row_goes_to_its_first_time() {
        let text = "[01:00.00][00:20.00]Chorus\n[00:40.00]Verse";

        assert_eq!(row_times(text), [Some(20.0), Some(40.0)]);
    }

    #[test]
    fn the_words_come_without_stamps_or_headers() {
        let text = "[ar:Someone]\n[00:12.50]<00:12.50>First <00:13.00>line\n\n[00:15.00]Second";

        assert_eq!(words_of(text), ["First line", "", "Second"]);
        assert_eq!(words_of("Just\nwords"), ["Just", "words"]);
    }

    #[test]
    fn row_times_follow_the_sheets_offset() {
        let text = "[offset:500]\n[00:10.00]First";

        assert_eq!(row_times(text), [None, Some(9.5)]);
    }
}
