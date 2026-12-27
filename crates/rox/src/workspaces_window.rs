//! Browse Workspaces: every workspace rox has, shipped and saved, as a preview tile. A tile
//! applies its workspace through the same card the Workspace menu shows, and a saved one can be
//! exported or deleted from here.
//!
//! Everything it asks is drawn in this window. Wayland doesn't let rox raise the main one, so a
//! dialog opened there can sit hidden behind this.

use std::collections::HashMap;
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, FocusHandle, Focusable as _, Global,
    KeyDownEvent, PathPromptOptions, Pixels, ScrollHandle, SharedString, Subscription, WeakEntity,
    Window, WindowHandle, canvas, div, prelude::*, px, rems, size, svg,
};
use gpui_component::Root;
use gpui_component::Sizable as _;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::{Scrollbar, ScrollbarShow};
use gpui_component::tooltip::Tooltip;

use rox_core::settings::{Settings, app_font};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel::{self, AppState};
use rox_panel_kit::PlaceholderKey as _;
use rox_panel_kit::plate;
use rox_panel_kit::ui::{SECTION_GAP, dialog_button, dialog_card, icon_button, small_button};
use rox_services::backdrop::WindowBackdrop;

use crate::workspace::{ApplyShaders, ShaderNotice, with_front_workspace};
use crate::workspaces::ApplyCard;

pub(crate) mod hover;
mod pictures;
pub(crate) mod tile;

use pictures::{Shot, TilePictures};

struct OpenWorkspaces(WindowHandle<Root>);

impl Global for OpenWorkspaces {}

pub(crate) fn open(state: AppState, cx: &mut App) {
    if let Some(open) = cx.try_global::<OpenWorkspaces>() {
        let handle = open.0;
        if handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return;
        }
    }

    let bounds = Bounds::centered(None, size(px(1280.), px(760.)), cx);
    let handle = panel::open_child_window(
        cx,
        || rox_i18n::t!("workspaces-window-title"),
        bounds,
        Some(size(px(640.), px(420.))),
        move |window, cx| cx.new(|cx| WorkspacesWindow::new(state, window, cx)),
    );
    cx.set_global(OpenWorkspaces(handle));
}

struct Shown(WeakEntity<WorkspacesWindow>);

impl Global for Shown {}

/// A saved workspace was written or replaced, by rox or by hand.
pub(crate) fn changed(cx: &mut App) {
    let shown = cx.try_global::<Shown>().and_then(|shown| shown.0.upgrade());
    if let Some(shown) = shown {
        shown.update(cx, |this, cx| this.reload(cx));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shelf {
    All,
    BuiltIn,
    Saved,
}

const SHELVES: [Shelf; 3] = [Shelf::All, Shelf::BuiltIn, Shelf::Saved];

impl Shelf {
    fn title(self) -> SharedString {
        match self {
            Shelf::All => rox_i18n::t!("workspaces-window-shelf-all"),
            Shelf::BuiltIn => rox_i18n::t!("workspaces-window-shelf-built-in"),
            Shelf::Saved => rox_i18n::t!("workspaces-window-shelf-saved"),
        }
    }

    fn holds(self, row: &Row) -> bool {
        match self {
            Shelf::All => true,
            Shelf::BuiltIn => row.builtin,
            Shelf::Saved => !row.builtin,
        }
    }
}

/// Where a tile's picture comes from.
enum Pictures {
    /// Embedded pictures of a shipped workspace.
    Shipped {
        dark: Option<SharedString>,
        light: Option<SharedString>,
    },
    /// The pictures a saved archive carries.
    Archive(crate::previews::Set),
    None,
}

struct Row {
    name: String,
    title: SharedString,
    author: Option<SharedString>,
    builtin: bool,
    /// The archive's size and time, so an edited one is read again.
    stamp: Option<(u64, std::time::SystemTime)>,
    pictures: Pictures,
}

struct WorkspacesWindow {
    state: AppState,
    backdrop: WindowBackdrop,
    rows: Vec<Row>,
    /// The workspace the look was last applied from.
    live: String,
    shelf: Shelf,
    find: Entity<InputState>,
    hovered: Option<String>,
    hovers: hover::Hovers,
    deleting: Option<String>,
    card: Option<Card>,
    _naming: Option<Subscription>,
    focus: FocusHandle,
    pictures: Entity<TilePictures>,
    tiles_width: f32,
    scroll: ScrollHandle,
    _subs: Vec<Subscription>,
}

/// What the window is asking, over everything else in it.
enum Card {
    /// The card the Workspace menu shows before a workspace replaces the look.
    Apply {
        card: Box<ApplyCard>,
        imported: bool,
    },
    Save(Entity<InputState>),
    Overwrite(String),
    Export(Box<crate::workspace_export::Form>, Exported),
}

/// Which copy an export takes.
#[derive(Clone, Copy, PartialEq)]
enum Exported {
    /// The workspace of a tile, as it was last saved.
    Stored,
    /// The look on screen, with whatever changed since it was last saved.
    Running,
}

fn stamp_of(path: &std::path::Path) -> Option<(u64, std::time::SystemTime)> {
    let meta = std::fs::metadata(path).ok()?;

    Some((meta.len(), meta.modified().ok()?))
}

impl WorkspacesWindow {
    fn new(state: AppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let find = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key(
                "workspaces-window-find-placeholder",
                window,
                cx,
            )
        });

        let pictures = cx.new(TilePictures::new);

        let _subs = vec![
            cx.observe(&pictures, |_, _, cx| cx.notify()),
            cx.observe(&state.now_art, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &find,
                window,
                |this: &mut Self, _, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.scroll.set_offset(gpui::point(px(0.), px(0.)));
                        cx.notify();
                    }
                },
            ),
            // A delete made elsewhere tells nobody, so coming back reads the list again.
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.reload(cx);
                }
            }),
        ];

        cx.set_global(Shown(cx.entity().downgrade()));

        let mut this = WorkspacesWindow {
            state,
            backdrop: WindowBackdrop::default(),
            rows: Vec::new(),
            live: String::new(),
            shelf: Shelf::All,
            find,
            hovered: None,
            hovers: hover::Hovers::default(),
            deleting: None,
            card: None,
            _naming: None,
            focus: cx.focus_handle(),
            pictures,
            tiles_width: 900.,
            scroll: ScrollHandle::new(),
            _subs,
        };
        this.reload(cx);

        this
    }

    /// Reads the list again. A saved workspace whose archive hasn't changed keeps what was read
    /// from it.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let mut kept: HashMap<String, Row> = std::mem::take(&mut self.rows)
            .into_iter()
            .map(|row| (row.name.clone(), row))
            .collect();

        self.rows = crate::workspaces::all()
            .into_iter()
            .map(|entry| {
                let stamp = entry.path.as_deref().and_then(stamp_of);
                match kept.remove(&entry.name) {
                    Some(row) if row.builtin == entry.builtin && row.stamp == stamp => Row {
                        // The title follows the language.
                        title: entry.title,
                        ..row
                    },
                    _ => read_row(entry, stamp),
                }
            })
            .collect();

        self.live = Settings::load().look.bundle.name;
        if let Some(name) = &self.deleting
            && !self.rows.iter().any(|row| row.name == *name)
        {
            self.deleting = None;
        }

        cx.notify();
    }

    fn set_shelf(&mut self, shelf: Shelf, cx: &mut Context<Self>) {
        if shelf == self.shelf {
            return;
        }

        self.shelf = shelf;
        self.scroll.set_offset(gpui::point(px(0.), px(0.)));
        cx.notify();
    }

    fn shown(&self, cx: &App) -> Vec<usize> {
        let typed = self.find.read(cx).value().trim().to_lowercase();

        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| self.shelf.holds(row))
            .filter(|(_, row)| {
                typed.is_empty()
                    || row.title.to_lowercase().contains(&typed)
                    || row.name.to_lowercase().contains(&typed)
                    || row
                        .author
                        .as_ref()
                        .is_some_and(|author| author.to_lowercase().contains(&typed))
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// The picture for a tile, which starts making it the first time it is asked for.
    fn picture(&self, row: usize, cx: &mut Context<Self>) -> Shot {
        match &self.rows[row].pictures {
            Pictures::Shipped { dark, light } => {
                let path = match palette::mode() {
                    palette::Mode::Dark => dark.as_ref().or(light.as_ref()),
                    palette::Mode::Light => light.as_ref().or(dark.as_ref()),
                };
                let Some(path) = path.cloned() else {
                    return Shot::Failed;
                };

                let read = {
                    let path = path.clone();
                    move || {
                        rox_design::assets::workspace_preview_bytes(&path)
                            .map(|bytes| bytes.into_owned())
                            .ok_or_else(|| format!("{path} isn't in the binary"))
                    }
                };
                self.pictures
                    .update(cx, |pictures, cx| pictures.get(path, read, cx))
            }

            Pictures::Archive(set) => {
                let set = set.clone();
                let index = set.first();
                let key = SharedString::from(format!("{}:{index}", set.key()));

                self.pictures.update(cx, |pictures, cx| {
                    pictures.get(key, move || set.read(index), cx)
                })
            }

            Pictures::None => Shot::Failed,
        }
    }

    fn ask(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.card = Some(Card::Apply {
            card: Box::new(ApplyCard::for_name(name)),
            imported: false,
        });
        self.hovered = None;
        window.focus(&self.focus);
        cx.notify();
    }

    fn close_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.card = None;
        self._naming = None;
        window.focus(&self.focus);
        cx.notify();
    }

    /// `shaders` is the one click here that may write the approved list.
    fn apply(&mut self, shaders: ApplyShaders, cx: &mut Context<Self>) {
        let Some(Card::Apply { card, .. }) = self.card.take() else {
            return;
        };
        if shaders == ApplyShaders::Wear {
            card.approve_shaders();
        }

        let name = card.name.clone();
        self.live = name.clone();
        with_front_workspace(cx, move |ws, window, cx| {
            ws.apply_workspace(&name, shaders, ShaderNotice::Told, window, cx);
        });
        cx.notify();
    }

    fn name_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key(
                "workspace-dialog-workspace-name-placeholder",
                window,
                cx,
            )
        });
        self._naming =
            Some(
                cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        this.commit_save(window, cx);
                    }
                }),
            );

        window.focus(&input.focus_handle(cx));
        self.card = Some(Card::Save(input));
        self.hovered = None;
        cx.notify();
    }

    fn commit_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Card::Save(input)) = &self.card else {
            return;
        };
        let name = input.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }

        if crate::workspaces::path_for(&name).exists() {
            self.card = Some(Card::Overwrite(name));
            self._naming = None;
            window.focus(&self.focus);
            cx.notify();
            return;
        }

        save_front(name, cx);
        self.close_card(window, cx);
    }

    fn overwrite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Card::Overwrite(name)) = self.card.take() {
            save_front(name, cx);
        }
        self.close_card(window, cx);
    }

    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "workspaces window: import workspace",
            PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            },
        );

        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.pop() else {
                return;
            };

            let imported = crate::workspaces::import_file(&path);
            this.update_in(cx, |this, window, cx| {
                let bundle = match imported {
                    Ok(bundle) => bundle,
                    Err(e) => {
                        log::warn!("workspace: importing {}: {e}", path.display());
                        let file = path
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        rox_panel_api::toast::Toast::new(panel::Tone::Bad, e)
                            .title(rox_i18n::t!(
                                "settings-workspace-import-failed",
                                file = file
                            ))
                            .show(window, cx);
                        return;
                    }
                };

                this.card = Some(Card::Apply {
                    card: Box::new(ApplyCard::of(&bundle)),
                    imported: true,
                });
                window.focus(&this.focus);
                this.reload(cx);
            })
            .ok();
        })
        .detach();
    }

    fn delete(&mut self, name: &str, cx: &mut Context<Self>) {
        let removed = crate::workspaces::remove(name);
        crate::addons::forget(&removed, cx);

        self.deleting = None;
        self.reload(cx);
    }

    /// No screenshots here: this window covers the one they'd show.
    fn export(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((bundle, _)) = crate::workspaces::resolve_with_origin(name) else {
            return;
        };

        let form = crate::workspace_export::Form::new(&bundle, false, window, cx);
        self.card = Some(Card::Export(Box::new(form), Exported::Stored));
        self.hovered = None;
        cx.notify();
    }

    fn export_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = Settings::load();
        let bundle = crate::workspaces::snapshot(&settings.look.bundle.name, &settings);

        let form = crate::workspace_export::Form::new(&bundle, false, window, cx);
        self.card = Some(Card::Export(Box::new(form), Exported::Running));
        self.hovered = None;
        cx.notify();
    }

    fn export_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Card::Export(form, _)) = self.card.as_mut()
            && !form.ready(window, cx)
        {
            cx.notify();
            return;
        }

        let Some(Card::Export(form, exported)) = self.card.take() else {
            return;
        };
        self.close_card(window, cx);

        if exported == Exported::Running {
            export_front(
                form.name.clone(),
                form.details(cx),
                window.window_handle(),
                cx,
            );
            return;
        }

        let Some((_, origin)) = crate::workspaces::resolve_with_origin(&form.name) else {
            return;
        };
        crate::workspace_export::start(
            &form.name,
            crate::workspace_export::Source::Stored(origin),
            form.details(cx),
            None,
            "workspaces window",
            window.window_handle(),
            cx,
        );
    }
}

/// Saves the front window's look as `name`. Its dock is flushed first: panel config only reaches
/// the settings file on the next dump.
fn save_front(name: String, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| {
        ws.persist(window, cx);
        crate::workspaces::save_live(&name, cx);
    });
}

/// Exports the front window's look, flushed first for the reason `save_front` gives.
fn export_front(
    name: String,
    details: crate::workspace_export::Details,
    toast_on: gpui::AnyWindowHandle,
    cx: &mut App,
) {
    with_front_workspace(cx, move |ws, window, cx| {
        ws.persist(window, cx);
        let bundle = crate::workspaces::snapshot(&name, &Settings::load());

        crate::workspace_export::start(
            &name,
            crate::workspace_export::Source::Running(Box::new(bundle)),
            details,
            None,
            "workspaces window",
            toast_on,
            cx,
        );
    });
}

fn read_row(entry: crate::workspaces::Entry, stamp: Option<(u64, std::time::SystemTime)>) -> Row {
    let (author, pictures) = if entry.builtin {
        (
            entry.author,
            Pictures::Shipped {
                dark: entry.preview_dark,
                light: entry.preview_light,
            },
        )
    } else {
        let author = crate::workspaces::resolve(&entry.name)
            .map(|bundle| bundle.meta.author.trim().to_string())
            .filter(|author| !author.is_empty());
        let pictures =
            crate::previews::Set::of_workspace(&rox_core::settings::workspaces_dir(), &entry.name)
                .map_or(Pictures::None, Pictures::Archive);

        (author, pictures)
    };

    Row {
        author: author.map(|author| {
            rox_package::text::plain(&author, rox_package::text::NAME_MAX, false).into()
        }),
        name: entry.name,
        title: entry.title,
        builtin: entry.builtin,
        stamp,
        pictures,
    }
}

fn line(text: impl Into<SharedString>) -> Div {
    div().text_color(palette::text_muted()).child(text.into())
}

const FLOOD_WIDTH: f32 = 200.;

const LOGO_SIZE: f32 = 88.;

const SCROLL_LANE: f32 = 16.0;

const FIND_WIDTH: Pixels = px(240.);

/// The name prompt and the overwrite question, as wide as the main window draws them.
const NAME_CARD_WIDTH: f32 = 320.;

impl WorkspacesWindow {
    /// The shelves listed down the flood with how many each holds, the one showing inverted.
    fn shelf_nav(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(SHELVES.iter().enumerate().map(|(i, shelf)| {
                let shelf = *shelf;
                let here = shelf == self.shelf;
                let held = self.rows.iter().filter(|row| shelf.holds(row)).count();

                plate::mono_label()
                    .flex()
                    .flex_row()
                    .gap(tokens::SPACE_SM)
                    .px(tokens::SPACE_XS)
                    .py(px(2.))
                    .cursor_pointer()
                    .map(|d| {
                        if here {
                            d.bg(palette::text_on_accent())
                                .text_color(palette::accent())
                        } else {
                            d.text_color(palette::text_on_accent())
                                .hover(|d| d.bg(palette::alpha(palette::text_on_accent(), 0x24)))
                        }
                    })
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _, _, cx| this.set_shelf(shelf, cx)),
                    )
                    .child(div().flex_none().child(plate::number(i)))
                    .child(div().flex_1().min_w_0().child(shelf.title()))
                    .child(div().flex_none().child(held.to_string()))
            }))
    }

    /// Export, and Delete on a saved one, over the corner of a hovered tile.
    fn tile_controls(&self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let tipped = |id: String, tip: SharedString, button: AnyElement| {
            div()
                .id(SharedString::from(id))
                .child(button)
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        };

        let export = {
            let name = row.name.clone();
            icon_button(
                icons::UPLOAD,
                false,
                cx.listener(move |this, _, window, cx| this.export(&name, window, cx)),
            )
            .keyed(SharedString::from(format!("workspace-export:{}", row.name)))
        };
        let delete = (!row.builtin).then(|| {
            let name = row.name.clone();
            icon_button(
                icons::TRASH,
                false,
                cx.listener(move |this, _, _, cx| {
                    this.deleting = Some(name.clone());
                    cx.notify();
                }),
            )
            .keyed(SharedString::from(format!("workspace-delete:{}", row.name)))
        });

        div()
            .flex()
            .flex_row()
            .gap(px(2.))
            .p(px(2.))
            .bg(palette::bg_menu())
            .border_1()
            .border_color(palette::border())
            .child(tipped(
                format!("workspace-export-tip:{}", row.name),
                rox_i18n::t!("workspaces-window-export"),
                export.into_any_element(),
            ))
            .children(delete.map(|delete| {
                tipped(
                    format!("workspace-delete-tip:{}", row.name),
                    rox_i18n::t!("workspaces-window-delete"),
                    delete.into_any_element(),
                )
            }))
            .into_any_element()
    }

    /// Asked under the tile, in place of its caption.
    fn delete_ask(&self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let name = row.name.clone();

        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(palette::text_bright())
                    .child(rox_i18n::t!(
                        "workspaces-window-delete-ask",
                        name = row.title.to_string()
                    )),
            )
            .child(
                small_button(
                    rox_i18n::t!("workspaces-window-delete"),
                    icons::TRASH,
                    false,
                    cx.listener(move |this, _, _, cx| this.delete(&name, cx)),
                )
                .keyed(SharedString::from(format!(
                    "workspace-delete-yes:{}",
                    row.name
                ))),
            )
            .child(
                small_button(
                    rox_i18n::t!("settings-common-cancel"),
                    icons::CLOSE,
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.deleting = None;
                        cx.notify();
                    }),
                )
                .keyed(SharedString::from(format!(
                    "workspace-delete-no:{}",
                    row.name
                ))),
            )
            .into_any_element()
    }

    fn shelf_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.shown(cx);
        if shown.is_empty() {
            let typed = !self.find.read(cx).value().trim().is_empty();
            return line(if typed {
                rox_i18n::t!("workspaces-window-none")
            } else {
                rox_i18n::t!("settings-workspace-empty")
            })
            .into_any_element();
        }

        let tiles_width = self.tiles_width;
        let entity = cx.entity().downgrade();
        let probe = canvas(
            |_, _, _| {},
            move |bounds: Bounds<Pixels>, _, window, _| {
                let measured = f32::from(bounds.size.width);
                if (measured - tiles_width).abs() > 0.5 {
                    let entity = entity.clone();
                    window.on_next_frame(move |_, cx| {
                        entity
                            .update(cx, |this, cx| {
                                this.tiles_width = measured;
                                cx.notify();
                            })
                            .ok();
                    });
                }
            },
        )
        .absolute()
        .inset_0();

        let gap = f32::from(tokens::SPACE_MD);
        let (columns, tile_width) = tile::columns(tiles_width, gap);
        let grid_width = tile_width * columns + gap * (columns - 1.);

        let scale = window.scale_factor();
        self.pictures
            .update(cx, |pictures, cx| pictures.measure(tile_width, scale, cx));

        let now = Instant::now();
        let still = rox_core::settings::reduce_motion();

        let mut tiles = Vec::with_capacity(shown.len());
        for (place, row) in shown.into_iter().enumerate() {
            let shot = self.picture(row, cx);
            let row = &self.rows[row];
            let name = row.name.clone();
            let hovered = self.hovered.as_deref() == Some(row.name.as_str());
            let live = row.name == self.live;
            let asking = self.deleting.as_deref() == Some(row.name.as_str());

            let loading = matches!(shot, Shot::Loading);
            let picture = match shot {
                Shot::Ready(image, aspect) => Some((image.into(), aspect)),
                Shot::Loading | Shot::Failed => None,
            };
            let aspect = picture
                .as_ref()
                .map_or(tile::FRAME_ASPECT, |(_, aspect)| *aspect);
            let cycle = tile::pan_cycle(tile_width, aspect);
            let key = SharedString::from(name.clone());
            let stand = self.hovers.step(&key, hovered, cycle, still, now);

            let look = tile::Tile {
                author: row.author.clone(),
                picture,
                loading,
                stand,
                coloured: true,
                tag: if live {
                    Some(rox_i18n::t!("workspaces-window-tag-live"))
                } else if row.builtin {
                    Some(rox_i18n::t!("menu-workspace-builtin-tag"))
                } else {
                    None
                },
                marked: live,
                over: (stand.glow > 0. && !asking).then(|| self.tile_controls(row, cx)),
                foot: asking.then(|| self.delete_ask(row, cx)),
                ..tile::Tile::new(place, row.title.clone(), tile_width)
            };

            let apply = name.clone();
            let (enter, leave) = (name.clone(), name.clone());
            tiles.push(
                tile::workspace_tile(
                    look,
                    cx.listener(move |this, _, window, cx| this.ask(&apply, window, cx)),
                )
                .id(SharedString::from(format!("workspace-tile:{name}")))
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.hovered = Some(enter.clone());
                    } else if this.hovered.as_deref() == Some(leave.as_str()) {
                        this.hovered = None;
                    }
                    cx.notify();
                })),
            );
        }

        if self.hovers.settle(now) {
            window.request_animation_frame();
        }

        div()
            .relative()
            .w_full()
            .child(probe)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .content_start()
                    .w(px(grid_width))
                    .gap(tokens::SPACE_MD)
                    .children(tiles),
            )
            .into_any_element()
    }
}

impl WorkspacesWindow {
    /// The card over the window. Enter does nothing on the apply card: one that asks about
    /// shaders is a consent, and it takes a press on the button that says so.
    fn card_over(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (card, width) = match self.card.as_ref()? {
            Card::Apply { card, imported } => (
                self.apply_card(card, *imported, cx),
                crate::package_card::WIDTH,
            ),
            Card::Save(input) => (self.save_card(input, cx), NAME_CARD_WIDTH),
            Card::Overwrite(name) => (self.overwrite_card(name, cx), NAME_CARD_WIDTH),
            Card::Export(form, _) => (
                self.export_card(form, cx),
                f32::from(crate::workspace_export::WIDTH),
            ),
        };

        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .p(tokens::SPACE_MD)
                .bg(gpui::rgba(0x00000066))
                .child(card.w(px(width))),
        )
    }

    fn apply_card(&self, card: &ApplyCard, imported: bool, cx: &mut Context<Self>) -> Div {
        let shaders = card.shader_line();
        let split = card.splits_apply();

        let body = crate::package_card::apply_body(
            card,
            crate::package_card::ApplyText {
                lead: Some(match imported {
                    true => rox_i18n::t!("workspace-apply-imported-body"),
                    false => rox_i18n::t!("workspace-apply-body"),
                }),
                version: None,
                notes: None,
                acts: false,
            },
        );

        let footer = card_buttons()
            .child(dialog_button(
                rox_i18n::t!("workspace-dialog-cancel"),
                false,
                cx.listener(|this, _, window, cx| this.close_card(window, cx)),
            ))
            .child(dialog_button(
                if split {
                    rox_i18n::t!("workspace-dialog-without-shaders")
                } else {
                    rox_i18n::t!("workspace-dialog-apply")
                },
                !split,
                cx.listener(|this, _, _, cx| this.apply(ApplyShaders::Skip, cx)),
            ))
            .children(split.then(|| {
                dialog_button(
                    if shaders.is_some() {
                        rox_i18n::t!("workspace-dialog-approve-apply")
                    } else {
                        rox_i18n::t!("workspace-dialog-with-shaders")
                    },
                    true,
                    cx.listener(|this, _, _, cx| this.apply(ApplyShaders::Wear, cx)),
                )
            }));

        dialog_card("workspaces-apply-card", body, footer)
    }

    fn save_card(&self, input: &Entity<InputState>, cx: &mut Context<Self>) -> Div {
        let body = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_MD)
            .child(div().child(rox_i18n::t!("workspace-dialog-save-workspace-title")))
            .child(Input::new(input));

        let footer = card_buttons()
            .child(dialog_button(
                rox_i18n::t!("workspace-dialog-cancel"),
                false,
                cx.listener(|this, _, window, cx| this.close_card(window, cx)),
            ))
            .child(dialog_button(
                rox_i18n::t!("workspace-dialog-save"),
                true,
                cx.listener(|this, _, window, cx| this.commit_save(window, cx)),
            ));

        // The typing context keeps the transport's bare keys out of the name.
        dialog_card("workspaces-save-card", body, footer).key_context("SearchInput")
    }

    fn export_card(&self, form: &crate::workspace_export::Form, cx: &mut Context<Self>) -> Div {
        let body = crate::workspace_export::body(
            form,
            |this: &mut Self| match this.card.as_mut() {
                Some(Card::Export(form, _)) => Some(form),
                _ => None,
            },
            cx,
        );
        let footer = crate::workspace_export::footer(
            form,
            |this: &mut Self, window, cx| this.close_card(window, cx),
            |this, _, window, cx| this.export_confirmed(window, cx),
            cx,
        );

        // The typing context keeps the transport's bare keys out of the fields.
        dialog_card("workspaces-export-card", body, footer).key_context("SearchInput")
    }

    fn overwrite_card(&self, name: &str, cx: &mut Context<Self>) -> Div {
        let body = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_MD)
            .child(div().child(rox_i18n::t!(
                "workspace-dialog-overwrite-title",
                name = name
            )))
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("workspace-overwrite-body")),
            );

        let footer = card_buttons()
            .child(dialog_button(
                rox_i18n::t!("workspace-dialog-cancel"),
                true,
                cx.listener(|this, _, window, cx| this.close_card(window, cx)),
            ))
            .child(dialog_button(
                rox_i18n::t!("workspace-dialog-overwrite"),
                false,
                cx.listener(|this, _, window, cx| this.overwrite(window, cx)),
            ));

        dialog_card("workspaces-overwrite-card", body, footer)
    }
}

fn card_buttons() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .justify_end()
        .gap(tokens::SPACE_SM)
}

impl Render for WorkspacesWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.state.player.entity_id();
        palette::note_focus(player, window.is_window_active(), cx);

        let body = self.shelf_body(window, cx);

        panel::window_body(player, || {
            let title = rox_i18n::t!("workspaces-window-heading");
            let emphasis = plate::last_word(&title).to_string();

            let heading = div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(tokens::SPACE_MD)
                        .child(plate::mono_label().flex_none().child(rox_i18n::t!(
                            "workspaces-window-count",
                            count = self.rows.len() as u64
                        )))
                        .child(Input::new(&self.find).small().w(FIND_WIDTH)),
                )
                .child(plate::heading(title.clone(), Some(&emphasis)).text_size(rems(2.25)))
                .child(line(rox_i18n::t!("workspaces-window-lead")));

            let scroll = div()
                .id("workspaces-shelf")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .pr(px(SCROLL_LANE))
                .pb(tokens::SPACE_MD)
                .child(body);

            // Room for two rows, so the shelf keeps its height where a language's buttons wrap.
            let buttons = div()
                .min_h(px(56.))
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(small_button(
                    rox_i18n::t!("workspace-save-current"),
                    icons::SAVE,
                    false,
                    cx.listener(|this, _, window, cx| {
                        this.name_current(window, cx);
                        // Or the press goes on to focus the window, off the name field.
                        window.prevent_default();
                    }),
                ))
                .child(small_button(
                    rox_i18n::t!("workspaces-window-export"),
                    icons::UPLOAD,
                    false,
                    cx.listener(|this, _, window, cx| this.export_current(window, cx)),
                ))
                .child(small_button(
                    rox_i18n::t!("workspace-import"),
                    icons::DOWNLOAD,
                    false,
                    cx.listener(|this, _, window, cx| this.import(window, cx)),
                ))
                .child(small_button(
                    rox_i18n::t!("workspaces-window-get-more"),
                    icons::GALLERY,
                    false,
                    |_, _, cx| crate::addons_window::open_workspaces(cx),
                ))
                .child(div().flex_1())
                .child(small_button(
                    rox_i18n::t!("welcome-close"),
                    icons::CLOSE,
                    false,
                    cx.listener(|_, _, window, _| window.remove_window()),
                ));

            // The buttons sit inside the rail, over the seam along its foot. Placed absolutely: as a
            // sized child, taffy can keep the height the buttons have when each wraps to its own row.
            let page = div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_MD)
                .pt(tokens::SPACE_MD)
                .pb(plate::SEAM_ROOM)
                .pl(SECTION_GAP)
                .pr(plate::RAIL_ROOM)
                .child(heading)
                .child(div().relative().flex_1().min_h_0().child(scroll).child(
                    div().absolute().inset_0().child(
                        Scrollbar::vertical(&self.scroll).scrollbar_show(ScrollbarShow::Always),
                    ),
                ))
                .child(buttons);

            let scale = palette::font_scale();
            let flood = plate::flood()
                .flex_none()
                .w(px(FLOOD_WIDTH * scale))
                .h_full()
                .flex()
                .flex_col()
                .justify_between()
                .gap(tokens::SPACE_MD)
                .p(tokens::SPACE_MD)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(SECTION_GAP)
                        .child(
                            svg()
                                .path(icons::LOGO)
                                .size(px(LOGO_SIZE * scale))
                                .flex_none()
                                .text_color(palette::text_on_accent()),
                        )
                        .child(self.shelf_nav(cx)),
                )
                .child(plate::wordmark(px(LOGO_SIZE * scale)));

            div()
                .size_full()
                .flex()
                .flex_col()
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .font_family(app_font())
                .relative()
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" && this.card.is_some() {
                        cx.stop_propagation();
                        this.close_card(window, cx);
                    }
                }))
                .children(self.backdrop.layer(&self.state.now_art, window, cx))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_row()
                        .bg(palette::bg_elevated())
                        .child(flood)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .relative()
                                .child(page)
                                .child(plate::rail()),
                        ),
                )
                .children(self.card_over(cx))
                .into_any_element()
        })
    }
}
