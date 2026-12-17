use crate::TabPanel;
use crate::resizable::PANEL_MIN_SIZE;
use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, EntityId, EventEmitter,
    FocusHandle, Focusable, Global, Hsla, IntoElement, Pixels, Render, SharedString, Size,
    Subscription, WeakEntity, Window,
};
use gpui_component::{button::Button, menu::PopupMenu};
use std::{collections::HashMap, sync::Arc};

use super::{DockArea, PanelInfo, PanelState, invalid_panel::InvalidPanel};

pub enum PanelEvent {
    ZoomIn,
    ZoomOut,
    LayoutChanged,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelStyle {
    #[default]
    Auto,
    TabBar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitleStyle {
    pub background: Hsla,
    pub foreground: Hsla,
}

#[derive(Clone, Copy, Default)]
pub enum PanelControl {
    Both,
    #[default]
    Menu,
    Toolbar,
}

impl PanelControl {
    #[inline]
    pub fn toolbar_visible(&self) -> bool {
        matches!(self, PanelControl::Both | PanelControl::Toolbar)
    }

    #[inline]
    pub fn menu_visible(&self) -> bool {
        matches!(self, PanelControl::Both | PanelControl::Menu)
    }
}

#[allow(unused_variables)]
pub trait Panel: EventEmitter<PanelEvent> + Render + Focusable {
    /// Serialized into saved layouts, so it must not change once defined.
    fn panel_name(&self) -> &'static str;

    fn tab_name(&self, cx: &App) -> Option<SharedString> {
        None
    }

    fn title(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rox_i18n::t!("dock-unnamed")
    }

    fn title_style(&self, cx: &App) -> Option<TitleStyle> {
        None
    }

    fn title_suffix(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        None::<gpui::Div>
    }

    fn locked(&self, cx: &App) -> bool {
        false
    }

    fn closable(&self, cx: &App) -> bool {
        true
    }

    fn zoomable(&self, cx: &App) -> Option<PanelControl> {
        Some(PanelControl::Menu)
    }

    fn visible(&self, cx: &App) -> bool {
        true
    }

    fn min_size(&self, cx: &App) -> Size<Pixels> {
        gpui::size(PANEL_MIN_SIZE, PANEL_MIN_SIZE)
    }

    fn max_size(&self, cx: &App) -> Size<Pixels> {
        let _ = cx;
        gpui::size(Pixels::MAX, Pixels::MAX)
    }

    fn accepts_drop(&self, cx: &App) -> bool {
        let _ = cx;
        false
    }

    fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {}

    fn set_zoomed(&mut self, zoomed: bool, window: &mut Window, cx: &mut Context<Self>) {}

    fn on_added_to(
        &mut self,
        tab_panel: WeakEntity<TabPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
    }

    fn on_removed(&mut self, window: &mut Window, cx: &mut Context<Self>) {}

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {}

    fn dropdown_menu(
        &mut self,
        this: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        this
    }

    fn toolbar_buttons(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<Button>> {
        None
    }

    fn dump(&self, cx: &App) -> PanelState {
        PanelState::new(self)
    }

    fn inner_padding(&self, cx: &App) -> bool {
        true
    }
}

#[allow(unused_variables)]
pub trait PanelView: 'static + Send + Sync {
    fn panel_name(&self, cx: &App) -> &'static str;
    fn panel_id(&self, cx: &App) -> EntityId;
    fn tab_name(&self, cx: &App) -> Option<SharedString>;
    fn title(&self, window: &mut Window, cx: &mut App) -> AnyElement;
    fn title_suffix(&self, window: &mut Window, cx: &mut App) -> Option<AnyElement>;
    fn title_style(&self, cx: &App) -> Option<TitleStyle>;
    fn locked(&self, cx: &App) -> bool;
    fn closable(&self, cx: &App) -> bool;
    fn zoomable(&self, cx: &App) -> Option<PanelControl>;
    fn visible(&self, cx: &App) -> bool;
    fn min_size(&self, cx: &App) -> Size<Pixels>;
    fn max_size(&self, cx: &App) -> Size<Pixels>;
    fn accepts_drop(&self, cx: &App) -> bool;
    fn set_active(&self, active: bool, window: &mut Window, cx: &mut App);
    fn set_zoomed(&self, zoomed: bool, window: &mut Window, cx: &mut App);
    fn on_added_to(&self, tab_panel: WeakEntity<TabPanel>, window: &mut Window, cx: &mut App);
    fn on_removed(&self, window: &mut Window, cx: &mut App);
    fn open_settings(&self, window: &mut Window, cx: &mut App);
    fn dropdown_menu(&self, menu: PopupMenu, window: &mut Window, cx: &mut App) -> PopupMenu;
    fn toolbar_buttons(&self, window: &mut Window, cx: &mut App) -> Option<Vec<Button>>;
    fn view(&self) -> AnyView;
    fn focus_handle(&self, cx: &App) -> FocusHandle;
    fn dump(&self, cx: &App) -> PanelState;
    fn inner_padding(&self, cx: &App) -> bool;

    fn notify_on_change(&self, watcher: EntityId, cx: &mut App) -> Subscription;
}

impl<T: Panel> PanelView for Entity<T> {
    fn panel_name(&self, cx: &App) -> &'static str {
        self.read(cx).panel_name()
    }

    fn panel_id(&self, _: &App) -> EntityId {
        self.entity_id()
    }

    fn tab_name(&self, cx: &App) -> Option<SharedString> {
        self.read(cx).tab_name(cx)
    }

    fn title(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        self.update(cx, |this, cx| this.title(window, cx).into_any_element())
    }

    fn title_suffix(&self, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        self.update(cx, |this, cx| {
            this.title_suffix(window, cx)
                .map(|el| el.into_any_element())
        })
    }

    fn title_style(&self, cx: &App) -> Option<TitleStyle> {
        self.read(cx).title_style(cx)
    }

    fn locked(&self, cx: &App) -> bool {
        self.read(cx).locked(cx)
    }

    fn closable(&self, cx: &App) -> bool {
        self.read(cx).closable(cx)
    }

    fn zoomable(&self, cx: &App) -> Option<PanelControl> {
        self.read(cx).zoomable(cx)
    }

    fn visible(&self, cx: &App) -> bool {
        self.read(cx).visible(cx)
    }

    fn min_size(&self, cx: &App) -> Size<Pixels> {
        self.read(cx).min_size(cx)
    }

    fn max_size(&self, cx: &App) -> Size<Pixels> {
        self.read(cx).max_size(cx)
    }

    fn accepts_drop(&self, cx: &App) -> bool {
        self.read(cx).accepts_drop(cx)
    }

    fn set_active(&self, active: bool, window: &mut Window, cx: &mut App) {
        self.update(cx, |this, cx| {
            this.set_active(active, window, cx);
        })
    }

    fn set_zoomed(&self, zoomed: bool, window: &mut Window, cx: &mut App) {
        self.update(cx, |this, cx| {
            this.set_zoomed(zoomed, window, cx);
        })
    }

    fn on_added_to(&self, tab_panel: WeakEntity<TabPanel>, window: &mut Window, cx: &mut App) {
        crate::note_owner(self.entity_id(), tab_panel.clone(), cx);
        self.update(cx, |this, cx| this.on_added_to(tab_panel, window, cx));
    }

    fn on_removed(&self, window: &mut Window, cx: &mut App) {
        self.update(cx, |this, cx| this.on_removed(window, cx));
    }

    fn open_settings(&self, window: &mut Window, cx: &mut App) {
        self.update(cx, |this, cx| this.open_settings(window, cx));
    }

    fn dropdown_menu(&self, menu: PopupMenu, window: &mut Window, cx: &mut App) -> PopupMenu {
        self.update(cx, |this, cx| this.dropdown_menu(menu, window, cx))
    }

    fn toolbar_buttons(&self, window: &mut Window, cx: &mut App) -> Option<Vec<Button>> {
        self.update(cx, |this, cx| this.toolbar_buttons(window, cx))
    }

    fn view(&self) -> AnyView {
        self.clone().into()
    }

    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.read(cx).focus_handle(cx)
    }

    fn dump(&self, cx: &App) -> PanelState {
        self.read(cx).dump(cx)
    }

    fn inner_padding(&self, cx: &App) -> bool {
        self.read(cx).inner_padding(cx)
    }

    fn notify_on_change(&self, watcher: EntityId, cx: &mut App) -> Subscription {
        // Compared, not forwarded: a blind forward would bounce notifies between the two forever.
        let mut last = TabFace::of(self, cx);
        cx.observe(self, move |panel, cx| {
            let face = TabFace::of(&panel, cx);
            if face != last {
                last = face;
                cx.notify(watcher);
            }
        })
    }
}

#[derive(PartialEq)]
struct TabFace {
    tab_name: Option<SharedString>,
    visible: bool,
    locked: bool,
    closable: bool,
    title_style: Option<TitleStyle>,
}

impl TabFace {
    fn of(panel: &dyn PanelView, cx: &App) -> Self {
        TabFace {
            tab_name: panel.tab_name(cx),
            visible: panel.visible(cx),
            locked: panel.locked(cx),
            closable: panel.closable(cx),
            title_style: panel.title_style(cx),
        }
    }
}

impl From<&dyn PanelView> for AnyView {
    fn from(handle: &dyn PanelView) -> Self {
        handle.view()
    }
}

impl<T: Panel> From<&dyn PanelView> for Entity<T> {
    fn from(value: &dyn PanelView) -> Self {
        value.view().downcast::<T>().unwrap()
    }
}

impl PartialEq for dyn PanelView {
    fn eq(&self, other: &Self) -> bool {
        self.view() == other.view()
    }
}

pub struct PanelRegistry {
    pub(super) items: HashMap<
        String,
        Arc<
            dyn Fn(
                WeakEntity<DockArea>,
                &PanelState,
                &PanelInfo,
                &mut Window,
                &mut App,
            ) -> Box<dyn PanelView>,
        >,
    >,
}
impl PanelRegistry {
    pub(crate) fn init(cx: &mut App) {
        if let None = cx.try_global::<PanelRegistry>() {
            cx.set_global(PanelRegistry::new());
        }
    }

    pub fn new() -> Self {
        Self {
            items: HashMap::new(),
        }
    }

    pub fn global(cx: &App) -> &Self {
        cx.global::<PanelRegistry>()
    }

    pub fn global_mut(cx: &mut App) -> &mut Self {
        cx.global_mut::<PanelRegistry>()
    }

    pub fn build_panel(
        panel_name: &str,
        dock_area: WeakEntity<DockArea>,
        panel_state: &PanelState,
        panel_info: &PanelInfo,
        window: &mut Window,
        cx: &mut App,
    ) -> Box<dyn PanelView> {
        if let Some(view) = Self::global(cx)
            .items
            .get(panel_name)
            .cloned()
            .map(|f| f(dock_area, panel_state, panel_info, window, cx))
        {
            return view;
        } else {
            Box::new(cx.new(|cx| InvalidPanel::new(&panel_name, panel_state.clone(), window, cx)))
        }
    }
}
impl Global for PanelRegistry {}

pub fn register_panel<F>(cx: &mut App, panel_name: &str, deserialize: F)
where
    F: Fn(
            WeakEntity<DockArea>,
            &PanelState,
            &PanelInfo,
            &mut Window,
            &mut App,
        ) -> Box<dyn PanelView>
        + 'static,
{
    PanelRegistry::init(cx);
    PanelRegistry::global_mut(cx)
        .items
        .insert(panel_name.to_string(), Arc::new(deserialize));
}

type MarkFn = dyn Fn(&dyn PanelView, &mut Window, &mut App) -> Option<AnyElement>;

/// What the app shows beside a panel's name on its tab or header, such as a mark that the panel
/// is being sent to another program.
struct TabMarks(std::rc::Rc<MarkFn>);

impl Global for TabMarks {}

pub fn set_tab_marks(
    mark: impl Fn(&dyn PanelView, &mut Window, &mut App) -> Option<AnyElement> + 'static,
    cx: &mut App,
) {
    cx.set_global(TabMarks(std::rc::Rc::new(mark)));
}

pub(crate) fn tab_mark(
    panel: &dyn PanelView,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let mark = cx.try_global::<TabMarks>()?.0.clone();
    mark(panel, window, cx)
}
