use std::sync::Arc;
use std::time::Instant;

use gpui::{
    App, Context, Div, EntityId, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    MouseDownEvent, Pixels, WeakEntity, Window, div, prelude::*,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Sizable as _};
use rox_dock::{Panel, PanelEvent, PanelView, TabPanel};
use serde::{Deserialize, Serialize};

use crate::composite::{self, Slot};
use crate::workspace::Workspace;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel::{self, AppState, PanelChrome, PanelSettings, Query, Section};
use rox_panel_api::panel_settings;
use rox_panel_kit::ScrubState;
use rox_panel_kit::ui as settings_ui;

const OVERLAY_INSET: Pixels = tokens::SPACE_MD;
const DEFAULT_DIM: f32 = 150.0 / 255.0;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub revealed: bool,
    pub dim: f32,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        OverlayConfig {
            chrome: PanelChrome::default(),
            revealed: false,
            dim: DEFAULT_DIM,
        }
    }
}

pub struct OverlayPanel {
    state: AppState,
    workspace: WeakEntity<Workspace>,
    config: OverlayConfig,
    slots: [Slot; 2],
    active: bool,
    fade_at: Instant,
    dim_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    introduced: bool,
}

impl OverlayPanel {
    pub fn new(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        config: OverlayConfig,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::restore(state, workspace, config, Vec::new(), cx)
    }

    pub fn restore(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        config: OverlayConfig,
        slots: Vec<Slot>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut fixed: [Slot; 2] = [None, None];
        for (slot, restored) in fixed.iter_mut().zip(slots) {
            *slot = restored;
        }
        OverlayPanel {
            state,
            workspace,
            config,
            slots: fixed,
            active: false,
            fade_at: Instant::now() - std::time::Duration::from_secs_f32(tokens::EASE_SECS),
            dim_scrub: ScrubState::default(),
            value_edit: panel::ValueEdit::default(),
            focus: cx.focus_handle(),
            tab_panel: None,
            introduced: false,
        }
    }

    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    fn strip_lead(&self) -> Option<&Arc<dyn PanelView>> {
        self.slots[0].as_ref()
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        composite::edit_config(&mut self.config, &self.tab_panel, cx, |config| {
            config.revealed = !config.revealed
        });

        if let Some(overlay) = &self.slots[1] {
            overlay.set_active(self.active && self.config.revealed, window, cx);
        }
        self.fade_at = Instant::now();
        cx.notify();
    }

    fn set_slot(&mut self, ix: usize, slot: Slot, cx: &mut Context<Self>) {
        self.slots[ix] = slot;
        self.slots_changed(cx);
    }

    fn slots_changed(&mut self, cx: &mut Context<Self>) {
        self.introduced = false;
        composite::layout_changed(&self.tab_panel, cx);
        cx.notify();
    }

    fn swap(&mut self, old: EntityId, slot: Slot, cx: &mut Context<Self>) -> bool {
        if !composite::swap_slot(&mut self.slots, old, slot) {
            return false;
        }

        self.slots_changed(cx);
        true
    }

    fn slot_control(
        &self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let child = self.slots[ix].clone()?;
        let role = if ix == 0 {
            "composite-slot-main"
        } else {
            "overlay-slot-overlay"
        };
        Some(
            composite::slot_button(
                ("overlay-slot", ix),
                child,
                Some(role),
                self.state.clone(),
                self.workspace.clone(),
                move |this: &mut Self, panel, cx| this.set_slot(ix, Some(panel), cx),
                |menu, _| menu,
                window,
                cx,
            )
            .into_any_element(),
        )
    }

    fn set_dim(&mut self, fraction: f32, cx: &mut Context<Self>) {
        composite::edit_config(&mut self.config, &self.tab_panel, cx, |config| {
            config.dim = fraction
        });
        cx.notify();
    }

    fn slot_content(&self, ix: usize, window: &Window, cx: &mut Context<Self>) -> Div {
        match &self.slots[ix] {
            Some(child) => composite::menu_routed_slot(child, &self.tab_panel, window, cx),
            None => {
                let weak = cx.entity().downgrade();
                composite::empty_slot(
                    if ix == 0 {
                        "overlay-add-0"
                    } else {
                        "overlay-add-1"
                    },
                    self.state.clone(),
                    self.workspace.clone(),
                    cx.entity_id(),
                    move |panel, _, cx| {
                        if let Some(this) = weak.upgrade() {
                            this.update(cx, |this, cx| this.set_slot(ix, Some(panel), cx));
                        }
                    },
                )
            }
        }
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let overlay_title = rox_i18n::t!("overlay-title");
        composite::report_hosted(
            self.slots.iter().flatten(),
            self.config
                .chrome
                .title
                .as_deref()
                .unwrap_or(&overlay_title),
            cx,
        );

        let u = rox_core::settings::motion_progress(self.fade_at, tokens::EASE_SECS);
        if u < 1.0 {
            window.request_animation_frame();
        }
        let u = u * u * (3.0 - 2.0 * u);
        let overlay_alpha = if self.config.revealed { u } else { 1.0 - u };

        let root = div()
            .size_full()
            .relative()
            .bg(palette::bg_root())
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if key.key != "tab"
                    || key.modifiers.control
                    || key.modifiers.alt
                    || key.modifiers.platform
                {
                    return;
                }
                if !this.focus.contains_focused(window, cx) {
                    return;
                }
                cx.stop_propagation();
                this.toggle(window, cx);
            }))
            // Keys dispatch along the focus path only, so a stray click pulls focus here for Tab.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    if !this.focus.contains_focused(window, cx) {
                        window.focus(&this.focus);
                    }
                }),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .overflow_hidden()
                    .children(crate::composition_window::outline::probe(
                        cx.entity_id(),
                        0,
                        cx,
                    ))
                    .child(self.slot_content(0, window, cx)),
            );

        let root = if overlay_alpha > 0.001 {
            root.child(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(overlay_alpha)
                    .child(div().absolute().inset_0().bg(palette::alpha(
                        palette::bg_root_opaque(),
                        (self.config.dim.clamp(0.0, 1.0) * 255.0).round() as u8,
                    )))
                    // Occluded so clicks never fall through to the dimmed main.
                    .child(
                        div().absolute().inset_0().p(OVERLAY_INSET).child(
                            div()
                                .size_full()
                                .children(crate::composition_window::outline::probe(
                                    cx.entity_id(),
                                    1,
                                    cx,
                                ))
                                .rounded(tokens::RADIUS)
                                .overflow_hidden()
                                .border_1()
                                .border_color(palette::border())
                                .when(self.slots[1].is_none(), |d| d.bg(palette::bg_root()))
                                .shadow_md()
                                .occlude()
                                .child(self.slot_content(1, window, cx)),
                        ),
                    ),
            )
        } else {
            root
        };

        if self.config.chrome.controls_hidden() {
            return root;
        }

        let level = composite::level(cx.entity_id(), cx);
        let toggle = cx.entity().downgrade();
        let controls = composite::corner_controls(level)
            .child(
                Button::new("overlay-toggle")
                    .icon(Icon::default().path(icons::LAYERS))
                    .small()
                    .ghost()
                    .tooltip(rox_i18n::t!("overlay-toggle"))
                    .on_click(move |_, window, cx| {
                        if let Some(this) = toggle.upgrade() {
                            this.update(cx, |this, cx| this.toggle(window, cx));
                        }
                    }),
            )
            .children(self.slot_control(1, window, cx))
            .children(self.slot_control(0, window, cx));
        let parent = composite::parent_button(rox_i18n::t!("overlay-title"), window, cx);
        root.child(controls)
            .child(composite::parent_controls(level).child(parent))
    }
}

impl PanelSettings for OverlayPanel {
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

    fn behavior_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let dim = self.config.dim.clamp(0.0, 1.0);
        vec![Section::bare(q, |rows| {
            rows.keyed(
                "overlay-dim",
                &["darken", "percent", "scrim"],
                settings_ui::scalar(
                    &self.dim_scrub,
                    &self.value_edit,
                    dim * 100.0,
                    settings_ui::span(0., 100., "%").hard(),
                    |this: &mut Self, percent, cx| this.set_dim(percent / 100.0, cx),
                    cx,
                ),
            )
        })]
    }
}

impl composite::Slots for OverlayPanel {
    fn remove_child(
        &mut self,
        old: EntityId,
        cx: &mut Context<Self>,
    ) -> Option<(usize, Arc<dyn PanelView>)> {
        let taken = composite::take_slot(&mut self.slots, old)?;
        self.slots_changed(cx);
        Some(taken)
    }

    fn refill_child(
        &mut self,
        ix: usize,
        panel: Arc<dyn PanelView>,
        cx: &mut Context<Self>,
    ) -> bool {
        let refilled = composite::refill_slot(&mut self.slots, ix, panel);
        if refilled {
            self.slots_changed(cx);
        }
        refilled
    }
}

impl composite::Hosting for OverlayPanel {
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

impl EventEmitter<PanelEvent> for OverlayPanel {}

impl Focusable for OverlayPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for OverlayPanel {
    fn panel_name(&self) -> &'static str {
        "overlay"
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        composite::open_slot_settings(&self.slots, window, cx);
    }

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("overlay-title"),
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
        self.active = active;
        if let Some(main) = &self.slots[0] {
            main.set_active(active, window, cx);
        }
        if let Some(overlay) = &self.slots[1] {
            overlay.set_active(active && self.config.revealed, window, cx);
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
        state.children = composite::dump_slots(&self.slots, cx);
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
        for child in self.slots.iter().flatten() {
            child.on_removed(window, cx);
        }
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let toggle = cx.entity().downgrade();
        let menu = menu.item(
            PopupMenuItem::new(rox_i18n::t!("overlay-toggle"))
                .icon(Icon::default().path(icons::LAYERS))
                .on_click(move |_, window, cx| {
                    if let Some(this) = toggle.upgrade() {
                        this.update(cx, |this, cx| this.toggle(window, cx));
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

impl Render for OverlayPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        composite::introduce_slots(
            self.slots.iter().flatten(),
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
