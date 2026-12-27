use std::sync::Arc;
use std::time::Instant;

use gpui::{
    App, Context, Div, EntityId, EventEmitter, FocusHandle, Focusable, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, ScrollDelta, ScrollWheelEvent, SharedString, WeakEntity,
    Window, canvas, div, linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Sizable as _};
use rox_dock::{Panel, PanelEvent, PanelView, TabPanel};
use serde::{Deserialize, Serialize};

use crate::composite::{self, Slot};
use crate::workspace::Workspace;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel::{self, AppState, PanelChrome, PanelSettings};
use rox_panel_api::panel_settings;
use rox_panel_kit::ScrubState;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SlideConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub active: usize,
}

const RAIL_H: Pixels = px(24.);

const SCRIM_W: Pixels = px(26.);

const DRAG_DEAD_ZONE: f32 = 0.015;

struct RailDrag {
    start_frac: f32,
    start_pos: f32,
    pos: f32,
    moved: bool,
}

pub struct SlidePanel {
    state: AppState,
    workspace: WeakEntity<Workspace>,
    config: SlideConfig,
    slides: Vec<Arc<dyn PanelView>>,
    from: f32,
    slide_at: Instant,
    rail: ScrubState,
    drag: Option<RailDrag>,
    wheel: f32,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    introduced: bool,
}

impl SlidePanel {
    pub fn new(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        config: SlideConfig,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::restore(state, workspace, config, Vec::new(), cx)
    }

    pub fn restore(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        mut config: SlideConfig,
        slots: Vec<Slot>,
        cx: &mut Context<Self>,
    ) -> Self {
        let slides: Vec<Arc<dyn PanelView>> = slots.into_iter().flatten().collect();
        config.active = config.active.min(slides.len().saturating_sub(1));
        let from = config.active as f32;
        SlidePanel {
            state,
            workspace,
            config,
            slides,
            from,
            slide_at: Instant::now() - std::time::Duration::from_secs_f32(tokens::EASE_SECS),
            rail: ScrubState::default(),
            drag: None,
            wheel: 0.0,
            focus: cx.focus_handle(),
            tab_panel: None,
            introduced: false,
        }
    }

    pub fn slides(&self) -> &[Arc<dyn PanelView>] {
        &self.slides
    }

    fn strip_lead(&self) -> Option<&Arc<dyn PanelView>> {
        self.slides.get(self.config.active)
    }

    fn pos(&self) -> f32 {
        if let Some(drag) = &self.drag {
            return drag.pos;
        }
        let u = rox_core::settings::motion_progress(self.slide_at, tokens::EASE_SECS);
        let u = u * u * (3.0 - 2.0 * u);
        self.from + (self.config.active as f32 - self.from) * u
    }

    fn begin_rail_drag(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let Some(frac) = self.rail.fraction(x) else {
            return;
        };
        let pos = self.pos();
        self.rail.begin();
        self.drag = Some(RailDrag {
            start_frac: frac,
            start_pos: pos,
            pos,
            moved: false,
        });
        cx.notify();
    }

    fn rail_drag_to(&mut self, frac: f32, cx: &mut Context<Self>) {
        let count = self.slides.len();
        let Some(drag) = &mut self.drag else {
            return;
        };
        let delta = drag.start_frac - frac;
        if delta.abs() > DRAG_DEAD_ZONE {
            drag.moved = true;
        }
        if !drag.moved {
            return;
        }
        drag.pos = (drag.start_pos + delta).clamp(0.0, count.saturating_sub(1) as f32);
        cx.notify();
    }

    fn end_rail_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rail.end();
        let Some(drag) = self.drag.take() else {
            return;
        };
        if !drag.moved {
            cx.notify();
            return;
        }
        let target = (drag.pos.round() as usize).min(self.slides.len().saturating_sub(1));

        if target != self.config.active {
            if let Some(child) = self.slides.get(self.config.active) {
                child.set_active(false, window, cx);
            }
            if let Some(child) = self.slides.get(target) {
                child.set_active(true, window, cx);
            }
            composite::edit_config(&mut self.config, &self.tab_panel, cx, |c| c.active = target);
        }
        self.from = drag.pos;
        self.slide_at = Instant::now();
        cx.notify();
    }

    fn go(&mut self, target: usize, window: &mut Window, cx: &mut Context<Self>) {
        let target = target.min(self.slides.len().saturating_sub(1));
        if target == self.config.active {
            return;
        }

        if let Some(child) = self.slides.get(self.config.active) {
            child.set_active(false, window, cx);
        }
        self.from = self.pos();
        composite::edit_config(&mut self.config, &self.tab_panel, cx, |c| c.active = target);
        if let Some(child) = self.slides.get(self.config.active) {
            child.set_active(true, window, cx);
        }
        self.slide_at = Instant::now();
        cx.notify();
    }

    /// Whether `child` is the slide showing, when there's more than one.
    pub fn shows(&self, child: EntityId) -> Option<bool> {
        (self.slides.len() > 1).then(|| {
            self.slides
                .get(self.config.active)
                .is_some_and(|slide| slide.view().entity_id() == child)
        })
    }

    /// Moves to the slide that is `child`.
    pub fn reveal(&mut self, child: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self
            .slides
            .iter()
            .position(|slide| slide.view().entity_id() == child)
        {
            self.go(ix, window, cx);
        }
    }

    fn snap(&mut self, cx: &mut Context<Self>) {
        self.from = self.config.active as f32;
        self.slide_at = Instant::now() - std::time::Duration::from_secs_f32(tokens::EASE_SECS);
        cx.notify();
    }

    fn add(&mut self, panel: Arc<dyn PanelView>, window: &mut Window, cx: &mut Context<Self>) {
        self.slides.push(panel);
        self.introduced = false;
        composite::layout_changed(&self.tab_panel, cx);
        if self.slides.len() == 1 {
            self.snap(cx);
            if let Some(child) = self.slides.get(self.config.active) {
                child.set_active(true, window, cx);
            }
        } else {
            self.go(self.slides.len() - 1, window, cx);
        }
    }

    fn replace(&mut self, ix: usize, panel: Arc<dyn PanelView>, cx: &mut Context<Self>) {
        if ix >= self.slides.len() {
            return;
        }
        self.slides[ix] = panel;
        self.introduced = false;
        composite::layout_changed(&self.tab_panel, cx);
        cx.notify();
    }

    fn swap(
        &mut self,
        old: EntityId,
        new: Option<Arc<dyn PanelView>>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !composite::swap_slide(&mut self.slides, &mut self.config.active, old, new) {
            return false;
        }

        self.slides_changed(cx);
        true
    }

    fn slides_changed(&mut self, cx: &mut Context<Self>) {
        self.introduced = false;
        composite::layout_changed(&self.tab_panel, cx);
        self.snap(cx);
    }

    fn shift(&mut self, ix: usize, right: bool, cx: &mut Context<Self>) {
        let other = if right { ix + 1 } else { ix.wrapping_sub(1) };
        if ix >= self.slides.len() || other >= self.slides.len() {
            return;
        }
        self.slides.swap(ix, other);
        if self.config.active == ix {
            self.config.active = other;
        } else if self.config.active == other {
            self.config.active = ix;
        }
        composite::layout_changed(&self.tab_panel, cx);
        self.snap(cx);
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let slide_title = rox_i18n::t!("slide-title");
        composite::report_hosted(
            self.slides.iter(),
            self.config.chrome.title.as_deref().unwrap_or(&slide_title),
            cx,
        );
        let active = self.config.active;
        let count = self.slides.len();
        let level = composite::level(cx.entity_id(), cx);
        let root = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(palette::bg_root())
            .track_focus(&self.focus);

        if count == 0 {
            let weak = cx.entity().downgrade();
            let empty = composite::empty_slot(
                "slide-add-first",
                self.state.clone(),
                self.workspace.clone(),
                cx.entity_id(),
                move |panel, window, cx| {
                    if let Some(this) = weak.upgrade() {
                        this.update(cx, |this, cx| this.add(panel, window, cx));
                    }
                },
            );
            if self.config.chrome.controls_hidden() {
                return root.child(empty);
            }
            let parent = composite::parent_button(rox_i18n::t!("slide-title"), window, cx);
            return root
                .child(empty)
                .child(composite::parent_controls(level).child(parent));
        }

        let pos = self.pos();
        if self.drag.is_none() && (pos - active as f32).abs() > f32::EPSILON {
            window.request_animation_frame();
        }

        let strip = self.slides.iter().enumerate().filter_map(|(i, child)| {
            let offset = i as f32 - pos;
            if offset.abs() >= 1.0 {
                return None;
            }
            Some(
                div()
                    .absolute()
                    .top_0()
                    .left(relative(offset))
                    .size_full()
                    .children(crate::composition_window::outline::probe(
                        cx.entity_id(),
                        i,
                        cx,
                    ))
                    .overflow_hidden()
                    .child(composite::menu_routed_slot(
                        child,
                        &self.tab_panel,
                        window,
                        cx,
                    )),
            )
        });
        let root = root.children(strip);

        let root = root.when(active > 0, |d| {
            let weak = cx.entity().downgrade();
            d.child(edge_scrim(false)).child(
                div()
                    .absolute()
                    .left(tokens::SPACE_XS)
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .child(
                        Button::new("slide-prev")
                            .icon(Icon::default().path(icons::CHEVRON_LEFT))
                            .small()
                            .ghost()
                            .on_click(move |_, window, cx| {
                                if let Some(this) = weak.upgrade() {
                                    this.update(cx, |this, cx| {
                                        let target = this.config.active.saturating_sub(1);
                                        this.go(target, window, cx);
                                    });
                                }
                            }),
                    ),
            )
        });
        let root = root.when(active + 1 < count, |d| {
            let weak = cx.entity().downgrade();
            d.child(edge_scrim(true)).child(
                div()
                    .absolute()
                    .right(tokens::SPACE_XS)
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .child(
                        Button::new("slide-next")
                            .icon(Icon::default().path(icons::CHEVRON_RIGHT))
                            .small()
                            .ghost()
                            .on_click(move |_, window, cx| {
                                if let Some(this) = weak.upgrade() {
                                    this.update(cx, |this, cx| {
                                        let target = this.config.active + 1;
                                        this.go(target, window, cx);
                                    });
                                }
                            }),
                    ),
            )
        });

        let root = root.when(count > 1, |d| {
            let weak = cx.entity().downgrade();
            let dragging = self.rail.is_dragging();
            d.child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(RAIL_H)
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(tokens::SPACE_XS)
                    .cursor_grab()
                    .when(dragging, |d| d.cursor_grabbing())
                    .hover(|d| d.bg(palette::alpha(palette::bg_control(), 0x30)))
                    .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                        let lines = match event.delta {
                            ScrollDelta::Lines(lines) => lines.y + lines.x,
                            ScrollDelta::Pixels(pixels) => f32::from(pixels.y + pixels.x) / 20.0,
                        };
                        this.wheel += lines;
                        // A wheel notch arrives as 3 lines.
                        while this.wheel <= -3.0 {
                            this.wheel += 3.0;
                            let target = this.config.active + 1;
                            this.go(target, window, cx);
                        }
                        while this.wheel >= 3.0 {
                            this.wheel -= 3.0;
                            let target = this.config.active.saturating_sub(1);
                            this.go(target, window, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            this.begin_rail_drag(event.position.x, cx);
                        }),
                    )
                    .child(
                        canvas(
                            {
                                let rail = self.rail.clone();
                                move |bounds, _, _| rail.set_bounds(bounds)
                            },
                            {
                                let rail = self.rail.clone();
                                let weak = weak.clone();
                                move |_, _, window, _| {
                                    rail_on_paint(&rail, &weak, window);
                                }
                            },
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .children((0..count).map(move |i| {
                        let weak = weak.clone();
                        div()
                            .size(px(8.))
                            .rounded_full()
                            .cursor_pointer()
                            .bg(if i == active {
                                palette::accent()
                            } else {
                                palette::bg_control()
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                move |_: &MouseDownEvent, window, cx| {
                                    if let Some(this) = weak.upgrade() {
                                        this.update(cx, |this, cx| this.go(i, window, cx));
                                    }
                                },
                            )
                    })),
            )
        });

        if self.config.chrome.controls_hidden() {
            return root;
        }

        let add_weak = cx.entity().downgrade();
        let host = cx.entity_id();
        let add = Button::new("slide-add")
            .icon(Icon::default().path(icons::PLUS))
            .small()
            .ghost()
            .dropdown_menu({
                let state = self.state.clone();
                let workspace = self.workspace.clone();
                move |menu, window, cx| {
                    let add_weak = add_weak.clone();
                    composite::pick_items(
                        menu,
                        state.clone(),
                        workspace.clone(),
                        host,
                        window,
                        cx,
                        move |panel, window, cx| {
                            if let Some(this) = add_weak.upgrade() {
                                this.update(cx, |this, cx| this.add(panel, window, cx));
                            }
                        },
                    )
                }
            });
        let tip = SharedString::from(format!("slide-add-tip-{host}"));
        let add = rox_panel_kit::menu_tip(tip, rox_i18n::t!("slide-add"), add, window, cx);
        let controls = composite::corner_controls(level).child(add).children(
            self.slides.get(active).cloned().map(|child| {
                composite::slot_button(
                    ("slide-slot", active),
                    child,
                    None,
                    self.state.clone(),
                    self.workspace.clone(),
                    move |this: &mut Self, panel, cx| this.replace(active, panel, cx),
                    move |menu, weak| {
                        let left = weak.clone();
                        let right = weak;
                        menu.item(
                            PopupMenuItem::new(rox_i18n::t!("composite-move-left"))
                                .icon(Icon::default().path(icons::CHEVRON_LEFT))
                                .disabled(active == 0)
                                .on_click(move |_, _, cx| {
                                    if let Some(this) = left.upgrade() {
                                        this.update(cx, |this, cx| this.shift(active, false, cx));
                                    }
                                }),
                        )
                        .item(
                            PopupMenuItem::new(rox_i18n::t!("composite-move-right"))
                                .icon(Icon::default().path(icons::CHEVRON_RIGHT))
                                .disabled(active + 1 >= count)
                                .on_click(move |_, _, cx| {
                                    if let Some(this) = right.upgrade() {
                                        this.update(cx, |this, cx| this.shift(active, true, cx));
                                    }
                                }),
                        )
                        .separator()
                    },
                    window,
                    cx,
                )
            }),
        );
        let parent = composite::parent_button(rox_i18n::t!("slide-title"), window, cx);
        root.child(controls)
            .child(composite::parent_controls(level).child(parent))
    }
}

fn edge_scrim(right: bool) -> Div {
    let shade = |alpha: u8| {
        let edge = linear_color_stop(palette::alpha(palette::bg_root_opaque(), alpha), 0.0);
        let fade = linear_color_stop(palette::alpha(palette::bg_root_opaque(), 0x00), 1.0);

        if right {
            linear_gradient(90., fade, edge)
        } else {
            linear_gradient(90., edge, fade)
        }
    };
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(SCRIM_W)
        .map(|d| if right { d.right_0() } else { d.left_0() })
        .bg(shade(0x38))
        .hover(move |d| d.bg(shade(0x78)))
}

/// From the rail's paint pass, since window handlers only last one frame.
fn rail_on_paint(rail: &ScrubState, weak: &WeakEntity<SlidePanel>, window: &mut Window) {
    if !rail.is_dragging() {
        return;
    }
    window.on_mouse_event({
        let rail = rail.clone();
        let weak = weak.clone();
        move |event: &MouseMoveEvent, phase, window, cx| {
            if !phase.bubble() || !rail.is_dragging() {
                return;
            }
            let Some(this) = weak.upgrade() else {
                return;
            };
            // A release outside the window never reaches the up handler,
            // so a move without the button held ends the drag.
            if event.pressed_button != Some(MouseButton::Left) {
                this.update(cx, |this, cx| this.end_rail_drag(window, cx));
                return;
            }
            if let Some(frac) = rail.fraction(event.position.x) {
                this.update(cx, |this, cx| this.rail_drag_to(frac, cx));
            }
        }
    });
    window.on_mouse_event({
        let rail = rail.clone();
        let weak = weak.clone();
        move |_: &MouseUpEvent, phase, window, cx| {
            if !phase.bubble() || !rail.is_dragging() {
                return;
            }
            if let Some(this) = weak.upgrade() {
                this.update(cx, |this, cx| this.end_rail_drag(window, cx));
            }
        }
    });
}

impl PanelSettings for SlidePanel {
    fn composite(&self) -> bool {
        true
    }

    fn state(&self) -> AppState {
        self.state.clone()
    }

    fn chrome(&self) -> &PanelChrome {
        &self.config.chrome
    }

    fn chrome_mut(&mut self) -> &mut PanelChrome {
        &mut self.config.chrome
    }

    fn set_custom_title(&mut self, title: Option<String>, cx: &mut Context<Self>) {
        self.config.chrome.title = title;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();
    }
}

impl composite::Slots for SlidePanel {
    fn remove_child(
        &mut self,
        old: EntityId,
        cx: &mut Context<Self>,
    ) -> Option<(usize, Arc<dyn PanelView>)> {
        let taken = composite::take_slide(&mut self.slides, &mut self.config.active, old)?;
        self.slides_changed(cx);
        Some(taken)
    }

    fn refill_child(
        &mut self,
        ix: usize,
        panel: Arc<dyn PanelView>,
        cx: &mut Context<Self>,
    ) -> bool {
        composite::refill_slide(&mut self.slides, &mut self.config.active, ix, panel);
        self.slides_changed(cx);
        true
    }
}

impl composite::Hosting for SlidePanel {
    fn workspace(&self) -> WeakEntity<Workspace> {
        self.workspace.clone()
    }

    fn replace_child(
        &mut self,
        old: EntityId,
        new: Arc<dyn PanelView>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.swap(old, Some(new), cx)
    }
}

impl EventEmitter<PanelEvent> for SlidePanel {}

impl Focusable for SlidePanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for SlidePanel {
    fn panel_name(&self) -> &'static str {
        "slide"
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let slots: Vec<composite::Slot> = self.slides.iter().cloned().map(Some).collect();
        composite::open_slot_settings(&slots, window, cx);
    }

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("slide-title"),
        )
    }

    fn title_suffix(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        self.strip_lead()?.clone().title_suffix(window, cx)
    }

    rox_panel_api::chrome_panel!(own dump);

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(child) = self.slides.get(self.config.active) {
            child.set_active(active, window, cx);
        }
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        rox_panel_api::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                rox_dock::resizable::PANEL_MIN_SIZE,
            ),
        )
    }

    fn dump(&self, cx: &App) -> rox_dock::PanelState {
        let mut state = rox_dock::PanelState::new(self);
        state.info = rox_dock::PanelInfo::panel(
            serde_json::to_value(self.config.clone()).unwrap_or(serde_json::Value::Null),
        );
        let slots: Vec<Slot> = self.slides.iter().cloned().map(Some).collect();
        state.children = composite::dump_slots(&slots, cx);
        state
    }

    fn on_added_to(
        &mut self,
        tab_panel: WeakEntity<TabPanel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_panel = Some(tab_panel.clone());
        self.introduced = false;
        self.state
            .tab_hosts
            .update(cx, |hosts, _| hosts.report(tab_panel));
    }

    fn on_removed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab_panel = None;
        self.introduced = false;
        for child in self.slides.iter() {
            child.on_removed(window, cx);
        }
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let prev = cx.entity().downgrade();
        let next = cx.entity().downgrade();
        let menu = menu
            .item(
                PopupMenuItem::new(rox_i18n::t!("slide-previous"))
                    .icon(Icon::default().path(icons::CHEVRON_LEFT))
                    .disabled(self.config.active == 0)
                    .on_click(move |_, window, cx| {
                        if let Some(this) = prev.upgrade() {
                            this.update(cx, |this, cx| {
                                let target = this.config.active.saturating_sub(1);
                                this.go(target, window, cx);
                            });
                        }
                    }),
            )
            .item(
                PopupMenuItem::new(rox_i18n::t!("slide-next"))
                    .icon(Icon::default().path(icons::CHEVRON_RIGHT))
                    .disabled(self.config.active + 1 >= self.slides.len())
                    .on_click(move |_, window, cx| {
                        if let Some(this) = next.upgrade() {
                            this.update(cx, |this, cx| {
                                let target = this.config.active + 1;
                                this.go(target, window, cx);
                            });
                        }
                    }),
            );
        let menu = panel_settings::rename_item(
            menu,
            &cx.entity(),
            self,
            self.tab_panel.clone(),
            window,
            cx,
        );
        let menu = panel_settings::settings_item(menu, &cx.entity(), cx);
        panel::popout_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            self.state.clone(),
            window,
        )
    }
}

impl Render for SlidePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        composite::introduce_slots(
            self.slides.iter(),
            &self.tab_panel,
            &mut self.introduced,
            window,
            cx,
        );
        composite::lead_strip(self.strip_lead(), cx);

        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}
