//! The canvas's own menus: Add to Canvas, the stage's and an item's right-click menus, and the
//! rows for the canvas as a panel and for whatever hosts it. A panel inside a grid keeps its own
//! menu, reached through its item's.

use std::sync::Arc;

use gpui::{
    App, Context, Entity, Focusable as _, MouseButton, Pixels, Point, SharedString, WeakEntity,
    Window, div, prelude::*,
};
use gpui_component::Icon;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use rox_canvas::{Content, Show};
use rox_dock::{PanelView, StackPanel, TabPanel};
use rox_panel_api::panel::{self, AppState, PanelSettings as _};
use rox_panel_api::panel_settings;

use super::adding::{self, Land, NewItem};
use super::{CanvasPanel, Shape, ShapeKind, image_assets, target_choices};
use crate::canvas::align::{Arrange, Line};
use crate::canvas::target;
use crate::composite;
use crate::keymap;
use crate::objects;
use crate::panel_catalog as catalog;
use crate::panel_presets;
use crate::panels::renderer::RendererPanel;
use crate::workspace::{self, Workspace};
use rox_design::assets::icons;
use rox_design::{palette, tokens};

const CANVAS_ITEMS: &str = "canvas-menu-section-items";

/// What a right press on the canvas opens.
#[derive(Debug, PartialEq)]
pub(crate) enum RightPress {
    Item(String),
    Stage,
}

/// In design mode the canvas answers every right press on its stage, grids included, so a grid
/// shows its item's menu and an empty grid can't pass the press to whatever lies under it.
pub(crate) fn right_press(hit: Option<&Shape>, selected: &[String]) -> RightPress {
    let Some(shape) = hit else {
        return RightPress::Stage;
    };

    // The item a left press would pick: the selected one along the chain, else the outermost.
    let chain = shape.chain();
    let id = chain
        .iter()
        .find(|id| selected.contains(id))
        .unwrap_or(&chain[0]);
    RightPress::Item(id.clone())
}

/// A left press inside a grid works the panel there; only its strip picks the item.
pub(crate) fn passes_to_panel(button: MouseButton, hit: Option<&Shape>) -> bool {
    button != MouseButton::Right && hit.is_some_and(|shape| shape.kind == ShapeKind::Grid)
}

/// The empty grids and groups that show a + in design mode, with where it sits.
pub(crate) fn plus_spots(
    shapes: &[Shape],
    empty: impl Fn(&Shape) -> bool,
) -> Vec<(String, ShapeKind, [f32; 2])> {
    shapes
        .iter()
        .filter(|shape| matches!(shape.kind, ShapeKind::Grid | ShapeKind::Group))
        .filter(|shape| !shape.locked && empty(shape))
        .map(|shape| (shape.id.clone(), shape.kind, shape.center()))
        .collect()
}

/// The name a panel's tab shows, which names the grid made to hold it.
pub(crate) fn panel_label(view: &Arc<dyn PanelView>, cx: &App) -> String {
    if let Some(name) = view.tab_name(cx) {
        return name.to_string();
    }
    if let Ok(renderer) = view.view().downcast::<RendererPanel>()
        && let Some(name) = renderer.read(cx).default_title()
    {
        return name.to_string();
    }
    if let Ok(browser) = view
        .view()
        .downcast::<rox_panels::source_browser::SourceBrowserPanel>()
        && let Some(name) = browser.read(cx).default_title()
    {
        return name.to_string();
    }

    let kind = view.panel_name(cx);
    match catalog::def_for(kind) {
        Some(def) => rox_i18n::t!(def.label).to_string(),
        None => rox_panel_kit::display_name(kind),
    }
}

/// Whether `name` is the stock name of a panel kind, which a grid took from the panel it held.
fn is_panel_label(name: &str) -> bool {
    catalog::sections()
        .flat_map(|section| section.panels)
        .any(|def| rox_i18n::t!(def.label).as_ref() == name)
}

pub(crate) fn panel_icon(view: &Arc<dyn PanelView>, cx: &App) -> &'static str {
    catalog::def_for(view.panel_name(cx)).map_or(icons::APP_WINDOW, |def| def.icon)
}

/// A row that shows its chord at the end, read from the keymap so a rebind shows.
fn chord_item(label: SharedString, icon: &'static str, command: &str) -> PopupMenuItem {
    let item = match keymap::shortcut(command) {
        None => PopupMenuItem::new(label),
        Some(keys) => PopupMenuItem::element(move |_, _| {
            div()
                .flex()
                .flex_1()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(div().flex_1().child(label.clone()))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(keys.clone()),
                )
        }),
    };
    item.icon(Icon::default().path(icon))
}

fn row(label: SharedString, icon: &'static str) -> PopupMenuItem {
    PopupMenuItem::new(label).icon(Icon::default().path(icon))
}

/// Runs `f` on the canvas from a menu row.
fn on_canvas(
    me: &WeakEntity<CanvasPanel>,
    f: impl Fn(&mut CanvasPanel, &mut Window, &mut Context<CanvasPanel>) + 'static,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
    let me = me.clone();
    move |_, window, cx| {
        me.update(cx, |this, cx| {
            this.menu = None;
            f(this, window, cx);
        })
        .ok();
    }
}

/// What Add to Canvas carries into its rows, none of which may read the canvas as they build.
#[derive(Clone)]
struct Adding {
    me: WeakEntity<CanvasPanel>,
    state: AppState,
    workspace: WeakEntity<Workspace>,
    land: Land,
    at: Option<[f32; 2]>,
}

fn add_rows(
    menu: PopupMenu,
    adding: &Adding,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let on_pick = {
        let adding = adding.clone();
        move |panel: Arc<dyn PanelView>, window: &mut Window, cx: &mut App| {
            let land = adding.land.clone();
            adding
                .me
                .update(cx, |this, cx| {
                    this.add_panel(panel, land, adding.at, window, cx)
                })
                .ok();
        }
    };

    let mut menu = composite::built_in_items(
        menu,
        adding.state.clone(),
        adding.workspace.clone(),
        0,
        window,
        cx,
        on_pick.clone(),
    );
    let dock = adding
        .workspace
        .upgrade()
        .map(|ws| ws.read(cx).dock().downgrade());
    if let Some(dock) = dock.clone() {
        menu = panel_presets::add_ons(menu, dock, 0, window, cx, on_pick.clone());
    }

    menu = canvas_items(menu, adding, window, cx);

    let presets = !panel_presets::saved().is_empty();
    let objects = adding.land == Land::Stage;
    if presets || objects {
        menu = workspace::popup_section(menu, workspace::SAVED_PANELS);
    }
    if let Some(dock) = dock {
        menu = panel_presets::pick_submenu(menu, dock, 0, window, cx, on_pick);
    }
    if objects {
        let objects = crate::canvas::overlay::objects_menu(adding.me.clone(), window, cx);
        menu = menu.item(
            PopupMenuItem::submenu(rox_i18n::t!("canvas-menu-objects"), objects)
                .icon(Icon::default().path(icons::BOOKMARK)),
        );
    }
    menu
}

fn canvas_items(
    menu: PopupMenu,
    adding: &Adding,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let held = adding.clone();
    let pick = move |what: NewItem| {
        let adding = held.clone();
        move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
            let land = adding.land.clone();
            adding
                .me
                .update(cx, |this, cx| {
                    this.add(what.clone(), land, adding.at, window, cx);
                })
                .ok();
        }
    };

    let menu = workspace::popup_section(menu, CANVAS_ITEMS);

    let images = image_assets();
    let image_pick = pick.clone();
    let from_file = adding.clone();
    let menu = menu.submenu_with_icon(
        Some(Icon::default().path(icons::IMAGE)),
        rox_i18n::t!("canvas-menu-image"),
        window,
        cx,
        move |mut menu, _, _| {
            for (id, file) in &images {
                menu = menu.item(
                    PopupMenuItem::new(SharedString::from(file.clone()))
                        .on_click(image_pick(NewItem::Image(id.clone()))),
                );
            }

            let from_file = from_file.clone();
            menu.separator().item(
                row(rox_i18n::t!("canvas-add-file"), icons::FOLDER).on_click(
                    move |_, window, cx| {
                        let image = ImageFor::New(from_file.land.clone(), from_file.at);
                        from_file
                            .me
                            .update(cx, |this, cx| this.add_file(image, window, cx))
                            .ok();
                    },
                ),
            )
        },
    );

    let mut menu = menu
        .item(
            row(rox_i18n::t!("canvas-menu-text"), icons::A_LARGE_SMALL)
                .on_click(pick(NewItem::Text)),
        )
        .item(
            row(rox_i18n::t!("canvas-menu-shader"), icons::BLEND).on_click(pick(NewItem::Shader)),
        );

    let renderers = target::renderer_choices(&rox_services::renderers::all());
    if !renderers.is_empty() {
        let target_pick = pick.clone();
        menu = menu.submenu_with_icon(
            Some(Icon::default().path(icons::MONITOR_PLAY)),
            rox_i18n::t!("canvas-menu-target"),
            window,
            cx,
            move |mut menu, _, _| {
                for choice in &renderers {
                    menu = menu.item(
                        PopupMenuItem::new(choice.shown())
                            .on_click(target_pick(NewItem::Target(choice.owner.clone()))),
                    );
                }
                menu
            },
        );
    }

    menu.item(
        row(rox_i18n::t!("canvas-menu-empty-grid"), icons::LAYOUT_GRID)
            .on_click(pick(NewItem::Grid)),
    )
    .item(row(rox_i18n::t!("canvas-menu-group"), icons::LAYERS).on_click(pick(NewItem::Group)))
}

/// A panel on a grid, with the tab group that holds it.
pub(crate) type Held = (Arc<dyn PanelView>, Option<WeakEntity<TabPanel>>);

type KindRows = Box<dyn FnOnce(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

/// Where an image picked from a file goes.
#[derive(Clone)]
pub(crate) enum ImageFor {
    New(Land, Option<[f32; 2]>),
    Swap(String),
}

impl CanvasPanel {
    fn adding(&self, land: Land, at: Option<[f32; 2]>, cx: &Context<Self>) -> Adding {
        Adding {
            me: cx.entity().downgrade(),
            state: self.state.clone(),
            workspace: self.workspace.clone(),
            land,
            at,
        }
    }

    /// Add to Canvas as a menu of its own, from the inspector's + or an empty group's.
    pub(crate) fn open_add_menu(
        &mut self,
        position: Point<Pixels>,
        land: Land,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let adding = self.adding(land, None, cx);
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            add_rows(menu, &adding, window, cx)
        });
        self.open_menu(position, menu, window, cx);
    }

    /// An empty grid's +: a panel picker that fills it.
    pub(crate) fn open_grid_picker(
        &mut self,
        id: &str,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (me, id) = (cx.entity().downgrade(), id.to_string());
        let (state, workspace) = (self.state.clone(), self.workspace.clone());
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            composite::pick_items_at(
                menu,
                state.clone(),
                workspace.clone(),
                0,
                window,
                cx,
                fill_grid(&me, &id),
            )
        });
        self.open_menu(position, menu, window, cx);
    }

    pub(super) fn open_stage_menu(
        &mut self,
        position: Point<Pixels>,
        local: [f32; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let me = cx.entity().downgrade();
        let adding = self.adding(Land::Stage, Some(local), cx);
        let open = self.is_active(cx);
        let foot = self.foot(cx);

        let menu = PopupMenu::build(window, cx, move |mut menu, window, cx| {
            if !open {
                menu = menu.item(
                    row(rox_i18n::t!("canvas-menu-show-inspector"), icons::SLIDERS).on_click(
                        on_canvas(&me, |this, window, cx| this.select(None, window, cx)),
                    ),
                );
            }

            let rows = adding.clone();
            menu = menu
                .submenu_with_icon(
                    Some(Icon::default().path(icons::PLUS)),
                    rox_i18n::t!("canvas-menu-add"),
                    window,
                    cx,
                    move |menu, window, cx| add_rows(menu, &rows, window, cx),
                )
                .item(
                    chord_item(
                        rox_i18n::t!("canvas-menu-select-all"),
                        icons::LIST_CHECKS,
                        "canvas_select_all",
                    )
                    .on_click(on_canvas(&me, |this, window, cx| {
                        this.select_all(window, cx)
                    })),
                );

            foot.rows(menu.separator(), window, cx)
        });
        self.open_menu(position, menu, window, cx);
    }

    /// An item's menu. From an inspector row it stops at Delete, since the canvas's own rows are
    /// already a header button away there.
    pub(crate) fn open_item_menu(
        &mut self,
        id: &str,
        position: Point<Pixels>,
        from_row: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self.config.canvas.find(id).cloned() else {
            return;
        };

        if self.selected.contains(id) {
            self.activate(window, cx);
        } else {
            self.select(Some(id.to_string()), window, cx);
        }

        let foot = (!from_row).then(|| self.foot(cx));
        if self.selected.several() {
            let count = self.selected.ids().len();
            let shows = self.shared_show();
            let me = cx.entity().downgrade();
            let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
                let menu = workspace::popup_heading(
                    menu,
                    rox_i18n::t!("canvas-menu-items-selected", count = count),
                );
                let menu = visibility_submenu(menu, &me, shows, window, cx);
                let menu = arrange_submenu(menu, &me, window, cx);
                let menu = edit_rows(menu, &me, None);
                match &foot {
                    Some(foot) => foot.rows(menu.separator(), window, cx),
                    None => menu,
                }
            });
            return self.open_menu(position, menu, window, cx);
        }

        let me = cx.entity().downgrade();
        let label = SharedString::from(match item.name.is_empty() {
            true => item.id.clone(),
            false => item.name.clone(),
        });
        let kind = self.kind_rows(&item, cx);

        let land = match item.content {
            Content::Group { .. } => Land::Group(item.id.clone()),
            _ => Land::Stage,
        };
        let local = super::local_point(position, self.bounds.get().origin);
        let at = (land == Land::Stage).then_some(local);
        let adding = self.adding(land, at, cx);

        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            let menu = workspace::popup_heading(menu, label.clone());
            let mut menu = kind(menu, window, cx);

            menu = state_rows(menu.separator(), &me, &item);
            let show = item.visibility.map(|held| held.show);
            menu = visibility_submenu(menu, &me, Some(show), window, cx);
            menu = arrange_submenu(menu, &me, window, cx);
            menu = edit_rows(menu, &me, Some(&item));

            let Some(foot) = &foot else {
                return menu;
            };
            let rows = adding.clone();
            let menu = menu.separator().submenu_with_icon(
                Some(Icon::default().path(icons::PLUS)),
                rox_i18n::t!("canvas-menu-add"),
                window,
                cx,
                move |menu, window, cx| add_rows(menu, &rows, window, cx),
            );
            foot.rows(menu, window, cx)
        });
        self.open_menu(position, menu, window, cx);
    }

    /// The canvas as a panel, its own rows under its own heading, then its host's.
    pub(crate) fn open_panel_rows(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let foot = self.foot(cx);
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            let menu = workspace::popup_heading(menu, foot.head.name());
            let menu = foot.own(menu, window, cx);
            composite::host_submenu(menu.separator(), foot.canvas.entity_id(), window, cx)
        });
        self.open_menu(position, menu, window, cx);
    }

    fn show_selected(&mut self, show: Option<Show>, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.selected.ids().to_vec();
        self.change(
            move |canvas| {
                for id in &ids {
                    if let Some(item) = canvas.find_mut(id) {
                        crate::canvas::overlay::set_mode(item, show);
                    }
                }
            },
            window,
            cx,
        );
    }

    /// The Show every selected item has, or None where they differ.
    fn shared_show(&self) -> Option<Option<Show>> {
        let mut shows = self
            .selected
            .ids()
            .iter()
            .filter_map(|id| self.config.canvas.find(id))
            .map(|item| item.visibility.map(|held| held.show));

        let first = shows.next()?;
        shows.all(|show| show == first).then_some(first)
    }

    fn foot(&self, cx: &Context<Self>) -> Foot {
        Foot {
            canvas: cx.entity(),
            head: panel_settings::MenuHead::of(self, cx),
            tab_panel: self.tab_panel.clone(),
            state: self.state.clone(),
        }
    }

    /// The rows that change what an item is or holds, ahead of the ones every item shares.
    fn kind_rows(&self, item: &rox_canvas::CanvasItem, cx: &mut Context<Self>) -> KindRows {
        let me = cx.entity().downgrade();
        let id = item.id.clone();

        match &item.content {
            Content::Grid { .. } => self.grid_rows(&id, cx),

            Content::Image { .. } => {
                let images = image_assets();
                Box::new(move |menu, window, cx| {
                    let picker = PopupMenu::build(window, cx, move |mut menu, _, _| {
                        for (asset, file) in &images {
                            let (asset, swap) = (asset.clone(), id.clone());
                            menu = menu.item(
                                PopupMenuItem::new(SharedString::from(file.clone())).on_click(
                                    on_canvas(&me, move |this, window, cx| {
                                        this.swap_image(&swap, asset.clone(), window, cx)
                                    }),
                                ),
                            );
                        }

                        let swap = id.clone();
                        menu.separator().item(
                            row(rox_i18n::t!("canvas-add-file"), icons::FOLDER).on_click(
                                on_canvas(&me, move |this, window, cx| {
                                    this.add_file(ImageFor::Swap(swap.clone()), window, cx)
                                }),
                            ),
                        )
                    });
                    menu.item(
                        PopupMenuItem::submenu(rox_i18n::t!("canvas-menu-change-image"), picker)
                            .icon(Icon::default().path(icons::IMAGE)),
                    )
                })
            }

            Content::Text { .. } => Box::new(move |menu, _, _| {
                menu.item(
                    row(rox_i18n::t!("canvas-menu-edit-text"), icons::PENCIL)
                        .on_click(on_canvas(&me, move |this, window, cx| {
                            this.edit_text(&id, window, cx)
                        })),
                )
            }),

            Content::Target { .. } => {
                let choices = target_choices(&rox_services::renderers::all());
                Box::new(move |menu, window, cx| {
                    let picker = PopupMenu::build(window, cx, move |mut menu, _, _| {
                        for (owner, label) in &choices {
                            let (owner, id) = (owner.clone(), id.clone());
                            menu = menu.item(
                                PopupMenuItem::new(SharedString::from(label.clone())).on_click(
                                    on_canvas(&me, move |this, window, cx| {
                                        this.pick_target_renderer(&id, owner.clone(), window, cx)
                                    }),
                                ),
                            );
                        }
                        menu
                    });
                    menu.item(
                        PopupMenuItem::submenu(rox_i18n::t!("canvas-menu-renderer"), picker)
                            .icon(Icon::default().path(icons::MONITOR_PLAY)),
                    )
                })
            }

            Content::Group { .. } => Box::new(move |menu, _, _| {
                menu.item(
                    chord_item(
                        rox_i18n::t!("canvas-ungroup"),
                        icons::LAYERS,
                        "canvas_ungroup",
                    )
                    .on_click(on_canvas(&me, |this, window, cx| {
                        this.ungroup_selected(window, cx)
                    })),
                )
            }),

            _ => Box::new(|menu, _, _| menu),
        }
    }

    /// A grid's rows: the menu of each panel it holds, then changing or adding to them.
    fn grid_rows(&self, id: &str, cx: &mut Context<Self>) -> KindRows {
        let me = cx.entity().downgrade();
        let held: Vec<_> = self
            .grid_panels(id, cx)
            .into_iter()
            .map(|(view, tabs)| {
                let label = rox_i18n::t!("canvas-menu-panel", panel = panel_label(&view, cx));
                let icon = panel_icon(&view, cx);
                let locked = view.locked(cx);
                (view, tabs, label, icon, locked)
            })
            .collect();
        let (state, workspace) = (self.state.clone(), self.workspace.clone());
        let id = id.to_string();

        Box::new(move |mut menu, window, cx| {
            for (view, _, label, icon, _) in &held {
                let own = view.clone();
                let panel_menu = PopupMenu::build(window, cx, move |menu, window, cx| {
                    let _grid = workspace::GridMenu::enter();
                    own.dropdown_menu(menu, window, cx)
                });
                menu = menu.item(
                    PopupMenuItem::submenu(label.clone(), panel_menu)
                        .icon(Icon::default().path(*icon)),
                );
            }

            if let [(view, tabs, _, _, locked)] = held.as_slice() {
                menu = composite::replace_item_as(
                    menu,
                    rox_i18n::t!("canvas-menu-change-panel"),
                    view.clone(),
                    *locked,
                    tabs.clone(),
                    window,
                    cx,
                );
            }

            let label = match held.is_empty() {
                true => rox_i18n::t!("canvas-menu-choose-panel"),
                false => rox_i18n::t!("canvas-menu-add-tab"),
            };
            let fill = fill_grid(&me, &id);
            let (state, workspace) = (state.clone(), workspace.clone());
            let picker = PopupMenu::build(window, cx, move |menu, window, cx| {
                composite::pick_items_at(
                    menu,
                    state.clone(),
                    workspace.clone(),
                    0,
                    window,
                    cx,
                    fill.clone(),
                )
            });
            menu.item(PopupMenuItem::submenu(label, picker).icon(Icon::default().path(icons::PLUS)))
        })
    }

    /// Every panel on a grid, each with the tab group that holds it.
    pub(crate) fn grid_panels(&self, id: &str, cx: &App) -> Vec<Held> {
        fn walk(node: &Arc<dyn PanelView>, cx: &App, out: &mut Vec<Held>) {
            let view = node.view();
            if let Ok(stack) = view.clone().downcast::<StackPanel>() {
                for child in stack.read(cx).panels() {
                    walk(child, cx, out);
                }
                return;
            }
            if let Ok(tabs) = view.downcast::<TabPanel>() {
                let weak = tabs.downgrade();
                for child in tabs.read(cx).panels() {
                    out.push((child.clone(), Some(weak.clone())));
                }
            }
        }

        let mut out = Vec::new();
        if let Some(area) = self.grid_area(id) {
            walk(&area.read(cx).items().view(), cx, &mut out);
        }
        out
    }

    /// The first tab group on a grid, where a new tab goes.
    pub(super) fn first_tabs(&self, id: &str, cx: &App) -> Option<Entity<TabPanel>> {
        fn first(node: &Arc<dyn PanelView>, cx: &App) -> Option<Entity<TabPanel>> {
            let view = node.view();
            if let Ok(tabs) = view.clone().downcast::<TabPanel>() {
                return Some(tabs);
            }
            let stack = view.downcast::<StackPanel>().ok()?;
            stack
                .read(cx)
                .panels()
                .iter()
                .find_map(|child| first(child, cx))
        }

        first(&self.grid_area(id)?.read(cx).items().view(), cx)
    }

    pub(crate) fn add_panel(
        &mut self,
        panel: Arc<dyn PanelView>,
        land: Land,
        at: Option<[f32; 2]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;

        let selected = self.selected_empty_group(cx);
        if adding::fills_selected(&land, at, selected.is_some())
            && let Some(id) = self.selected.primary().map(str::to_string)
        {
            return self.fill(&id, panel, window, cx);
        }

        let name = panel_label(&panel, cx);
        let Some(id) = self.add(NewItem::Panel(name), land, at, window, cx) else {
            return;
        };
        self.fill(&id, panel, window, cx);
    }

    /// Puts `panel` in a grid's empty tab group, or as a tab in its first one, and names an
    /// unnamed grid after it.
    pub(super) fn fill(
        &mut self,
        id: &str,
        panel: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;

        let Some(tabs) = self.kept_tabs(id, cx).or_else(|| self.first_tabs(id, cx)) else {
            return;
        };
        let name = panel_label(&panel, cx);
        let was_empty = self.grid_panels(id, cx).is_empty();
        tabs.update(cx, |tabs, cx| tabs.add_panel(panel, window, cx));

        // A new tab leaves the name alone; the first panel in an empty grid names it.
        let grid = rox_i18n::t!("canvas-new-grid");
        let stock = |name: &str| name == grid.as_ref() || is_panel_label(name);
        let renames = was_empty
            && self
                .config
                .canvas
                .find(id)
                .is_some_and(|item| adding::takes_panel_name(&item.name, stock));
        if renames {
            let id = id.to_string();
            self.change(
                move |canvas| {
                    if let Some(item) = canvas.find_mut(&id) {
                        item.name = name;
                    }
                },
                window,
                cx,
            );
        }
        cx.notify();
    }

    pub(super) fn swap_image(
        &mut self,
        id: &str,
        asset: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let files = image_assets();
        let file_of = |asset: &str| {
            files
                .iter()
                .find(|(id, _)| id == asset)
                .map(|(_, file)| adding::image_name(file))
        };
        let named = file_of(&asset);

        let id = id.to_string();
        self.change(
            move |canvas| {
                let Some(item) = canvas.find_mut(&id) else {
                    return;
                };
                let Content::Image { asset: held, .. } = &mut item.content else {
                    return;
                };

                // A name that came from the old file follows the new one.
                if item.name.is_empty() || Some(&item.name) == file_of(held).as_ref() {
                    item.name = named.unwrap_or_default();
                }
                *held = asset;
            },
            window,
            cx,
        );
    }

    fn edit_text(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.select(Some(id.to_string()), window, cx);

        // The text field is made when the inspector draws the item, so it's focused after.
        cx.on_next_frame(window, |this, window, cx| {
            if let Some(input) = this.inspector.pattern_input() {
                window.focus(&input.read(cx).focus_handle(cx));
            }
        });
    }
}

/// The canvas's rows as a panel and its host's, at the foot of its menus.
#[derive(Clone)]
struct Foot {
    canvas: Entity<CanvasPanel>,
    head: panel_settings::MenuHead,
    tab_panel: Option<WeakEntity<TabPanel>>,
    state: AppState,
}

impl Foot {
    fn own(&self, menu: PopupMenu, window: &mut Window, cx: &mut App) -> PopupMenu {
        let menu = panel_settings::own_rows(
            menu,
            &self.canvas,
            self.head.clone(),
            self.tab_panel.clone(),
            window,
            cx,
        );
        let menu = panel_settings::settings_item(menu, &self.canvas, cx);
        panel::popout_item(
            menu,
            &self.canvas,
            self.tab_panel.clone(),
            self.state.clone(),
            window,
        )
    }

    fn rows(&self, menu: PopupMenu, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
        let own = self.clone();
        let menu = menu.submenu_with_icon(
            Some(Icon::default().path(icons::APP_WINDOW)),
            rox_i18n::t!("canvas-menu-canvas-panel"),
            window,
            cx,
            move |menu, window, cx| own.own(menu, window, cx),
        );
        composite::host_submenu(menu, self.canvas.entity_id(), window, cx)
    }
}

fn fill_grid(
    me: &WeakEntity<CanvasPanel>,
    id: &str,
) -> impl Fn(Arc<dyn PanelView>, &mut Window, &mut App) + Clone + 'static {
    let (me, id) = (me.clone(), id.to_string());
    move |panel, window, cx| {
        me.update(cx, |this, cx| this.fill(&id, panel, window, cx))
            .ok();
    }
}

fn state_rows(
    menu: PopupMenu,
    me: &WeakEntity<CanvasPanel>,
    item: &rox_canvas::CanvasItem,
) -> PopupMenu {
    let id = item.id.clone();
    let flip = |id: String, f: fn(&mut rox_canvas::CanvasItem)| {
        on_canvas(me, move |this, window, cx| {
            let id = id.clone();
            this.change(
                move |canvas| {
                    if let Some(item) = canvas.find_mut(&id) {
                        f(item);
                    }
                },
                window,
                cx,
            );
        })
    };

    let (hide, hide_icon) = match item.visible {
        true => (rox_i18n::t!("canvas-menu-hide"), icons::EYE_OFF),
        false => (rox_i18n::t!("canvas-menu-show"), icons::EYE),
    };
    let (lock, lock_icon) = match item.locked {
        true => (rox_i18n::t!("canvas-menu-unlock"), icons::LOCK_OPEN),
        false => (rox_i18n::t!("canvas-menu-lock"), icons::LOCK),
    };

    let renaming = id.clone();
    menu.item(
        row(rox_i18n::t!("canvas-menu-rename"), icons::PENCIL)
            .on_click(on_canvas(me, move |this, window, cx| {
                this.rename(&renaming, window, cx)
            })),
    )
    .item(row(hide, hide_icon).on_click(flip(id.clone(), |item| item.visible = !item.visible)))
    .item(row(lock, lock_icon).on_click(flip(id, |item| item.locked = !item.locked)))
}

/// When the selection shows, `current` ticked.
fn visibility_submenu(
    menu: PopupMenu,
    me: &WeakEntity<CanvasPanel>,
    current: Option<Option<Show>>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let me = me.clone();
    menu.submenu_with_icon(
        Some(Icon::default().path(icons::POINTER)),
        rox_i18n::t!("canvas-section-visibility"),
        window,
        cx,
        move |mut menu, _, _| {
            for show in [None, Some(Show::Hovered), Some(Show::Moving)] {
                menu = menu.item(
                    PopupMenuItem::new(crate::canvas::overlay::mode_label(show))
                        .checked(current == Some(show))
                        .on_click(on_canvas(&me, move |this, window, cx| {
                            this.show_selected(show, window, cx)
                        })),
                );
            }
            menu
        },
    )
}

fn arrange_submenu(
    menu: PopupMenu,
    me: &WeakEntity<CanvasPanel>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let me = me.clone();
    menu.submenu_with_icon(
        Some(Icon::default().path(icons::ALIGN_CENTER_VERTICAL)),
        rox_i18n::t!("canvas-menu-arrange"),
        window,
        cx,
        move |mut menu, _, _| {
            for line in Line::ALL {
                let (icon, name, _) = crate::canvas::overlay::line_face(line);
                menu =
                    menu.item(row(rox_i18n::t!(name), icon).on_click(on_canvas(
                        &me,
                        move |this, window, cx| {
                            this.arrange_selected(Arrange::Align(line), window, cx)
                        },
                    )));
            }

            menu = menu
                .item(
                    row(rox_i18n::t!("canvas-align-fill"), icons::FILL)
                        .on_click(on_canvas(&me, |this, window, cx| {
                            this.arrange_selected(Arrange::Fill, window, cx)
                        })),
                )
                .item(
                    row(rox_i18n::t!("canvas-align-fit"), icons::RATIO)
                        .on_click(on_canvas(&me, |this, window, cx| {
                            this.arrange_selected(Arrange::Fit, window, cx)
                        })),
                )
                .separator();

            menu.item(
                row(rox_i18n::t!("canvas-bring-to-front"), icons::BRING_TO_FRONT).on_click(
                    on_canvas(&me, |this, window, cx| this.end_depth(true, window, cx)),
                ),
            )
            .item(
                row(rox_i18n::t!("canvas-bring-forward"), icons::ARROW_UP)
                    .on_click(on_canvas(&me, |this, window, cx| {
                        this.step_depth(true, window, cx)
                    })),
            )
            .item(
                row(rox_i18n::t!("canvas-send-back"), icons::ARROW_DOWN)
                    .on_click(on_canvas(&me, |this, window, cx| {
                        this.step_depth(false, window, cx)
                    })),
            )
            .item(
                row(rox_i18n::t!("canvas-send-to-back"), icons::SEND_TO_BACK)
                    .on_click(on_canvas(&me, |this, window, cx| {
                        this.end_depth(false, window, cx)
                    })),
            )
        },
    )
}

/// Group, Export Object and Delete. `item` is None for several at once, which can't export.
fn edit_rows(
    menu: PopupMenu,
    me: &WeakEntity<CanvasPanel>,
    item: Option<&rox_canvas::CanvasItem>,
) -> PopupMenu {
    let mut menu = menu.item(
        chord_item(rox_i18n::t!("canvas-group"), icons::LAYERS, "canvas_group").on_click(
            on_canvas(me, |this, window, cx| this.group_selected(window, cx)),
        ),
    );

    if let Some(item) = item {
        let id = item.id.clone();
        menu = menu.item(
            row(rox_i18n::t!("canvas-menu-export-object"), icons::UPLOAD)
                .on_click(on_canvas(me, move |this, window, cx| {
                    objects::open_export(this, &id, window, cx)
                })),
        );
    }

    menu.item(
        chord_item(rox_i18n::t!("canvas-delete"), icons::TRASH, "canvas_delete").on_click(
            on_canvas(me, |this, window, cx| this.delete_selected(window, cx)),
        ),
    )
}

/// Whether a grid's dock holds a canvas, which takes its own right presses.
pub(super) fn holds_canvas(panels: &[Held]) -> bool {
    panels
        .iter()
        .any(|(view, _)| view.view().downcast::<CanvasPanel>().is_ok())
}
