use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, Div, Entity, Focusable as _, KeyBinding, PathPromptOptions, ScrollHandle,
    SharedString, Subscription, Task, Window, actions, div, prelude::*, px, size,
};
use gpui_component::Sizable;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::scroll::Scrollbar;

use rox_core::settings::{ConvertSettings, LayoutSize, Settings, lay_changes};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::text_tags::first_name;
use rox_library::writer::Field;
use rox_panel_api::panel::{self, AppState};
use rox_panel_kit::ui::{
    self as settings_ui, Seg, footer_buttons, kbd_line, section, window_footer,
};
use rox_services::backdrop::{NowPlayingArt, WindowBackdrop};
use rox_services::ffmpeg;

use crate::convert::{self, Custom, Entry, Format, Preset, Row, Span};
use crate::matching::open_or_focus;
use crate::tags::guess;

rox_panel_kit::window_registry!(OpenConverters, Vec<i64>);

actions!(convert_dialog, [Convert]);

const CONTEXT: &str = "ConvertDialog";

pub fn bindings() -> Vec<KeyBinding> {
    vec![KeyBinding::new("enter", Convert, Some(CONTEXT))]
}

pub fn open(state: AppState, ids: Vec<i64>, cx: &mut App) {
    if ids.is_empty() {
        return;
    }
    if !ffmpeg::available() {
        crate::ffmpeg_setup::open(cx);
        return;
    }

    let mut key = ids.clone();
    key.sort_unstable();
    open_or_focus::<OpenConverters>(
        key,
        move |cx| {
            let (width, height) = Settings::load()
                .windows
                .convert_dialog
                .filter(|s| s.width >= 400. && s.height >= 300.)
                .map(|s| (s.width, s.height))
                .unwrap_or((900., 600.));
            let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
            rox_panel_api::panel::open_child_window(
                cx,
                || rox_i18n::t!("convert-dialog-window-title"),
                bounds,
                Some(settings_ui::MIN_SIZE),
                move |window, cx| cx.new(|cx| ConvertDialog::new(state, ids, window, cx)),
            )
        },
        cx,
    );
}

struct Track {
    row: Row,
    name: SharedString,
}

const CHECK_SETTLE: Duration = Duration::from_millis(600);

#[derive(Clone, PartialEq)]
enum Check {
    Waiting,
    Checking,
    Passed,
    Failed(SharedString),
}

impl From<Result<(), String>> for Check {
    fn from(answer: Result<(), String>) -> Check {
        match answer {
            Ok(()) => Check::Passed,
            Err(reason) => Check::Failed(reason.into()),
        }
    }
}

pub struct ConvertDialog {
    tracks: Vec<Track>,
    preset: Preset,
    custom: bool,
    custom_ext: Entity<InputState>,
    custom_args: Entity<InputState>,
    check: Check,
    check_task: Option<Task<()>>,
    dest: Option<PathBuf>,
    pattern: Entity<InputState>,
    plan: Vec<Entry>,
    parse_error: Option<SharedString>,
    opened: ConvertSettings,
    scroll: ScrollHandle,
    now_art: Entity<NowPlayingArt>,
    backdrop: WindowBackdrop,
    _input_events: Vec<Subscription>,
    _backdrop_changed: Subscription,
}

impl ConvertDialog {
    fn new(state: AppState, ids: Vec<i64>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let projection = state.library.read(cx).projection().cloned();
        let tracks = {
            let library = state.library.read(cx);
            let row_of: HashMap<i64, u32> = projection
                .as_ref()
                .map(|projection| {
                    projection
                        .db_id
                        .iter()
                        .enumerate()
                        .filter(|(row, _)| !projection.is_dead(*row as u32))
                        .map(|(row, &id)| (id, row as u32))
                        .collect()
                })
                .unwrap_or_default();
            let mut tracks: Vec<Track> = Vec::with_capacity(ids.len());
            for &id in &ids {
                let Some(src) = library
                    .paths_for(&[id])
                    .ok()
                    .and_then(|mut paths| paths.pop())
                else {
                    continue;
                };
                let (values, span, title) = projection
                    .as_ref()
                    .and_then(|projection| {
                        let row = *row_of.get(&id)?;
                        let v = projection.resolve(row);
                        let mut values = vec![
                            (Field::Title, v.title.to_owned()),
                            // One name each: a folder is one artist's, and stays where it was when a
                            // file gains more of them.
                            (Field::Artist, first_name(v.artist).to_owned()),
                            (Field::AlbumArtist, first_name(v.album_artist).to_owned()),
                            (Field::Album, v.album.to_owned()),
                            (Field::Genre, v.genre.to_owned()),
                        ];

                        for (field, number) in [
                            (Field::Year, v.year),
                            (Field::TrackNo, v.track_no),
                            (Field::DiscNo, v.disc_no),
                        ] {
                            if number > 0 {
                                values.push((field, number.to_string()));
                            }
                        }

                        let span = projection.span(row).map(|span| Span {
                            start_ms: span.start_ms,
                            end_ms: span.end_ms,
                        });
                        Some((values, span, v.title.to_owned()))
                    })
                    .unwrap_or_default();
                let name = if span.is_some() && !title.is_empty() {
                    title
                } else {
                    src.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| src.display().to_string())
                };
                tracks.push(Track {
                    row: Row { src, span, values },
                    name: name.into(),
                });
            }
            tracks
        };
        let saved = Settings::load().convert;
        let custom = saved.preset == Format::CUSTOM_KEY;
        let preset = Preset::from_key(&saved.preset).unwrap_or_default();
        let seed = if saved.pattern.trim().is_empty() {
            if saved.mirror {
                convert::MIRROR_PATTERN.to_owned()
            } else {
                convert::DEFAULT_PATTERN.to_owned()
            }
        } else {
            saved.pattern.clone()
        };

        let dest = saved.destination.filter(|dir| dir.is_dir());
        let pattern = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(seed)
                .placeholder(convert::DEFAULT_PATTERN)
        });
        let custom_ext = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved.custom_ext.clone())
                .placeholder("ogg")
        });
        let custom_args = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved.custom_args.clone())
                .placeholder("-c:a libvorbis -q:a 6")
        });
        let mut _input_events = Vec::new();
        _input_events.push(cx.subscribe_in(
            &pattern,
            window,
            |this: &mut Self, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.replan(cx);
                }
            },
        ));
        for input in [&custom_ext, &custom_args] {
            _input_events.push(cx.subscribe_in(
                input,
                window,
                |this: &mut Self, _, event: &InputEvent, _window, cx| match event {
                    InputEvent::PressEnter { .. } => this.check_soon(false, cx),
                    InputEvent::Change => {
                        this.replan(cx);
                        this.check_soon(true, cx);
                    }
                    _ => {}
                },
            ));
        }
        window.focus(&pattern.read(cx).focus_handle(cx));
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
        let this = cx.entity().downgrade();
        rox_panel_api::windows::on_close(window, cx, move |window, cx| {
            if let Some(this) = this.upgrade() {
                this.update(cx, |this, cx| this.persist_frame(window, cx));
            }
            true
        });
        let mut this = ConvertDialog {
            tracks,
            preset,
            custom,
            custom_ext,
            custom_args,
            check: Check::Waiting,
            check_task: None,
            dest,
            pattern,
            plan: Vec::new(),
            parse_error: None,
            opened: ConvertSettings::default(),
            scroll: ScrollHandle::new(),
            now_art: state.now_art,
            backdrop: WindowBackdrop::default(),
            _input_events,
            _backdrop_changed,
        };
        this.opened = this.choices(cx);
        this.replan(cx);
        if this.custom {
            this.check_soon(false, cx);
        }
        this
    }

    fn replan(&mut self, cx: &mut Context<Self>) {
        let Some(dest) = self.dest.clone() else {
            self.plan.clear();
            self.parse_error = None;
            cx.notify();
            return;
        };
        match guess::parse(self.pattern.read(cx).value().trim()) {
            Ok(pattern) => {
                let rows: Vec<Row> = self
                    .tracks
                    .iter()
                    .map(|track| Row {
                        src: track.row.src.clone(),
                        span: track.row.span,
                        values: track.row.values.clone(),
                    })
                    .collect();
                let ext = self.ext(cx);
                self.plan = convert::plan(&rows, &dest, &pattern, &ext, &|path| path.exists());
                self.parse_error = None;
            }
            Err(e) => {
                self.plan.clear();
                self.parse_error = Some(e.into());
            }
        }
        cx.notify();
    }

    fn ext(&self, cx: &App) -> String {
        match self.format(cx) {
            Some(format) => format.ext().to_owned(),
            None => self.typed_ext(cx),
        }
    }

    fn typed_ext(&self, cx: &App) -> String {
        self.custom_ext
            .read(cx)
            .value()
            .trim()
            .trim_start_matches('.')
            .trim()
            .to_ascii_lowercase()
    }

    fn pair(&self, cx: &App) -> Result<Custom, String> {
        Custom::parse(
            &self.custom_ext.read(cx).value(),
            &self.custom_args.read(cx).value(),
        )
    }

    fn format(&self, cx: &App) -> Option<Format> {
        if self.custom {
            self.pair(cx).ok().map(Format::Custom)
        } else {
            Some(Format::Preset(self.preset))
        }
    }

    fn format_ready(&self) -> bool {
        !self.custom || self.check == Check::Passed
    }

    fn check_soon(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let custom = match self.pair(cx) {
            Ok(custom) => custom,
            Err(reason) => {
                self.check_task = None;
                self.check = Check::Failed(reason.into());
                cx.notify();
                return;
            }
        };
        if let Some(known) = convert::checked(&custom) {
            self.check_task = None;
            self.check = Check::from(known);
            cx.notify();
            return;
        }
        self.check = if debounce {
            Check::Waiting
        } else {
            Check::Checking
        };
        cx.notify();
        self.check_task = Some(cx.spawn(async move |this, cx| {
            if debounce {
                cx.background_executor().timer(CHECK_SETTLE).await;
                this.update(cx, |this, cx| {
                    this.check = Check::Checking;
                    cx.notify();
                })
                .ok();
            }
            let answer = cx
                .background_executor()
                .spawn({
                    let custom = custom.clone();
                    async move { convert::check(&custom) }
                })
                .await;
            this.update(cx, |this, cx| {
                if this.pair(cx).as_ref() == Ok(&custom) {
                    this.check = Check::from(answer);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn converting(&self) -> usize {
        self.plan.iter().filter(|entry| entry.converts()).count()
    }

    fn spans(&self) -> usize {
        self.tracks
            .iter()
            .filter(|track| track.row.span.is_some())
            .count()
    }

    fn mirroring(&self, cx: &App) -> bool {
        self.pattern.read(cx).value().contains('/')
    }

    fn set_mirror(&mut self, mirror: bool, window: &mut Window, cx: &mut Context<Self>) {
        let pattern = if mirror {
            convert::MIRROR_PATTERN
        } else {
            convert::DEFAULT_PATTERN
        };
        self.pattern
            .update(cx, |input, cx| input.set_value(pattern, window, cx));
        self.replan(cx);
    }

    fn set_preset(&mut self, preset: Preset, cx: &mut Context<Self>) {
        self.preset = preset;
        self.custom = false;
        self.check_task = None;
        self.replan(cx);
    }

    fn set_custom(&mut self, cx: &mut Context<Self>) {
        self.custom = true;
        self.replan(cx);
        self.check_soon(false, cx);
    }

    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "convert: pick output folder",
            PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: None,
            },
        );
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = rx.await
                && let Some(dir) = paths.pop()
            {
                this.update(cx, |this, cx| {
                    this.dest = Some(dir);
                    this.replan(cx);
                })
                .ok();
            }
        })
        .detach();
    }

    fn convert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dest) = self.dest.clone() else {
            return;
        };

        if !self.format_ready() {
            return;
        }
        let Some(format) = self.format(cx) else {
            return;
        };
        let items: Vec<convert::Item> = self
            .plan
            .iter()
            .filter(|entry| entry.converts())
            .map(|entry| entry.item.clone())
            .collect();
        if items.is_empty() {
            return;
        }
        let skipped = self.plan.len() - items.len();
        self.remember(cx);
        self.persist_frame(window, cx);
        convert::start(items, format, dest, skipped, cx);
        window.remove_window();
    }

    fn choices(&self, cx: &App) -> ConvertSettings {
        // Only a custom pair that doesn't parse yet has no format.
        let format = self.format(cx);

        ConvertSettings {
            preset: format
                .as_ref()
                .map_or(Format::CUSTOM_KEY, Format::key)
                .to_owned(),
            destination: self.dest.clone(),
            pattern: self.pattern.read(cx).value().trim().to_owned(),
            custom_ext: self.typed_ext(cx),
            custom_args: self.custom_args.read(cx).value().trim().to_owned(),
            mirror: self.mirroring(cx),
            ..ConvertSettings::default()
        }
    }

    /// The next dialog opens on this run's choices. One left as the dialog opened stays as the
    /// file has it.
    fn remember(&self, cx: &App) {
        let run = self.choices(cx);
        Settings::update(|s| lay_changes(&mut s.convert, &self.opened, &run));
    }

    fn persist_frame(&self, window: &Window, _cx: &App) {
        let frame = window.window_bounds().get_bounds();
        Settings::update(move |s| {
            s.windows.convert_dialog = Some(LayoutSize {
                width: frame.size.width.into(),
                height: frame.size.height.into(),
                ..Default::default()
            });
        });
    }

    fn preview_row(&self, entry: &Entry, track: &Track) -> Div {
        let dest = self.dest.clone().unwrap_or_default();
        let (line, color) = match &entry.skip {
            Some(skip) => (SharedString::from(skip.label()), palette::text_faint()),
            None => (
                SharedString::from(
                    entry
                        .item
                        .dest
                        .strip_prefix(&dest)
                        .unwrap_or(&entry.item.dest)
                        .to_string_lossy()
                        .into_owned(),
                ),
                palette::text_bright(),
            ),
        };
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap(tokens::SPACE_MD)
            .py(px(2.))
            .text_xs()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(palette::text_muted())
                    .child(track.name.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(palette::text_faint())
                    .child(if entry.converts() { "→" } else { "·" }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(color)
                    .child(line),
            )
    }

    fn check_note(&self) -> Div {
        let (line, color): (SharedString, gpui::Rgba) = match &self.check {
            Check::Waiting => (
                rox_i18n::t!("convert-dialog-check-waiting"),
                palette::text_muted(),
            ),
            Check::Checking => (
                rox_i18n::t!("convert-dialog-checking"),
                palette::text_muted(),
            ),
            Check::Passed => (
                rox_i18n::t!("convert-dialog-check-passed"),
                palette::tone_good(),
            ),
            Check::Failed(reason) => (reason.clone(), palette::tone_bad()),
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(div().w(px(84.)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .text_xs()
                    .child(div().text_color(color).map(|d| match self.check {
                        Check::Checking => d.child(rox_panel_api::spin::working(line)),
                        _ => d.child(line),
                    }))
                    .child(
                        div()
                            .text_color(palette::text_faint())
                            .child(rox_i18n::t!("convert-dialog-custom-note")),
                    ),
            )
    }

    fn control_row(label: impl Into<SharedString>, control: impl IntoElement) -> Div {
        let label = label.into();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .w(px(84.))
                    .flex_none()
                    .text_color(palette::text_muted())
                    .child(label),
            )
            .child(div().flex_1().min_w_0().child(control))
    }

    fn controls(&self, cx: &mut Context<Self>) -> Div {
        let current = self.preset;
        let custom = self.custom;
        let label: SharedString = if custom {
            rox_i18n::t!("convert-dialog-custom-label")
        } else {
            current.label()
        };
        let host = cx.entity().downgrade();
        let picker = settings_ui::select_field("convert-preset", label, false).dropdown_menu(
            move |mut menu, _, _| {
                for preset in Preset::ALL {
                    let host = host.clone();
                    menu = menu.item(
                        PopupMenuItem::new(preset.label())
                            .checked(!custom && preset == current)
                            .on_click(move |_, _, cx| {
                                if let Some(host) = host.upgrade() {
                                    host.update(cx, |this, cx| this.set_preset(preset, cx));
                                }
                            }),
                    );
                }
                let host = host.clone();
                menu.item(
                    PopupMenuItem::new(rox_i18n::t!("convert-dialog-custom-menu-item"))
                        .checked(custom)
                        .on_click(move |_, _, cx| {
                            if let Some(host) = host.upgrade() {
                                host.update(cx, |this, cx| this.set_custom(cx));
                            }
                        }),
                )
            },
        );
        let dest: SharedString = match &self.dest {
            Some(dir) => dir.display().to_string().into(),
            None => rox_i18n::t!("convert-dialog-choose-folder"),
        };
        let dest_color = if self.dest.is_some() {
            palette::text_bright()
        } else {
            palette::text_muted()
        };
        let mirroring = self.mirroring(cx);
        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(Self::control_row(
                rox_i18n::t!("convert-dialog-label-format"),
                picker,
            ))
            .when(custom, |controls| {
                controls
                    .child(Self::control_row(
                        rox_i18n::t!("convert-dialog-label-extension"),
                        Input::new(&self.custom_ext).small(),
                    ))
                    .child(Self::control_row(
                        "ffmpeg",
                        Input::new(&self.custom_args).small(),
                    ))
                    .child(self.check_note())
            })
            .child(Self::control_row(
                rox_i18n::t!("convert-dialog-label-into"),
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
                            .text_xs()
                            .text_color(dest_color)
                            .child(dest),
                    )
                    .child(settings_ui::small_button(
                        rox_i18n::t!("convert-dialog-browse"),
                        icons::FOLDER,
                        false,
                        cx.listener(|this, _, window, cx| this.browse(window, cx)),
                    )),
            ))
            .child(Self::control_row(
                rox_i18n::t!("convert-dialog-label-named"),
                panel::pattern_input(
                    "convert-pattern",
                    &self.pattern,
                    guess::PLACEHOLDERS,
                    vec![rox_i18n::t!("convert-dialog-pattern-help")],
                    None,
                ),
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(div().w(px(84.)).flex_none())
                    .child(
                        div()
                            .id("convert-mirror")
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .cursor_pointer()
                            .child(settings_ui::checkbox(mirroring))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette::text_muted())
                                    .child(rox_i18n::t!("convert-dialog-mirror")),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.set_mirror(!mirroring, window, cx);
                            })),
                    ),
            )
    }

    fn status(&self) -> Option<(SharedString, gpui::Rgba)> {
        if let Some(e) = &self.parse_error {
            return Some((e.clone(), palette::tone_bad()));
        }
        if self.dest.is_none() {
            return Some((
                rox_i18n::t!("convert-dialog-pick-folder"),
                palette::tone_warn(),
            ));
        }
        if !self.format_ready() {
            return Some((
                rox_i18n::t!("convert-dialog-format-not-ready"),
                palette::tone_warn(),
            ));
        }
        if self.converting() == 0 {
            return Some((
                rox_i18n::t!("convert-dialog-nothing-to-convert"),
                palette::tone_warn(),
            ));
        }
        None
    }

    fn span_note(&self) -> Option<SharedString> {
        let spans = self.spans();
        (spans > 0).then(|| rox_i18n::t!("convert-dialog-span-note", count = spans as u64))
    }

    fn footer(&self, ready: bool, cx: &mut Context<Self>) -> Div {
        let hint = match self.status() {
            Some((line, color)) => div()
                .text_xs()
                .text_color(color)
                .child(line)
                .into_any_element(),
            None => kbd_line([
                Seg::Text(rox_i18n::t!("hint-press")),
                Seg::Key(rox_i18n::t!("hint-key-enter")),
                Seg::Text(rox_i18n::t!("hint-to-convert")),
            ])
            .text_xs()
            .into_any_element(),
        };
        window_footer().child(hint).child(
            footer_buttons()
                .child(settings_ui::small_button(
                    rox_i18n::t!("convert-dialog-convert-button"),
                    icons::AUDIO_LINES,
                    !ready,
                    cx.listener(|this, _, window, cx| this.convert(window, cx)),
                ))
                .child(settings_ui::small_button(
                    rox_i18n::t!("settings-common-cancel"),
                    icons::CLOSE,
                    false,
                    cx.listener(|this, _, window, cx| {
                        this.persist_frame(window, cx);
                        window.remove_window();
                    }),
                )),
        )
    }
}

impl Render for ConvertDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = self.converting() > 0 && self.format_ready();
        let rows = self
            .plan
            .iter()
            .zip(&self.tracks)
            .map(|(entry, track)| self.preview_row(entry, track))
            .collect::<Vec<_>>();
        let count = div()
            .text_xs()
            .text_color(palette::text())
            .child(rox_i18n::t!(
                "convert-dialog-will-convert",
                count = self.converting() as u64,
                total = self.tracks.len() as u64
            ))
            .into_any_element();
        let preview = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .when_some(self.span_note(), |preview, note| {
                preview.child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(note),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(
                        div()
                            .id("convert-preview")
                            .size_full()
                            .flex()
                            .flex_col()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .children(rows),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .child(Scrollbar::vertical(&self.scroll)),
                    ),
            );

        div()
            .size_full()
            .flex()
            .flex_col()
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &Convert, window, cx| this.convert(window, cx)))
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
                    .gap(tokens::SPACE_MD)
                    .p(tokens::SPACE_MD)
                    .child(section(
                        rox_i18n::t!("convert-section-output"),
                        None,
                        self.controls(cx),
                    ))
                    .child(
                        section(
                            rox_i18n::t!("convert-section-preview"),
                            Some(count),
                            preview,
                        )
                        .flex_1()
                        .min_h_0(),
                    ),
            )
            .child(self.footer(ready, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_saves_what_the_dialog_changed_and_leaves_the_rest() {
        let opened = ConvertSettings {
            preset: "flac".into(),
            pattern: "%title%".into(),
            ..ConvertSettings::default()
        };
        let run = ConvertSettings {
            destination: Some("/music/out".into()),
            pattern: "%artist%/%title%".into(),
            mirror: true,
            ..opened.clone()
        };

        let mut file = opened.clone();
        file.preset = "mp3-v0".into();
        file.custom_args = "-q:a 5".into();
        file.ffmpeg = "/opt/ffmpeg".into();
        lay_changes(&mut file, &opened, &run);

        assert_eq!(file.destination, run.destination);
        assert_eq!((file.pattern, file.mirror), (run.pattern, true));
        assert_eq!(file.preset, "mp3-v0");
        assert_eq!(file.custom_args, "-q:a 5");
        assert_eq!(file.ffmpeg, "/opt/ffmpeg");
    }
}
