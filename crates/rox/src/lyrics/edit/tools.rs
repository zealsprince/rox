use std::ops::Range;

use gpui::{App, Context, Div, Entity, Focusable, SharedString, Subscription, Window, div, px};
use gpui::{WeakEntity, prelude::*};
use gpui_component::Sizable as _;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};

use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::lyrics::authoring::{self, Details, ReadingIssue, ReadingSpot};
use rox_library::lyrics::{self};
use rox_panel_kit::ui::{self as settings_ui, SmallButton};

use super::LyricsEdit;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tool {
    Translation,
    Reading,
    Voice,
    Details,
}

/// Language tags translations most often take, each with the name it goes by in its own
/// language. The spec's recommended codes lead.
const LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("ja", "日本語"),
    ("ja-Latn", "Rōmaji"),
    ("ko", "한국어"),
    ("zh-Hans", "简体中文"),
    ("zh-Hant", "繁體中文"),
    ("zh-Latn", "Pīnyīn"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("it", "Italiano"),
    ("pt", "Português"),
    ("ru", "Русский"),
    ("uk", "Українська"),
];

const FIELD_LABEL_W: f32 = 64.;

pub(super) struct Tools {
    lang: Entity<InputState>,
    translation: Entity<InputState>,
    /// The lyric row and language the translation field was filled for.
    loaded: Option<(usize, String)>,
    reading: Entity<InputState>,
    spot: Result<ReadingSpot, ReadingIssue>,
    /// The kanji the reading field was filled for.
    reading_for: Option<Range<usize>>,
    refused: Option<ReadingIssue>,
    voice: Entity<InputState>,
    details: [Entity<InputState>; 6],
    _events: Vec<Subscription>,
}

impl Tools {
    pub(super) fn new(window: &mut Window, cx: &mut Context<LyricsEdit>) -> Self {
        let field =
            |placeholder: SharedString, window: &mut Window, cx: &mut Context<LyricsEdit>| {
                cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
            };

        let lang = field("en".into(), window, cx);
        let translation = field(
            rox_i18n::t!("lyrics-edit-translation-placeholder"),
            window,
            cx,
        );
        let reading = field(rox_i18n::t!("lyrics-edit-reading-placeholder"), window, cx);
        let voice = field(rox_i18n::t!("lyrics-edit-voice-placeholder"), window, cx);
        let details = [
            field(SharedString::default(), window, cx),
            field(SharedString::default(), window, cx),
            field(SharedString::default(), window, cx),
            field("mm:ss".into(), window, cx),
            field(SharedString::default(), window, cx),
            field(SharedString::default(), window, cx),
        ];

        let mut events = vec![
            cx.subscribe_in(&lang, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.tools.loaded = None;
                    this.follow_cursor(true, window, cx);
                }
            }),
            on_enter(&translation, window, cx, LyricsEdit::apply_translation),
            on_enter(&reading, window, cx, LyricsEdit::apply_reading),
            on_enter(&voice, window, cx, LyricsEdit::add_voice),
        ];
        for detail in &details {
            events.push(on_enter(detail, window, cx, LyricsEdit::apply_details));
        }

        Tools {
            lang,
            translation,
            loaded: None,
            reading,
            spot: Err(ReadingIssue::NoKanji),
            reading_for: None,
            refused: None,
            voice,
            details,
            _events: events,
        }
    }

    /// Fills the translation and reading fields for wherever the cursor went, leaving a field
    /// alone while it still speaks for the same line or kanji.
    pub(super) fn follow(
        &mut self,
        text: &str,
        row: usize,
        selection: Range<usize>,
        window: &mut Window,
        cx: &mut Context<LyricsEdit>,
    ) {
        let lyric = authoring::lyric_row(text, row);
        let lang = self.lang.read(cx).value().trim().to_string();
        let key = lyric.map(|lyric| (lyric, lang.clone()));
        if key != self.loaded {
            let value = lyric
                .and_then(|lyric| authoring::translation_of(text, lyric, &lang))
                .unwrap_or_default();
            self.translation
                .update(cx, |input, cx| input.set_value(value, window, cx));
            self.loaded = key;
        }

        let whole = selection.end <= text.len()
            && text.is_char_boundary(selection.start)
            && text.is_char_boundary(selection.end);
        self.spot = match whole {
            true => authoring::reading_spot(text, selection),
            false => Err(ReadingIssue::NoKanji),
        };
        let base = self.spot.as_ref().ok().map(|spot| spot.base.clone());
        if base != self.reading_for {
            let value = self
                .spot
                .as_ref()
                .ok()
                .and_then(|spot| spot.reading.clone())
                .unwrap_or_default();
            self.reading
                .update(cx, |input, cx| input.set_value(value, window, cx));
            self.reading_for = base;
            self.refused = None;
        }
    }
}

fn on_enter(
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<LyricsEdit>,
    then: fn(&mut LyricsEdit, &mut Window, &mut Context<LyricsEdit>),
) -> Subscription {
    cx.subscribe_in(
        input,
        window,
        move |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { secondary: false }) {
                then(this, window, cx);
            }
        },
    )
}

/// The box a tool opens in, over the sheet, as the tag editor's Guess panel does.
fn panel() -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(tokens::SPACE_XS)
        .p(tokens::SPACE_SM)
        .border_1()
        .border_color(palette::border())
        .rounded(tokens::RADIUS)
        .text_xs()
}

fn muted(text: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .text_color(palette::text_muted())
        .child(text.into())
}

/// One row's words as the panel shows them, without stamps or markup.
fn shown_words(text: &str, row: usize) -> Option<SharedString> {
    let raw = text.split('\n').nth(row)?;
    let line = lyrics::parse_sheet(raw).lines.into_iter().next()?;
    Some(line.text.into())
}

fn row_of(text: &str, at: usize) -> usize {
    text.get(..at)
        .map_or(0, |before| before.matches('\n').count())
}

impl LyricsEdit {
    /// Re-reads the cursor and selection from the input and points the tools at them.
    /// `force` re-points even when neither moved, for a change to the text under them.
    pub(super) fn follow_cursor(
        &mut self,
        force: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The playhead mark repaints the input on clock ticks, so the cheap raw position is
        // checked before the sheet gets copied out.
        let probe = self.input.update(cx, |state, cx| {
            let selected = gpui::EntityInputHandler::selected_text_range(state, false, window, cx)
                .map(|s| s.range.start.min(s.range.end)..s.range.start.max(s.range.end));
            (state.cursor(), selected)
        });
        if !force && probe == self.probe {
            return;
        }
        self.probe = probe.clone();

        let (cursor, selected) = probe;
        let (text, row) = {
            let state = self.input.read(cx);
            (
                state.value().to_string(),
                state.cursor_position().line as usize,
            )
        };
        let selection = selected
            .map(|s| super::utf16_to_byte(&text, s.start)..super::utf16_to_byte(&text, s.end))
            .unwrap_or(cursor..cursor);

        self.cursor_row = row;
        self.selection = selection.clone();
        self.tools.follow(&text, row, selection, window, cx);
        cx.notify();
    }

    /// The two stamp buttons, which sit with the offset nudge in the section header.
    pub(super) fn stamp_buttons(&self, ready: bool, cx: &mut Context<Self>) -> Div {
        let position = self.playback_position(cx);
        let stamp_label = match position {
            Some(secs) => {
                rox_i18n::t!(
                    "lyrics-edit-stamp-time",
                    time = rox_services::player::fmt_time(secs)
                )
            }
            None => rox_i18n::t!("lyrics-edit-stamp"),
        };
        let unheard = !ready || position.is_none();

        // Keyed apart from its label: a focused button keyed by a ticking label drops focus.
        let stamp = settings_ui::small_button(
            stamp_label,
            icons::CLOCK,
            unheard,
            cx.listener(|this, _, window, cx| this.stamp_line(window, cx)),
        )
        .keyed("lyrics-edit-stamp");
        let word = settings_ui::small_button(
            rox_i18n::t!("lyrics-edit-stamp-word"),
            icons::AUDIO_LINES,
            unheard,
            cx.listener(|this, _, window, cx| this.stamp_word(window, cx)),
        );

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(stamp)
            .child(word)
    }

    pub(super) fn tool_row(&self, ready: bool, cx: &mut Context<Self>) -> Div {
        let host = cx.entity().downgrade();
        let clear = settings_ui::menu_button(
            "lyrics-edit-clear",
            rox_i18n::t!("lyrics-edit-clear"),
            icons::BROOM,
        )
        .dropdown_menu(move |menu, _, _| {
            let words = host.clone();
            let all = host.clone();
            menu.item(
                PopupMenuItem::new(rox_i18n::t!("lyrics-edit-clear-word-times")).on_click(
                    move |_, window, cx| {
                        words
                            .update(cx, |this, cx| this.clear_times(true, window, cx))
                            .ok();
                    },
                ),
            )
            .item(
                PopupMenuItem::new(rox_i18n::t!("lyrics-edit-clear-all-times")).on_click(
                    move |_, window, cx| {
                        all.update(cx, |this, cx| this.clear_times(false, window, cx))
                            .ok();
                    },
                ),
            )
        });

        div()
            .flex_none()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(self.tool_button(Tool::Translation, ready, cx))
            .child(self.tool_button(Tool::Reading, ready, cx))
            .child(self.tool_button(Tool::Voice, ready, cx))
            .child(self.tool_button(Tool::Details, ready, cx))
            .child(clear)
    }

    fn tool_button(&self, tool: Tool, ready: bool, cx: &mut Context<Self>) -> SmallButton {
        let (label, icon) = match tool {
            Tool::Translation => (rox_i18n::t!("lyrics-edit-translation"), icons::GLOBE),
            Tool::Reading => (rox_i18n::t!("lyrics-edit-reading"), icons::A_LARGE_SMALL),
            Tool::Voice => (rox_i18n::t!("lyrics-edit-voice"), icons::MIC),
            Tool::Details => (rox_i18n::t!("lyrics-edit-details"), icons::INFO),
        };

        settings_ui::small_button(
            label,
            icon,
            !ready,
            cx.listener(move |this, _, window, cx| this.toggle_tool(tool, window, cx)),
        )
        .when(self.tool == Some(tool), |button| {
            button.bg(palette::bg_control_active())
        })
    }

    fn toggle_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        if self.tool == Some(tool) {
            self.tool = None;
            self.focus_later(&self.input.clone(), window, cx);
            cx.notify();
            return;
        }
        self.tool = Some(tool);

        let focus = match tool {
            Tool::Translation => {
                self.seed_language(window, cx);
                Some(self.tools.translation.clone())
            }
            Tool::Reading => Some(self.tools.reading.clone()),
            Tool::Voice => None,
            Tool::Details => {
                self.load_details(window, cx);
                Some(self.tools.details[0].clone())
            }
        };
        self.follow_cursor(true, window, cx);
        if let Some(focus) = focus {
            self.focus_later(&focus, window, cx);
        }
        cx.notify();
    }

    /// Focuses a field once the press that led here is done. A button takes focus on the
    /// same mouse-down that runs its handler, after the handler, so a direct focus is lost.
    pub(super) fn focus_later(
        &self,
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = input.read(cx).focus_handle(cx);
        cx.on_next_frame(window, move |_, window, _| window.focus(&target));
    }

    /// A first translation language: one the sheet already carries, or else the language
    /// rox speaks, unless that's the one the song is sung in.
    fn seed_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.tools.lang.read(cx).value().trim().is_empty() {
            return;
        }

        let spoken = rox_i18n::locale().split('-').next().unwrap_or("en");
        let lang = match self.read.languages.first() {
            Some(lang) => lang.clone(),
            None if self.read.lang.as_deref() != Some(spoken) => spoken.to_string(),
            None => "en".to_string(),
        };
        self.tools
            .lang
            .update(cx, |input, cx| input.set_value(lang, window, cx));
    }

    pub(super) fn tool_panel(&self, ready: bool, cx: &mut Context<Self>) -> Option<Div> {
        let panel = match self.tool? {
            Tool::Translation => self.translation_panel(ready, cx),
            Tool::Reading => self.reading_panel(ready, cx),
            Tool::Voice => self.voice_panel(ready, cx),
            Tool::Details => self.details_panel(ready, cx),
        };
        Some(panel)
    }

    /// The language menu beside a language field: the sheet's own languages, then the
    /// common ones by name.
    fn language_menu(
        &self,
        id: &'static str,
        pick: fn(&mut LyricsEdit, &str, &mut Window, &mut Context<LyricsEdit>),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let host = cx.entity().downgrade();
        let ours = self.read.languages.clone();
        settings_ui::menu_button(id, "", icons::GLOBE).dropdown_menu(
            move |mut menu: PopupMenu, _, _| {
                let item =
                    |menu: PopupMenu, label: String, code: &str, host: &WeakEntity<LyricsEdit>| {
                        let host = host.clone();
                        let code = code.to_string();
                        menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                            host.update(cx, |this, cx| pick(this, &code, window, cx))
                                .ok();
                        }))
                    };

                for code in &ours {
                    menu = item(menu, code.clone(), code, &host);
                }
                if !ours.is_empty() {
                    menu = menu.separator();
                }
                for (code, name) in LANGUAGES {
                    menu = item(menu, format!("{name} ({code})"), code, &host);
                }
                menu
            },
        )
    }

    fn translation_panel(&self, ready: bool, cx: &mut Context<Self>) -> Div {
        let text = self.text(cx);
        let lyric = authoring::lyric_row(&text, self.cursor_row);
        let lang = self.tools.lang.read(cx).value().trim().to_string();
        let lang_ok = lyrics::is_language_tag(&lang);
        let note = match lyric {
            None => Some(rox_i18n::t!("lyrics-edit-translation-no-line")),
            Some(_) if !lang_ok => Some(rox_i18n::t!("lyrics-edit-language-invalid")),
            Some(_) => None,
        };
        let shown = lyric.and_then(|row| shown_words(&text, row));

        panel()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .min_w_0()
                    .child(muted(rox_i18n::t!("lyrics-edit-translating")))
                    .when_some(shown, |d, shown| {
                        d.child(div().flex_1().min_w_0().truncate().child(shown))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .child(
                        div()
                            .w(px(72.))
                            .flex_none()
                            .child(Input::new(&self.tools.lang).small()),
                    )
                    .child(self.language_menu(
                        "lyrics-edit-translation-lang",
                        LyricsEdit::pick_language,
                        cx,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.tools.translation).small()),
                    )
                    .child(settings_ui::small_button(
                        rox_i18n::t!("dialog-apply"),
                        icons::CHECK,
                        !ready || lyric.is_none() || !lang_ok,
                        cx.listener(|this, _, window, cx| this.apply_translation(window, cx)),
                    )),
            )
            .when_some(note, |d, note| d.child(muted(note)))
    }

    fn pick_language(&mut self, code: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.tools.lang.update(cx, |input, cx| {
            input.set_value(code.to_string(), window, cx)
        });
        self.focus_later(&self.tools.translation.clone(), window, cx);
    }

    pub(super) fn apply_translation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let Some(lyric) = authoring::lyric_row(&text, self.cursor_row) else {
            return;
        };
        let lang = self.tools.lang.read(cx).value().trim().to_string();
        if !lyrics::is_language_tag(&lang) {
            return;
        }

        let value = self.tools.translation.read(cx).value().to_string();
        let edited = authoring::set_translation(&text, lyric, &lang, &value);
        self.apply(edited.text, Some(edited.cursor), window, cx);
        self.focus_later(&self.tools.translation.clone(), window, cx);
    }

    fn reading_panel(&self, ready: bool, cx: &mut Context<Self>) -> Div {
        let text = self.text(cx);
        let body = match &self.tools.spot {
            Ok(spot) => div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(muted(rox_i18n::t!("lyrics-edit-reading-for")))
                .child(
                    div()
                        .flex_none()
                        .text_base()
                        .child(text.get(spot.base.clone()).unwrap_or_default().to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&self.tools.reading).small()),
                )
                .child(settings_ui::small_button(
                    rox_i18n::t!("dialog-apply"),
                    icons::CHECK,
                    !ready,
                    cx.listener(|this, _, window, cx| this.apply_reading(window, cx)),
                )),
            Err(issue) => muted(reading_issue(*issue)),
        };

        panel()
            .child(body)
            .when_some(self.tools.refused, |d, issue| {
                d.child(
                    div()
                        .text_color(palette::tone_warn())
                        .child(reading_issue(issue)),
                )
            })
    }

    pub(super) fn apply_reading(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(spot) = self.tools.spot.clone() else {
            return;
        };
        let reading = self.tools.reading.read(cx).value().to_string();
        match authoring::set_reading(&self.text(cx), spot.base, &reading) {
            Ok(edited) => {
                self.tools.refused = None;
                self.apply(edited.text, Some(edited.cursor), window, cx);
                self.focus_later(&self.tools.reading.clone(), window, cx);
            }
            Err(issue) => {
                self.tools.refused = Some(issue);
                cx.notify();
            }
        }
    }

    /// The rows a voice goes on: every row the selection touches, or the cursor's line.
    fn voice_rows(&self, text: &str) -> Option<Range<usize>> {
        // A selection dragged down to the start of a line doesn't take that line in.
        let end = match text.get(..self.selection.end) {
            Some(before) if self.selection.end > self.selection.start && before.ends_with('\n') => {
                self.selection.end - 1
            }
            _ => self.selection.end,
        };
        let first = row_of(text, self.selection.start);
        let last = row_of(text, end);
        if first != last {
            return Some(first..last + 1);
        }

        let lyric = authoring::lyric_row(text, self.cursor_row)?;
        Some(lyric..lyric + 1)
    }

    fn voice_panel(&self, ready: bool, cx: &mut Context<Self>) -> Div {
        let text = self.text(cx);
        let rows = self.voice_rows(&text);
        let current = rows
            .as_ref()
            .and_then(|rows| authoring::voice_of(&text, rows.start));
        let shown = rows
            .as_ref()
            .filter(|rows| rows.len() == 1)
            .and_then(|rows| shown_words(&text, rows.start));
        let inert = !ready || rows.is_none();

        let chip = |label: SharedString, voice: Option<String>, cx: &mut Context<Self>| {
            let on = voice == current;
            settings_ui::small_button(
                label.clone(),
                icons::MIC,
                inert,
                cx.listener(move |this, _, window, cx| this.apply_voice(voice.clone(), window, cx)),
            )
            .keyed(SharedString::from(format!("lyrics-edit-voice:{label}")))
            .when(on, |button| button.bg(palette::bg_control_active()))
        };

        let mut chips = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(chip(rox_i18n::t!("lyrics-edit-voice-none"), None, cx));
        for voice in &self.read.voices {
            chips = chips.child(chip(voice.clone().into(), Some(voice.clone()), cx));
        }
        let typed = self.tools.voice.read(cx).value().to_string();

        panel()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .min_w_0()
                    .child(muted(match rows {
                        None => rox_i18n::t!("lyrics-edit-voice-no-line"),
                        Some(_) => rox_i18n::t!("lyrics-edit-voice-for"),
                    }))
                    .when_some(shown, |d, shown| {
                        d.child(div().flex_1().min_w_0().truncate().child(shown))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .child(chips)
                    .child(
                        div()
                            .w(px(140.))
                            .child(Input::new(&self.tools.voice).small()),
                    )
                    .child(settings_ui::small_button(
                        rox_i18n::t!("lyrics-edit-voice-add"),
                        icons::PLUS,
                        inert || authoring::voice_label(&typed).is_none(),
                        cx.listener(|this, _, window, cx| this.add_voice(window, cx)),
                    )),
            )
    }

    fn apply_voice(&mut self, voice: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let Some(rows) = self.voice_rows(&text) else {
            return;
        };
        let edited = authoring::set_voice(&text, rows, voice.as_deref());
        self.apply(edited.text, Some(edited.cursor), window, cx);
    }

    pub(super) fn add_voice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.tools.voice.read(cx).value().to_string();
        let Some(label) = authoring::voice_label(&typed).map(str::to_owned) else {
            return;
        };
        self.tools
            .voice
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.apply_voice(Some(label), window, cx);
    }

    fn details_panel(&self, ready: bool, cx: &mut Context<Self>) -> Div {
        let labels = [
            rox_i18n::t!("tags-field-title"),
            rox_i18n::t!("tags-field-artist"),
            rox_i18n::t!("tags-field-album"),
            rox_i18n::t!("lyrics-edit-detail-length"),
            rox_i18n::t!("lyrics-edit-detail-by"),
            rox_i18n::t!("lyrics-edit-detail-language"),
        ];
        let field = |ix: usize, label: SharedString, extra: Option<gpui::AnyElement>| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .child(muted(label).w(px(FIELD_LABEL_W)).truncate())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&self.tools.details[ix]).small()),
                )
                .children(extra)
        };
        let pair = |left: Div, right: Div| {
            div()
                .flex()
                .flex_row()
                .gap(tokens::SPACE_MD)
                .child(left)
                .child(right)
        };
        let [title, artist, album, length, by, lang] = labels;
        let menu = self
            .language_menu(
                "lyrics-edit-detail-lang",
                LyricsEdit::pick_detail_language,
                cx,
            )
            .into_any_element();
        let has_track = !self.query.title.is_empty() || self.query.duration_secs.is_some();

        panel()
            .child(pair(field(0, title, None), field(1, artist, None)))
            .child(pair(field(2, album, None), field(3, length, None)))
            .child(pair(field(5, lang, Some(menu)), field(4, by, None)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(tokens::SPACE_SM)
                    .child(settings_ui::small_button(
                        rox_i18n::t!("lyrics-edit-details-fill"),
                        icons::MUSIC,
                        !ready || !has_track,
                        cx.listener(|this, _, window, cx| this.fill_details(window, cx)),
                    ))
                    .child(settings_ui::small_button(
                        rox_i18n::t!("dialog-apply"),
                        icons::CHECK,
                        !ready,
                        cx.listener(|this, _, window, cx| this.apply_details(window, cx)),
                    )),
            )
    }

    fn set_detail(
        &mut self,
        ix: usize,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tools.details[ix].update(cx, |input, cx| input.set_value(value, window, cx));
    }

    fn load_details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let details = authoring::details(&self.text(cx));
        let values = [
            details.title,
            details.artist,
            details.album,
            details.length,
            details.by,
            details.lang,
        ];
        for (ix, value) in values.into_iter().enumerate() {
            self.set_detail(ix, value, window, cx);
        }
    }

    fn pick_detail_language(&mut self, code: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.set_detail(5, code.to_string(), window, cx);
    }

    /// Fills the fields the track's own tags can answer. The sheet changes on Apply.
    fn fill_details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.query.clone();
        let length = query.duration_secs.map(authoring::length_tag);
        let found = [
            (0, Some(query.title)),
            (1, Some(query.artist)),
            (2, Some(query.album)),
            (3, length),
        ];
        for (ix, value) in found {
            if let Some(value) = value.filter(|v| !v.trim().is_empty()) {
                self.set_detail(ix, value, window, cx);
            }
        }
    }

    pub(super) fn apply_details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = |ix: usize, cx: &App| self.tools.details[ix].read(cx).value().to_string();
        let details = Details {
            title: value(0, cx),
            artist: value(1, cx),
            album: value(2, cx),
            length: value(3, cx),
            by: value(4, cx),
            lang: value(5, cx),
        };
        let written = authoring::set_details(&self.text(cx), &details);
        self.apply(written, None, window, cx);

        // Details is a one-off form, so applying it hands the sheet its room back.
        self.tool = None;
        self.focus_later(&self.input.clone(), window, cx);
        cx.notify();
    }

    fn clear_times(&mut self, words_only: bool, window: &mut Window, cx: &mut Context<Self>) {
        let stripped = authoring::strip_times(&self.text(cx), words_only);
        self.apply(stripped, None, window, cx);
    }
}

fn reading_issue(issue: ReadingIssue) -> SharedString {
    match issue {
        ReadingIssue::NoKanji => rox_i18n::t!("lyrics-edit-reading-pick"),
        ReadingIssue::NotKanji => rox_i18n::t!("lyrics-edit-reading-kanji-only"),
        ReadingIssue::NotKana => rox_i18n::t!("lyrics-edit-reading-kana"),
    }
}
