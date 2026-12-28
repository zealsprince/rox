use std::ops::Range;
use std::sync::Once;

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, EntityInputHandler, Focusable, KeyBinding,
    KeyDownEvent, SharedString, Subscription, Window, actions, div, prelude::*, px, size,
};
use gpui_component::Sizable;
use gpui_component::highlighter::LanguageRegistry;
use gpui_component::input::{Input, InputEvent, InputState, Position};

use rox_library::lyrics::authoring;
use rox_library::lyrics::{self, Format, Source, Subject, Warning};
use rox_net::providers::TrackQuery;

use crate::matching::open_or_focus;
use rox_core::settings::lyrics_dir;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::actions::StampWord;
use rox_panel_api::panel::AppState;
use rox_panel_api::unsaved::{self, Leaving};
use rox_panel_kit::ui::{
    self as settings_ui, Seg, footer_buttons, icon_button, kbd_line, section, window_footer,
};
use rox_panels::lyrics::StampLine;
use rox_services::backdrop::{NowPlayingArt, WindowBackdrop};
use rox_services::lyrics::{LyricsTarget, playing_shared_subject, save_target};
use rox_services::player::song_clock;

mod tools;
mod warnings;

use tools::{Tool, Tools};

const DEFAULT_SIZE: (f32, f32) = (575., 620.);

const MARK_ALPHA: u8 = 48;

const DEFAULT_STEP: &str = "0.25";

actions!(lyrics_edit, [Save]);

const CONTEXT: &str = "LyricsEdit";

#[cfg(target_os = "macos")]
const SAVE_CHORD: &str = "cmd-enter";

#[cfg(not(target_os = "macos"))]
const SAVE_CHORD: &str = "ctrl-enter";

/// Also bound on the input, which binds the same chord to a newline and wins while focused.
pub fn bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new(SAVE_CHORD, Save, Some(CONTEXT)),
        KeyBinding::new(SAVE_CHORD, Save, Some(&format!("{CONTEXT} > Input"))),
    ]
}

rox_panel_kit::window_registry!(OpenEditors, Subject);

pub fn open(state: AppState, target: LyricsTarget, cx: &mut App) {
    open_or_focus::<OpenEditors>(
        target.subject.clone(),
        move |cx| {
            let bounds = Bounds::centered(None, size(px(DEFAULT_SIZE.0), px(DEFAULT_SIZE.1)), cx);
            rox_panel_api::panel::open_child_window(
                cx,
                || rox_i18n::t!("lyrics-edit-window-title"),
                bounds,
                Some(settings_ui::MIN_SIZE),
                move |window, cx| cx.new(|cx| LyricsEdit::new(state, target, window, cx)),
            )
        },
        cx,
    );
}

/// What the editor knows of the sheet as typed, refreshed on every change.
#[derive(Default)]
struct Read {
    format: Option<Format>,
    synced: bool,
    warnings: Vec<(usize, Warning)>,
    voices: Vec<String>,
    languages: Vec<String>,
    lang: Option<String>,
    markup: bool,
}

struct LyricsEdit {
    state: AppState,
    subject: Subject,
    line: SharedString,
    query: TrackQuery,
    input: Entity<InputState>,
    target: Source,
    target_exists: bool,
    baseline: Option<String>,
    error: Option<SharedString>,
    saving: bool,
    leaving: Leaving,
    rows: Vec<(usize, f64)>,
    read: Read,
    cursor_row: usize,
    selection: Range<usize>,
    /// The input's raw cursor and UTF-16 selection when the tools last followed them.
    probe: (usize, Option<Range<usize>>),
    tool: Option<Tool>,
    tools: Tools,
    step: Entity<InputState>,
    shown_secs: Option<u64>,
    now_art: Entity<NowPlayingArt>,
    backdrop: WindowBackdrop,
    _backdrop_changed: Subscription,
    _player_changed: Subscription,
    _input_changed: Subscription,
    _cursor_moved: Subscription,
    _step_changed: Subscription,
    _draft_dropped: Subscription,
}

impl LyricsEdit {
    fn new(
        state: AppState,
        target: LyricsTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subject = target.subject.clone();

        // Code editor mode for its diagnostics, which is how a warning sits on its line.
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .code_editor(sheet_language())
                .line_number(false)
        });
        window.focus(&input.read(cx).focus_handle(cx));
        let step = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(DEFAULT_STEP)
                .validate(|s, _| s.trim().is_empty() || s.trim().parse::<f64>().is_ok())
        });
        let line = target.label();
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
        let _player_changed =
            rox_services::player::observe_clock(&state.player, cx, |this: &mut Self, _, cx| {
                this.tick(cx)
            });
        let _input_changed = cx.subscribe_in(
            &input,
            window,
            |this: &mut Self, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.reindex(cx);
                    this.publish(cx);
                    this.follow_cursor(true, window, cx);
                }
            },
        );
        // The input says nothing when only its cursor moves, so the tools follow it on each of
        // its repaints and bail when nothing moved.
        let _cursor_moved = cx.observe_in(&input, window, |this: &mut Self, _, window, cx| {
            this.follow_cursor(false, window, cx)
        });
        let _step_changed = cx.subscribe(&step, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let _draft_dropped = cx.on_release({
            let subject = subject.clone();
            move |_, cx| crate::lyrics::preview(&subject, None, cx)
        });
        let save_to = save_target(&subject);
        let now_art = state.now_art.clone();
        let tools = Tools::new(window, cx);
        let this = LyricsEdit {
            state,
            subject,
            line: line.into(),
            query: target.query,
            input,
            target: save_to,
            target_exists: false,
            baseline: None,
            error: None,
            saving: false,
            leaving: Leaving::new(cx),
            rows: Vec::new(),
            read: Read::default(),
            cursor_row: 0,
            selection: 0..0,
            probe: (0, None),
            tool: None,
            tools,
            step,
            shown_secs: None,
            now_art,
            backdrop: WindowBackdrop::default(),
            _backdrop_changed,
            _player_changed,
            _input_changed,
            _cursor_moved,
            _step_changed,
            _draft_dropped,
        };
        this.load(window, cx);
        unsaved::guard(window, cx);
        this
    }

    fn text(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    fn dirty(&self, cx: &App) -> bool {
        self.baseline
            .as_ref()
            .is_some_and(|baseline| self.input.read(cx).value() != baseline.as_str())
    }

    fn ready(&self) -> bool {
        !self.saving && self.baseline.is_some()
    }

    fn publish(&self, cx: &mut Context<Self>) {
        if self.baseline.is_none() {
            return;
        }
        let text = self.text(cx);
        let subject = self.subject.clone();
        cx.defer(move |cx| crate::lyrics::preview(&subject, Some(&text), cx));
    }

    fn load(&self, window: &mut Window, cx: &mut Context<Self>) {
        let subject = self.subject.clone();
        let chosen = self.target.clone();
        cx.spawn_in(window, async move |this, cx| {
            let (read, target, exists) = cx
                .background_executor()
                .spawn({
                    let subject = subject.clone();
                    async move {
                        let read = lyrics::load(&subject, Some(&lyrics_dir()));
                        let target = lyrics::home(read.as_ref(), chosen);
                        let exists = matches!(&target, Source::Sidecar(file) if file.exists());
                        (read, target, exists)
                    }
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                if this.subject != subject {
                    return;
                }
                let text = read.as_ref().map(|l| l.text.clone()).unwrap_or_default();
                this.target = target;
                this.target_exists = exists;
                this.input
                    .update(cx, |input, cx| input.set_value(text.clone(), window, cx));
                this.baseline = Some(text);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn playback_position(&self, cx: &App) -> Option<f64> {
        let player = self.state.player.read(cx);
        let playing = playing_shared_subject(&self.state.library, player, cx);
        if playing.as_ref() != Some(&self.subject) {
            return None;
        }
        let now = player.now_playing()?;

        Some(song_clock(now.position_secs, now.song_start_secs))
    }

    fn reindex(&mut self, cx: &mut Context<Self>) {
        let text = self.text(cx);
        self.rows = lyrics::stamp_rows(&text);

        let sheet = lyrics::parse_sheet(&text);
        let mut languages: Vec<String> = sheet.meta.langs.clone();
        for translation in sheet.lines.iter().flat_map(|line| &line.translations) {
            if !languages.contains(&translation.lang) {
                languages.push(translation.lang.clone());
            }
        }
        languages.retain(|lang| Some(lang) != sheet.meta.lang.as_ref());
        let voices = authoring::voices(&text);
        let markup = !voices.is_empty()
            || text
                .split('\n')
                .any(|row| authoring::row_kind(row) == authoring::Row::Translation);

        self.read = Read {
            format: Some(sheet.format()),
            synced: sheet.synced,
            warnings: warnings::shown(&sheet),
            voices,
            languages,
            lang: sheet.meta.lang.clone(),
            markup,
        };
        warnings::underline(&self.input, &text, &self.read.warnings, cx);

        self.mark(self.playback_position(cx), cx);
        cx.notify();
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let position = self.playback_position(cx);
        self.mark(position, cx);
        let secs = position.map(|secs| secs as u64);
        if secs != self.shown_secs {
            self.shown_secs = secs;
            cx.notify();
        }
    }

    fn mark(&mut self, position: Option<f64>, cx: &mut Context<Self>) {
        let row = position.and_then(|position| lyrics::row_at(&self.rows, position));
        let wash = palette::alpha(palette::accent(), MARK_ALPHA);
        self.input.update(cx, |input, cx| {
            input.set_marked_line(row.map(|row| (row, wash.into())), cx);
        });
    }

    /// Puts `new` in place of the sheet by replacing only the span that changed, so the edit
    /// lands in the input's undo history and the view stays where it is. `cursor` is a byte
    /// offset into `new`; without one the cursor rides along with the text around it.
    fn apply(
        &mut self,
        new: String,
        cursor: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.ready() {
            return;
        }

        self.input.update(cx, |state, cx| {
            let old = state.value().to_string();
            let at = cursor.unwrap_or_else(|| authoring::carry_cursor(&old, &new, state.cursor()));
            if old != new {
                let (was, is) = authoring::splice(&old, &new);
                let range = utf16_len(&old[..was.start])..utf16_len(&old[..was.end]);
                state.replace_text_in_range(Some(range), &new[is], window, cx);
            }

            let (line, col) = authoring::line_col(&new, at);
            state.set_cursor_position(Position::new(line, col), window, cx);
        });
    }

    fn step_secs(&self, cx: &App) -> Option<f64> {
        let secs: f64 = self.step.read(cx).value().trim().parse().ok()?;
        (secs.is_finite() && secs > 0.0).then_some(secs)
    }

    fn nudge(&mut self, direction: f64, window: &mut Window, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let Some(step) = self.step_secs(cx) else {
            return;
        };

        let shifted = lyrics::shift_stamps(&self.text(cx), step * direction);
        self.apply(shifted, None, window, cx);
    }

    fn offset_control(&self, ready: bool, cx: &mut Context<Self>) -> AnyElement {
        let inert = !ready || self.rows.is_empty() || self.step_secs(cx).is_none();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .text_xs()
            .child(
                div()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("lyrics-edit-offset")),
            )
            .child(div().w(px(56.)).child(Input::new(&self.step).xsmall()))
            .child(
                div()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("lyrics-edit-offset-unit")),
            )
            .child(icon_button(
                icons::CHEVRON_LEFT,
                inert,
                cx.listener(|this, _, window, cx| this.nudge(-1.0, window, cx)),
            ))
            .child(icon_button(
                icons::CHEVRON_RIGHT,
                inert,
                cx.listener(|this, _, window, cx| this.nudge(1.0, window, cx)),
            ))
            .into_any_element()
    }

    fn cursor_row(&self, cx: &App) -> usize {
        self.input.read(cx).cursor_position().line as usize
    }

    fn stamp_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.playback_position(cx);
        let edited = authoring::stamp_line(&self.text(cx), self.cursor_row(cx), at);
        self.apply(edited.text, Some(edited.cursor), window, cx);
    }

    fn stamp_word(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.playback_position(cx) else {
            return;
        };
        let Some(edited) = authoring::stamp_word(&self.text(cx), self.cursor_row(cx), at) else {
            return;
        };
        self.apply(edited.text, Some(edited.cursor), window, cx);
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leaving.stop(window);

        let (Some(baseline), false) = (&self.baseline, self.saving) else {
            return;
        };
        let text = self.text(cx);
        if &text == baseline {
            window.remove_window();
            return;
        }
        self.saving = true;
        self.error = None;
        let subject = self.subject.clone();
        let target = self.target.clone();
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn({
                    let subject = subject.clone();
                    let target = target.clone();
                    let text = text.clone();
                    async move { lyrics::save(&subject, &target, &text, Some(&lyrics_dir())) }
                })
                .await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(()) => {
                    crate::lyrics::saved(&subject, &this.state.library, cx);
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

    /// Where a save goes and what it writes, so neither comes as a surprise.
    fn destination(&self, cx: &App) -> Option<SharedString> {
        let format: SharedString = match self.read.format? {
            Format::Xlrc => "XLRC".into(),
            Format::Lrc => "LRC".into(),
            Format::Plain => rox_i18n::t!("lyrics-edit-format-plain"),
        };
        let format = format.to_string();

        Some(match &self.target {
            Source::Sidecar(found) => {
                let file = lyrics::sidecar_path(found, &self.text(cx));
                let name = file
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| file.display().to_string());
                let old = found
                    .extension()
                    .filter(|_| self.target_exists && &file != found)
                    .map(|ext| format!(".{}", ext.to_string_lossy()));

                match old {
                    Some(old) => rox_i18n::t!(
                        "lyrics-edit-saves-beside",
                        format = format,
                        file = name,
                        old = old
                    ),
                    None => {
                        rox_i18n::t!("lyrics-edit-saves-sidecar", format = format, file = name)
                    }
                }
            }
            Source::Store(_) => rox_i18n::t!("lyrics-edit-saves-store", format = format),
            Source::Tag => rox_i18n::t!("lyrics-edit-saves-tag", format = format),
        })
    }

    fn heading(&self, cx: &App) -> Div {
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_MD)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(palette::text_muted())
                    .child(self.line.clone()),
            )
            .when_some(self.destination(cx), |d, destination| {
                d.child(
                    div()
                        .flex_shrink()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(destination),
                )
            })
    }

    fn footer(&self, ready: bool, cx: &mut Context<Self>) -> Div {
        let reason = if self.baseline.is_none() {
            Some(rox_i18n::t!("lyrics-edit-loading"))
        } else if self.saving {
            Some(rox_i18n::t!("lyrics-edit-saving"))
        } else {
            None
        };
        let hint = match reason {
            Some(reason) => div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_panel_api::spin::working(reason))
                .into_any_element(),
            None => {
                let mut segs = vec![
                    Seg::Text(rox_i18n::t!("hint-press")),
                    Seg::Key(settings_ui::chord("Enter")),
                ];
                match self.playback_position(cx) {
                    Some(_) => segs.extend([
                        Seg::Text(rox_i18n::t!("lyrics-edit-hint-to-save")),
                        Seg::Key(crate::keymap::display("shift-enter").into()),
                        Seg::Text(rox_i18n::t!("lyrics-edit-hint-line")),
                        Seg::Key(crate::keymap::display("alt-enter").into()),
                        Seg::Text(rox_i18n::t!("lyrics-edit-hint-word")),
                    ]),
                    None => segs.push(Seg::Text(rox_i18n::t!("hint-to-save"))),
                }
                kbd_line(segs).text_xs().into_any_element()
            }
        };
        window_footer()
            .child(div().flex_1().min_w_0().child(hint))
            .child(
                footer_buttons()
                    .child(settings_ui::small_button(
                        rox_i18n::t!("dialog-save"),
                        icons::CHECK,
                        !ready,
                        cx.listener(|this, _, window, cx| this.save(window, cx)),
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

const SHEET_LANGUAGE: &str = "rox-lyrics-sheet";

/// The vendored highlighter is built without its language pack, so every name, `text`
/// included, resolves to JSON and paints the digits of a stamp. The sheet keeps JSON's
/// parser, since diagnostics only draw under a highlighter, with no colours on top.
fn sheet_language() -> &'static str {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        let registry = LanguageRegistry::singleton();
        let Some(mut config) = registry.language("json") else {
            return;
        };

        config.name = SHEET_LANGUAGE.into();
        config.highlights = SharedString::default();
        config.injections = SharedString::default();
        config.locals = SharedString::default();
        registry.register(SHEET_LANGUAGE, &config);
    });

    SHEET_LANGUAGE
}

fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

fn utf16_to_byte(text: &str, utf16: usize) -> usize {
    let mut seen = 0;
    for (ix, c) in text.char_indices() {
        if seen >= utf16 {
            return ix;
        }
        seen += c.len_utf16();
    }
    text.len()
}

impl unsaved::Draft for LyricsEdit {
    fn unsaved(&self, cx: &App) -> bool {
        !self.saving && self.dirty(cx)
    }

    fn leaving(&mut self) -> &mut Leaving {
        &mut self.leaving
    }

    fn save_and_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save(window, cx);
    }
}

impl Render for LyricsEdit {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = self.ready();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(palette::bg_elevated())
            .text_color(palette::text_bright())
            .text_sm()
            .key_context("SearchInput LyricsEdit")
            .on_action(cx.listener(|this, _: &StampLine, window, cx| {
                cx.stop_propagation();
                this.stamp_line(window, cx);
            }))
            .on_action(cx.listener(|this, _: &StampWord, window, cx| {
                cx.stop_propagation();
                this.stamp_word(window, cx);
            }))
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save(window, cx)))
            .on_key_down(|event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    unsaved::close(window, cx);
                }
            })
            .children(self.backdrop.layer(&self.now_art, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .bg(palette::bg_elevated())
                    .gap(tokens::SPACE_SM)
                    .p(tokens::SPACE_MD)
                    .child(
                        section(
                            rox_i18n::t!("lyrics-edit-section"),
                            Some(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(tokens::SPACE_MD)
                                    .child(self.stamp_buttons(ready, cx))
                                    .child(self.offset_control(ready, cx))
                                    .into_any_element(),
                            ),
                            div()
                                .flex_1()
                                .min_h_0()
                                .flex()
                                .flex_col()
                                .gap(tokens::SPACE_SM)
                                .child(self.heading(cx))
                                .child(self.tool_row(ready, cx))
                                .children(self.tool_panel(ready, cx))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_h_0()
                                        .rounded(tokens::RADIUS)
                                        .border_1()
                                        .border_color(palette::border())
                                        .bg(palette::bg_root())
                                        .overflow_hidden()
                                        .child(
                                            Input::new(&self.input)
                                                .appearance(false)
                                                .h_full()
                                                .small(),
                                        ),
                                )
                                .children(self.warning_strip(cx)),
                        )
                        .flex_1()
                        .min_h_0(),
                    )
                    .when_some(self.error.clone(), |d, error| {
                        d.child(div().text_color(palette::text_muted()).child(error))
                    }),
            )
            .child(self.footer(ready, cx))
            .children(unsaved::prompt(self, window, cx))
    }
}
