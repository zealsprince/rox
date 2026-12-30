use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyEntity, App, Bounds, Context, Div, Entity, EntityId, FocusHandle,
    Focusable as _, Global, Hsla, KeyBinding, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PathPromptOptions, ScrollAnchor, ScrollHandle, SharedString,
    Subscription, Task, WeakEntity, Window, WindowHandle, actions, canvas, div, prelude::*, px,
    size, svg,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::{Icon, Root, Sizable as _};

use crate::openers::{PresetApply, Rebuilt};
use crate::panel::shader::{ShaderError, ShaderFault};
use crate::panel::{self, AppState, PanelChrome, PanelSettings, ScrubState, shader};
use crate::query::search::{SearchBox, SearchEvent};
use rox_core::settings;
use rox_design::assets::{builtin_icons, icons};
use rox_design::palette::{self, LetterCase, Palette, PanelTheme, ROLES, Side, Sides};
use rox_design::tokens;
use rox_services::backdrop::WindowBackdrop;
// The frame sliders' ceilings are shared with the app settings window.
use crate::signal_ui::{self, routes::RouteEditState};
use rox_core::settings::panel_presets::{PresetEntry, PresetScope, SaveScope};
use rox_core::settings::{BORDER_MAX, MARGIN_MAX, PADDING_MAX, PanelPreset, ROUNDING_MAX};
use rox_dock::{PanelState, PanelView, TabPanel};
use rox_panel_kit::PlaceholderKey as _;
use rox_panel_kit::nav_width;
use rox_panel_kit::ui::{
    self as settings_ui, PageBody, Query, SECTION_GAP, Section, Seg, SidesScrub, grid_columns,
    kbd_line, page_width, section, sidebar, small_button,
};
use rox_viz::signal::Route;

mod send;

actions!(panel_settings, [Rename, SavePreset]);

#[macro_export]
macro_rules! opens_settings {
    () => {
        fn open_settings(&mut self, _: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
            // Deferred: the entity is leased for this update, and `open` reads it, which would
            // panic.
            let panel = cx.entity();
            cx.defer(move |cx| $crate::panel_settings::open(panel, cx));
        }
    };
}

/// The chrome methods most panels share: `tab_name`, `locked`, `max_size` and `dump`, all read
/// from a `config` field that holds a `chrome: PanelChrome` and serializes. The panel still
/// writes `min_size`, since `max_size` builds on it.
///
/// `chrome_panel!(own dump)` leaves `dump` out, for a panel that saves more than its config.
/// A panel whose title, lock or size works any other way writes these methods by hand instead.
#[macro_export]
macro_rules! chrome_panel {
    () => {
        $crate::chrome_panel!(own dump);

        fn dump(&self, _cx: &gpui::App) -> rox_dock::PanelState {
            let mut state = rox_dock::PanelState::new(self);
            state.info = rox_dock::PanelInfo::panel(
                serde_json::to_value(&self.config).unwrap_or(serde_json::Value::Null),
            );
            state
        }
    };

    (own dump) => {
        fn tab_name(&self, _cx: &gpui::App) -> Option<gpui::SharedString> {
            self.config
                .chrome
                .title
                .clone()
                .map(gpui::SharedString::from)
        }

        fn locked(&self, _cx: &gpui::App) -> bool {
            self.config.chrome.locked
        }

        fn max_size(&self, cx: &gpui::App) -> gpui::Size<gpui::Pixels> {
            $crate::panel::chrome_max_size(&self.config.chrome, self.min_size(cx))
        }
    };
}

const RENAME_CONTEXT: &str = "PanelRename";
const PRESET_CONTEXT: &str = "PanelSavePreset";

pub fn bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("enter", Rename, Some(RENAME_CONTEXT)),
        KeyBinding::new("enter", SavePreset, Some(PRESET_CONTEXT)),
    ]
}

#[derive(Default)]
struct OpenPanelSettings(HashMap<EntityId, WindowHandle<Root>>);

impl Global for OpenPanelSettings {}

#[derive(Default)]
struct PresetMarks {
    applied: HashMap<EntityId, PanelPreset>,
}

impl Global for PresetMarks {}

impl PresetMarks {
    fn note(&mut self, from: EntityId, to: EntityId, named: Option<PanelPreset>) {
        self.applied.remove(&from);
        if let Some(named) = named {
            self.applied.insert(to, named);
        }
    }

    fn applied(&self, id: EntityId) -> Option<&PanelPreset> {
        self.applied.get(&id)
    }
}

pub fn note_preset_apply(
    from: EntityId,
    rebuilt: EntityId,
    named: Option<PanelPreset>,
    cx: &mut App,
) {
    cx.default_global::<PresetMarks>()
        .note(from, rebuilt, named);
}

/// What the settings, rename and save-preset windows need from their panel. The windows hold
/// this instead of `WeakEntity<P>`, so they compile once rather than once per panel type.
trait SettingsTarget: Send + Sync {
    fn entity_id(&self) -> EntityId;

    fn alive(&self) -> bool;

    fn view(&self) -> Option<Arc<dyn PanelView>>;

    fn read(&self, cx: &App) -> Option<Facts>;

    fn dump(&self, cx: &App) -> Option<PanelState>;

    fn edit(&self, edit: Edit<'_>, cx: &mut App);

    fn sections(
        &self,
        which: Sections,
        q: &Query,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Section>;

    fn page_body(
        &self,
        page: &'static str,
        q: &Query,
        window: &mut Window,
        cx: &mut App,
    ) -> PageBody;

    fn observe(&self, cx: &mut Context<PanelSettingsWindow>) -> Option<Subscription>;

    /// The same kind of panel after a preset rebuilt it, or None for another kind.
    fn retarget(&self, rebuilt: &Arc<dyn PanelView>) -> Option<Target>;
}

type Target = Arc<dyn SettingsTarget>;

fn target<P: PanelSettings>(panel: &Entity<P>) -> Target {
    Arc::new(panel.downgrade())
}

/// The panel's plain answers, read in one go.
struct Facts {
    name: &'static str,
    state: AppState,
    custom_title: Option<String>,
    chrome: PanelChrome,
    theme: PanelTheme,
    own_font: bool,
    slider: bool,
    composite: bool,
    pages: &'static [(&'static str, &'static str)],
    surface_shader: bool,
}

impl Facts {
    /// The title the panel shows: its own, or its kind's display name.
    fn label(&self) -> String {
        self.custom_title
            .clone()
            .unwrap_or_else(|| panel::display_name(self.name))
    }
}

enum Edit<'a> {
    Locked(bool),
    Anchor(bool),
    HideControls(bool),
    MinWidth(Option<f32>),
    MinHeight(Option<f32>),
    MaxWidth(Option<f32>),
    MaxHeight(Option<f32>),
    Title(Option<String>),
    Theme(Box<dyn FnOnce(&mut PanelTheme) + 'a>),
    /// Edits the chrome in place and notifies.
    Chrome(Box<dyn FnOnce(&mut PanelChrome) + 'a>),
}

#[derive(Clone, Copy)]
enum Sections {
    Appearance,
    Behavior,
}

impl<P: PanelSettings> SettingsTarget for WeakEntity<P> {
    fn entity_id(&self) -> EntityId {
        gpui::AnyWeakEntity::entity_id(self)
    }

    fn alive(&self) -> bool {
        self.upgrade().is_some()
    }

    fn view(&self) -> Option<Arc<dyn PanelView>> {
        Some(Arc::new(self.upgrade()?))
    }

    fn read(&self, cx: &App) -> Option<Facts> {
        let panel = self.upgrade()?;
        let panel = panel.read(cx);
        Some(Facts {
            name: panel.panel_name(),
            state: panel.state(),
            custom_title: panel.custom_title().map(str::to_owned),
            chrome: panel.chrome().clone(),
            theme: panel.theme(),
            own_font: panel.has_own_font(),
            slider: panel.has_slider(),
            composite: panel.composite(),
            pages: panel.pages(),
            surface_shader: panel.surface_shader(),
        })
    }

    fn dump(&self, cx: &App) -> Option<PanelState> {
        Some(self.upgrade()?.read(cx).dump(cx))
    }

    fn edit(&self, edit: Edit<'_>, cx: &mut App) {
        let Some(panel) = self.upgrade() else {
            return;
        };
        panel.update(cx, |panel, cx| match edit {
            Edit::Locked(on) => panel.set_locked(on, cx),
            Edit::Anchor(on) => panel.set_anchor(on, cx),
            Edit::HideControls(on) => panel.set_hide_controls(on, cx),
            Edit::MinWidth(px) => panel.set_min_width(px, cx),
            Edit::MinHeight(px) => panel.set_min_height(px, cx),
            Edit::MaxWidth(px) => panel.set_max_width(px, cx),
            Edit::MaxHeight(px) => panel.set_max_height(px, cx),
            Edit::Title(title) => panel.set_custom_title(title, cx),

            Edit::Theme(edit) => {
                let mut theme = panel.theme();
                edit(&mut theme);
                panel.set_theme(theme, cx);
            }

            Edit::Chrome(edit) => {
                edit(panel.chrome_mut());
                cx.notify();
            }
        });
    }

    fn sections(
        &self,
        which: Sections,
        q: &Query,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Section> {
        let Some(panel) = self.upgrade() else {
            return Vec::new();
        };
        panel.update(cx, |panel, cx| match which {
            Sections::Appearance => panel.appearance_section(q, window, cx),
            Sections::Behavior => panel.behavior_section(q, window, cx),
        })
    }

    fn page_body(
        &self,
        page: &'static str,
        q: &Query,
        window: &mut Window,
        cx: &mut App,
    ) -> PageBody {
        let Some(panel) = self.upgrade() else {
            return PageBody::new();
        };
        panel.update(cx, |panel, cx| panel.page_body(page, q, window, cx))
    }

    fn observe(&self, cx: &mut Context<PanelSettingsWindow>) -> Option<Subscription> {
        let panel = self.upgrade()?;
        Some(cx.observe(&panel, |this, _, cx| this.follow(cx)))
    }

    fn retarget(&self, rebuilt: &Arc<dyn PanelView>) -> Option<Target> {
        let panel = rebuilt.view().downcast::<P>().ok()?;
        Some(target(&panel))
    }
}

pub fn settings_item<P: PanelSettings>(menu: PopupMenu, panel: &Entity<P>, _cx: &App) -> PopupMenu {
    settings_row(menu, target(panel), panel.clone().into())
}

// The target is weak, so `keep` is what holds the panel alive for as long as the menu is.
fn settings_row(menu: PopupMenu, panel: Target, keep: AnyEntity) -> PopupMenu {
    menu.item(
        PopupMenuItem::new(rox_i18n::t!("panel-settings"))
            .icon(Icon::default().path(icons::SETTINGS))
            .on_click(move |_, _, cx| {
                let _ = &keep;
                open_target(panel.clone(), cx);
            }),
    )
}

/// Where these pages are among the shared pages that lead the nav.
const APPEARANCE_PAGE: usize = 0;
const BEHAVIOR_PAGE: usize = 1;

/// The page a panel's settings were asked to open on, and what to scroll to there.
#[derive(Default)]
struct RequestedPage(HashMap<EntityId, (usize, Landing)>);

#[derive(Clone, Copy)]
enum Landing {
    Top,
    Section(&'static str),
    /// The colors, with these roles marked: one bit each, in the order of [`ROLES`].
    Roles(u32),
}

impl Global for RequestedPage {}

pub fn open_page<P: PanelSettings>(panel: Entity<P>, page: &str, cx: &mut App) {
    let index = panel
        .read(cx)
        .pages()
        .iter()
        .position(|(label, _)| *label == page);
    if let Some(index) = index {
        // The shared pages lead the nav, so a panel's own pages start at 3.
        cx.default_global::<RequestedPage>()
            .0
            .insert(panel.entity_id(), (index + 3, Landing::Top));
    }
    open(panel, cx);
}

/// Opens the panel's settings on the Behavior page, scrolled to the one of the panel's own
/// sections there that goes by `section`.
pub fn open_section<P: PanelSettings>(panel: Entity<P>, section: &'static str, cx: &mut App) {
    cx.default_global::<RequestedPage>().0.insert(
        panel.entity_id(),
        (BEHAVIOR_PAGE, Landing::Section(section)),
    );
    open(panel, cx);
}

/// Has the settings of the panel with this id open on its colors, with the roles in `roles`
/// marked, the next time they're asked for.
pub fn request_roles(panel: EntityId, roles: u32, cx: &mut App) {
    cx.default_global::<RequestedPage>()
        .0
        .insert(panel, (APPEARANCE_PAGE, Landing::Roles(roles)));
}

/// Whether a page of this panel's settings was asked for and hasn't been shown yet.
pub fn asked_for(panel: EntityId, cx: &App) -> bool {
    cx.try_global::<RequestedPage>()
        .is_some_and(|asked| asked.0.contains_key(&panel))
}

pub fn open<P: PanelSettings>(panel: Entity<P>, cx: &mut App) {
    open_target(target(&panel), cx);
}

fn open_target(panel: Target, cx: &mut App) {
    let id = panel.entity_id();
    if let Some(handle) = cx
        .try_global::<OpenPanelSettings>()
        .and_then(|open| open.0.get(&id).copied())
        && handle
            .update(cx, |_, window, _| {
                window.activate_window();
                // A page asked for is read as the window draws.
                window.refresh();
            })
            .is_ok()
    {
        return;
    }
    let Some(facts) = panel.read(cx) else {
        return;
    };
    let name = facts.name;
    let title = move || {
        rox_i18n::t!(
            "panel-settings-window-title",
            panel = panel::display_name(name)
        )
    };

    let min = settings_ui::MIN_SIZE;
    let (width, height) = settings::Settings::load()
        .windows
        .panel_settings
        .filter(|s| s.width >= f32::from(min.width) && s.height >= f32::from(min.height))
        .map(|s| (s.width, s.height))
        .unwrap_or((640., 480.));
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let state = facts.state;
    let handle = crate::panel::open_child_window(
        cx,
        title,
        bounds,
        Some(settings_ui::MIN_SIZE),
        move |window, cx| cx.new(|cx| PanelSettingsWindow::new(panel, state, window, cx)),
    );
    cx.default_global::<OpenPanelSettings>()
        .0
        .insert(id, handle);
}

/// A page of the app's settings a panel asked for, with the search to run on it or the
/// section to open it at.
pub struct AppPage {
    pub key: &'static str,
    pub search: Option<SharedString>,
    pub section: Option<&'static str>,
}

#[derive(Default)]
struct RequestedAppPage(Option<AppPage>);

impl Global for RequestedAppPage {}

/// The settings window tests this against its own type, so a rename can't break the jump.
pub const SETTINGS_ACTION: &str = "rox::OpenSettings";

pub fn open_app_page(key: &'static str, window: &mut Window, cx: &mut App) {
    open_app_rows(key, None, None, window, cx);
}

pub fn open_app_search(key: &'static str, search: SharedString, window: &mut Window, cx: &mut App) {
    open_app_rows(key, Some(search), None, window, cx);
}

/// Opens the page scrolled to the section a page gave that name.
pub fn open_app_section(
    key: &'static str,
    section: &'static str,
    window: &mut Window,
    cx: &mut App,
) {
    open_app_rows(key, None, Some(section), window, cx);
}

fn open_app_rows(
    key: &'static str,
    search: Option<SharedString>,
    section: Option<&'static str>,
    window: &mut Window,
    cx: &mut App,
) {
    cx.set_global(RequestedAppPage(Some(AppPage {
        key,
        search,
        section,
    })));

    let Ok(action) = cx.build_action(SETTINGS_ACTION, None) else {
        log::warn!("the settings window's action is not registered");
        return;
    };

    window.dispatch_action(action, cx);
}

pub fn requested_app_page(cx: &mut App) -> Option<AppPage> {
    cx.default_global::<RequestedAppPage>().0.take()
}

const PENDING_LINES: usize = 400;

/// How much of a shader error its banner shows.
const ERROR_LINES: usize = 8;

/// Layouts and bundles carry shaders as plain WGSL, so a person reads the code here first.
pub fn pending_shader(
    id: &'static str,
    source: &str,
    path: Option<&Path>,
    approve: impl Fn(&settings_ui::Press, &mut Window, &mut App) + 'static,
    turn_off: impl Fn(&settings_ui::Press, &mut Window, &mut App) + 'static,
) -> Div {
    let lines: Vec<String> = source
        .lines()
        .take(PENDING_LINES)
        .map(str::to_string)
        .collect();
    let clipped = source.lines().count().saturating_sub(lines.len());
    let origin: SharedString = match path {
        Some(path) => rox_i18n::t!(
            "shader-pending-origin-file",
            path = path.display().to_string()
        ),
        None => rox_i18n::t!("shader-pending-origin-inline"),
    };
    let listing = div()
        .id(id)
        .max_h(px(280.))
        .overflow_y_scroll()
        .p(tokens::SPACE_SM)
        .rounded(tokens::RADIUS)
        .bg(palette::bg_control())
        .flex()
        .flex_col()
        .text_xs()
        .text_color(palette::text_muted())
        .children(lines)
        .when(clipped > 0, |listing| {
            listing.child(div().text_color(palette::text_faint()).child(rox_i18n::t!(
                "shader-pending-more-lines",
                count = clipped as u64
            )))
        });
    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_MD)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("shader-confirm-arrived"))
                .child(origin)
                .child(rox_i18n::t!(
                    "shader-confirm-hash",
                    hash = shader::fingerprint(source).to_string()
                )),
        )
        .child(listing)
        // The approval gate: a workspace can't redraw what these two buttons show.
        .child(builtin_icons(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(small_button(
                    rox_i18n::t!("panel-approve"),
                    icons::CHECK,
                    false,
                    approve,
                ))
                .child(small_button(
                    rox_i18n::t!("panel-turn-off"),
                    icons::CLOSE,
                    false,
                    turn_off,
                )),
        ))
}

#[derive(Default)]
pub struct ShaderNameField {
    input: Option<Entity<InputState>>,
    placeholder: String,
}

impl ShaderNameField {
    fn input(
        &mut self,
        placeholder: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<InputState> {
        if let Some(input) = self.input.clone() {
            if self.placeholder != placeholder {
                self.placeholder = placeholder.to_string();
                let text = SharedString::from(placeholder.to_string());
                input.update(cx, |input, cx| input.set_placeholder(text, window, cx));
            }
            return input;
        }
        self.placeholder = placeholder.to_string();
        let text = SharedString::from(placeholder.to_string());
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(text));
        self.input = Some(input.clone());
        input
    }

    fn value(&self, cx: &App) -> String {
        self.input
            .as_ref()
            .map(|input| input.read(cx).value().trim().to_string())
            .unwrap_or_default()
    }
}

/// A plain row, not a picker entry: inputs and the picker's popup both defer, and gpui 0.2.2 panics
/// on a deferred element that defers again.
fn save_block<P: 'static>(
    field: &mut ShaderNameField,
    fallback: &str,
    save: fn(&mut P, String, &mut Context<P>),
    window: &mut Window,
    cx: &mut Context<P>,
) -> Div {
    let input = field.input(fallback, window, cx);
    let typed = field.value(cx);
    let name = if typed.is_empty() {
        fallback.to_string()
    } else {
        typed
    };
    let replaces = settings::shader_pool_get(&name).is_some();
    let note: SharedString = if replaces {
        rox_i18n::t!("shader-save-replaces", name = name.clone())
    } else {
        rox_i18n::t!("shader-save-adds", name = name.clone())
    };
    let button = {
        let input = input.clone();
        let fallback = fallback.to_string();
        small_button(
            if replaces {
                rox_i18n::t!("shader-save-replace")
            } else {
                rox_i18n::t!("shader-save-to-workspace")
            },
            icons::PLUS,
            false,
            cx.listener(move |this, _, _, cx| {
                let typed = input.read(cx).value().trim().to_string();
                let name = if typed.is_empty() {
                    fallback.clone()
                } else {
                    typed
                };
                if name.is_empty() {
                    return;
                }
                save(this, name, cx);
            }),
        )
    };
    let row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(div().flex_1().min_w_0().child(Input::new(&input).small()))
        .child(button);
    div().flex().flex_col().gap(px(2.)).child(row).child(
        div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(note),
    )
}

fn shader_groups(overlays_only: bool) -> Vec<(bool, SharedString, SharedString)> {
    if overlays_only {
        vec![(
            true,
            rox_i18n::t!("shader-group-examples"),
            rox_i18n::t!("shader-group-this-workspace"),
        )]
    } else {
        vec![
            (
                false,
                rox_i18n::t!("shader-group-scenes"),
                rox_i18n::t!("shader-group-workspace-scenes"),
            ),
            (
                true,
                rox_i18n::t!("shader-group-overlays"),
                rox_i18n::t!("shader-group-workspace-overlays"),
            ),
        ]
    }
}

/// The line under a shader's Source row.
pub fn source_note(choice: &shader::Pick) -> SharedString {
    match choice {
        shader::Pick::Empty => rox_i18n::t!("shader-note-empty"),
        shader::Pick::Example(index) => shader::pick_blurb(*index),
        shader::Pick::Named {
            name,
            missing: true,
        } => rox_i18n::t!("shader-note-missing", name = name.clone()),
        shader::Pick::Named { .. } => rox_i18n::t!("shader-note-shared"),
        shader::Pick::File(path) => {
            rox_i18n::t!("shader-note-file", path = path.display().to_string())
        }
        shader::Pick::Custom => rox_i18n::t!("shader-note-custom"),
    }
}

pub struct ShaderSource<'a, P: 'static> {
    pub id: &'static str,
    pub name: Option<&'a str>,
    pub path: Option<&'a Path>,
    pub resolved: Option<&'a str>,
    pub clear: Option<fn(&mut P, &mut Context<P>)>,
    pub overlays_only: bool,
    pub use_example: fn(&mut P, usize, &mut Context<P>),
    pub use_named: fn(&mut P, String, &mut Context<P>),
    pub choose_file: fn(&mut P, &mut Window, &mut Context<P>),
    pub edit: fn(&mut P, &mut Window, &mut Context<P>),
    pub eject: fn(&mut P, &mut Context<P>),
    pub detach: fn(&mut P, &mut Context<P>),
    pub reload: fn(&mut P, &mut Context<P>),
    pub save: fn(&mut P, String, &mut Context<P>),
    pub field: &'a mut ShaderNameField,
    pub fallback: &'a str,
}

impl<P: 'static> ShaderSource<'_, P> {
    pub fn render(self, window: &mut Window, cx: &mut Context<P>) -> Div {
        let ShaderSource {
            id,
            name,
            path,
            resolved,
            clear,
            overlays_only,
            use_example,
            use_named,
            choose_file,
            edit,
            eject,
            detach,
            reload,
            save,
            field,
            fallback,
        } = self;
        let choice = shader::pick(name, path, resolved);

        let pool = settings::shader_pool();
        let current = choice.clone();
        let host = cx.entity().downgrade();
        let picker = settings_ui::select_field(
            SharedString::from(format!("{id}-source")),
            shader::pick_label(&choice),
            matches!(choice, shader::Pick::Empty),
        )
        .dropdown_menu(move |mut menu, _, _| {
            menu = menu.scrollable(true).max_h(px(320.));
            if let Some(clear) = clear {
                let host = host.clone();
                menu = menu.item(
                    PopupMenuItem::new(rox_i18n::t!("shader-pick-none"))
                        .checked(matches!(current, shader::Pick::Empty))
                        .on_click(move |_, _, cx| {
                            if let Some(host) = host.upgrade() {
                                host.update(cx, clear);
                            }
                        }),
                );
            }
            {
                let host = host.clone();
                menu = menu
                    .item(
                        PopupMenuItem::new(rox_i18n::t!("shader-from-file"))
                            .icon(Icon::default().path(icons::FOLDER))
                            .on_click(move |_, window, cx| {
                                if let Some(host) = host.upgrade() {
                                    host.update(cx, |this, cx| choose_file(this, window, cx));
                                }
                            }),
                    )
                    .separator();
            }

            for (overlay, examples, workspace) in shader_groups(overlays_only) {
                menu = menu.item(PopupMenuItem::label(examples));
                for (index, preset) in shader::PRESETS.iter().enumerate() {
                    if shader::overlay(preset.source) != overlay {
                        continue;
                    }
                    let host = host.clone();
                    menu = menu.item(
                        PopupMenuItem::new(preset.label)
                            .checked(current == shader::Pick::Example(index))
                            .on_click(move |_, _, cx| {
                                if let Some(host) = host.upgrade() {
                                    host.update(cx, |this, cx| use_example(this, index, cx));
                                }
                            }),
                    );
                }
                let worn: Vec<_> = pool
                    .iter()
                    .filter(|entry| shader::overlay(&entry.source) == overlay)
                    .collect();
                if worn.is_empty() {
                    continue;
                }
                menu = menu.item(PopupMenuItem::label(workspace));
                for entry in worn {
                    let host = host.clone();
                    let entry_name = entry.name.clone();
                    let checked = matches!(
                        &current,
                        shader::Pick::Named { name, .. } if name == &entry_name
                    );
                    menu = menu.item(
                        PopupMenuItem::new(entry.name.clone())
                            .checked(checked)
                            .on_click(move |_, _, cx| {
                                let entry_name = entry_name.clone();
                                if let Some(host) = host.upgrade() {
                                    host.update(cx, |this, cx| use_named(this, entry_name, cx));
                                }
                            }),
                    );
                }
            }
            menu
        });

        let note = source_note(&choice);

        let empty = matches!(choice, shader::Pick::Empty);
        let named = matches!(choice, shader::Pick::Named { .. });
        let missing = matches!(choice, shader::Pick::Named { missing: true, .. });
        let file = matches!(choice, shader::Pick::File(_));
        let actions = (!empty).then(|| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(small_button(
                    rox_i18n::t!("shader-edit-here"),
                    icons::PENCIL,
                    missing,
                    cx.listener(move |this, _, window, cx| edit(this, window, cx)),
                ))
                .when(file, |row| {
                    row.child(small_button(
                        rox_i18n::t!("shader-reload"),
                        icons::REFRESH_CW,
                        false,
                        cx.listener(move |this, _, _, cx| reload(this, cx)),
                    ))
                })
                .when(!file, |row| {
                    row.child(small_button(
                        rox_i18n::t!("shader-edit-as-file"),
                        icons::EXTERNAL_LINK,
                        missing,
                        cx.listener(move |this, _, _, cx| eject(this, cx)),
                    ))
                })
                .when(named, |row| {
                    row.child(small_button(
                        rox_i18n::t!("shader-make-private-copy"),
                        icons::COPY,
                        missing,
                        cx.listener(move |this, _, _, cx| detach(this, cx)),
                    ))
                })
        });

        let save = (!empty && !named).then(|| save_block(field, fallback, save, window, cx));

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_MD)
            .child(panel::setting_row_noted(
                rox_i18n::t!("shader-source"),
                Some(note),
                picker,
            ))
            .children(actions)
            .children(save)
    }
}

#[derive(Default)]
struct OpenRenames(HashMap<EntityId, WindowHandle<Root>>);

impl Global for OpenRenames {}

/// What a panel's menu shows of it. Taken from the panel itself, which is leased while its
/// menu builds.
#[derive(Clone)]
pub struct MenuHead {
    name: SharedString,
    locked: bool,
}

impl MenuHead {
    pub fn of<P: PanelSettings>(panel: &P, cx: &App) -> MenuHead {
        MenuHead {
            name: menu_name(
                panel.custom_title(),
                panel.default_title(),
                panel.panel_name(),
            ),
            locked: panel.locked(cx),
        }
    }

    pub fn name(&self) -> SharedString {
        self.name.clone()
    }
}

/// The name a panel's menu heads with: the one its tab shows.
pub fn menu_name(
    custom: Option<&str>,
    default: Option<SharedString>,
    panel_name: &str,
) -> SharedString {
    match (custom, default) {
        (Some(custom), _) => SharedString::from(custom.to_owned()),
        (None, Some(default)) => default,
        (None, None) => panel::display_name(panel_name).into(),
    }
}

pub fn rename_item<P: PanelSettings>(
    menu: PopupMenu,
    panel: &Entity<P>,
    this: &P,
    tab_panel: Option<WeakEntity<TabPanel>>,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let head = MenuHead::of(this, cx);
    rename_item_with(menu, panel, head, tab_panel, window, cx)
}

/// The host's section, then the section headed with the panel's own name.
pub fn rename_item_with<P: PanelSettings>(
    menu: PopupMenu,
    panel: &Entity<P>,
    head: MenuHead,
    tab_panel: Option<WeakEntity<TabPanel>>,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    if !settings::design_mode() {
        let menu = crate::openers::host_items(menu, panel.entity_id(), window, cx);
        return menu.separator().label(head.name);
    }

    let id = panel.entity_id();
    let menu = crate::openers::add_panel_submenu(menu, id, tab_panel.clone(), window, cx);
    let menu = crate::openers::host_items(menu, id, window, cx);
    let menu = rename_rows(menu, head.name, target(panel), panel.clone().into());

    let view: Arc<dyn PanelView> = Arc::new(panel.clone());
    crate::openers::replace_item(menu, view, head.locked, tab_panel, window, cx)
}

/// The panel's own rows with no heading, no host section and no Add Panel, for a host that
/// shows the panel under a row of its own.
pub fn own_rows<P: PanelSettings>(
    menu: PopupMenu,
    panel: &Entity<P>,
    head: MenuHead,
    tab_panel: Option<WeakEntity<TabPanel>>,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let menu = preset_and_rename(menu, target(panel), panel.clone().into());

    let view: Arc<dyn PanelView> = Arc::new(panel.clone());
    crate::openers::replace_item(menu, view, head.locked, tab_panel, window, cx)
}

fn rename_rows(menu: PopupMenu, name: SharedString, panel: Target, keep: AnyEntity) -> PopupMenu {
    preset_and_rename(menu.separator().label(name), panel, keep)
}

fn preset_and_rename(menu: PopupMenu, panel: Target, keep: AnyEntity) -> PopupMenu {
    let (saving, kept) = (panel.clone(), keep.clone());
    menu.item(
        PopupMenuItem::new(rox_i18n::t!("panel-save-as-preset"))
            .icon(Icon::default().path(icons::DOWNLOAD))
            .on_click(move |_, _, cx| {
                let _ = &kept;
                open_save_preset(saving.clone(), cx);
            }),
    )
    .item(
        PopupMenuItem::new(rox_i18n::t!("panel-rename"))
            .icon(Icon::default().path(icons::PENCIL))
            .on_click(move |_, _, cx| {
                let _ = &keep;
                open_rename(panel.clone(), cx);
            }),
    )
}

fn open_rename(panel: Target, cx: &mut App) {
    let id = panel.entity_id();
    if let Some(handle) = cx
        .try_global::<OpenRenames>()
        .and_then(|open| open.0.get(&id).copied())
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    let Some(facts) = panel.read(cx) else {
        return;
    };
    let name = facts.name;
    let title = move || {
        rox_i18n::t!(
            "panel-rename-window-title",
            panel = panel::display_name(name)
        )
    };
    let bounds = Bounds::centered(None, size(px(380.), px(195.)), cx);
    let handle = crate::panel::open_child_window(cx, title, bounds, None, move |window, cx| {
        cx.new(|cx| RenameWindow::new(panel, facts, window, cx))
    });
    cx.default_global::<OpenRenames>().0.insert(id, handle);
}

/// None for an empty field, which goes back to the built-in name.
fn typed_name(input: &Entity<InputState>, cx: &App) -> Option<String> {
    let name = input.read(cx).value().trim().to_string();
    (!name.is_empty()).then_some(name)
}

struct RenameWindow {
    panel: Target,
    input: Entity<InputState>,
    state: AppState,
    backdrop: WindowBackdrop,
    _input_events: Subscription,
    _backdrop_changed: Subscription,
}

impl RenameWindow {
    fn new(panel: Target, facts: Facts, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = facts.state;
        let (current, placeholder) = (
            facts.custom_title.unwrap_or_default(),
            panel::display_name(facts.name),
        );
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(current)
        });
        let _input_events =
            cx.subscribe_in(&input, window, |this, input, event: &InputEvent, _, cx| {
                if let InputEvent::Change = event {
                    this.panel.edit(Edit::Title(typed_name(input, cx)), cx);
                }
            });
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
        window.focus(&input.read(cx).focus_handle(cx));
        RenameWindow {
            panel,
            input,
            state,
            backdrop: WindowBackdrop::default(),
            _input_events,
            _backdrop_changed,
        }
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .border_t_1()
            .border_color(palette::border())
            .bg(palette::bg_panel())
            .child(
                kbd_line([
                    Seg::Text(rox_i18n::t!("hint-press")),
                    Seg::Key(rox_i18n::t!("hint-key-enter")),
                    Seg::Text(rox_i18n::t!("panel-rename-hint-after")),
                ])
                .text_xs(),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(small_button(
                        rox_i18n::t!("panel-rename"),
                        icons::CHECK,
                        false,
                        cx.listener(|_, _, window, _| window.remove_window()),
                    ))
                    .child(small_button(
                        rox_i18n::t!("bake-cancel"),
                        icons::CLOSE,
                        false,
                        cx.listener(|_, _, window, _| window.remove_window()),
                    )),
            )
    }
}

impl Render for RenameWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .key_context(RENAME_CONTEXT)
            .on_action(cx.listener(|_, _: &Rename, window, _| window.remove_window()))
            .bg(palette::bg_elevated())
            .text_color(palette::text_bright())
            .text_sm()
            .children(self.backdrop.layer(&self.state.now_art, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .bg(palette::bg_elevated())
                    .p(tokens::SPACE_MD)
                    .child(section(
                        rox_i18n::t!("panel-rename-name"),
                        None,
                        div()
                            .flex()
                            .flex_col()
                            .gap(tokens::SPACE_XS)
                            .child(Input::new(&self.input).w_full())
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette::text_muted())
                                    .child(rox_i18n::t!("panel-rename-note")),
                            ),
                    )),
            )
            .child(self.footer(cx))
    }
}

#[derive(Default)]
struct OpenPresetSaves(HashMap<EntityId, WindowHandle<Root>>);

impl Global for OpenPresetSaves {}

fn open_save_preset(panel: Target, cx: &mut App) {
    let id = panel.entity_id();
    if let Some(handle) = cx
        .try_global::<OpenPresetSaves>()
        .and_then(|open| open.0.get(&id).copied())
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    let Some(facts) = panel.read(cx) else {
        return;
    };
    let name = facts.name;
    let title = move || {
        rox_i18n::t!(
            "panel-save-preset-window-title",
            panel = panel::display_name(name)
        )
    };
    let bounds = Bounds::centered(None, size(px(420.), px(300.)), cx);
    let handle = crate::panel::open_child_window(cx, title, bounds, None, move |window, cx| {
        cx.new(|cx| SavePresetWindow::new(panel, facts, window, cx))
    });
    cx.default_global::<OpenPresetSaves>().0.insert(id, handle);
}

struct SavePresetWindow {
    panel: Target,
    input: Entity<InputState>,
    fallback: SharedString,
    scope: SaveScope,
    taken_workspace: Vec<String>,
    taken_global: Vec<String>,
    state: AppState,
    backdrop: WindowBackdrop,
    _input_events: Subscription,
    _backdrop_changed: Subscription,
}

impl SavePresetWindow {
    fn new(panel: Target, facts: Facts, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = facts.state;
        let fallback = panel::display_name(facts.name);
        let current = facts.custom_title.unwrap_or_else(|| fallback.clone());
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(fallback.clone())
                .default_value(current)
        });
        let _input_events = cx.subscribe_in(&input, window, |_, _, event: &InputEvent, _, cx| {
            if let InputEvent::Change = event {
                cx.notify()
            }
        });
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
        window.focus(&input.read(cx).focus_handle(cx));
        let saved = settings::Settings::load();
        let names = |presets: Vec<PanelPreset>| presets.into_iter().map(|p| p.name).collect();
        SavePresetWindow {
            panel,
            input,
            fallback: fallback.into(),
            scope: SaveScope::Workspace,
            taken_workspace: names(settings::panel_presets::all(&saved)),
            taken_global: names(settings::panel_presets::global(&saved)),
            state,
            backdrop: WindowBackdrop::default(),
            _input_events,
            _backdrop_changed,
        }
    }

    fn taken(&self) -> &[String] {
        match self.scope {
            SaveScope::Workspace => &self.taken_workspace,
            SaveScope::Global => &self.taken_global,
        }
    }

    fn name(&self, cx: &App) -> String {
        let typed = self.input.read(cx).value().trim().to_string();
        if typed.is_empty() {
            self.fallback.to_string()
        } else {
            typed
        }
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name(cx);
        if let Some(dump) = self.panel.dump(cx) {
            match serde_json::to_value(&dump) {
                Ok(value) => settings::panel_presets::save_to(self.scope, name, value),
                Err(e) => log::warn!("panel presets: {name} would not serialize: {e}"),
            }
        }
        window.remove_window();
    }

    fn footer(&self, replaces: bool, name: &str, cx: &mut Context<Self>) -> Div {
        let hint = if replaces {
            let note = match self.scope {
                SaveScope::Workspace => "preset-save-replaces",
                SaveScope::Global => "preset-save-replaces-global",
            };
            div()
                .text_xs()
                .text_color(palette::tone_warn())
                .child(rox_i18n::t!(note, name = name))
                .into_any_element()
        } else {
            kbd_line([
                Seg::Text(rox_i18n::t!("hint-press")),
                Seg::Key(rox_i18n::t!("hint-key-enter")),
                Seg::Text(rox_i18n::t!("preset-save-hint-after")),
            ])
            .text_xs()
            .into_any_element()
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .border_t_1()
            .border_color(palette::border())
            .bg(palette::bg_panel())
            .child(hint)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(small_button(
                        if replaces {
                            rox_i18n::t!("shader-save-replace")
                        } else {
                            rox_i18n::t!("preset-save")
                        },
                        icons::DOWNLOAD,
                        false,
                        cx.listener(|this, _, window, cx| this.commit(window, cx)),
                    ))
                    .child(small_button(
                        rox_i18n::t!("bake-cancel"),
                        icons::CLOSE,
                        false,
                        cx.listener(|_, _, window, _| window.remove_window()),
                    )),
            )
    }
}

impl Render for SavePresetWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.name(cx);
        let replaces = self.taken().iter().any(|taken| taken == &name);
        let tail = match self.scope {
            SaveScope::Workspace => "preset-back-tail",
            SaveScope::Global => "preset-back-tail-global",
        };
        let scope = panel::setting_row(
            rox_i18n::t!("preset-save-scope"),
            Some(rox_i18n::t!("preset-save-scope.description")),
            panel::choices_shared(
                &[
                    (rox_i18n::t!("preset-scope-workspace"), SaveScope::Workspace),
                    (rox_i18n::t!("preset-scope-global"), SaveScope::Global),
                ],
                self.scope,
                |this: &mut Self, scope, cx| {
                    this.scope = scope;
                    cx.notify();
                },
                cx,
            ),
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .key_context(PRESET_CONTEXT)
            .on_action(cx.listener(|this, _: &SavePreset, window, cx| this.commit(window, cx)))
            .bg(palette::bg_elevated())
            .text_color(palette::text_bright())
            .text_sm()
            .children(self.backdrop.layer(&self.state.now_art, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .bg(palette::bg_elevated())
                    .p(tokens::SPACE_MD)
                    .flex()
                    .flex_col()
                    .gap(tokens::SPACE_MD)
                    .child(section(
                        rox_i18n::t!("preset-save-name"),
                        None,
                        div()
                            .flex()
                            .flex_col()
                            .gap(tokens::SPACE_XS)
                            .child(Input::new(&self.input).w_full())
                            .child(div().text_xs().text_color(palette::text_muted()).child(
                                kbd_line([
                                    Seg::Text(rox_i18n::t!("preset-back-from")),
                                    Seg::Key(rox_i18n::t!("preset-back-add-panel")),
                                    Seg::Text(rox_i18n::t!("preset-back-then")),
                                    Seg::Key(rox_i18n::t!("preset-back-presets")),
                                    Seg::Text(rox_i18n::t!(tail)),
                                ]),
                            )),
                    ))
                    .child(scope),
            )
            .child(self.footer(replaces, &name, cx))
    }
}

#[derive(Clone, Copy, Default)]
struct SizeLimits {
    min_width: Option<f32>,
    min_height: Option<f32>,
    max_width: Option<f32>,
    max_height: Option<f32>,
}

fn link_knob(own: &mut Option<Sides>, app: Sides) {
    let shown = own.unwrap_or(app);
    if shown.uniform().is_none() {
        *own = Some(shown.linked());
    }
}

fn split_knob(value: Sides) -> bool {
    value.uniform().is_none()
}

#[derive(Clone, Copy, PartialEq)]
enum ShadowChoice {
    Background,
    Black,
    Custom,
}

/// When the window redraws for a change in its panel. An animated panel changes with every
/// frame it draws, and rebuilding this window each time takes the main thread from the panel's
/// window and from the audio feed its picture follows.
#[derive(Default)]
struct Follow {
    drawn: Option<Instant>,
    /// The last press, drag or key here, whose edits show at once.
    touched: Rc<Cell<Option<Instant>>>,
    later: Option<Task<()>>,
}

impl Follow {
    const EVERY: Duration = Duration::from_millis(100);
    const TOUCH: Duration = Duration::from_millis(250);

    /// How long the redraw waits, or None when it goes now.
    fn wait(&self, now: Instant) -> Option<Duration> {
        let since = |at: Option<Instant>| at.map(|at| now.saturating_duration_since(at));
        if since(self.touched.get()).is_some_and(|since| since < Self::TOUCH) {
            return None;
        }

        since(self.drawn)
            .and_then(|since| Self::EVERY.checked_sub(since))
            .filter(|wait| !wait.is_zero())
    }
}

struct PanelSettingsWindow {
    panel: Target,
    follow: Follow,
    page: usize,
    /// The section the page scrolls to when it's next built.
    landing: Option<&'static str>,
    /// The roles marked on the color page, one bit each.
    marked: u32,
    land_on_mark: bool,
    pickers: Vec<Entity<ColorPickerState>>,
    shadow_picker: Entity<ColorPickerState>,
    opacity_scrub: ScrubState,
    shadow_strength_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    margin_scrub: SidesScrub,
    padding_scrub: SidesScrub,
    rounding_scrub: ScrubState,
    edge_fade_scrub: ScrubState,
    border_scrub: SidesScrub,
    margin_split: bool,
    padding_split: bool,
    border_split: bool,
    font_scale_scrub: ScrubState,
    slider_rounding_scrub: ScrubState,
    shader_routes: RouteEditState,
    shader_slots: Vec<ScrubState>,
    shader_name: ShaderNameField,
    name_input: Entity<InputState>,
    min_width_input: Entity<InputState>,
    min_height_input: Entity<InputState>,
    max_width_input: Entity<InputState>,
    max_height_input: Entity<InputState>,
    _name_events: Subscription,
    _min_width_events: Subscription,
    _min_height_events: Subscription,
    _max_width_events: Subscription,
    _max_height_events: Subscription,
    swatch_resolve: Option<Palette>,
    scroll: ScrollHandle,
    nav_scroll: ScrollHandle,
    search: Entity<SearchBox>,
    _search_changes: Subscription,
    /// A window with focus nowhere gets no keys at all.
    focus: FocusHandle,
    state: AppState,
    backdrop: WindowBackdrop,
    _picker_changes: Vec<Subscription>,
    _panel_changed: Option<Subscription>,
    _backdrop_changed: Subscription,
    opened: Option<PanelPreset>,
    opened_named: Option<PanelPreset>,
    send: send::SendFields,
}

impl PanelSettingsWindow {
    fn follow(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let Some(wait) = self.follow.wait(now) else {
            self.follow.drawn = Some(now);
            self.follow.later = None;
            cx.notify();
            return;
        };
        if self.follow.later.is_some() {
            return;
        }

        self.follow.later = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| {
                this.follow.drawn = Some(Instant::now());
                this.follow.later = None;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Notes every press, drag and key in the window, open menus included.
    fn touches(&self) -> impl IntoElement + use<> {
        let touched = self.follow.touched.clone();

        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let at = touched.clone();
                window.on_mouse_event(move |_: &MouseDownEvent, phase, _, _| {
                    if phase.capture() {
                        at.set(Some(Instant::now()));
                    }
                });
                let at = touched.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, _| {
                    if phase.capture() {
                        at.set(Some(Instant::now()));
                    }
                });
                let at = touched.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, _| {
                    if phase.capture() && event.pressed_button.is_some() {
                        at.set(Some(Instant::now()));
                    }
                });
                window.on_key_event(move |_: &KeyDownEvent, phase, _, _| {
                    if phase.capture() {
                        touched.set(Some(Instant::now()));
                    }
                });
            },
        )
        .absolute()
    }

    fn new(panel: Target, state: AppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let facts = panel.read(cx);
        let theme = facts
            .as_ref()
            .map(|facts| facts.theme.clone())
            .unwrap_or_default();
        let _panel_changed = panel.observe(cx);
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());

        let opened = facts.as_ref().and_then(|facts| {
            let dump = serde_json::to_value(panel.dump(cx)?).ok()?;
            Some(PanelPreset {
                name: facts.name.to_string(),
                panel: dump,
            })
        });
        let opened_named = cx
            .try_global::<PresetMarks>()
            .and_then(|marks| marks.applied(panel.entity_id()).cloned());
        crate::windows::on_close(window, cx, move |window, _| {
            let frame = window.window_bounds().get_bounds();
            settings::Settings::update(move |s| {
                s.windows.panel_settings = Some(settings::LayoutSize {
                    width: frame.size.width.into(),
                    height: frame.size.height.into(),
                    ..Default::default()
                });
            });
            true
        });
        let mut pickers = Vec::with_capacity(ROLES.len());
        let mut _picker_changes = Vec::with_capacity(ROLES.len());
        for (index, role) in ROLES.iter().enumerate() {
            let color = theme
                .color(role.name)
                .unwrap_or_else(|| (role.get)(&palette::resolved()));
            let picker = cx.new(|cx| ColorPickerState::new(window, cx).default_value(color));
            _picker_changes.push(cx.subscribe_in(
                &picker,
                window,
                move |this, _picker, event: &ColorPickerEvent, window, cx| {
                    let ColorPickerEvent::Change(color) = event;
                    this.role_edited(index, *color, window, cx);
                },
            ));
            pickers.push(picker);
        }

        let shadow_seed = match theme.shadow_pick() {
            palette::ShadowPick::Custom(color) => color,
            _ => palette::bg_root_solid(),
        };
        let shadow_picker =
            cx.new(|cx| ColorPickerState::new(window, cx).default_value(shadow_seed));
        _picker_changes.push(cx.subscribe_in(
            &shadow_picker,
            window,
            |this, _picker, event: &ColorPickerEvent, _, cx| {
                let ColorPickerEvent::Change(color) = event;
                if let Some(color) = color {
                    let hex = palette::to_hex(color.to_rgb());
                    this.update_theme(|theme| theme.shadow_color = Some(hex), cx);
                }
            },
        ));

        let (builtin, custom) = facts
            .as_ref()
            .map(|facts| (panel::display_name(facts.name), facts.custom_title.clone()))
            .unwrap_or_default();
        let name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(builtin)
                .default_value(custom.unwrap_or_default())
        });
        let _name_events = cx.subscribe(&name_input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.panel.edit(Edit::Title(typed_name(&input, cx)), cx);
            }
        });

        let chrome = facts.map(|facts| facts.chrome).unwrap_or_default();
        let field = |value: Option<f32>, window: &mut Window, cx: &mut Context<Self>| {
            let seed = value.map(|n| format!("{n:.0}")).unwrap_or_default();
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder_key("panel-size-off", window, cx)
                    .default_value(seed)
            })
        };
        let min_width_input = field(chrome.min_width, window, cx);
        let min_height_input = field(chrome.min_height, window, cx);
        let max_width_input = field(chrome.max_width, window, cx);
        let max_height_input = field(chrome.max_height, window, cx);
        let watch = |input: &Entity<InputState>,
                     apply: fn(&mut Self, Option<f32>, &mut Context<Self>),
                     window: &mut Window,
                     cx: &mut Context<Self>| {
            cx.subscribe_in(
                input,
                window,
                move |this, input, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.size_limit_edited(input, apply, window, cx);
                    }
                },
            )
        };
        let _min_width_events = watch(&min_width_input, Self::apply_min_width, window, cx);
        let _min_height_events = watch(&min_height_input, Self::apply_min_height, window, cx);
        let _max_width_events = watch(&max_width_input, Self::apply_max_width, window, cx);
        let _max_height_events = watch(&max_height_input, Self::apply_max_height, window, cx);
        let search = cx.new(|cx| {
            SearchBox::new("query-search", "", window, cx)
                .small()
                .icon()
        });
        let _search_changes = cx.subscribe_in(
            &search,
            window,
            |_: &mut Self, _, event, window, cx| match event {
                SearchEvent::Changed => cx.notify(),
                // An empty search has no use for Escape, so it closes the window like anywhere else.
                SearchEvent::Dismissed => crate::windows::close(window, cx),
                SearchEvent::Submitted | SearchEvent::FocusChanged => {}
            },
        );
        let send = send::SendFields::new(window, cx);
        let focus = cx.focus_handle();
        window.focus(&focus);

        let app_frame = settings::app_frame();
        PanelSettingsWindow {
            panel,
            follow: Follow::default(),
            page: 0,
            landing: None,
            marked: 0,
            land_on_mark: false,
            pickers,
            shadow_picker,
            opacity_scrub: ScrubState::default(),
            shadow_strength_scrub: ScrubState::default(),
            value_edit: panel::ValueEdit::default(),
            margin_scrub: SidesScrub::default(),
            padding_scrub: SidesScrub::default(),
            rounding_scrub: ScrubState::default(),
            edge_fade_scrub: ScrubState::default(),
            border_scrub: SidesScrub::default(),
            margin_split: split_knob(chrome.theme.margin.unwrap_or(app_frame.margin)),
            padding_split: split_knob(chrome.theme.padding.unwrap_or(app_frame.padding)),
            border_split: split_knob(chrome.theme.border_sides(app_frame.border)),
            font_scale_scrub: ScrubState::default(),
            slider_rounding_scrub: ScrubState::default(),
            shader_routes: RouteEditState::default(),
            shader_slots: (0..shader::SLOTS).map(|_| ScrubState::default()).collect(),
            shader_name: ShaderNameField::default(),
            name_input,
            min_width_input,
            min_height_input,
            max_width_input,
            max_height_input,
            _name_events,
            _min_width_events,
            _min_height_events,
            _max_width_events,
            _max_height_events,
            swatch_resolve: None,
            scroll: ScrollHandle::new(),
            nav_scroll: ScrollHandle::new(),
            search,
            _search_changes,
            focus,
            state,
            backdrop: WindowBackdrop::default(),
            _picker_changes,
            _panel_changed,
            _backdrop_changed,
            opened,
            opened_named,
            send,
        }
    }

    fn set_panel_locked(&mut self, on: bool, cx: &mut Context<Self>) {
        self.panel.edit(Edit::Locked(on), cx);
    }

    fn set_panel_anchor(&mut self, on: bool, cx: &mut Context<Self>) {
        self.panel.edit(Edit::Anchor(on), cx);
    }

    fn set_panel_controls(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.panel.edit(Edit::HideControls(!shown), cx);
    }

    fn size_limit_edited(
        &mut self,
        input: &Entity<InputState>,
        apply: fn(&mut Self, Option<f32>, &mut Context<Self>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = input.read(cx).value().to_string();
        let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();

        if digits != raw {
            input.update(cx, |state, cx| state.set_value(digits.clone(), window, cx));
        }
        let value = digits.parse::<f32>().ok().filter(|n| *n > 0.);
        apply(self, value, cx);
    }

    fn apply_min_width(&mut self, value: Option<f32>, cx: &mut Context<Self>) {
        self.panel.edit(Edit::MinWidth(value), cx);
    }

    fn apply_min_height(&mut self, value: Option<f32>, cx: &mut Context<Self>) {
        self.panel.edit(Edit::MinHeight(value), cx);
    }

    fn apply_max_width(&mut self, value: Option<f32>, cx: &mut Context<Self>) {
        self.panel.edit(Edit::MaxWidth(value), cx);
    }

    fn apply_max_height(&mut self, value: Option<f32>, cx: &mut Context<Self>) {
        self.panel.edit(Edit::MaxHeight(value), cx);
    }

    fn reset_min_width(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.min_width_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.apply_min_width(None, cx);
    }

    fn reset_min_height(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.min_height_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.apply_min_height(None, cx);
    }

    fn reset_max_width(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.max_width_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.apply_max_width(None, cx);
    }

    fn reset_max_height(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.max_height_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.apply_max_height(None, cx);
    }

    fn update_theme(&mut self, edit: impl FnOnce(&mut PanelTheme), cx: &mut Context<Self>) {
        self.panel.edit(Edit::Theme(Box::new(edit)), cx);
    }

    fn role_edited(
        &mut self,
        index: usize,
        color: Option<Hsla>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match color {
            Some(color) => {
                let name = ROLES[index].name;
                self.update_theme(|theme| theme.set_color(name, Some(color.to_rgb())), cx);
            }
            None => self.reset_role(index, window, cx),
        }
    }

    fn reset_role(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let role = &ROLES[index];
        self.update_theme(|theme| theme.set_color(role.name, None), cx);
        let inherited = (role.get)(&palette::resolved());
        self.pickers[index].update(cx, |picker, cx| picker.set_value(inherited, window, cx));
    }

    fn sync_swatches(&mut self, theme: &PanelTheme, window: &mut Window, cx: &mut Context<Self>) {
        let resolve = palette::resolved();
        let moved = |last: &Palette| {
            ROLES
                .iter()
                .any(|role| (role.get)(last) != (role.get)(&resolve))
        };
        if self
            .swatch_resolve
            .as_ref()
            .is_some_and(|last| !moved(last))
        {
            return;
        }
        self.swatch_resolve = Some(resolve);
        for (role, picker) in ROLES.iter().zip(&self.pickers) {
            if theme.colors.contains_key(role.name) && theme.reference(role.name).is_none() {
                continue;
            }
            let color = theme
                .color(role.name)
                .unwrap_or_else(|| (role.get)(&resolve));
            picker.update(cx, |picker, cx| picker.set_value(color, window, cx));
        }
    }

    fn set_role_reference(
        &mut self,
        index: usize,
        target: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let role = &ROLES[index];
        self.update_theme(|theme| theme.set_reference(role.name, target), cx);
        if let Some(target) = ROLES.iter().find(|role| role.name == target) {
            let color = (target.get)(&palette::resolved());
            self.pickers[index].update(cx, |picker, cx| picker.set_value(color, window, cx));
        }
    }

    fn set_opacity_override(&mut self, on: bool, cx: &mut Context<Self>) {
        let value = on.then(palette::app_surface_opacity);
        self.update_theme(|theme| theme.surface_opacity = value, cx);
    }

    fn set_opacity(&mut self, value: f32, cx: &mut Context<Self>) {
        self.update_theme(|theme| theme.surface_opacity = Some(value), cx);
    }

    fn set_edge_fade(&mut self, on: bool, cx: &mut Context<Self>) {
        self.update_theme(|theme| theme.edge_fade = (!on).then_some(false), cx);
    }

    fn set_edge_fade_size(&mut self, value: f32, cx: &mut Context<Self>) {
        let size = value.round();
        self.update_theme(
            |theme| theme.edge_fade_size = (size != palette::EDGE_FADE_SIZE).then_some(size),
            cx,
        );
    }

    fn set_edge_fade_style(
        &mut self,
        style: Option<palette::EdgeFadeStyle>,
        cx: &mut Context<Self>,
    ) {
        self.update_theme(|theme| theme.edge_fade_style = style, cx);
    }

    fn set_text_shadow(&mut self, on: bool, cx: &mut Context<Self>) {
        self.update_theme(|theme| theme.text_shadow = on.then_some(true), cx);
    }

    fn set_shadow_strength(&mut self, percent: f32, cx: &mut Context<Self>) {
        self.update_theme(|theme| theme.shadow_strength = Some(percent / 100.0), cx);
    }

    fn set_shadow_choice(&mut self, choice: ShadowChoice, cx: &mut Context<Self>) {
        let color = match choice {
            ShadowChoice::Background => None,
            ShadowChoice::Black => Some(palette::SHADOW_BLACK.to_string()),
            ShadowChoice::Custom => Some(palette::to_hex(
                self.shadow_picker
                    .read(cx)
                    .value()
                    .map_or_else(palette::bg_root_solid, |c| c.to_rgb()),
            )),
        };
        self.update_theme(|theme| theme.shadow_color = color, cx);
    }

    fn set_margin(&mut self, side: Option<Side>, value: f32, cx: &mut Context<Self>) {
        let app = settings::app_frame().margin;
        self.update_theme(
            move |theme| theme.margin = Some(theme.margin.unwrap_or(app).edited(side, value)),
            cx,
        );
    }

    fn set_padding(&mut self, side: Option<Side>, value: f32, cx: &mut Context<Self>) {
        let app = settings::app_frame().padding;
        self.update_theme(
            move |theme| theme.padding = Some(theme.padding.unwrap_or(app).edited(side, value)),
            cx,
        );
    }

    fn set_rounding(&mut self, value: f32, cx: &mut Context<Self>) {
        self.update_theme(|theme| theme.rounding = Some(value), cx);
    }

    fn set_border(&mut self, side: Option<Side>, value: f32, cx: &mut Context<Self>) {
        let app = settings::app_frame().border;
        self.update_theme(
            move |theme| {
                theme.border = Some(theme.border_sides(app).edited(side, value));
                theme.border_edges = None;
            },
            cx,
        );
    }

    fn split_margin(&mut self, split: bool, cx: &mut Context<Self>) {
        self.margin_split = split;
        let app = settings::app_frame().margin;
        if !split {
            self.update_theme(move |theme| link_knob(&mut theme.margin, app), cx);
        }
        cx.notify();
    }

    fn split_padding(&mut self, split: bool, cx: &mut Context<Self>) {
        self.padding_split = split;
        let app = settings::app_frame().padding;
        if !split {
            self.update_theme(move |theme| link_knob(&mut theme.padding, app), cx);
        }
        cx.notify();
    }

    fn split_border(&mut self, split: bool, cx: &mut Context<Self>) {
        self.border_split = split;
        let app = settings::app_frame().border;
        if !split {
            self.update_theme(
                move |theme| {
                    let shown = theme.border_sides(app);
                    if shown.uniform().is_none() {
                        theme.border = Some(shown.linked());
                    }
                    theme.border_edges = None;
                },
                cx,
            );
        }
        cx.notify();
    }

    fn reset_margin(&mut self, cx: &mut Context<Self>) {
        self.update_theme(|theme| theme.margin = None, cx);
    }

    fn reset_padding(&mut self, cx: &mut Context<Self>) {
        self.update_theme(|theme| theme.padding = None, cx);
    }

    fn reset_rounding(&mut self, cx: &mut Context<Self>) {
        self.update_theme(|theme| theme.rounding = None, cx);
    }

    fn reset_border(&mut self, cx: &mut Context<Self>) {
        self.update_theme(
            |theme| {
                theme.border = None;
                theme.border_edges = None;
            },
            cx,
        );
    }

    fn set_font_scale(&mut self, percent: f32, cx: &mut Context<Self>) {
        let scale = percent / 100.0;
        self.update_theme(|theme| theme.font_scale = Some(scale), cx);
    }

    fn reset_font_scale(&mut self, cx: &mut Context<Self>) {
        self.update_theme(|theme| theme.font_scale = None, cx);
    }

    fn set_slider_rounding(&mut self, value: f32, cx: &mut Context<Self>) {
        self.update_theme(|theme| theme.slider_rounding = Some(value), cx);
    }

    fn reset_slider_rounding(&mut self, cx: &mut Context<Self>) {
        self.update_theme(|theme| theme.slider_rounding = None, cx);
    }

    fn set_slider_knob(&mut self, on: bool, cx: &mut Context<Self>) {
        self.update_theme(|theme| theme.slider_knob = Some(on), cx);
    }

    fn reset_slider_knob(&mut self, cx: &mut Context<Self>) {
        self.update_theme(|theme| theme.slider_knob = None, cx);
    }

    fn slider_knob_row(&self, value: Option<bool>, cx: &mut Context<Self>) -> panel::Valued {
        let reset = value.is_some().then(|| {
            settings_ui::icon_button(
                icons::REFRESH_CW,
                false,
                cx.listener(|this, _, _, cx| this.reset_slider_knob(cx)),
            )
            .into_any_element()
        });
        panel::valued(
            panel::toggle(
                value.unwrap_or(tokens::app_slider_look().knob),
                Self::set_slider_knob,
                cx,
            ),
            reset,
        )
    }

    fn font_scale_row(&self, value: Option<f32>, cx: &mut Context<Self>) -> Div {
        let scale = value.unwrap_or(1.0);
        let slider = settings_ui::scalar(
            &self.font_scale_scrub,
            &self.value_edit,
            scale * 100.0,
            settings_ui::span(
                palette::PANEL_FONT_SCALE_MIN * 100.0,
                palette::PANEL_FONT_SCALE_MAX * 100.0,
                "%",
            )
            .hard(),
            Self::set_font_scale,
            cx,
        );
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .when(value.is_some(), |row| {
                row.child(settings_ui::icon_button(
                    icons::REFRESH_CW,
                    false,
                    cx.listener(|this, _, _, cx| this.reset_font_scale(cx)),
                ))
            })
            .child(slider)
    }

    #[allow(clippy::too_many_arguments)]
    fn frame_slider(
        &self,
        scrub: &ScrubState,
        value: Option<f32>,
        inherited: f32,
        max: f32,
        apply: fn(&mut Self, f32, &mut Context<Self>),
        reset: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Div {
        let shown = value.unwrap_or(inherited);

        let slider = settings_ui::scalar(
            scrub,
            &self.value_edit,
            shown,
            settings_ui::span(0., max, " px"),
            apply,
            cx,
        );
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .when(value.is_some(), |row| {
                row.child(settings_ui::icon_button(
                    icons::REFRESH_CW,
                    false,
                    cx.listener(move |this, _, _, cx| reset(this, cx)),
                ))
            })
            .child(slider)
    }

    #[allow(clippy::too_many_arguments)]
    fn frame_sides(
        &self,
        scrub: &SidesScrub,
        shown: Sides,
        overridden: bool,
        split: bool,
        max: f32,
        on_split: fn(&mut Self, bool, &mut Context<Self>),
        apply: fn(&mut Self, Option<Side>, f32, &mut Context<Self>),
        reset: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Div {
        let control = settings_ui::sides_control(
            scrub,
            &self.value_edit,
            shown,
            split,
            settings_ui::span(0., max, " px"),
            on_split,
            apply,
            cx,
        );
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .when(overridden, |row| {
                row.child(settings_ui::icon_button(
                    icons::REFRESH_CW,
                    false,
                    cx.listener(move |this, _, _, cx| reset(this, cx)),
                ))
            })
            .child(control)
    }

    fn reset_colors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.update_theme(|theme| theme.colors.clear(), cx);
        for (role, picker) in ROLES.iter().zip(&self.pickers) {
            let inherited = (role.get)(&palette::resolved());
            picker.update(cx, |picker, cx| picker.set_value(inherited, window, cx));
        }
    }

    fn effective_palette(&self, cx: &Context<Self>) -> Palette {
        let mut palette = palette::resolved();
        let theme = self
            .panel
            .read(cx)
            .map(|facts| facts.theme)
            .unwrap_or_default();
        for role in ROLES {
            if let Some(color) = theme.color(role.name) {
                (role.set)(&mut palette, color);
            }
        }
        palette
    }

    fn override_all(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) {
        self.update_theme(
            |theme| {
                for role in ROLES {
                    theme.set_color(role.name, Some((role.get)(&palette)));
                }
            },
            cx,
        );
        for (role, picker) in ROLES.iter().zip(&self.pickers) {
            let color = (role.get)(&palette);
            picker.update(cx, |picker, cx| picker.set_value(color, window, cx));
        }
    }

    fn inverse_colors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let inverted = self.effective_palette(cx).inverse();
        self.override_all(inverted, window, cx);
    }

    fn apply_song_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let themed = palette::resolved();
        self.override_all(themed, window, cx);
    }

    fn reset_frame(&mut self, cx: &mut Context<Self>) {
        self.update_theme(
            |theme| {
                theme.margin = None;
                theme.padding = None;
                theme.rounding = None;
                theme.border = None;
                theme.border_edges = None;
            },
            cx,
        );
    }

    fn size_limit_row(
        &self,
        input: &Entity<InputState>,
        has_limit: bool,
        reset: fn(&mut Self, &mut Window, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .when(has_limit, |row| {
                row.child(settings_ui::icon_button(
                    icons::REFRESH_CW,
                    false,
                    cx.listener(move |this, _, window, cx| reset(this, window, cx)),
                ))
            })
            .child(Input::new(input).small().w(px(64.)))
            .child(
                div()
                    .flex_none()
                    .text_color(palette::text_muted())
                    .child("px"),
            )
    }

    /// Takes up a name given somewhere else, unless one is being typed here.
    fn sync_name(&mut self, custom: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.name_input.read(cx);
        if input.focus_handle(cx).is_focused(window)
            || typed_name(&self.name_input, cx).as_deref() == custom
        {
            return;
        }

        let name = custom.unwrap_or_default().to_string();
        self.name_input
            .update(cx, |input, cx| input.set_value(name, window, cx));
    }

    #[allow(clippy::too_many_arguments)]
    fn behavior_page(
        &mut self,
        q: &Query,
        locked: bool,
        anchor: bool,
        hide_controls: bool,
        composite: bool,
        limits: SizeLimits,
        extra: Vec<Section>,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let page = PageBody::new()
            .section(Section::new(
                q,
                icons::MOVE,
                rox_i18n::t!("panel-section-placement"),
                None,
                |rows| {
                    rows.keyed(
                        "panel-locked",
                        &["lock", "pin", "fixed", "drag", "dock"],
                        panel::toggle(locked, Self::set_panel_locked, cx),
                    )
                    .keyed(
                        "panel-drag-anchor",
                        &["drag", "move", "window", "decorations", "titlebar"],
                        panel::toggle(anchor, Self::set_panel_anchor, cx),
                    )
                    .when(composite, |rows| {
                        rows.keyed(
                            "panel-slot-controls",
                            &["slot", "corner", "buttons", "swap", "remove"],
                            panel::toggle(!hide_controls, Self::set_panel_controls, cx),
                        )
                    })
                },
            ))
            .section(Section::new(
                q,
                icons::MAXIMIZE,
                rox_i18n::t!("panel-section-size"),
                None,
                |rows| {
                    rows.keyed(
                        "panel-min-width",
                        &["size", "limit", "narrow", "floor"],
                        self.size_limit_row(
                            &self.min_width_input,
                            limits.min_width.is_some(),
                            Self::reset_min_width,
                            cx,
                        ),
                    )
                    .keyed(
                        "panel-max-width",
                        &["size", "limit", "wide", "cap"],
                        self.size_limit_row(
                            &self.max_width_input,
                            limits.max_width.is_some(),
                            Self::reset_max_width,
                            cx,
                        ),
                    )
                    .keyed(
                        "panel-min-height",
                        &["size", "limit", "short", "floor"],
                        self.size_limit_row(
                            &self.min_height_input,
                            limits.min_height.is_some(),
                            Self::reset_min_height,
                            cx,
                        ),
                    )
                    .keyed(
                        "panel-max-height",
                        &["size", "limit", "tall", "cap"],
                        self.size_limit_row(
                            &self.max_height_input,
                            limits.max_height.is_some(),
                            Self::reset_max_height,
                            cx,
                        ),
                    )
                },
            ));

        extra.into_iter().fold(page, PageBody::section)
    }

    fn shader_page(&mut self, q: &Query, window: &mut Window, cx: &mut Context<Self>) -> PageBody {
        if !self.panel.alive() {
            return PageBody::new();
        }

        self.absorb_hot_source(cx);
        let Some(facts) = self.panel.read(cx) else {
            return PageBody::new();
        };
        let configured = facts.chrome.shader.clone();

        let enabled = configured.as_ref().is_some_and(|shader| shader.enabled);
        let shader = configured.unwrap_or_default();
        // For a named panel the gate and the approval block read the pool's copy, so a bundled
        // shader can't slip past them under a name with an empty source behind it.
        let resolved = shader::resolve_source(shader.name.as_deref(), &shader.source);
        let running = resolved.clone().unwrap_or_default();
        let pending = (!running.trim().is_empty() && !shader::approved(&running)).then(|| {
            let approving = running.clone();
            pending_shader(
                "panel-shader-pending",
                &running,
                shader.path.as_deref(),
                cx.listener(move |this, _, _, cx| {
                    shader::approve(&approving);
                    // The path is from the bundle's machine. A file there on this one would be
                    // pulled over the approved text, so an imported shader keeps no bookmark.
                    this.edit_shader(
                        |shader| {
                            shader.path = None;
                            shader.enabled = true;
                        },
                        cx,
                    );
                }),
                cx.listener(move |this, _, _, cx| {
                    this.edit_shader(move |shader| shader.enabled = false, cx)
                }),
            )
        });

        let id = self.panel.entity_id();
        let fault = shader::action_error(id)
            .or_else(|| {
                (enabled && shader.runnable())
                    .then(|| shader::error(id))
                    .flatten()
            })
            .map(|error| ShaderFault::from(error).clipped(ERROR_LINES));

        let labels = shader::slot_labels(&running);
        self.shader_routes.sync(&shader.routes);

        let fallback = {
            let label = facts.label();
            shader::eject_name(&label, &shader.source)
        };
        let picked_note = source_note(&shader::pick(
            shader.name.as_deref(),
            shader.path.as_deref(),
            resolved.as_deref(),
        ));
        let picked = ShaderSource {
            id: "panel-shader",
            name: shader.name.as_deref(),
            path: shader.path.as_deref(),
            resolved: resolved.as_deref(),
            clear: Some(|this: &mut Self, cx| this.clear_shader(cx)),
            overlays_only: true,
            use_example: |this: &mut Self, index, cx| this.use_shader_example(index, cx),
            use_named: |this: &mut Self, name, cx| this.use_pool_shader(name, cx),
            choose_file: |this: &mut Self, window, cx| this.pick_shader_file(window, cx),
            edit: |this: &mut Self, window, cx| this.edit_shader_in_app(window, cx),
            eject: |this: &mut Self, cx| this.eject_shader(cx),
            detach: |this: &mut Self, cx| this.detach_shader(cx),
            reload: |this: &mut Self, cx| this.reload_shader(cx),
            save: |this: &mut Self, name, cx| this.save_shader_to_pool(name, cx),
            field: &mut self.shader_name,
            fallback: &fallback,
        }
        .render(window, cx);

        let scene = enabled && !running.trim().is_empty() && !shader::overlay(&running);
        let note = |text: SharedString| {
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(text)
                .into_any_element()
        };

        let hub = self.state.signals.clone();
        let editor = signal_ui::routes::RouteEditor {
            id: "panel-shader-route",
            hub: &hub,
            routes: &shader.routes,
            labels: &labels,
            value_edit: &self.value_edit,
            ui: &self.shader_routes,
            ui_mut: |this: &mut Self| &mut this.shader_routes,
            mutate: Arc::new(
                |this: &mut Self, edit: &mut dyn FnMut(&mut Vec<Route>), cx: &mut Context<Self>| {
                    this.edit_shader(|shader| edit(&mut shader.routes), cx);
                },
            ),
        };
        let add = editor.add_button(cx);

        let slots = signal_ui::slots::SlotList {
            hub: &hub,
            routes: &shader.routes,
            manual: &shader.manual,
            labels: &labels,
            value_edit: &self.value_edit,
            scrubs: &self.shader_slots,
            set: Arc::new(|this: &mut Self, slot, value, cx| {
                this.set_shader_manual(slot, value, cx)
            }),
        }
        .render(cx);

        let mut page = PageBody::new();
        if let Some(body) = pending {
            page = page.section(Section::new(
                q,
                icons::ALERT,
                rox_i18n::t!("panel-awaiting-approval"),
                None,
                |rows| {
                    rows.custom(
                        &["shader", "approve", "approval", "pending", "wgsl"],
                        || body.into_any_element(),
                    )
                },
            ));
        }

        page.section(Section::new(
            q,
            icons::BLEND,
            rox_i18n::t!("panel-section-shader"),
            None,
            |rows| {
                rows.keyed(
                    "panel-surface-shader",
                    &["shader", "wgsl", "effect", "overlay", "surface"],
                    panel::toggle(
                        enabled,
                        |this: &mut Self, on, cx| {
                            this.edit_shader(move |shader| shader.enabled = on, cx)
                        },
                        cx,
                    ),
                )
                .described(
                    &rox_i18n::t!("shader-source"),
                    &picked_note,
                    &[
                        "shader",
                        "wgsl",
                        "file",
                        "reload",
                        "source",
                        "example",
                        "preset",
                        "workspace",
                    ],
                    || picked.into_any_element(),
                )
                .when(scene, |rows| {
                    rows.custom(&["shader", "scene", "covers", "overlay"], || {
                        note(rox_i18n::t!("panel-shader-is-scene"))
                    })
                })
                .when_some(fault, |rows, fault| {
                    rows.labelled(&fault.title, fault.keywords, || {
                        fault.banner().into_any_element()
                    })
                })
                .keyed(
                    "panel-run-when-idle",
                    &["shader", "idle", "pause", "freeze", "silent"],
                    panel::toggle(
                        shader.run_when_idle,
                        |this: &mut Self, on, cx| {
                            this.edit_shader(move |shader| shader.run_when_idle = on, cx)
                        },
                        cx,
                    ),
                )
            },
        ))
        .section(Section::new(
            q,
            icons::ACTIVITY,
            rox_i18n::t!("panel-section-signals"),
            Some(add.into_any_element()),
            |rows| {
                rows.custom(&["shader", "signal", "route", "bind", "modulation"], || {
                    editor.list(cx).into_any_element()
                })
            },
        ))
        .section(Section::new(
            q,
            icons::GAUGE,
            rox_i18n::t!("panel-section-slots"),
            None,
            |rows| {
                rows.custom(&["shader", "slot", "knob", "manual"], || {
                    slots.into_any_element()
                })
            },
        ))
    }

    fn absorb_hot_source(&mut self, cx: &mut Context<Self>) {
        if !self.panel.alive() {
            return;
        }
        let Some(hot) = shader::hot_source(self.panel.entity_id()) else {
            return;
        };
        let stale = self.panel.read(cx).is_some_and(|facts| {
            facts
                .chrome
                .shader
                .as_ref()
                .is_some_and(|shader| shader.source != hot)
        });
        if stale {
            self.panel.edit(
                Edit::Chrome(Box::new(move |chrome| {
                    if let Some(shader) = chrome.shader.as_mut() {
                        shader.source = hot;
                    }
                })),
                cx,
            );
        }
    }

    fn edit_shader(&mut self, edit: impl FnOnce(&mut shader::PanelShader), cx: &mut Context<Self>) {
        if !self.panel.alive() {
            return;
        }
        shader::clear_errors(self.panel.entity_id());
        self.panel.edit(
            Edit::Chrome(Box::new(move |chrome| {
                edit(
                    chrome
                        .shader
                        .get_or_insert_with(shader::PanelShader::default),
                )
            })),
            cx,
        );
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(150))
                .await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }

    fn edit_shader_in_app(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        use shader::edit::{EditKey, ShaderEditTarget};

        let Some(facts) = self.panel.read(cx) else {
            return;
        };
        let shader = facts.chrome.shader.clone().unwrap_or_default();
        let target = match shader.name.as_deref() {
            Some(name) => ShaderEditTarget::pool(name),
            None => {
                let title = facts.label();
                let weak = self.panel.clone();
                Some(ShaderEditTarget {
                    key: EditKey::Panel(self.panel.entity_id()),
                    title: title.into(),
                    source: shader.source.clone(),
                    ctx: shader::ProgramCtx::of(None, shader.path.as_deref()),
                    path: shader.path.clone(),
                    write: Arc::new(move |source, cx| {
                        if !weak.alive() {
                            return;
                        }

                        shader::clear_errors(weak.entity_id());
                        weak.edit(
                            Edit::Chrome(Box::new(move |chrome| {
                                let shader = chrome
                                    .shader
                                    .get_or_insert_with(shader::PanelShader::default);
                                shader.source = source;

                                shader.enabled = true;
                            })),
                            cx,
                        );
                    }),
                })
            }
        };
        let Some(target) = target else {
            return;
        };
        crate::openers::shader_editor(facts.state, target, cx);
    }

    fn set_shader_manual(&mut self, slot: usize, value: f32, cx: &mut Context<Self>) {
        if !self.panel.alive() {
            return;
        }
        self.panel.edit(
            Edit::Chrome(Box::new(move |chrome| {
                let shader = chrome
                    .shader
                    .get_or_insert_with(shader::PanelShader::default);
                shader::set_manual_value(&mut shader.manual, slot, value);
            })),
            cx,
        );
        cx.notify();
    }

    fn pick_shader_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "panel settings: pick shader file",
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
            this.update(cx, |this, cx| this.load_shader_file(path, cx))
                .ok();
        })
        .detach();
    }

    fn reload_shader(&mut self, cx: &mut Context<Self>) {
        let path = self
            .panel
            .read(cx)
            .and_then(|facts| facts.chrome.shader?.path);
        if let Some(path) = path {
            self.load_shader_file(path, cx);
        }
    }

    fn eject_shader(&mut self, cx: &mut Context<Self>) {
        let Some(facts) = self.panel.read(cx) else {
            return;
        };
        let shader = facts.chrome.shader.clone().unwrap_or_default();
        let ejected = match shader.name.as_deref() {
            Some(name) => shader::eject_pool_entry(name),
            None => {
                let label = facts.label();
                shader::eject(&shader::eject_name(&label, &shader.source), &shader.source)
            }
        };
        match ejected {
            Ok(path) => {
                shader::note_action(self.panel.entity_id(), None);
                if shader.name.is_none() {
                    let bookmark = path.clone();
                    self.edit_shader(move |shader| shader.path = Some(bookmark), cx);
                }
                rox_core::desktop::open_with_system(
                    cx,
                    "panel settings: open ejected shader",
                    &path,
                );
            }
            Err(error) => {
                shader::note_action(
                    self.panel.entity_id(),
                    Some(ShaderError::Eject(error.to_string())),
                );
                cx.notify();
            }
        }
    }

    fn detach_shader(&mut self, cx: &mut Context<Self>) {
        let Some(facts) = self.panel.read(cx) else {
            return;
        };
        let name = facts.chrome.shader.and_then(|shader| shader.name);
        let Some(entry) = name.as_deref().and_then(settings::shader_pool_get) else {
            return;
        };
        self.edit_shader(
            move |shader| {
                shader.source = entry.source;
                shader.name = None;
                shader.path = None;
            },
            cx,
        );
    }

    /// Nothing is approved on the way through: a shader from a bundle still has to be read.
    fn use_pool_shader(&mut self, name: String, cx: &mut Context<Self>) {
        self.edit_shader(
            move |shader| {
                shader.name = Some(name);
                shader.source = String::new();
                shader.path = None;

                shader.enabled = true;
            },
            cx,
        );
    }

    fn use_shader_example(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(preset) = shader::PRESETS.get(index) else {
            return;
        };
        let source = preset.source.to_string();
        self.edit_shader(
            move |shader| {
                shader.source = source;
                shader.name = None;
                shader.path = None;
                shader.enabled = true;
            },
            cx,
        );
    }

    fn clear_shader(&mut self, cx: &mut Context<Self>) {
        self.edit_shader(
            |shader| {
                shader.name = None;
                shader.source = String::new();
                shader.path = None;
            },
            cx,
        );
    }

    fn save_shader_to_pool(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(shader) = self.panel.read(cx).and_then(|facts| facts.chrome.shader) else {
            return;
        };
        let name = name.trim().to_string();
        if name.is_empty() || shader.source.trim().is_empty() {
            return;
        }

        crate::panel::shader::save_to_pool(&name, &shader.source, shader.path.clone());
        self.edit_shader(
            move |shader| {
                shader.name = Some(name);
                shader.source = String::new();
                shader.path = None;
            },
            cx,
        );
    }

    fn load_shader_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        match std::fs::read_to_string(&path) {
            Ok(source) => self.edit_shader(
                move |shader| {
                    crate::panel::shader::approve(&source);
                    shader.source = source;
                    shader.name = None;
                    shader.path = Some(path);
                    shader.enabled = true;
                },
                cx,
            ),
            Err(error) => {
                if self.panel.alive() {
                    shader::note_action(
                        self.panel.entity_id(),
                        Some(ShaderError::Unread {
                            path,
                            error: error.to_string(),
                        }),
                    );
                }
                cx.notify();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn appearance_page(
        &mut self,
        q: &Query,
        theme: &PanelTheme,
        extra: Vec<Section>,
        own_font: bool,
        has_slider: bool,
        columns: usize,
        mark: Option<ScrollAnchor>,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let opacity = Section::new(
            q,
            icons::EYE,
            rox_i18n::t!("panel-section-opacity"),
            None,
            |rows| {
                rows.keyed(
                    "panel-own-opacity",
                    &["transparency", "translucent", "backdrop", "override"],
                    panel::toggle(
                        theme.surface_opacity.is_some(),
                        Self::set_opacity_override,
                        cx,
                    ),
                )
                .when_some(theme.surface_opacity, |rows, value| {
                    rows.keyed(
                        "panel-surface-opacity",
                        &["transparency", "translucent", "backdrop"],
                        settings_ui::slider_edit(
                            &self.opacity_scrub,
                            &self.value_edit,
                            value,
                            Self::set_opacity,
                            cx,
                        ),
                    )
                })
                .keyed(
                    "panel-edge-fade",
                    &["scroll", "gradient", "more", "overflow", "edge"],
                    panel::toggle(theme.fades_edges(), Self::set_edge_fade, cx),
                )
                .when(theme.fades_edges(), |rows| {
                    rows.keyed(
                        "panel-edge-fade-size",
                        &["scroll", "gradient", "length", "size", "edge"],
                        settings_ui::scalar(
                            &self.edge_fade_scrub,
                            &self.value_edit,
                            theme.edge_fade_size(),
                            settings_ui::span(
                                palette::EDGE_FADE_SIZE_MIN,
                                palette::EDGE_FADE_SIZE_MAX,
                                " px",
                            ),
                            Self::set_edge_fade_size,
                            cx,
                        ),
                    )
                    .keyed(
                        "panel-edge-fade-style",
                        &["scroll", "gradient", "overlay", "items", "rows", "edge"],
                        panel::choices_shared(
                            &[
                                (rox_i18n::t!("panel-edge-fade-style-auto"), None),
                                (
                                    rox_i18n::t!("panel-edge-fade-style-overlay"),
                                    Some(palette::EdgeFadeStyle::Overlay),
                                ),
                                (
                                    rox_i18n::t!("panel-edge-fade-style-items"),
                                    Some(palette::EdgeFadeStyle::Items),
                                ),
                            ],
                            theme.edge_fade_style,
                            Self::set_edge_fade_style,
                            cx,
                        ),
                    )
                })
                .keyed(
                    "panel-text-shadow",
                    &["outline", "contrast", "readable", "drop shadow"],
                    panel::toggle(theme.text_shadow == Some(true), Self::set_text_shadow, cx),
                )
                .when(theme.text_shadow == Some(true), |rows| {
                    let pick = theme.shadow_pick();
                    let choice = match pick {
                        palette::ShadowPick::Background => ShadowChoice::Background,
                        palette::ShadowPick::Black => ShadowChoice::Black,
                        palette::ShadowPick::Custom(_) => ShadowChoice::Custom,
                    };
                    rows.keyed(
                        "panel-shadow-strength",
                        &["shadow", "dark", "heavy", "faint"],
                        settings_ui::scalar(
                            &self.shadow_strength_scrub,
                            &self.value_edit,
                            theme.shadow_strength() * 100.0,
                            settings_ui::span(
                                palette::SHADOW_STRENGTH_MIN * 100.0,
                                palette::SHADOW_STRENGTH_MAX * 100.0,
                                "%",
                            )
                            .hard(),
                            Self::set_shadow_strength,
                            cx,
                        ),
                    )
                    .keyed(
                        "panel-shadow-color",
                        &["shadow", "black", "background", "custom"],
                        panel::choices_shared(
                            &[
                                (
                                    rox_i18n::t!("panel-shadow-background"),
                                    ShadowChoice::Background,
                                ),
                                (rox_i18n::t!("panel-shadow-black"), ShadowChoice::Black),
                                (rox_i18n::t!("shader-pick-custom"), ShadowChoice::Custom),
                            ],
                            choice,
                            Self::set_shadow_choice,
                            cx,
                        ),
                    )
                    .when(choice == ShadowChoice::Custom, |rows| {
                        rows.keyed(
                            "panel-shadow-custom-color",
                            &["shadow", "pick"],
                            ColorPicker::new(&self.shadow_picker).small(),
                        )
                    })
                })
            },
        );

        let app = settings::app_frame();
        let frame_controls = small_button(
            rox_i18n::t!("panel-reset"),
            icons::REFRESH_CW,
            false,
            cx.listener(|this, _, _, cx| this.reset_frame(cx)),
        );
        let frame = Section::new(
            q,
            icons::SQUARE_DASHED,
            rox_i18n::t!("panel-section-frame"),
            Some(frame_controls.into_any_element()),
            |rows| {
                rows.keyed(
                    "panel-margin",
                    &["spacing", "gap", "outside", "sides"],
                    self.frame_sides(
                        &self.margin_scrub,
                        theme.margin.unwrap_or(app.margin),
                        theme.margin.is_some(),
                        self.margin_split,
                        MARGIN_MAX,
                        Self::split_margin,
                        Self::set_margin,
                        Self::reset_margin,
                        cx,
                    ),
                )
                .keyed(
                    "panel-padding",
                    &["spacing", "inset", "inside", "sides"],
                    self.frame_sides(
                        &self.padding_scrub,
                        theme.padding.unwrap_or(app.padding),
                        theme.padding.is_some(),
                        self.padding_split,
                        PADDING_MAX,
                        Self::split_padding,
                        Self::set_padding,
                        Self::reset_padding,
                        cx,
                    ),
                )
                .keyed(
                    "panel-rounding",
                    &["corner radius", "rounded"],
                    self.frame_slider(
                        &self.rounding_scrub,
                        theme.rounding,
                        app.rounding,
                        ROUNDING_MAX,
                        Self::set_rounding,
                        Self::reset_rounding,
                        cx,
                    ),
                )
                .keyed(
                    "panel-border",
                    &["outline", "stroke", "edge", "sides"],
                    self.frame_sides(
                        &self.border_scrub,
                        theme.border_sides(app.border),
                        theme.border.is_some() || theme.border_edges.is_some(),
                        self.border_split,
                        BORDER_MAX,
                        Self::split_border,
                        Self::set_border,
                        Self::reset_border,
                        cx,
                    ),
                )
            },
        );

        // A panel with a font of its own keeps the letter case here, since it applies to any text.
        let font = {
            let reset = small_button(
                rox_i18n::t!("panel-reset"),
                icons::REFRESH_CW,
                theme.font.is_none() && theme.font_scale.is_none() && theme.letter_case.is_none(),
                cx.listener(|this, _, _, cx| {
                    this.update_theme(
                        |theme| {
                            theme.font = None;
                            theme.font_scale = None;
                            theme.letter_case = None;
                        },
                        cx,
                    )
                }),
            );
            Section::new(
                q,
                icons::ALIGN_LEFT,
                rox_i18n::t!("panel-section-font"),
                Some(reset.into_any_element()),
                |rows| {
                    rows.when(!own_font, |rows| {
                        rows.keyed(
                            "panel-font",
                            &["typeface", "family", "text"],
                            panel::font_picker(
                                "panel-font",
                                theme.font.clone(),
                                |this: &mut Self, font, cx| {
                                    this.update_theme(|theme| theme.font = font, cx)
                                },
                                cx,
                            ),
                        )
                        .keyed(
                            "panel-font-size",
                            &["text size", "scale", "zoom"],
                            self.font_scale_row(theme.font_scale, cx),
                        )
                    })
                    .keyed(
                        "panel-letter-case",
                        &["case", "upper", "capital", "caps", "letters"],
                        panel::choices_shared(
                            &[
                                (rox_i18n::t!("panel-letter-case-default"), None),
                                (
                                    rox_i18n::t!("panel-letter-case-as-written"),
                                    Some(LetterCase::AsWritten),
                                ),
                                (
                                    rox_i18n::t!("panel-letter-case-upper"),
                                    Some(LetterCase::Upper),
                                ),
                            ],
                            theme.letter_case,
                            |this: &mut Self, case, cx| {
                                this.update_theme(|theme| theme.letter_case = case, cx)
                            },
                            cx,
                        ),
                    )
                },
            )
        };

        let slider = has_slider.then(|| {
            let reset = small_button(
                rox_i18n::t!("panel-reset"),
                icons::REFRESH_CW,
                theme.slider_rounding.is_none() && theme.slider_knob.is_none(),
                cx.listener(|this, _, _, cx| {
                    this.update_theme(
                        |theme| {
                            theme.slider_rounding = None;
                            theme.slider_knob = None;
                        },
                        cx,
                    )
                }),
            );
            Section::new(
                q,
                icons::SLIDERS,
                rox_i18n::t!("panel-section-slider"),
                Some(reset.into_any_element()),
                |rows| {
                    rows.keyed(
                        "panel-slider-rounding",
                        &["corner radius", "rounded", "volume", "square"],
                        self.frame_slider(
                            &self.slider_rounding_scrub,
                            theme.slider_rounding,
                            tokens::app_slider_look().rounding,
                            tokens::SLIDER_ROUNDING_MAX,
                            Self::set_slider_rounding,
                            Self::reset_slider_rounding,
                            cx,
                        ),
                    )
                    .keyed(
                        "panel-slider-knob",
                        &["handle", "thumb", "volume", "drag"],
                        self.slider_knob_row(theme.slider_knob, cx),
                    )
                },
            )
        });

        let colors = self.colors_section(q, theme, columns, mark, cx);

        let mut page = PageBody::new()
            .section(Section::bare(q, |rows| {
                rows.row(
                    rox_i18n::t!("panel-rename-name"),
                    Some(rox_i18n::t!("panel-rename-note")),
                    Input::new(&self.name_input)
                        .small()
                        .w(settings_ui::SELECT_W),
                )
            }))
            .section(opacity)
            .section(frame)
            .section(font);
        for section in slider.into_iter().chain(extra) {
            page = page.section(section);
        }
        page.section(colors)
    }

    fn colors_section(
        &self,
        q: &Query,
        theme: &PanelTheme,
        columns: usize,
        mark: Option<ScrollAnchor>,
        cx: &mut Context<Self>,
    ) -> Section {
        let song_on = palette::art_theming();
        let color_controls = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_end()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(small_button(
                rox_i18n::t!("panel-inverse"),
                icons::CONTRAST,
                false,
                cx.listener(|this, _, window, cx| this.inverse_colors(window, cx)),
            ))
            .child(small_button(
                rox_i18n::t!("panel-apply-song-theme"),
                icons::DISC,
                !song_on,
                cx.listener(|this, _, window, cx| this.apply_song_theme(window, cx)),
            ))
            .child(small_button(
                rox_i18n::t!("panel-reset"),
                icons::REFRESH_CW,
                false,
                cx.listener(|this, _, window, cx| this.reset_colors(window, cx)),
            ));

        Section::new(
            q,
            icons::PALETTE,
            rox_i18n::t!("panel-section-colors"),
            Some(color_controls.into_any_element()),
            |rows| {
                rows.custom(
                    &[
                        "palette", "accent", "swatch", "role", "override", "link", "inverse",
                    ],
                    || {
                        let overridden = |name: &str| theme.colors.contains_key(name);
                        let marked = |ix: usize| self.marked & (1 << ix) != 0;
                        let weak = cx.entity().downgrade();
                        let grid = settings_ui::role_grid(columns, |j| {
                            let role = &ROLES[j];

                            let control = ColorPicker::new(&self.pickers[j])
                                .small()
                                .m(px(-4.))
                                .into_any_element();

                            let linked = theme.reference(role.name);
                            let pick = weak.clone();
                            let link = Button::new(("role-link", j))
                                .icon(Icon::default().path(icons::LINK))
                                .xsmall()
                                .map(|b| {
                                    if linked.is_some() {
                                        b.primary()
                                    } else {
                                        b.ghost()
                                    }
                                })
                                .dropdown_menu(move |mut menu, _, _| {
                                    menu = menu.scrollable(true).max_h(px(320.));
                                    let mut group = "";
                                    for target in ROLES {
                                        if target.name == ROLES[j].name {
                                            continue;
                                        }
                                        if target.group != group {
                                            group = target.group;
                                            menu = menu.item(PopupMenuItem::label(
                                                settings_ui::role_group_label(group),
                                            ));
                                        }
                                        let pick = pick.clone();
                                        menu = menu.item(
                                            PopupMenuItem::new(settings_ui::role_label(
                                                target.name,
                                            ))
                                            .checked(linked == Some(target.name))
                                            .on_click(move |_, window, cx| {
                                                if let Some(this) = pick.upgrade() {
                                                    this.update(cx, |this, cx| {
                                                        this.set_role_reference(
                                                            j,
                                                            target.name,
                                                            window,
                                                            cx,
                                                        )
                                                    });
                                                }
                                            }),
                                        );
                                    }
                                    menu
                                })
                                .into_any_element();
                            let reset = overridden(role.name).then(|| {
                                settings_ui::icon_button(
                                    icons::REFRESH_CW,
                                    false,
                                    cx.listener(move |this, _, window, cx| {
                                        this.reset_role(j, window, cx)
                                    }),
                                )
                                .into_any_element()
                            });
                            let trailing = div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(2.))
                                .child(link)
                                .when_some(reset, |d, reset| d.child(reset))
                                .into_any_element();
                            let cell = settings_ui::color_cell(
                                control,
                                settings_ui::role_label(role.name),
                                overridden(role.name) || marked(j),
                                Some(trailing),
                            );
                            if !marked(j) {
                                return cell.into_any_element();
                            }

                            let first = self.marked.trailing_zeros() as usize == j;
                            let anchor = mark.clone().filter(|_| first);
                            settings_ui::marked_cell(cell, ("marked-role", j), anchor)
                        });
                        div()
                            .flex()
                            .flex_col()
                            .gap(tokens::SPACE_XS)
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette::text_muted())
                                    .child(rox_i18n::t!("panel-colors-overrides-note")),
                            )
                            .child(grid)
                            .into_any_element()
                    },
                )
            },
        )
    }
}

fn hosted_in(groups: &[Vec<EntityId>], id: EntityId) -> bool {
    groups.iter().any(|group| group.contains(&id))
}

fn preset_groups(entries: Vec<PresetEntry>, kind: &str) -> Vec<(PresetScope, Vec<PanelPreset>)> {
    let mut groups: Vec<(PresetScope, Vec<PanelPreset>)> = [
        PresetScope::Builtin,
        PresetScope::Global,
        PresetScope::Workspace,
    ]
    .into_iter()
    .map(|scope| (scope, Vec::new()))
    .collect();

    for entry in entries {
        if entry.preset.panel_name() != Some(kind) {
            continue;
        }
        match groups.iter_mut().find(|(scope, _)| *scope == entry.scope) {
            Some((_, presets)) => presets.push(entry.preset),
            None => groups.push((entry.scope, vec![entry.preset])),
        }
    }

    groups.retain(|(_, presets)| !presets.is_empty());
    groups
}

fn preset_item(
    mut preset: PanelPreset,
    scope: &PresetScope,
    panel: Target,
    state: AppState,
    me: WeakEntity<PanelSettingsWindow>,
) -> PopupMenuItem {
    if *scope == PresetScope::Builtin {
        preset.name = rox_i18n::t!(&preset.name).to_string();
    }
    let label: SharedString = preset.name.clone().into();
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        let Some(panel) = panel.view() else {
            return;
        };
        crate::openers::apply_panel_preset(
            panel,
            PresetApply::pick(preset.clone()),
            state.clone(),
            follow_rebuild(me.clone(), window),
            cx,
        );
    })
}

fn follow_rebuild(me: WeakEntity<PanelSettingsWindow>, window: &Window) -> Rebuilt {
    let handle = window.window_handle();
    Box::new(move |rebuilt, cx| {
        let _ = handle.update(cx, |_, window, cx| {
            let _ = me.update(cx, |this, cx| this.retarget(rebuilt, window, cx));
        });
    })
}

impl PanelSettingsWindow {
    /// Scrolls the page to the section the window was asked to open at, the first time
    /// that section is built.
    fn land(&mut self, sections: Vec<Section>, window: &mut Window, cx: &mut App) -> Vec<Section> {
        let Some(name) = self.landing.take() else {
            return sections;
        };

        let anchor = ScrollAnchor::for_handle(self.scroll.clone());
        anchor.scroll_to(window, cx);
        // The anchor moves the page on the next frame and asks for no redraw of its own.
        window.on_next_frame(|window, _| window.refresh());

        sections
            .into_iter()
            .map(|section| match section.name() == Some(name) {
                true => section.anchored(anchor.clone()),

                false => section,
            })
            .collect()
    }

    /// Scrolls the page to the first marked role, once per time one was asked for.
    fn mark_anchor(&mut self, window: &mut Window, cx: &mut App) -> Option<ScrollAnchor> {
        if !std::mem::take(&mut self.land_on_mark) || self.marked == 0 {
            return None;
        }

        let anchor = ScrollAnchor::for_handle(self.scroll.clone());
        anchor.scroll_to(window, cx);
        window.on_next_frame(|window, _| window.refresh());
        Some(anchor)
    }

    fn open_page(&mut self, page: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        self.landing = None;
        self.marked = 0;
        if !self.search.read(cx).query().is_empty() {
            self.search
                .update(cx, |search, cx| search.set_value("", window, cx));
        }
        cx.notify();
    }

    fn build_page(
        &mut self,
        facts: &Facts,
        page: usize,
        q: &Query,
        columns: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        match page {
            0 => {
                let theme = facts.theme.clone();
                self.sync_swatches(&theme, window, cx);
                self.sync_name(facts.custom_title.as_deref(), window, cx);
                let mark = self.mark_anchor(window, cx);
                let extra = self.panel.sections(Sections::Appearance, q, window, cx);
                self.appearance_page(
                    q,
                    &theme,
                    extra,
                    facts.own_font,
                    facts.slider,
                    columns,
                    mark,
                    cx,
                )
            }

            1 => {
                // Through chrome(): PanelSettings::locked and the dock's Panel::locked share the
                // name.
                let composite = facts.composite;
                let (locked, anchor, hide_controls, limits) = {
                    let chrome = &facts.chrome;
                    (
                        chrome.locked,
                        chrome.anchor,
                        chrome.hide_controls,
                        SizeLimits {
                            min_width: chrome.min_width,
                            min_height: chrome.min_height,
                            max_width: chrome.max_width,
                            max_height: chrome.max_height,
                        },
                    )
                };
                let mut extra = self.panel.sections(Sections::Behavior, q, window, cx);
                extra.extend(self.send_section(q, window, cx));
                let extra = self.land(extra, window, cx);
                self.behavior_page(
                    q,
                    locked,
                    anchor,
                    hide_controls,
                    composite,
                    limits,
                    extra,
                    cx,
                )
            }

            2 => self.shader_page(q, window, cx),

            _ => {
                let Some(&(name, _)) = facts.pages.get(page - 3) else {
                    return PageBody::new();
                };
                self.panel.page_body(name, q, window, cx)
            }
        }
    }

    fn search_results(
        text: &str,
        entries: &[(usize, SharedString, &'static str)],
        pages: Vec<PageBody>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if pages.iter().all(|body| body.hits() == 0) {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("settings-search-no-matches", text = text))
                .into_any_element();
        }

        div()
            .flex()
            .flex_col()
            .gap(SECTION_GAP)
            .children(
                entries
                    .iter()
                    .zip(pages)
                    .filter(|(_, body)| body.hits() > 0)
                    .map(|((page, label, icon), body)| {
                        let page = *page;
                        let rule = || div().flex_1().h(px(1.)).bg(palette::border());
                        div()
                            .flex()
                            .flex_col()
                            .gap(tokens::SPACE_SM)
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(tokens::SPACE_SM)
                                    .cursor_pointer()
                                    .text_color(palette::text_muted())
                                    .hover(|d| d.text_color(palette::text()))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            this.open_page(page, window, cx);
                                        }),
                                    )
                                    .child(rule())
                                    .child(svg().path(*icon).size(px(14.)).flex_none())
                                    .child(label.clone())
                                    .child(rule()),
                            )
                            .child(body.element())
                    }),
            )
            .into_any_element()
    }

    fn presets_head(&self, me: WeakEntity<Self>, cx: &App) -> Option<Div> {
        let groups: Vec<Vec<EntityId>> = self
            .state
            .tab_hosts
            .read(cx)
            .groups()
            .iter()
            .map(|tabs| {
                tabs.read(cx)
                    .panels()
                    .iter()
                    .map(|hosted| hosted.view().entity_id())
                    .collect()
            })
            .collect();
        let id = self.panel.entity_id();
        if !hosted_in(&groups, id) && !crate::openers::hosted_by_composite(id, cx) {
            return None;
        }

        let dump = serde_json::to_value(self.panel.dump(cx)?).ok();

        let applied = cx
            .try_global::<PresetMarks>()
            .and_then(|marks| marks.applied(id))
            .filter(|applied| dump.as_ref() == Some(&applied.panel))
            .map(|applied| SharedString::from(applied.name.clone()));
        let changed = self
            .opened
            .as_ref()
            .is_some_and(|opened| dump.as_ref() != Some(&opened.panel));

        let (picking, state, me_pick) = (self.panel.clone(), self.state.clone(), me.clone());
        let picker = settings_ui::menu_button(
            "panel-presets",
            applied.unwrap_or_else(|| rox_i18n::t!("menu-panels-presets")),
            icons::COPY,
        )
        .w_full()
        .dropdown_menu(move |mut menu, window, cx| {
            let Some(kind) = picking.read(cx).map(|facts| facts.name) else {
                return menu;
            };
            let groups = preset_groups(crate::openers::preset_sources(kind), kind);
            if groups.is_empty() {
                return menu
                    .item(PopupMenuItem::new(rox_i18n::t!("preset-none-for-kind")).disabled(true));
            }

            for (scope, presets) in groups {
                let heading = match &scope {
                    PresetScope::Builtin => rox_i18n::t!("preset-group-builtin"),
                    PresetScope::Global => rox_i18n::t!("preset-group-global"),
                    PresetScope::Workspace => rox_i18n::t!("preset-group-workspace"),
                    PresetScope::Other(workspace) => {
                        let (picking, state, me) =
                            (picking.clone(), state.clone(), me_pick.clone());
                        menu = menu.submenu_with_icon(
                            Some(Icon::default().path(icons::LAYERS)),
                            rox_i18n::t!("preset-group-other", workspace = workspace.clone()),
                            window,
                            cx,
                            move |mut sub, _, _| {
                                for preset in &presets {
                                    sub = sub.item(preset_item(
                                        preset.clone(),
                                        &scope,
                                        picking.clone(),
                                        state.clone(),
                                        me.clone(),
                                    ));
                                }
                                sub
                            },
                        );
                        continue;
                    }
                };
                menu = menu.item(PopupMenuItem::label(heading));
                for preset in presets {
                    menu = menu.item(preset_item(
                        preset,
                        &scope,
                        picking.clone(),
                        state.clone(),
                        me_pick.clone(),
                    ));
                }
            }
            menu
        });

        let saving = self.panel.clone();
        let save = settings_ui::icon_button(icons::DOWNLOAD, false, move |_, _, cx| {
            if saving.alive() {
                open_save_preset(saving.clone(), cx);
            }
        })
        .keyed("preset-save");

        let (resetting, state, me_reset) = (self.panel.clone(), self.state.clone(), me);
        let (opened, opened_named) = (self.opened.clone(), self.opened_named.clone());
        let undo = settings_ui::icon_button(icons::SEEK_BACK, !changed, move |_, window, cx| {
            let (Some(panel), Some(opened)) = (resetting.view(), opened.clone()) else {
                return;
            };
            crate::openers::apply_panel_preset(
                panel,
                PresetApply::reset(opened, opened_named.clone()),
                state.clone(),
                follow_rebuild(me_reset.clone(), window),
                cx,
            );
        })
        .keyed("preset-reset");

        let picker = div().flex_1().min_w_0().overflow_hidden().child(picker);

        Some(
            div()
                .flex_none()
                .w_full()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .child(picker)
                .child(save)
                .child(undo),
        )
    }

    fn retarget(
        &mut self,
        rebuilt: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.panel.retarget(&rebuilt) else {
            return;
        };
        let Some(facts) = panel.read(cx) else {
            return;
        };

        let was = self.panel.entity_id();
        let open = cx.default_global::<OpenPanelSettings>();
        if let Some(handle) = open.0.remove(&was) {
            open.0.insert(panel.entity_id(), handle);
        }

        self._panel_changed = panel.observe(cx);
        self.panel = panel;

        let chrome = facts.chrome;
        let seed = |value: Option<f32>| value.map(|n| format!("{n:.0}")).unwrap_or_default();
        for (input, value) in [
            (&self.min_width_input, chrome.min_width),
            (&self.min_height_input, chrome.min_height),
            (&self.max_width_input, chrome.max_width),
            (&self.max_height_input, chrome.max_height),
        ] {
            input.update(cx, |state, cx| state.set_value(seed(value), window, cx));
        }
        let app_frame = settings::app_frame();
        self.margin_split = split_knob(chrome.theme.margin.unwrap_or(app_frame.margin));
        self.padding_split = split_knob(chrome.theme.padding.unwrap_or(app_frame.padding));
        self.border_split = split_knob(chrome.theme.border_sides(app_frame.border));

        let theme = facts.theme;
        let resolve = palette::resolved();
        for (role, picker) in ROLES.iter().zip(&self.pickers) {
            let color = theme
                .color(role.name)
                .unwrap_or_else(|| (role.get)(&resolve));
            picker.update(cx, |picker, cx| picker.set_value(color, window, cx));
        }
        self.swatch_resolve = Some(resolve);

        cx.notify();
    }
}

impl Render for PanelSettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.panel.alive()
            && let Some((page, landing)) = cx
                .default_global::<RequestedPage>()
                .0
                .remove(&self.panel.entity_id())
        {
            self.open_page(page, window, cx);

            match landing {
                Landing::Top => {}

                Landing::Section(name) => self.landing = Some(name),

                Landing::Roles(roles) => {
                    self.marked = roles;
                    self.land_on_mark = true;
                }
            }
        }

        // Everything builds inside the tint: color reads resolve eagerly as the div chains build.
        let player = self.state.player.entity_id();
        palette::note_focus(player, window.is_window_active(), cx);
        let text = self.search.read(cx).query().trim().to_string();
        let q = Query::parse(&text);

        panel::window_body(player, || {
            let me = cx.entity().downgrade();
            let presets = self.presets_head(me, cx);
            let search = self.search.update(cx, |search, cx| search.element(cx));
            let search = div()
                .pb(tokens::SPACE_SM)
                .border_b_1()
                .border_color(palette::border())
                .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                    if this.search.read(cx).is_focused(window, cx) {
                        window.focus(&this.focus);
                    }
                }))
                .child(search);
            let (nav, body): (Div, AnyElement) =
                match self.panel.read(cx) {
                    None => (
                        sidebar(),
                        div()
                            .text_color(palette::text_muted())
                            .child(rox_i18n::t!("panel-was-closed"))
                            .into_any_element(),
                    ),
                    Some(facts) => {
                        let pages = facts.pages;

                        let surface_shader = facts.surface_shader;
                        let mut picked = self.page.min(pages.len() + 2);

                        if !surface_shader && picked == 2 {
                            picked = 0;
                        }

                        let mut entries: Vec<(usize, SharedString, &'static str)> = vec![
                            (0, rox_i18n::t!("panel-page-appearance"), icons::PALETTE),
                            (1, rox_i18n::t!("panel-page-behavior"), icons::SLIDERS),
                        ];
                        if surface_shader {
                            entries.push((2, rox_i18n::t!("panel-page-shader"), icons::BLEND));
                        }
                        entries.extend(
                            pages
                                .iter()
                                .enumerate()
                                .map(|(i, &(label, icon))| (i + 3, panel::page_label(label), icon)),
                        );

                        let labels: Vec<_> =
                            entries.iter().map(|(_, label, _)| label.clone()).collect();
                        let nav_w = nav_width(&labels, settings::app_font(), window);
                        let columns = grid_columns(page_width(nav_w, window));

                        let results: Option<Vec<PageBody>> = q.active().then(|| {
                            entries
                                .iter()
                                .map(|&(page, ..)| {
                                    self.build_page(&facts, page, &q, columns, window, cx)
                                })
                                .collect()
                        });

                        let rows: Vec<AnyElement> = entries
                            .iter()
                            .enumerate()
                            .map(|(index, (page, label, icon))| {
                                let page = *page;
                                let empty = results
                                    .as_ref()
                                    .is_some_and(|results| results[index].hits() == 0);
                                settings_ui::nav_item(
                                    label.clone(),
                                    icon,
                                    picked == page,
                                    move |this: &mut Self, window, cx| {
                                        this.open_page(page, window, cx);
                                    },
                                    cx,
                                )
                                .when(empty, |d| d.opacity(0.4))
                                .into_any_element()
                            })
                            .collect();

                        let nav = sidebar().children(presets).child(search).child(
                            settings_ui::nav_scroll(
                                "panel-settings-nav",
                                &self.nav_scroll,
                                move |col| col.children(rows),
                            ),
                        );

                        let nav = nav.w(nav_w);

                        let body = match results {
                            Some(results) => Self::search_results(&text, &entries, results, cx),
                            None => self
                                .build_page(&facts, picked, &q, columns, window, cx)
                                .element(),
                        };
                        (nav, body)
                    }
                };

            // Building the rows read the panel, and gpui redraws a window for every change in
            // what its frame read. `follow` paces this window instead.
            cx.forget_read(self.panel.entity_id());

            div()
                .size_full()
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                    crate::windows::close_on_escape(event, &this.focus, window, cx);
                }))
                .flex()
                .flex_row()
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .font_family(settings::app_font())
                .children(self.backdrop.layer(&self.state.now_art, window, cx))
                .child(self.touches())
                .child(nav)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .relative()
                        .bg(palette::bg_panel())
                        .child(
                            div()
                                .id("panel-settings-page")
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&self.scroll)
                                .p(tokens::SPACE_MD)
                                .child(body),
                        )
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .child(Scrollbar::vertical(&self.scroll)),
                        ),
                )
                .into_any_element()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panels_frames_redraw_its_settings_ten_times_a_second_and_an_edit_at_once() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);

        let mut follow = Follow::default();
        assert_eq!(follow.wait(start), None, "the first change shows at once");

        follow.drawn = Some(start);
        assert_eq!(follow.wait(at(16)), Some(Duration::from_millis(84)));
        assert_eq!(follow.wait(at(100)), None);

        follow.touched.set(Some(at(10)));
        assert_eq!(follow.wait(at(16)), None, "a drag's edits aren't held");
        follow.drawn = Some(at(250));
        assert_eq!(follow.wait(at(270)), Some(Duration::from_millis(80)));
    }

    #[test]
    fn a_menu_heads_with_the_name_its_tab_shows() {
        let milkdrop = Some(SharedString::from("Milkdrop"));

        assert_eq!(menu_name(None, milkdrop.clone(), "renderer"), "Milkdrop");
        assert_eq!(menu_name(Some("Visuals"), milkdrop, "renderer"), "Visuals");
        assert_eq!(
            menu_name(None, None, "renderer"),
            panel::display_name("renderer"),
            "a panel whose kind names it keeps the kind's name"
        );
    }

    #[test]
    fn the_window_is_only_offered_overlays() {
        let offered = |overlays_only| -> Vec<&'static str> {
            shader_groups(overlays_only)
                .iter()
                .flat_map(|&(overlay, _, _)| {
                    shader::PRESETS
                        .iter()
                        .filter(move |preset| shader::overlay(preset.source) == overlay)
                        .map(|preset| preset.label)
                })
                .collect()
        };
        let window = offered(true);
        assert!(
            window.contains(&"Sheen"),
            "an overlay is offered: {window:?}"
        );
        assert!(window.contains(&"Tube"));
        for scene in ["Plasma", "Trails", "Cover", "Bloom"] {
            assert!(
                !window.contains(&scene),
                "{scene} covers the window and mustn't be offered for it"
            );
        }

        let panel = offered(false);
        assert_eq!(panel.len(), shader::PRESETS.len());
        for preset in shader::PRESETS {
            assert!(
                panel.contains(&preset.label),
                "{} went missing",
                preset.label
            );
        }
    }

    #[test]
    fn the_filtered_list_drops_the_split() {
        assert_eq!(shader_groups(true).len(), 1);

        assert_eq!(
            shader_groups(true)[0].1,
            rox_i18n::t!("shader-group-examples")
        );
        assert_eq!(shader_groups(false).len(), 2);
    }

    #[test]
    fn preset_marks_follow_the_panel_across_rebuilds() {
        let mut marks = PresetMarks::default();
        let (a, b, c) = (
            EntityId::from(1u64),
            EntityId::from(2u64),
            EntityId::from(3u64),
        );
        let preset = |name: &str| PanelPreset {
            name: name.into(),
            panel: serde_json::json!({ "panel_name": "lyrics" }),
        };

        marks.note(a, b, Some(preset("Karaoke")));
        assert!(marks.applied(a).is_none(), "the name moved on");
        assert_eq!(marks.applied(b).map(|p| p.name.as_str()), Some("Karaoke"));

        marks.note(b, c, None);
        assert!(marks.applied(b).is_none());
        assert!(marks.applied(c).is_none());
    }

    #[test]
    fn presets_row_hides_without_a_tab_group() {
        let (ours, other) = (EntityId::from(7), EntityId::from(9));
        assert!(hosted_in(&[vec![other], vec![other, ours]], ours));
        assert!(!hosted_in(&[vec![other]], ours), "popped out or in a slot");
        assert!(!hosted_in(&[], ours));
    }

    #[test]
    fn preset_groups_run_in_picker_order_for_one_kind() {
        let entry = |scope: PresetScope, name: &str, kind: &str| PresetEntry {
            scope,
            preset: PanelPreset {
                name: name.into(),
                panel: serde_json::json!({ "panel_name": kind }),
            },
        };
        let groups = preset_groups(
            vec![
                entry(PresetScope::Other("Night".into()), "Dim", "lyrics"),
                entry(PresetScope::Workspace, "Mine", "lyrics"),
                entry(PresetScope::Global, "Scope", "spectrum"),
                entry(PresetScope::Builtin, "lyrics-preset-quiet", "lyrics"),
                entry(PresetScope::Other("Day".into()), "Bright", "lyrics"),
                entry(PresetScope::Other("Night".into()), "Dimmer", "lyrics"),
            ],
            "lyrics",
        );
        let order: Vec<_> = groups
            .iter()
            .map(|(scope, presets)| {
                let names: Vec<_> = presets.iter().map(|p| p.name.as_str()).collect();
                (scope.clone(), names)
            })
            .collect();
        assert_eq!(
            order,
            [
                (PresetScope::Builtin, vec!["lyrics-preset-quiet"]),
                (PresetScope::Workspace, vec!["Mine"]),
                (PresetScope::Other("Night".into()), vec!["Dim", "Dimmer"]),
                (PresetScope::Other("Day".into()), vec!["Bright"]),
            ],
            "the global run held only another kind, so it drops out"
        );
        assert!(preset_groups(Vec::new(), "lyrics").is_empty());
    }
}
