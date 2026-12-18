//! The Icons window: every built-in icon a workspace can redraw, with Replace and Reset.

use std::collections::BTreeMap;

use gpui::{
    AnyElement, App, Bounds, Context, ElementId, Entity, EntityId, Global, ListAlignment,
    ListState, PathPromptOptions, SharedString, Subscription, WeakEntity, Window, WindowHandle,
    div, prelude::*, px, size, svg,
};
use gpui_component::input::{
    Enter, Input, InputEvent, InputState, MoveDown, MoveLeft, MoveRight, MoveUp,
};
use gpui_component::scroll::Scrollbar;
use gpui_component::tooltip::Tooltip;
use gpui_component::{Root, Sizable as _};

use rox_core::settings::icons::{self as icon_rules, Broken, Refusal};
use rox_core::settings::{IconsView, IconsWindowState, Settings};
use rox_design::assets::{builtin_icons, icon_path, icons, replaceable_icons, replacement_path};
use rox_design::{palette, tokens};
use rox_panel_api::panel;
use rox_panel_kit::PlaceholderKey as _;
use rox_panel_kit::ui as settings_ui;

const MIN: gpui::Size<gpui::Pixels> = gpui::Size {
    width: px(420.),
    height: px(360.),
};

const GLYPH: f32 = 16.;
const TILE_GLYPH: f32 = 20.;
const TILE_W: f32 = 112.;

/// An icon button's glyph, inside its padding.
const BUTTON: gpui::Pixels = px(14.);

struct OpenIcons {
    handle: WindowHandle<Root>,
    view: WeakEntity<IconsWindow>,
}

impl Global for OpenIcons {}

/// Opens the window, or raises the one already open. It closes when `parent` goes.
pub(crate) fn open<P: 'static>(parent: &Entity<P>, cx: &mut App) {
    if let Some(open) = cx.try_global::<OpenIcons>()
        && open.view.upgrade().is_some()
    {
        let handle = open.handle;
        if handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return;
        }
    }

    let player =
        rox_panel_api::windows::front_workspace(cx).map(|(_, state)| state.player.entity_id());
    let saved = Settings::load().windows.icons;
    let (width, height) = saved
        .filter(|s| s.width >= f32::from(MIN.width) && s.height >= f32::from(MIN.height))
        .map(|s| (s.width, s.height))
        .unwrap_or((640., 640.));
    let view = saved.map(|s| s.view).unwrap_or_default();
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);

    let parent = parent.clone();
    let built: std::rc::Rc<std::cell::RefCell<Option<WeakEntity<IconsWindow>>>> =
        Default::default();
    let handle = panel::open_child_window(
        cx,
        || rox_i18n::t!("icons-window-title"),
        bounds,
        Some(MIN),
        {
            let built = built.clone();
            move |window, cx| {
                let icons = cx.new(|cx| IconsWindow::new(&parent, player, view, window, cx));
                *built.borrow_mut() = Some(icons.downgrade());
                icons
            }
        },
    );

    let view = built.borrow_mut().take();
    if let Some(view) = view {
        cx.set_global(OpenIcons { handle, view });
    }
}

pub(crate) fn refusal_text(refusal: &Refusal, file: &str) -> SharedString {
    match refusal {
        Refusal::NotReplaceable { name } => {
            rox_i18n::t!(
                "settings-workspace-icons-not-replaceable",
                name = name.as_str()
            )
        }

        Refusal::NotSvg => rox_i18n::t!("settings-workspace-icons-not-svg", file = file),

        Refusal::TooLarge { kib } => rox_i18n::t!(
            "settings-workspace-icons-too-large",
            file = file,
            kib = kib.to_string()
        ),

        Refusal::ReadsFiles => rox_i18n::t!("settings-workspace-icons-embeds-image", file = file),

        Refusal::DoesntParse(_) => {
            rox_i18n::t!("settings-workspace-icons-doesnt-parse", file = file)
        }

        Refusal::Unreadable(reason) => rox_i18n::t!(
            "settings-workspace-icons-unreadable",
            file = file,
            reason = reason.as_str()
        ),

        Refusal::Unsaved(reason) => rox_i18n::t!(
            "settings-workspace-icons-unsaved",
            file = file,
            reason = reason.as_str()
        ),
    }
}

/// A pick just refused says so first. Otherwise a replacement the live look holds that fell back
/// to the built-in says why, in the same words.
fn cell_note(refused: Option<SharedString>, broken: Option<Broken>) -> Option<SharedString> {
    refused.or_else(|| broken.map(|broken| refusal_text(&broken.refusal, &broken.file)))
}

/// Built-in icon names holding `filter`, the replaced ones first.
fn listed<'a>(filter: &str, replaced: &BTreeMap<String, String>) -> (Vec<&'a str>, Vec<&'a str>)
where
    'static: 'a,
{
    let filter = filter.trim().to_lowercase();

    replaceable_icons()
        .filter(|name| filter.is_empty() || name.contains(filter.as_str()))
        .partition(|name| replaced.contains_key(*name))
}

/// One line of the window's list. The list keeps each row's measured height, so a row carries
/// what changes its height and nothing else.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Heading {
        replaced: bool,
    },
    Item {
        name: &'static str,
        replaced: bool,
        noted: bool,
    },
    Tiles {
        names: Vec<&'static str>,
        replaced: bool,
    },
}

impl Row {
    fn names(&self) -> &[&'static str] {
        match self {
            Row::Heading { .. } => &[],
            Row::Item { name, .. } => std::slice::from_ref(name),
            Row::Tiles { names, .. } => names,
        }
    }
}

/// A heading per group, then one row per icon in the list, or `columns` tiles a row in the grid.
fn rows(
    mine: &[&'static str],
    rest: &[&'static str],
    view: IconsView,
    columns: usize,
    noted: impl Fn(&'static str, bool) -> bool,
) -> Vec<Row> {
    let mut rows = Vec::new();

    for (names, replaced) in [(mine, true), (rest, false)] {
        if names.is_empty() {
            continue;
        }

        rows.push(Row::Heading { replaced });
        match view {
            IconsView::List => rows.extend(names.iter().map(|&name| Row::Item {
                name,
                replaced,
                noted: noted(name, replaced),
            })),

            IconsView::Grid => rows.extend(names.chunks(columns.max(1)).map(|names| Row::Tiles {
                names: names.to_vec(),
                replaced,
            })),
        }
    }

    rows
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Up,
    Down,
    Left,
    Right,
}

/// Where an arrow takes the selection. Up and Down keep the column, so in the grid they cross
/// from the replaced group into the built-ins the way the eye does. Left and Right run on through
/// the row ends. Nothing selected, or a name the filter hid, starts at the first icon.
fn stepped(rows: &[Row], at: Option<&str>, step: Step) -> Option<(&'static str, usize)> {
    let placed: Vec<(usize, usize, &'static str)> = rows
        .iter()
        .enumerate()
        .flat_map(|(row, line)| {
            line.names()
                .iter()
                .enumerate()
                .map(move |(column, &name)| (row, column, name))
        })
        .collect();

    let first = placed.first().map(|&(row, _, name)| (name, row))?;
    let Some(from) = at.and_then(|at| placed.iter().position(|&(_, _, name)| name == at)) else {
        return Some(first);
    };
    let (row, column, _) = placed[from];

    let flat = |to: Option<usize>| {
        let (row, _, name) = placed[to.unwrap_or(from).min(placed.len() - 1)];
        Some((name, row))
    };
    let holds = |line: &usize| !rows[*line].names().is_empty();

    let next = match step {
        Step::Left => return flat(from.checked_sub(1)),
        Step::Right => return flat(Some(from + 1)),
        Step::Up => (0..row).rev().find(holds),
        Step::Down => (row + 1..rows.len()).find(holds),
    };

    let Some(next) = next else {
        return flat(None);
    };
    let names = rows[next].names();
    Some((names[column.min(names.len() - 1)], next))
}

fn columns(width: f32) -> usize {
    let gap = f32::from(tokens::SPACE_XS);

    ((width + gap) / (TILE_W + gap)).floor().max(1.) as usize
}

struct IconsWindow {
    player: Option<EntityId>,
    filter: Entity<InputState>,
    view: IconsView,
    /// Why the last file picked for an icon was turned away, by icon name.
    refused: BTreeMap<String, SharedString>,
    picking: bool,
    cursor: Option<&'static str>,
    hovered: Option<&'static str>,
    list: ListState,
    /// Tiles a grid row holds at the window's width.
    columns: usize,
    /// The rows the list was last measured for.
    shown: Vec<Row>,
    _filter_changed: Subscription,
    _parent_gone: Subscription,
}

impl IconsWindow {
    fn new<P: 'static>(
        parent: &Entity<P>,
        player: Option<EntityId>,
        view: IconsView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> IconsWindow {
        rox_panel_api::windows::on_close(window, cx, |window, _| {
            let frame = window.window_bounds().get_bounds();
            Settings::update(move |s| {
                let saved = s
                    .windows
                    .icons
                    .get_or_insert_with(IconsWindowState::default);
                saved.width = frame.size.width.into();
                saved.height = frame.size.height.into();
            });
            true
        });

        // The window belongs to the settings window that opened it and goes with it.
        let handle = window.window_handle();
        let _parent_gone = cx.observe_release(parent, move |_, _, cx| {
            handle
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        });

        let filter = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key(
                "settings-workspace-icons-filter",
                window,
                cx,
            )
        });
        filter.update(cx, |filter, cx| filter.focus(window, cx));
        let _filter_changed = cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });

        IconsWindow {
            player,
            filter,
            view,
            refused: BTreeMap::new(),
            picking: false,
            cursor: None,
            hovered: None,
            // Every row is measured, so the scrollbar holds still while it scrolls.
            list: ListState::new(0, ListAlignment::Top, px(200.)).measure_all(),
            columns: 1,
            shown: Vec::new(),
            _filter_changed,
            _parent_gone,
        }
    }

    fn set_view(&mut self, view: IconsView, cx: &mut Context<Self>) {
        if self.view == view {
            return;
        }

        self.view = view;
        Settings::update(move |s| {
            s.windows
                .icons
                .get_or_insert_with(IconsWindowState::default)
                .view = view;
        });
        cx.notify();
    }

    /// The list keeps each row's measured height, so a row that changed is measured again. A
    /// change in the row count starts the list over from its top.
    fn measure(&mut self, rows: Vec<Row>) {
        if self.shown == rows {
            return;
        }

        if self.shown.len() == rows.len() {
            for (ix, _) in self
                .shown
                .iter()
                .zip(&rows)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
            {
                self.list.splice(ix..ix + 1, 1);
            }
        } else {
            self.list.reset(rows.len());
        }

        self.shown = rows;
    }

    fn step(&mut self, step: Step, cx: &mut Context<Self>) {
        let Some((name, row)) = stepped(&self.shown, self.cursor, step) else {
            return;
        };

        self.cursor = Some(name);
        self.list.scroll_to_reveal_item(row);
        cx.notify();
    }

    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self
            .cursor
            .filter(|at| self.shown.iter().any(|row| row.names().contains(at)));

        if let Some(name) = shown {
            self.replace_icon(name, window, cx);
        }
    }

    fn select(&mut self, name: &'static str, cx: &mut Context<Self>) {
        if self.cursor != Some(name) {
            self.cursor = Some(name);
            cx.notify();
        }
    }

    fn note(&self, name: &'static str, replaced: bool) -> Option<SharedString> {
        cell_note(
            self.refused.get(name).cloned(),
            replaced
                .then(|| crate::workspace_icons::broken(name))
                .flatten(),
        )
    }

    fn row(&self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        match row {
            Row::Heading { replaced } => div()
                .pt(tokens::SPACE_SM)
                .pb(tokens::SPACE_XS)
                .text_xs()
                .text_color(palette::text_muted())
                .child(if *replaced {
                    rox_i18n::t!("settings-workspace-icons-replaced")
                } else {
                    rox_i18n::t!("settings-common-built-in")
                })
                .into_any_element(),

            Row::Item { name, replaced, .. } => self.item(name, *replaced, cx),

            // A short last row keeps its tiles the width of the rows above it.
            Row::Tiles { names, replaced } => div()
                .flex()
                .flex_row()
                .items_start()
                .gap(tokens::SPACE_XS)
                .pb(tokens::SPACE_XS)
                .children(names.iter().map(|name| self.tile(name, *replaced, cx)))
                .children(
                    (names.len()..self.columns)
                        .map(|_| div().flex_1().min_w_0().into_any_element()),
                )
                .into_any_element(),
        }
    }

    fn buttons(&self, name: &'static str, replaced: bool, cx: &mut Context<Self>) -> gpui::Div {
        let replace = settings_ui::small_button(
            rox_i18n::t!("settings-workspace-icons-replace"),
            icons::UPLOAD,
            self.picking,
            cx.listener(move |this, _, window, cx| this.replace_icon(name, window, cx)),
        )
        .keyed(SharedString::from(format!("icon-replace-{name}")));

        let reset = replaced.then(|| {
            settings_ui::small_button(
                rox_i18n::t!("settings-workspace-icons-reset"),
                icons::SEEK_BACK,
                false,
                cx.listener(move |this, _, _, cx| this.reset_icon(name, cx)),
            )
            .keyed(SharedString::from(format!("icon-reset-{name}")))
        });

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(replace)
            .children(reset)
    }

    fn glyphs(name: &'static str, replaced: bool, glyph: f32) -> gpui::Div {
        let draw = |path: SharedString| {
            svg()
                .path(path)
                .size(px(glyph))
                .flex_none()
                .text_color(palette::text_bright())
        };

        // The left glyph is the original, whatever the look replaced.
        let original = builtin_icons(draw(icon_path(name).into()));
        let replacement = replacement_path(name)
            .filter(|_| replaced)
            .map(|path| draw(path).into_any_element());

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(original)
            .children(replacement)
    }

    fn item(&self, name: &'static str, replaced: bool, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.cursor == Some(name);
        let note = self.note(name, replaced);

        div()
            .id(ElementId::Name(format!("icon-row:{name}").into()))
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .border_b_1()
            .border_color(palette::border())
            .when(selected, |row| {
                row.bg(palette::alpha(palette::accent(), 0x22))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.select(name, cx)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(
                        div()
                            .w(px(GLYPH * 2.) + tokens::SPACE_SM)
                            .flex_none()
                            .child(Self::glyphs(name, replaced, GLYPH)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(self.buttons(name, replaced, cx)),
            )
            .children(note.map(|why| div().text_xs().text_color(palette::tone_bad()).child(why)))
            .into_any_element()
    }

    fn tile(&self, name: &'static str, replaced: bool, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.cursor == Some(name);
        let note = self.note(name, replaced);

        // A screen of tiles is most of the 195, so only the tile under the pointer or the
        // selection builds its buttons. The row keeps its height either way.
        let row = div()
            .h(BUTTON + tokens::SPACE_XS * 2.)
            .flex()
            .flex_row()
            .justify_center()
            .gap(tokens::SPACE_XS);
        let buttons = if selected || self.hovered == Some(name) {
            self.tile_buttons(row, name, replaced, cx)
        } else {
            row
        };

        div()
            .id(ElementId::Name(format!("icon-tile:{name}").into()))
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(tokens::SPACE_XS)
            .p(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .border_1()
            .border_color(if note.is_some() {
                palette::tone_bad()
            } else if selected {
                palette::accent()
            } else {
                gpui::rgba(0)
            })
            .bg(if selected {
                palette::alpha(palette::accent(), 0x22)
            } else {
                palette::bg_control()
            })
            .on_hover(
                cx.listener(move |this, hovered: &bool, _, cx| this.hover(name, *hovered, cx)),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.select(name, cx)))
            .child(
                div()
                    .h(px(TILE_GLYPH + 8.))
                    .flex()
                    .items_center()
                    .child(Self::glyphs(name, replaced, TILE_GLYPH)),
            )
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(name),
            )
            .child(buttons)
            .when_some(note, |tile, why| {
                tile.tooltip(move |window, cx| Tooltip::new(why.clone()).build(window, cx))
            })
            .into_any_element()
    }

    fn hover(&mut self, name: &'static str, hovered: bool, cx: &mut Context<Self>) {
        let was = self.hovered;

        if hovered {
            self.hovered = Some(name);
        } else if self.hovered == Some(name) {
            self.hovered = None;
        }

        if self.hovered != was {
            cx.notify();
        }
    }

    fn tile_buttons(
        &self,
        row: gpui::Div,
        name: &'static str,
        replaced: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let replace = settings_ui::icon_button(
            icons::UPLOAD,
            self.picking,
            cx.listener(move |this, _, window, cx| this.replace_icon(name, window, cx)),
        )
        .keyed(SharedString::from(format!("icon-replace-{name}")));
        let reset = replaced.then(|| {
            settings_ui::icon_button(
                icons::SEEK_BACK,
                false,
                cx.listener(move |this, _, _, cx| this.reset_icon(name, cx)),
            )
            .keyed(SharedString::from(format!("icon-reset-{name}")))
        });
        let tip = |id: &str, tip: SharedString, button: AnyElement| {
            div()
                .id(SharedString::from(format!("{id}-{name}")))
                .child(button)
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        };

        row.child(tip(
            "icon-replace-tip",
            rox_i18n::t!("settings-workspace-icons-replace"),
            replace.into_any_element(),
        ))
        .children(reset.map(|reset| {
            tip(
                "icon-reset-tip",
                rox_i18n::t!("settings-workspace-icons-reset"),
                reset.into_any_element(),
            )
        }))
    }

    fn replace_icon(&mut self, name: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking {
            return;
        }
        self.picking = true;
        self.cursor = Some(name);
        cx.notify();

        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "icons window: replace an icon",
            PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            },
        );

        cx.spawn_in(window, async move |this, cx| {
            let path = match rx.await {
                Ok(Ok(Some(mut paths))) => paths.pop(),
                _ => None,
            };

            let read = match path.clone() {
                Some(path) => Some(
                    cx.background_executor()
                        .spawn(async move { icon_rules::read_svg(&path) })
                        .await,
                ),
                None => None,
            };

            this.update(cx, |this, cx| {
                this.picking = false;

                if let (Some(path), Some(read)) = (path, read) {
                    let file = path
                        .file_name()
                        .map(|file| file.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string());

                    match read.and_then(|bytes| icon_rules::replace(name, &file, &bytes)) {
                        Ok(()) => {
                            this.refused.remove(name);
                            crate::workspace_icons::show(&Settings::load().look.bundle.icons, cx);
                        }

                        Err(refusal) => {
                            log::warn!("workspace icons: {name}: {}", refusal.describe(&file));
                            this.refused
                                .insert(name.to_string(), refusal_text(&refusal, &file));
                        }
                    }
                }

                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn reset_icon(&mut self, name: &'static str, cx: &mut Context<Self>) {
        self.refused.remove(name);

        if icon_rules::reset(name) {
            crate::workspace_icons::show(&Settings::load().look.bundle.icons, cx);
        }
        cx.notify();
    }

    fn header(&self, cx: &mut Context<Self>) -> gpui::Div {
        let hint = |text: SharedString| {
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(text)
        };

        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(tokens::SPACE_XS)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .border_b_1()
            .border_color(palette::border())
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
                            .child(Input::new(&self.filter).small().cleanable(true)),
                    )
                    .child(panel::choices_icons(
                        &[
                            (icons::ROWS_3, IconsView::List),
                            (icons::LAYOUT_GRID, IconsView::Grid),
                        ],
                        self.view,
                        |this: &mut Self, view, cx| this.set_view(view, cx),
                        cx,
                    )),
            )
            .child(hint(rox_i18n::t!("settings-workspace-icons-hint")))
            .when(!rox_design::assets::workspace_icons(), |header| {
                header.child(hint(rox_i18n::t!("settings-workspace-icons-off")))
            })
    }

    /// The grid has no room under a tile, so the selected icon's note reads here.
    fn footer(&self) -> Option<gpui::Div> {
        let name = self.cursor.filter(|_| self.view == IconsView::Grid)?;
        let replaced = self.shown.iter().any(
            |row| matches!(row, Row::Tiles { names, replaced: true } if names.contains(&name)),
        );
        let why = self.note(name, replaced)?;

        Some(
            div()
                .flex_none()
                .px(tokens::SPACE_MD)
                .py(tokens::SPACE_SM)
                .border_t_1()
                .border_color(palette::border())
                .text_xs()
                .text_color(palette::tone_bad())
                .child(format!("{name}: {why}")),
        )
    }
}

impl Render for IconsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::integrations::frames::frame_begins(window, cx);

        let replaced = Settings::load().look.bundle.icons;
        let filter = self.filter.read(cx).value().to_string();
        let (mine, rest) = listed(&filter, &replaced);

        let width = window.viewport_size().width - tokens::SPACE_MD * 2.;
        self.columns = columns(f32::from(width));
        let rows = rows(&mine, &rest, self.view, self.columns, |name, replaced| {
            self.refused.contains_key(name)
                || (replaced && crate::workspace_icons::broken(name).is_some())
        });
        self.measure(rows);

        let player = self.player.unwrap_or_else(|| cx.entity().entity_id());
        palette::note_focus(player, window.is_window_active(), cx);

        // Built inside the closure, or it reads the palette before the tint.
        panel::window_body(player, || {
            let header = self.header(cx);

            let body = if self.shown.is_empty() {
                div()
                    .flex_1()
                    .min_h_0()
                    .p(tokens::SPACE_MD)
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("settings-workspace-icons-none"))
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(
                        gpui::list(
                            self.list.clone(),
                            cx.processor(|this, ix: usize, _, cx| {
                                let row = match this.shown.get(ix).cloned() {
                                    Some(row) => this.row(&row, cx),
                                    None => div().into_any_element(),
                                };

                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .px(tokens::SPACE_MD)
                                    .child(row)
                                    .into_any_element()
                            }),
                        )
                        .size_full(),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .child(Scrollbar::vertical(&self.list)),
                    )
                    .into_any_element()
            };

            // The filter only wires arrows on a multi-line box, so take them on the way down,
            // as the Milkdrop picker does. Left and Right move through the grid's tiles.
            let grid = self.view == IconsView::Grid;
            div()
                .size_full()
                .flex()
                .flex_col()
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.step(Step::Up, cx)))
                .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.step(Step::Down, cx)))
                .when(grid, |body| {
                    body.capture_action(
                        cx.listener(|this, _: &MoveLeft, _, cx| this.step(Step::Left, cx)),
                    )
                    .capture_action(
                        cx.listener(|this, _: &MoveRight, _, cx| this.step(Step::Right, cx)),
                    )
                })
                .capture_action(cx.listener(|this, _: &Enter, window, cx| this.enter(window, cx)))
                .child(header)
                .child(body)
                .children(self.footer())
                .into_any_element()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &'static str, replaced: bool) -> Row {
        Row::Item {
            name,
            replaced,
            noted: false,
        }
    }

    #[test]
    fn the_replaced_icons_list_first_and_the_filter_narrows_both() {
        let replaced = BTreeMap::from([
            ("play".to_string(), "disc".to_string()),
            ("pause".to_string(), "diamond".to_string()),
        ]);

        let (mine, rest) = listed("", &replaced);
        assert_eq!(mine, ["pause", "play"]);
        assert_eq!(mine.len() + rest.len(), icon_rules::max());

        let (mine, rest) = listed("  PLAY ", &replaced);
        assert_eq!(mine, ["play"]);
        assert!(rest.iter().all(|name| name.contains("play")));
        assert!(!rest.contains(&"play"));

        let (mine, rest) = listed("no-such-icon", &replaced);
        assert!(mine.is_empty() && rest.is_empty());
    }

    #[test]
    fn the_list_heads_each_group_and_gives_each_icon_a_row() {
        let rows = rows(
            &["pause", "play"],
            &["a", "b"],
            IconsView::List,
            4,
            |name, _| name == "b",
        );

        assert_eq!(
            rows,
            [
                Row::Heading { replaced: true },
                item("pause", true),
                item("play", true),
                Row::Heading { replaced: false },
                item("a", false),
                Row::Item {
                    name: "b",
                    replaced: false,
                    noted: true,
                },
            ]
        );
        assert!(rows_of(&[], &[], IconsView::List).is_empty());
    }

    fn rows_of(mine: &[&'static str], rest: &[&'static str], view: IconsView) -> Vec<Row> {
        rows(mine, rest, view, 2, |_, _| false)
    }

    #[test]
    fn the_grid_heads_each_group_and_fills_rows_to_the_width() {
        assert_eq!(
            rows_of(
                &["pause", "play"],
                &["a", "b", "c", "d", "e"],
                IconsView::Grid
            ),
            [
                Row::Heading { replaced: true },
                Row::Tiles {
                    names: vec!["pause", "play"],
                    replaced: true,
                },
                Row::Heading { replaced: false },
                Row::Tiles {
                    names: vec!["a", "b"],
                    replaced: false,
                },
                Row::Tiles {
                    names: vec!["c", "d"],
                    replaced: false,
                },
                Row::Tiles {
                    names: vec!["e"],
                    replaced: false,
                },
            ]
        );
        assert!(rows_of(&[], &[], IconsView::Grid).is_empty());
    }

    #[test]
    fn tiles_fit_the_width_and_never_drop_below_one() {
        assert_eq!(columns(0.), 1);
        assert_eq!(columns(TILE_W), 1);
        assert_eq!(columns(TILE_W * 3. + f32::from(tokens::SPACE_XS) * 2.), 3);
    }

    #[test]
    fn arrows_walk_the_list_one_row_at_a_time() {
        let rows = rows_of(&["pause"], &["a", "b"], IconsView::List);

        assert_eq!(stepped(&rows, None, Step::Down), Some(("pause", 1)));
        assert_eq!(stepped(&rows, Some("pause"), Step::Down), Some(("a", 3)));
        assert_eq!(stepped(&rows, Some("a"), Step::Up), Some(("pause", 1)));
        assert_eq!(stepped(&rows, Some("pause"), Step::Up), Some(("pause", 1)));
        assert_eq!(stepped(&rows, Some("b"), Step::Down), Some(("b", 4)));
        assert_eq!(
            stepped(&rows, Some("hidden"), Step::Down),
            Some(("pause", 1)),
            "a name the filter hid starts over"
        );
        assert_eq!(stepped(&[], None, Step::Down), None);
    }

    #[test]
    fn arrows_in_the_grid_keep_the_column_and_run_through_row_ends() {
        let rows = rows(
            &["pause"],
            &["a", "b", "c", "d", "e"],
            IconsView::Grid,
            3,
            |_, _| false,
        );
        // 0 Replaced, 1 [pause], 2 Built-in, 3 [a b c], 4 [d e]

        assert_eq!(stepped(&rows, Some("c"), Step::Down), Some(("e", 4)));
        assert_eq!(stepped(&rows, Some("e"), Step::Up), Some(("b", 3)));
        assert_eq!(stepped(&rows, Some("b"), Step::Up), Some(("pause", 1)));
        assert_eq!(stepped(&rows, Some("pause"), Step::Down), Some(("a", 3)));
        assert_eq!(stepped(&rows, Some("c"), Step::Right), Some(("d", 4)));
        assert_eq!(stepped(&rows, Some("a"), Step::Left), Some(("pause", 1)));
        assert_eq!(stepped(&rows, Some("e"), Step::Right), Some(("e", 4)));
        assert_eq!(stepped(&rows, Some("e"), Step::Down), Some(("e", 4)));
    }

    #[test]
    fn a_broken_replacement_says_why_unless_a_pick_was_just_refused() {
        let broken = Broken {
            name: "menu".to_string(),
            file: "menu-shape.svg".to_string(),
            refusal: Refusal::DoesntParse("unexpected end of stream".to_string()),
        };
        let picked: SharedString = "picked.svg isn't an .svg file".into();

        assert_eq!(cell_note(None, None), None);
        assert_eq!(
            cell_note(None, Some(broken.clone())),
            Some(refusal_text(&broken.refusal, "menu-shape.svg")),
            "the same words a refused pick gets"
        );
        assert_eq!(cell_note(Some(picked.clone()), Some(broken)), Some(picked));
    }

    #[test]
    fn every_refusal_and_the_window_read_in_every_language() {
        let refusals = [
            Refusal::NotReplaceable {
                name: "triangle-alert".to_string(),
            },
            Refusal::NotSvg,
            Refusal::TooLarge { kib: 64 },
            Refusal::ReadsFiles,
            Refusal::DoesntParse("unexpected end of stream".to_string()),
            Refusal::Unreadable("permission denied".to_string()),
            Refusal::Unsaved("disk full".to_string()),
        ];

        for locale in rox_i18n::LOCALES.iter().map(|locale| locale.id) {
            rox_i18n::pin_thread_locale(locale);
            for refusal in &refusals {
                let text = refusal_text(refusal, "shape.svg");
                assert!(
                    !text.contains("settings-workspace-icons"),
                    "{locale}: {text}"
                );
            }

            for key in ["icons-window-title", "settings-workspace-icons-edit"] {
                let text = rox_i18n::t!(key);
                assert!(!text.contains(key), "{locale}: {text}");
            }
        }
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    }
}
