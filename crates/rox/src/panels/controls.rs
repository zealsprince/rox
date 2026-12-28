use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, MouseButton, MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, Rgba,
    ScrollWheelEvent, SharedString, Stateful, Subscription, WeakEntity, Window, canvas, div,
    prelude::*, px, svg,
};
use gpui_component::Sizable as _;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::PopupMenu;
use rox_dock::{Panel, PanelEvent, TabPanel};
use serde::{Deserialize, Serialize};

use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::buttons::{self, StateSpec};
use rox_panel_api::marks::{MarkCache, Marks};
use rox_panel_api::openers::CommandArgument;
use rox_panel_api::panel::{
    self, AppState, DividerStyle, GapLength, PageBody, PanelChrome, PanelSettings, Query, Section,
};
use rox_panel_api::panel_settings;
use rox_panel_api::position_bound;
use rox_panel_api::source::TrackSource;
use rox_panel_kit::ui as settings_ui;
use rox_panel_kit::{
    Align, PickRow, ScrubState, SearchPicker, Tip, icon_picker, justify, picker, search_picker,
    setting_row,
};
use rox_panels::transport::{SPEEDS, pitch_label, speed_label, volume_wheel, wheel_notches};
use rox_playback::pace;
use rox_services::catalog::LibraryEvent;

use crate::commands;
use crate::hold::Hold;
use crate::keymap::{self, Group, Takes};
use crate::panels::navigation::steer;
use crate::panels::navigation::tabs::{self, Named};
use rox_panel_kit::PlaceholderKey as _;

mod list;

const GLYPH: f32 = 16.0;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlsConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub buttons: Vec<CustomButton>,
    pub items: Vec<WellItem>,
    pub align: Align,
    #[serde(skip_serializing_if = "ControlsLayout::is_row")]
    pub layout: ControlsLayout,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ControlsLayout {
    #[default]
    Row,
    List,
}

impl ControlsLayout {
    fn is_row(&self) -> bool {
        *self == ControlsLayout::Row
    }
}

impl Default for ControlsConfig {
    fn default() -> Self {
        ControlsConfig {
            chrome: PanelChrome::default(),
            buttons: Vec::new(),
            items: Vec::new(),
            align: Align::Center,
            layout: ControlsLayout::Row,
        }
    }
}

/// Untagged so a saved well reads as `[3, "spacer", 7]`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WellItem {
    Button(u64),
    Furniture(
        #[serde(serialize_with = "save_furniture", deserialize_with = "load_furniture")] Furniture,
    ),
    Slider(Slider),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Slider {
    Speed,
    Pitch,
    Volume,
}

impl Slider {
    const ALL: [Slider; 3] = [Slider::Speed, Slider::Pitch, Slider::Volume];

    fn label(self) -> SharedString {
        match self {
            Slider::Speed => rox_i18n::t!("controls-slider-speed"),

            Slider::Pitch => rox_i18n::t!("controls-slider-pitch"),

            Slider::Volume => rox_i18n::t!("controls-slider-volume"),
        }
    }

    /// What it sets, for a row that is plainly a slider.
    fn name(self) -> SharedString {
        match self {
            Slider::Speed => rox_i18n::t!("playback-item-speed"),

            Slider::Pitch => rox_i18n::t!("settings-playback-pitch"),

            Slider::Volume => rox_i18n::t!("playback-item-volume"),
        }
    }

    fn entry(self) -> panel::ArrangeEntry<WellItem> {
        panel::ArrangeEntry {
            id: match self {
                Slider::Speed => "slider-speed".into(),
                Slider::Pitch => "slider-pitch".into(),
                Slider::Volume => "slider-volume".into(),
            },
            label: self.label(),
            icon: Some(icons::SLIDERS),
            value: WellItem::Slider(self),
            repeats: false,
            variants: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Furniture {
    Spacer(GapLength),
    Divider(DividerStyle),
}

impl panel::ArrangeItem for Furniture {
    fn catalog() -> &'static [panel::ArrangeSpec<Self>] {
        FURNITURE
    }
}

const FURNITURE: &[panel::ArrangeSpec<Furniture>] = &[
    rox_panel_api::spacer_spec!(Furniture::Spacer),
    rox_panel_api::divider_spec!(Furniture::Divider),
];

fn save_furniture<S: serde::Serializer>(
    piece: &Furniture,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    panel::SavedItem(*piece).serialize(serializer)
}

fn load_furniture<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Furniture, D::Error> {
    panel::SavedItem::<Furniture>::deserialize(deserializer).map(|piece| piece.0)
}

enum Placed<'a> {
    Button(&'a CustomButton),
    Furniture(Furniture),
    Slider(Slider),
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CustomButton {
    pub id: u64,
    pub action: String,
    pub state: String,
    pub cases: Vec<ButtonCase>,
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ButtonCase {
    pub when: String,
    pub icon: String,
    pub color: String,
    pub tip: String,
}

fn assign_button_ids(buttons: &mut [CustomButton]) {
    let mut next = buttons.iter().map(|def| def.id).max().unwrap_or(0) + 1;
    for i in 0..buttons.len() {
        let taken = buttons[..i].iter().any(|def| def.id == buttons[i].id);
        if buttons[i].id == 0 || taken {
            buttons[i].id = next;
            next += 1;
        }
    }
}

fn normalize_items(items: &[WellItem], buttons: &[CustomButton]) -> Vec<WellItem> {
    let mut out: Vec<WellItem> = Vec::with_capacity(items.len());
    for item in items {
        match item {
            WellItem::Furniture(_) => out.push(*item),

            WellItem::Slider(_) => {
                if !out.contains(item) {
                    out.push(*item);
                }
            }

            WellItem::Button(id) => {
                let defined = buttons.iter().any(|def| def.id == *id);
                if defined && !out.contains(item) {
                    out.push(*item);
                }
            }
        }
    }

    out
}

fn placed<'a>(items: &[WellItem], buttons: &'a [CustomButton]) -> Vec<Placed<'a>> {
    items
        .iter()
        .filter_map(|item| match item {
            WellItem::Furniture(kind) => Some(Placed::Furniture(*kind)),
            WellItem::Slider(slider) => Some(Placed::Slider(*slider)),
            WellItem::Button(id) => buttons.iter().find(|def| def.id == *id).map(Placed::Button),
        })
        .collect()
}

fn remove_at(buttons: &mut Vec<CustomButton>, items: &mut Vec<WellItem>, index: usize) {
    if index >= buttons.len() {
        return;
    }

    let gone = WellItem::Button(buttons.remove(index).id);
    items.retain(|item| *item != gone);
}

fn well_registry(buttons: &[CustomButton]) -> Vec<panel::ArrangeEntry<WellItem>> {
    let mut entries: Vec<_> = buttons
        .iter()
        .map(|def| {
            let label = if def.action.is_empty() {
                rox_i18n::t!("button-editor-unnamed")
            } else {
                command_label(&def.action)
            };

            panel::ArrangeEntry {
                id: SharedString::from(format!("b{}", def.id)),
                label,
                icon: Some(icon_for(
                    def.cases
                        .first()
                        .map(|case| case.icon.as_str())
                        .unwrap_or(""),
                )),
                value: WellItem::Button(def.id),
                repeats: false,
                variants: Vec::new(),
            }
        })
        .collect();

    entries.extend(Slider::ALL.map(Slider::entry));
    entries.extend(
        FURNITURE
            .iter()
            .map(|spec| spec.entry_as(WellItem::Furniture)),
    );

    entries
}

pub(crate) fn icon_for(path: &str) -> &'static str {
    icons::CATALOG
        .iter()
        .find(|entry| **entry == path)
        .copied()
        .unwrap_or(icons::SQUARE_DASHED)
}

pub(crate) fn color_for(role: &str) -> Rgba {
    let Some(entry) = palette::ROLES.iter().find(|entry| entry.name == role) else {
        return palette::text();
    };

    (entry.get)(&palette::eased())
}

pub(crate) fn state_spec(id: &str) -> Option<&'static StateSpec> {
    buttons::STATES.iter().find(|spec| spec.id == id)
}

/// Kept off `keymap::COMMANDS`; the test below keeps the two in step.
const POSITION_BOUND: &[&str] = &[
    "ab_repeat",
    "bookmark",
    "bookmark_named",
    "cue",
    "cue_next",
    "cue_prev",
    "next_bookmark",
    "prev_bookmark",
];

fn needs_position(action: &str) -> bool {
    POSITION_BOUND.contains(&action)
}

const STOCK_ICONS: &[(&str, &str)] = &[
    ("jump_to_playing", icons::LOCATE),
    ("run_plugin_action", icons::PLUG),
    ("speed_down", icons::ARROW_DOWN),
    ("speed_up", icons::ARROW_UP),
];

fn stock_icon(action: &str) -> Option<&'static str> {
    STOCK_ICONS
        .iter()
        .find(|(id, _)| *id == action)
        .map(|(_, icon)| *icon)
}

fn command_label(action: &str) -> SharedString {
    keymap::action_label(action)
}

/// What a button says with no tip of its own. A layout button names its layout, or says the
/// look has none by that name.
fn default_tip(def: &CustomButton, case: Option<&str>) -> SharedString {
    let (_, arg) = keymap::split(&def.action);
    let layout = def.state == buttons::LAYOUT_STATE;

    match (layout, case, arg) {
        (true, Some("missing"), Some(name)) => missing_layout(name),

        (true, Some("missing"), None) => rox_i18n::t!("button-layout-unset"),

        (true, Some("active"), Some(name)) => {
            rox_i18n::t!("button-layout-leave", name = name.to_string())
        }

        _ => command_label(&def.action),
    }
}

fn missing_layout(name: &str) -> SharedString {
    rox_i18n::t!("button-layout-missing", name = name.to_string())
}

/// The layouts a layout button can name. One the look has lost stays listed, marked missing,
/// so the picker still shows what the button holds.
fn layout_options(current: Option<&str>) -> Vec<(String, SharedString)> {
    let names = rox_core::settings::layouts::names();

    let mut options = vec![(String::new(), rox_i18n::t!("button-editor-layout-none"))];
    if let Some(current) = current
        && !names.iter().any(|name| name == current)
    {
        options.push((current.to_string(), missing_layout(current)));
    }
    options.extend(
        names
            .iter()
            .map(|name| (name.clone(), SharedString::from(name.clone()))),
    );

    options
}

/// The views and tabs a view button can name. One the window has
/// lost stays listed, marked missing, so the picker still shows what the button holds.
fn view_options(
    none: SharedString,
    current: Option<&str>,
    names: &[Named],
) -> Vec<(String, SharedString)> {
    let mut options = vec![(String::new(), none)];
    if let Some(current) = current
        && !names
            .iter()
            .any(|named| named.offered && named.name == current)
    {
        // A name the picker doesn't offer can still be in the window, such as a panel inside a
        // Navigation's view.
        let label = match names.iter().find(|named| named.name == current) {
            Some(named) => named.label.clone(),
            None => rox_i18n::t!(
                "button-view-missing",
                name = tabs::label(current).to_string()
            ),
        };
        options.push((current.to_string(), label));
    }
    options.extend(
        names
            .iter()
            .filter(|named| named.offered)
            .map(|named| (named.name.clone(), named.label.clone())),
    );

    options
}

/// The speeds a speed button can play at: the Speed menu's presets. One written by hand stays
/// listed, so the picker still shows what the button holds.
fn speed_options(current: Option<&str>) -> Vec<(String, SharedString)> {
    let mut speeds: Vec<String> = SPEEDS.iter().map(f32::to_string).collect();
    if let Some(current) = current
        && !speeds.iter().any(|speed| speed == current)
    {
        speeds.insert(0, current.to_string());
    }

    let mut options = vec![(String::new(), rox_i18n::t!("button-editor-speed-none"))];
    options.extend(speeds.into_iter().map(|speed| {
        let label = buttons::speed_arg(&speed).map_or_else(|| speed.clone(), speed_label);
        (speed, SharedString::from(label))
    }));

    options
}

/// The argument a stored command takes, for the row that picks it. `views` are the names of the
/// window's views, asked for when the command takes one.
pub(crate) fn argument(
    action: &str,
    views: impl FnOnce() -> Vec<Named>,
) -> Option<CommandArgument> {
    let (id, arg) = keymap::split(action);

    let command = keymap::command(id)?;

    let (label, description, options) = match command.takes? {
        Takes::Layout => (
            rox_i18n::t!("button-editor-layout"),
            rox_i18n::t!("button-editor-layout.description"),
            layout_options(arg),
        ),

        Takes::View if id == keymap::JUMP_TO_PLAYING => (
            rox_i18n::t!("button-editor-view"),
            rox_i18n::t!("button-editor-jump-view-description"),
            view_options(rox_i18n::t!("button-editor-jump-view-none"), arg, &views()),
        ),

        Takes::View => (
            rox_i18n::t!("button-editor-view"),
            rox_i18n::t!("button-editor-view.description"),
            view_options(rox_i18n::t!("button-editor-view-none"), arg, &views()),
        ),

        Takes::PluginAction => (
            rox_i18n::t!("button-editor-plugin-action"),
            rox_i18n::t!("button-editor-plugin-action.description"),
            crate::plugin_buttons::options(arg),
        ),

        Takes::Speed => (
            rox_i18n::t!("button-editor-speed"),
            rox_i18n::t!("button-editor-speed.description"),
            speed_options(arg),
        ),

        takes => (
            command.label(),
            command.description(),
            commands::options(takes, arg),
        ),
    };

    Some(CommandArgument {
        label,
        description,
        options,
    })
}

/// A picker for the argument of `action`, with a search and only the rows in sight drawn, since a
/// library can have thousands of genres.
pub(crate) fn argument_picker<P: 'static>(
    id: &'static str,
    action: &str,
    options: Vec<(String, SharedString)>,
    apply: impl Fn(&mut P, String, &mut Context<P>) + 'static,
    cx: &mut Context<P>,
) -> SearchPicker {
    let held = keymap::split(action).1.unwrap_or_default();
    let label = options
        .iter()
        .find(|(value, _)| value == held)
        .map(|(_, label)| label.clone())
        .unwrap_or_default();

    let rows = options
        .into_iter()
        .map(|(value, label)| PickRow {
            terms: vec![label.to_lowercase().into()],
            label,
            value: Some(value.into()),
            icon: None,
        })
        .collect();

    search_picker(
        id,
        Arc::new(rows),
        label,
        Some(held.to_string().into()),
        rox_i18n::t!("query-search"),
        rox_i18n::t!("picker-no-matches"),
        move |this: &mut P, value, cx| apply(this, value.unwrap_or_default(), cx),
        cx,
    )
}

/// The window's layout, for buttons that follow one. The views showing are left for a caller
/// with a button that follows one to fill in.
pub(crate) fn shell(window: &Window, cx: &App) -> buttons::Shell {
    buttons::Shell {
        mini: crate::workspace::mini_showing(window, cx),
        layout: crate::workspace::layout_showing(window, cx),
        views: Vec::new(),
        eq_presets: Vec::new(),
        workspace: None,
    }
}

struct ButtonLook {
    icon: &'static str,
    color: Rgba,
    tip: SharedString,
}

impl ButtonLook {
    fn placeholder() -> Self {
        ButtonLook {
            icon: icons::SQUARE_DASHED,
            color: palette::text_muted(),
            tip: rox_i18n::t!("panel-controls-unconfigured"),
        }
    }
}

fn look(def: &CustomButton, case: Option<&str>) -> ButtonLook {
    if def.action.is_empty() {
        return ButtonLook::placeholder();
    }

    let row = case
        .and_then(|id| def.cases.iter().find(|row| row.when == id))
        .or_else(|| def.cases.first());

    let Some(row) = row else {
        return ButtonLook::placeholder();
    };

    let missing = def.state == buttons::LAYOUT_STATE && case == Some("missing");
    let tip = if row.tip.is_empty() || missing {
        default_tip(def, case)
    } else {
        SharedString::from(row.tip.clone())
    };

    ButtonLook {
        icon: icon_for(&row.icon),
        color: color_for(&row.color),
        tip,
    }
}

fn seed_cases(spec: Option<&StateSpec>, held: &[ButtonCase]) -> Vec<ButtonCase> {
    let Some(spec) = spec else {
        let kept = held.iter().find(|row| row.when.is_empty()).cloned();
        return vec![kept.unwrap_or_else(|| ButtonCase {
            color: "text".to_string(),
            ..ButtonCase::default()
        })];
    };

    spec.cases
        .iter()
        .map(|case| {
            held.iter()
                .find(|row| row.when == case.id)
                .cloned()
                .unwrap_or(ButtonCase {
                    when: case.id.to_string(),
                    icon: case.icon.to_string(),
                    color: case.color.to_string(),
                    tip: String::new(),
                })
        })
        .collect()
}

pub(crate) fn prefill_action(action: &mut String, spec: Option<&StateSpec>) {
    if !action.is_empty() {
        return;
    }

    if let Some(spec) = spec.filter(|spec| !spec.action.is_empty()) {
        *action = spec.action.to_string();
    }
}

pub(crate) fn command_rows() -> Arc<Vec<PickRow>> {
    static ROWS: rox_i18n::LocaleCache<Arc<Vec<PickRow>>> = rox_i18n::LocaleCache::new();

    ROWS.get(|| {
        let mut rows = Vec::new();
        for group in Group::ALL {
            for command in keymap::global_commands().filter(|c| c.group == *group) {
                rows.push(command_row(command));
            }
        }
        Arc::new(rows)
    })
}

/// [`command_rows`] with a row for no command first.
pub(crate) fn click_rows() -> Arc<Vec<PickRow>> {
    static ROWS: rox_i18n::LocaleCache<Arc<Vec<PickRow>>> = rox_i18n::LocaleCache::new();

    ROWS.get(|| {
        let mut rows = vec![PickRow {
            label: rox_i18n::t!("canvas-item-on-click-none"),
            value: None,
            terms: Vec::new(),
            icon: None,
        }];
        rows.extend(command_rows().iter().cloned());
        Arc::new(rows)
    })
}

pub(crate) fn command_row(command: &'static keymap::Command) -> PickRow {
    let label = command.label();
    let lowered = label.to_lowercase();

    let mut terms: Vec<SharedString> = vec![command.id.to_lowercase().into()];
    terms.extend(
        lowered
            .split_whitespace()
            .map(|word| SharedString::from(word.to_owned())),
    );
    terms.push(lowered.into());

    PickRow {
        label,
        value: Some(SharedString::from(command.id)),
        terms,
        icon: Some(SharedString::from(command.group.icon())),
    }
}

/// A list of what changes how the music plays, for a popover's card.
pub(crate) fn playback_menu() -> ControlsConfig {
    let commands = [
        ("daycore", "player.daycore"),
        ("normal_speed", "player.normal_speed"),
        ("nightcore", "player.nightcore"),
        ("toggle_keep_pitch", "player.keep_pitch"),
        ("toggle_eq", "player.eq"),
        ("sleep_timer:30", "player.sleep_at"),
        ("sleep_off", "player.sleep"),
    ];
    let buttons = (1..)
        .zip(commands)
        .map(|(id, (action, state))| CustomButton {
            id,
            action: action.to_string(),
            state: state.to_string(),
            cases: seed_cases(state_spec(state), &[]),
        })
        .collect();

    ControlsConfig {
        buttons,
        items: vec![
            WellItem::Button(1),
            WellItem::Button(2),
            WellItem::Button(3),
            WellItem::Slider(Slider::Speed),
            WellItem::Slider(Slider::Pitch),
            WellItem::Button(4),
            WellItem::Furniture(Furniture::Divider(DividerStyle::Stretch)),
            WellItem::Slider(Slider::Volume),
            WellItem::Button(5),
            WellItem::Button(6),
            WellItem::Button(7),
        ],
        layout: ControlsLayout::List,
        ..ControlsConfig::default()
    }
}

/// `held` is the button's id where it repeats under a hold, which needs its [`hold_watch`].
fn press(
    held: Option<u64>,
    action: String,
) -> impl Fn(&mut ControlsPanel, &mut Window, &mut Context<ControlsPanel>) + 'static {
    move |this, window, cx| {
        if action.is_empty() {
            // Deferred: `open` reads this entity back while it's still leased here.
            let panel = cx.entity();
            cx.defer(move |cx| panel_settings::open(panel, cx));
            return;
        }

        keymap::dispatch(&action, window, cx);
        this.held = held.zip(Hold::start(&action, cx.entity_id(), window, cx));
    }
}

/// Lies over a button that repeats and ends its hold on the release, wherever that lands, or
/// once the pointer is off it.
fn hold_watch(id: u64, panel: WeakEntity<ControlsPanel>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            panel
                .update(cx, |this, _| {
                    if let Some((held, hold)) = &this.held
                        && *held == id
                    {
                        hold.drawn();
                    }
                })
                .ok();

            let end = move |cx: &mut App| {
                panel
                    .update(cx, |this, _| {
                        this.held.take_if(|(held, _)| *held == id);
                    })
                    .ok();
            };

            let moved = end.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, _, _, cx| {
                if !bounds.contains(&event.position) {
                    moved(cx);
                }
            });

            let exited = end.clone();
            window.on_mouse_event(move |_: &MouseExitEvent, _, _, cx| exited(cx));

            window.on_mouse_event(move |event: &MouseUpEvent, _, _, cx| {
                if event.button == MouseButton::Left {
                    end(cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

/// `.id()` not `.track_focus()`, so a press doesn't pull focus out of a search box.
fn button_element(
    id: SharedString,
    look: &ButtonLook,
    locked: bool,
    on_click: impl Fn(&mut ControlsPanel, &mut Window, &mut Context<ControlsPanel>) + 'static,
    cx: &mut Context<ControlsPanel>,
) -> Stateful<Div> {
    let color = if locked {
        palette::text_muted()
    } else {
        look.color
    };
    let icon = look.icon;

    let body = div()
        .p(tokens::ICON_PAD)
        .rounded(tokens::RADIUS)
        .children(rox_panel_kit::ui::control_edge(tokens::RADIUS))
        .map(|d| {
            if locked {
                return d;
            }

            d.hover(|d| d.bg(palette::bg_control()))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| on_click(this, window, cx)),
                )
        })
        .child(svg().path(icon).size(px(GLYPH)).text_color(color));

    let tip = if locked {
        position_bound::reason()
    } else {
        look.tip.clone()
    };

    Tip::keyed(id, tip).apply(body)
}

pub(crate) fn playing_marks(
    cache: &mut MarkCache,
    state: &AppState,
    wanted: bool,
    cx: &App,
) -> Option<Marks> {
    let key = wanted
        .then(|| TrackSource::Playing.resolve(state, cx))
        .flatten();
    let Some(key) = key else {
        cache.clear();
        return None;
    };

    Some(cache.resolve(&key, state.library.read(cx)))
}

pub struct ControlsPanel {
    state: AppState,
    config: ControlsConfig,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    tips: HashMap<(u64, String), (Entity<InputState>, Subscription)>,
    open: HashSet<u64>,
    speed_scrub: ScrubState,
    pitch_scrub: ScrubState,
    volume_scrub: ScrubState,
    marks: MarkCache,
    /// The button held down, by its id, while its command repeats.
    held: Option<(u64, Hold)>,
    /// The window the panel draws in, for its editor, which draws in a window of its own.
    window: Option<AnyWindowHandle>,
    _player_changed: Subscription,
    _scrobbler_changed: Subscription,
    _discord_changed: Subscription,
    _eq_changed: Subscription,
    _library_changed: Subscription,
    _views_changed: Subscription,
}

impl ControlsPanel {
    pub fn new(state: AppState, mut config: ControlsConfig, cx: &mut Context<Self>) -> Self {
        assign_button_ids(&mut config.buttons);

        config.items = normalize_items(&config.items, &config.buttons);

        let _player_changed = cx.observe(&state.player, |_, _, cx| cx.notify());
        let _scrobbler_changed = cx.observe(&state.scrobbler, |_, _, cx| cx.notify());
        let _discord_changed = cx.observe(&state.discord, |_, _, cx| cx.notify());

        let _eq_changed = rox_services::player::observe_eq(cx);
        let _views_changed = steer::observe_views(cx);
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, library, event: &LibraryEvent, cx| {
                if this.marks.apply(event, library.read(cx)) {
                    cx.notify();
                }
            },
        );

        ControlsPanel {
            state,
            config,
            focus: cx.focus_handle(),
            tab_panel: None,
            tips: HashMap::new(),
            open: HashSet::new(),
            speed_scrub: ScrubState::default(),
            pitch_scrub: ScrubState::default(),
            volume_scrub: ScrubState::default(),
            marks: MarkCache::default(),
            held: None,
            window: None,
            _player_changed,
            _scrobbler_changed,
            _discord_changed,
            _eq_changed,
            _library_changed,
            _views_changed,
        }
    }

    /// The state a slot reads. A row in the list shows how its command stands, so one that
    /// follows nothing reads its command's own.
    fn follows<'a>(&self, slot: &Placed<'a>) -> &'a str {
        match slot {
            Placed::Button(def) if self.config.layout == ControlsLayout::List => {
                list::followed(def).map_or("", |spec| spec.id)
            }

            Placed::Button(def) => &def.state,

            Placed::Furniture(_) | Placed::Slider(_) => "",
        }
    }

    /// How tall the panel is with every row of its list in sight, or None for a strip.
    pub fn natural_height(&self) -> Option<Pixels> {
        if self.config.layout != ControlsLayout::List {
            return None;
        }

        let placed = placed(&self.config.items, &self.config.buttons);
        Some(panel::framed_height(&self.config.chrome, || {
            list::height(&placed)
        }))
    }

    fn live_cases(
        &self,
        placed: &[Placed<'_>],
        marks: Option<Marks>,
        window: &Window,
        cx: &App,
    ) -> Vec<Option<&'static str>> {
        let views = placed
            .iter()
            .any(|slot| buttons::needs_views(self.follows(slot)));
        let mut shell = shell(window, cx);
        if views {
            shell.views = steer::showing(window.window_handle(), cx, None);
        }
        if placed
            .iter()
            .any(|slot| buttons::needs_saved(self.follows(slot)))
        {
            commands::read_saved(&mut shell);
        }
        let live = buttons::Live {
            player: self.state.player.read(cx),
            library: self.state.library.read(cx),
            scrobbler: self.state.scrobbler.read(cx),
            discord: self.state.discord.read(cx),
            marks,
            shell,
            arg: None,
        };
        placed
            .iter()
            .map(|slot| match slot {
                Placed::Button(def) => {
                    let live = buttons::Live {
                        arg: keymap::split(&def.action).1,
                        ..live.clone()
                    };
                    buttons::read_state(self.follows(slot), &live)
                }

                Placed::Furniture(_) | Placed::Slider(_) => None,
            })
            .collect()
    }

    fn body(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let placed = placed(&self.config.items, &self.config.buttons);
        let marked = placed
            .iter()
            .any(|slot| buttons::needs_marks(self.follows(slot)));
        let marks = playing_marks(&mut self.marks, &self.state, marked, cx);
        let cases = self.live_cases(&placed, marks, window, cx);
        let unbound = !position_bound::allowed(&self.state, cx);

        if self.config.layout == ControlsLayout::List {
            return self.list(&placed, &cases, unbound, cx);
        }

        let strip = div()
            .size_full()
            .bg(palette::bg_root())
            .flex()
            .items_center()
            .map(|d| justify(d, self.config.align))
            .gap(tokens::SPACE_XS)
            .px(tokens::SPACE_SM);

        if placed.is_empty() {
            let blank = ButtonLook::placeholder();
            return strip.child(button_element(
                "custom-button-empty".into(),
                &blank,
                false,
                press(None, String::new()),
                cx,
            ));
        }

        let mut children = Vec::with_capacity(placed.len());
        for (index, slot) in placed.iter().enumerate() {
            let child = match slot {
                Placed::Button(def) => {
                    let resolved = look(def, cases[index]);
                    let id = SharedString::from(format!("custom-button-{}", def.id));
                    let locked = unbound && needs_position(&def.action);
                    let on_click = press(Some(def.id), def.action.clone());
                    button_element(id, &resolved, locked, on_click, cx)
                        .when(keymap::repeats(&def.action), |d| {
                            d.relative()
                                .child(hold_watch(def.id, cx.entity().downgrade()))
                        })
                        .into_any_element()
                }

                Placed::Furniture(Furniture::Spacer(length)) => {
                    panel::spacer(*length).into_any_element()
                }

                Placed::Furniture(Furniture::Divider(style)) => {
                    panel::divider(*style, panel::bar_height(1.0)).into_any_element()
                }

                Placed::Slider(Slider::Speed) => self.speed_slider(cx),

                Placed::Slider(Slider::Pitch) => self.pitch_slider(cx),

                Placed::Slider(Slider::Volume) => self.volume_slider(cx),
            };
            children.push(child);
        }

        strip.children(children)
    }

    fn list(
        &self,
        placed: &[Placed<'_>],
        cases: &[Option<&'static str>],
        unbound: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        if placed.is_empty() {
            return list::frame(vec![list::blank(cx)]);
        }

        let rows = placed
            .iter()
            .zip(cases)
            .map(|(slot, case)| match slot {
                Placed::Button(def) => list::button(def, *case, unbound, cx),

                Placed::Furniture(piece) => list::furniture(*piece).into_any_element(),

                Placed::Slider(Slider::Speed) => self.speed_slider(cx),

                Placed::Slider(Slider::Pitch) => self.pitch_slider(cx),

                Placed::Slider(Slider::Volume) => self.volume_slider(cx),
            })
            .collect();
        list::frame(rows)
    }

    fn speed_slider(&self, cx: &mut Context<Self>) -> AnyElement {
        let player = self.state.player.clone();
        let speed = player.read(cx).speed();
        let look = tokens::slider_look();

        let set = {
            let player = player.clone();
            move |fraction: f32, cx: &mut App| {
                let speed = fraction_speed(fraction);
                player.update(cx, |player, cx| player.set_speed(speed, cx));
            }
        };
        let reset = {
            let player = player.clone();
            move |cx: &mut App| player.update(cx, |player, cx| player.set_speed(1.0, cx))
        };
        slider_element(
            Slider::Speed,
            self.config.layout,
            &self.speed_scrub,
            speed_label(speed),
            move |bounds, window| {
                panel::paint_slider(speed_fraction(speed), false, look, bounds, window)
            },
            set,
            (speed != 1.0).then_some(reset),
            move |event, cx| {
                let steps = wheel_notches(event);
                player.update(cx, |player, cx| player.step_speed(f64::from(steps), cx));
            },
        )
    }

    fn pitch_slider(&self, cx: &mut Context<Self>) -> AnyElement {
        let player = self.state.player.clone();
        let pitch = player.read(cx).pitch();
        let look = tokens::slider_look();

        let set = {
            let player = player.clone();
            move |fraction: f32, cx: &mut App| {
                let pitch = fraction_pitch(fraction);
                player.update(cx, |player, cx| player.set_pitch(pitch, cx));
            }
        };
        let reset = {
            let player = player.clone();
            move |cx: &mut App| player.update(cx, |player, cx| player.set_pitch(0.0, cx))
        };
        slider_element(
            Slider::Pitch,
            self.config.layout,
            &self.pitch_scrub,
            pitch_label(pitch),
            move |bounds, window| {
                panel::paint_slider(pitch_fraction(pitch), false, look, bounds, window)
            },
            set,
            (pitch != 0.0).then_some(reset),
            move |event, cx| {
                let steps = wheel_notches(event);
                player.update(cx, |player, cx| player.step_pitch(f64::from(steps), cx));
            },
        )
    }

    fn volume_slider(&self, cx: &mut Context<Self>) -> AnyElement {
        let player = self.state.player.clone();
        let (volume, muted) = {
            let player = player.read(cx);
            (player.volume(), player.muted())
        };
        let look = tokens::slider_look();
        let ceiling = rox_core::settings::volume_ceiling();

        let set = {
            let player = player.clone();
            move |fraction: f32, cx: &mut App| {
                let volume = panel::fraction_volume(fraction, ceiling);
                player.update(cx, |player, cx| player.set_volume(volume, cx));
            }
        };
        let reset = {
            let player = player.clone();
            move |cx: &mut App| player.update(cx, |player, cx| player.set_volume(1.0, cx))
        };
        let usual = ceiling.min(1.0);
        slider_element(
            Slider::Volume,
            self.config.layout,
            &self.volume_scrub,
            rox_i18n::format::format_percent(f64::from((volume * 100.0).round())),
            move |bounds, window| {
                panel::paint_volume_slider(volume, ceiling, muted, look, bounds, window)
            },
            set,
            (volume != usual).then_some(reset),
            move |event, cx| volume_wheel(&player, event, cx),
        )
    }
}

const READOUT_W: f32 = 44.0;

/// A press this close to 1x, as a part of the slider's length, lands on it.
const UNITY_PULL: f32 = 0.015;

/// Where a speed sits on its slider. By ratio, so half and double speed are the two ends and 1x is
/// the middle.
fn speed_fraction(speed: f32) -> f32 {
    let (min, max) = (pace::SPEED_MIN as f32, pace::SPEED_MAX as f32);
    ((speed / min).ln() / (max / min).ln()).clamp(0.0, 1.0)
}

fn fraction_speed(fraction: f32) -> f32 {
    let fraction = fraction.clamp(0.0, 1.0);
    if (fraction - speed_fraction(1.0)).abs() < UNITY_PULL {
        return 1.0;
    }

    let (min, max) = (pace::SPEED_MIN as f32, pace::SPEED_MAX as f32);
    let speed = min * (max / min).powf(fraction);
    (speed * 100.0).round() / 100.0
}

fn pitch_fraction(semitones: f32) -> f32 {
    let (min, max) = (pace::PITCH_MIN as f32, pace::PITCH_MAX as f32);
    ((semitones - min) / (max - min)).clamp(0.0, 1.0)
}

/// Whole semitones, so 0 is one of the stops.
fn fraction_pitch(fraction: f32) -> f32 {
    let (min, max) = (pace::PITCH_MIN as f32, pace::PITCH_MAX as f32);
    (min + (max - min) * fraction.clamp(0.0, 1.0)).round()
}

/// In a strip, a slider with its value after it, as wide as the strip lets it be. In a list, a row
/// of its own. `reset` is None with the value already at its usual.
#[allow(clippy::too_many_arguments)]
fn slider_element(
    slider: Slider,
    layout: ControlsLayout,
    scrub: &ScrubState,
    value: String,
    paint: impl Fn(Bounds<Pixels>, &mut Window) + 'static,
    set: impl Fn(f32, &mut App) + Clone + 'static,
    reset: Option<impl Fn(&mut App) + 'static>,
    wheel: impl Fn(&ScrollWheelEvent, &mut App) + 'static,
) -> AnyElement {
    let (id, reset_id) = match slider {
        Slider::Speed => ("controls-speed", "controls-speed-reset"),
        Slider::Pitch => ("controls-pitch", "controls-pitch-reset"),
        Slider::Volume => ("controls-volume", "controls-volume-reset"),
    };

    let track = div()
        .flex_1()
        .min_w(tokens::SLIDER_MIN_W)
        .h(tokens::CONTROL_H)
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, {
            let (scrub, set) = (scrub.clone(), set.clone());
            move |event, _, cx| {
                scrub.begin();
                if let Some(fraction) = scrub.fraction(event.position.x) {
                    set(fraction, cx);
                }
            }
        })
        .child(
            canvas(
                {
                    let scrub = scrub.clone();
                    move |bounds, _, _| scrub.set_bounds(bounds)
                },
                {
                    let scrub = scrub.clone();
                    move |bounds, _, window, _| {
                        paint(bounds, window);
                        panel::scrub_on_paint(&scrub, window, set);
                    }
                },
            )
            .size_full(),
        );

    if layout == ControlsLayout::List {
        let reset = reset.map(|set| list::reset(reset_id, set));
        // The list scrolls under it, so a wheel it takes goes no further.
        let track = track.w_full().id(id).on_scroll_wheel(move |event, _, cx| {
            cx.stop_propagation();
            wheel(event, cx);
        });
        return list::slider(slider.name(), value, reset, track).into_any_element();
    }

    let row = div()
        .flex_1()
        .max_w(tokens::SLIDER_MAX_W)
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .px(tokens::SPACE_XS)
        .child(track)
        .child(
            div()
                .w(px(READOUT_W) * palette::row_scale())
                .flex_none()
                .whitespace_nowrap()
                .text_center()
                .text_sm()
                .text_color(palette::text_muted())
                .child(value),
        );
    let row = Tip::keyed(id, slider.label())
        .apply(row)
        .on_scroll_wheel(move |event, _, cx| wheel(event, cx));
    row.into_any_element()
}

impl ControlsPanel {
    fn buttons_page(&mut self, q: &Query, window: &mut Window, cx: &mut Context<Self>) -> PageBody {
        self.sync_tips(window, cx);

        let add = settings_ui::small_button(
            rox_i18n::t!("button-editor-add"),
            icons::PLUS,
            false,
            cx.listener(|this, _, _, cx| this.add_button(cx)),
        );

        let mut list = div().flex().flex_col().gap(tokens::SPACE_MD);
        if self.config.buttons.is_empty() {
            list = list.child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("button-editor-empty")),
            );
        }
        let own = self.window.unwrap_or_else(|| window.window_handle());
        let views = steer::view_names(own, cx, None);
        for index in 0..self.config.buttons.len() {
            list = list.child(self.button_block(index, &views, cx));
        }

        PageBody::new().section(Section::new(
            q,
            icons::GAMEPAD,
            rox_i18n::t!("button-editor-section-buttons"),
            Some(add.into_any_element()),
            |rows| {
                rows.custom(&["button", "command", "custom", "case", "state"], || {
                    list.into_any_element()
                })
            },
        ))
    }

    fn layout_page(&mut self, q: &Query, cx: &mut Context<Self>) -> PageBody {
        PageBody::new().section(Section::bare(q, |rows| {
            let rows = rows.keyed(
                "controls-show-as",
                &["row", "list", "strip", "vertical", "menu"],
                panel::choices_shared(
                    &[
                        (rox_i18n::t!("controls-show-as-row"), ControlsLayout::Row),
                        (rox_i18n::t!("controls-show-as-list"), ControlsLayout::List),
                    ],
                    self.config.layout,
                    |this: &mut Self, layout, cx| {
                        this.config.layout = layout;
                        cx.notify();
                    },
                    cx,
                ),
            );

            // A list's rows are as wide as the panel, which leaves nothing to align.
            let rows = match self.config.layout {
                ControlsLayout::Row => panel::align_rows(
                    rows,
                    self.config.align,
                    |this: &mut Self, align, cx| {
                        this.config.align = align;
                        cx.notify();
                    },
                    cx,
                ),

                ControlsLayout::List => rows,
            };

            rows.block(
                "button-editor-section-layout",
                &["order", "reorder", "hide", "show", "tray"],
                panel::arrange_editor(
                    "controls-items",
                    well_registry(&self.config.buttons),
                    &self.config.items,
                    |this: &mut Self, items, cx| {
                        this.config.items = items;
                        cx.notify();
                    },
                    cx,
                ),
            )
        }))
    }

    fn sync_tips(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted: Vec<(u64, String)> = self
            .config
            .buttons
            .iter()
            .flat_map(|def| {
                def.cases
                    .iter()
                    .map(move |case| (def.id, case.when.clone()))
            })
            .collect();

        self.tips.retain(|key, _| wanted.contains(key));

        for key in wanted {
            if self.tips.contains_key(&key) {
                continue;
            }

            let current = self
                .case(key.0, &key.1)
                .map(|case| case.tip.clone())
                .unwrap_or_default();
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder_key("button-editor-tip-placeholder", window, cx)
                    .default_value(current)
            });
            let (id, when) = key.clone();
            let events = cx.subscribe(
                &input,
                move |this: &mut Self, input, event: &InputEvent, cx| {
                    if !matches!(event, InputEvent::Change) {
                        return;
                    }

                    let text = input.read(cx).value().to_string();
                    if let Some(case) = this.case_mut(id, &when) {
                        case.tip = text;
                        cx.notify();
                    }
                },
            );
            self.tips.insert(key, (input, events));
        }
    }

    fn case(&self, id: u64, when: &str) -> Option<&ButtonCase> {
        self.button(id)?.cases.iter().find(|case| case.when == when)
    }

    fn case_mut(&mut self, id: u64, when: &str) -> Option<&mut ButtonCase> {
        self.button_mut(id)?
            .cases
            .iter_mut()
            .find(|case| case.when == when)
    }

    fn button(&self, id: u64) -> Option<&CustomButton> {
        self.config.buttons.iter().find(|def| def.id == id)
    }

    fn button_mut(&mut self, id: u64) -> Option<&mut CustomButton> {
        self.config.buttons.iter_mut().find(|def| def.id == id)
    }

    fn add_button(&mut self, cx: &mut Context<Self>) {
        self.config.buttons.push(CustomButton::default());
        assign_button_ids(&mut self.config.buttons);

        if let Some(added) = self.config.buttons.last() {
            self.open.insert(added.id);
        }
        cx.notify();
    }

    fn toggle_open(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.open.remove(&id) {
            self.open.insert(id);
        }
        cx.notify();
    }

    fn remove_button(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.config.buttons.len() {
            remove_at(&mut self.config.buttons, &mut self.config.items, index);
            cx.notify();
        }
    }

    fn move_button(&mut self, index: usize, delta: isize, cx: &mut Context<Self>) {
        let Some(to) = index.checked_add_signed(delta) else {
            return;
        };

        if to < self.config.buttons.len() {
            self.config.buttons.swap(index, to);
            cx.notify();
        }
    }

    fn button_block(&self, index: usize, views: &[Named], cx: &mut Context<Self>) -> Stateful<Div> {
        let def = &self.config.buttons[index];
        let id = def.id;
        let last = self.config.buttons.len() - 1;
        let spec = state_spec(&def.state);

        let name = if def.action.is_empty() {
            rox_i18n::t!("button-editor-unnamed")
        } else {
            command_label(&def.action)
        };

        let open = self.open.contains(&id);
        let header = settings_ui::block_header(
            div()
                .id(SharedString::from(format!("button-fold-{id}")))
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| this.toggle_open(id, cx)),
                )
                .child(
                    svg()
                        .path(if open {
                            icons::CHEVRON_DOWN
                        } else {
                            icons::CHEVRON_RIGHT
                        })
                        .size(px(12.))
                        .text_color(palette::text_muted()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(name),
                ),
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .child(settings_ui::icon_button(
                    icons::ARROW_UP,
                    index == 0,
                    cx.listener(move |this, _, _, cx| this.move_button(index, -1, cx)),
                ))
                .child(settings_ui::icon_button(
                    icons::ARROW_DOWN,
                    index == last,
                    cx.listener(move |this, _, _, cx| this.move_button(index, 1, cx)),
                ))
                .child(settings_ui::icon_button(
                    icons::TRASH,
                    false,
                    cx.listener(move |this, _, _, cx| this.remove_button(index, cx)),
                )),
        );

        let mut block = div()
            .id(SharedString::from(format!("button-{id}")))
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(header);

        if !open {
            return block;
        }

        block = block.child(setting_row(
            rox_i18n::t!("button-editor-action"),
            Some(rox_i18n::t!("button-editor-action.description")),
            self.command_field(id, def, cx),
        ));

        if def.action.is_empty() {
            return block;
        }

        if let Some(argument) = argument(&def.action, || views.to_vec()) {
            block = block.child(setting_row(
                argument.label.clone(),
                Some(argument.description.clone()),
                self.argument_field(id, def, argument, cx),
            ));
        }

        block = block
            .child(setting_row(
                rox_i18n::t!("button-editor-state"),
                Some(rox_i18n::t!("button-editor-state.description")),
                self.state_field(id, def, cx),
            ))
            .child(self.preview_row(def, spec, cx));

        for case in &def.cases {
            block = block.child(self.case_block(id, case, spec, cx));
        }

        block
    }

    fn argument_field(
        &self,
        id: u64,
        def: &CustomButton,
        argument: CommandArgument,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (command, _) = keymap::split(&def.action);
        let command = command.to_string();
        commands::prepare(&def.action, cx);

        argument_picker(
            "button-argument",
            &def.action,
            argument.options,
            move |this: &mut Self, name: String, cx| {
                if let Some(def) = this.button_mut(id) {
                    def.action = match name.is_empty() {
                        true => command.clone(),
                        false => keymap::with_arg(&command, &name),
                    };
                }
                cx.notify();
            },
            cx,
        )
        .into_any_element()
    }

    fn command_field(&self, id: u64, def: &CustomButton, cx: &mut Context<Self>) -> AnyElement {
        let (command, _) = keymap::split(&def.action);
        let current: Option<SharedString> = (!command.is_empty())
            .then(|| SharedString::from(command.to_string()))
            .filter(|action| keymap::COMMANDS.iter().any(|command| *action == command.id));
        let label = match &current {
            Some(action) => command_label(action),
            None => rox_i18n::t!("button-editor-action-none"),
        };

        search_picker(
            "button-action",
            command_rows(),
            label,
            current,
            rox_i18n::t!("button-editor-action-search"),
            rox_i18n::t!("button-editor-action-empty"),
            move |this: &mut Self, value, cx| {
                let Some(value) = value else {
                    return;
                };

                if let Some(def) = this.button_mut(id) {
                    if keymap::split(&def.action).0 != value {
                        def.action = value;
                    }

                    // A button for one layout, speed or preset lights for its own unless it was
                    // told to follow another state. A jump goes to its view and never lights.
                    let own = buttons::own_state(keymap::split(&def.action).0);
                    if let Some(own) = own
                        && def.state.is_empty()
                    {
                        def.state = own.id.to_string();
                        def.cases = seed_cases(state_spec(&def.state), &def.cases);
                    }

                    if def.cases.is_empty() {
                        def.cases = seed_cases(None, &[]);

                        if let (Some(icon), Some(case)) =
                            (stock_icon(&def.action), def.cases.first_mut())
                        {
                            case.icon = icon.to_string();
                        }
                    }
                }
                cx.notify();
            },
            cx,
        )
        .into_any_element()
    }

    fn state_field(&self, id: u64, def: &CustomButton, cx: &mut Context<Self>) -> AnyElement {
        picker(
            "button-state",
            def.state.clone(),
            state_options(),
            false,
            move |this: &mut Self, state: String, cx| {
                let spec = state_spec(&state);
                if let Some(def) = this.button_mut(id) {
                    def.state = state;
                    def.cases = seed_cases(spec, &def.cases);
                    prefill_action(&mut def.action, spec);
                }
                cx.notify();
            },
            cx,
        )
        .into_any_element()
    }

    fn preview_row(
        &self,
        def: &CustomButton,
        spec: Option<&'static StateSpec>,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut row = div().flex().flex_row().items_start().gap(tokens::SPACE_MD);

        for (index, case) in def.cases.iter().enumerate() {
            let resolved = look(def, Some(&case.when));
            let id = SharedString::from(format!("preview-{}-{index}", def.id));
            row = row.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(2.))
                    .child(button_element(
                        id,
                        &resolved,
                        false,
                        press(None, def.action.clone()),
                        cx,
                    ))
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(case_label(spec, &case.when)),
                    ),
            );
        }

        setting_row(rox_i18n::t!("button-editor-preview"), None, row)
    }

    fn case_block(
        &self,
        id: u64,
        case: &ButtonCase,
        spec: Option<&'static StateSpec>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let when = case.when.clone();
        let roles: Vec<(String, SharedString)> = palette::ROLES
            .iter()
            .map(|role| (role.name.to_string(), settings_ui::role_label(role.name)))
            .collect();

        let icon = {
            let when = when.clone();
            icon_picker(
                "case-icon",
                &case.icon,
                move |this: &mut Self, path: SharedString, cx| {
                    if let Some(case) = this.case_mut(id, &when) {
                        case.icon = path.to_string();
                        cx.notify();
                    }
                },
                cx,
            )
        };

        let color = {
            let when = when.clone();
            let current = if case.color.is_empty() {
                "text".to_string()
            } else {
                case.color.clone()
            };
            picker(
                "case-color",
                current,
                roles,
                false,
                move |this: &mut Self, role: String, cx| {
                    if let Some(case) = this.case_mut(id, &when) {
                        case.color = role;
                        cx.notify();
                    }
                },
                cx,
            )
        };

        let mut body = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(settings_ui::block_header(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(case_label(spec, &when)),
                div(),
            ))
            .child(setting_row(rox_i18n::t!("button-editor-icon"), None, icon))
            .child(setting_row(
                rox_i18n::t!("button-editor-color"),
                None,
                color,
            ));

        if let Some((input, _)) = self.tips.get(&(id, when.clone())) {
            body = body.child(setting_row(
                rox_i18n::t!("button-editor-tip"),
                None,
                div().w(px(180.)).child(Input::new(input).small()),
            ));
        }

        div()
            .id(SharedString::from(format!("case-{id}-{when}")))
            .child(settings_ui::nested(body))
    }
}

pub(crate) fn state_options() -> Vec<(String, SharedString)> {
    let mut options = vec![(String::new(), rox_i18n::t!("button-editor-state-none"))];
    options.extend(
        buttons::STATES
            .iter()
            .map(|spec| (spec.id.to_string(), rox_i18n::t!(spec.label_key))),
    );

    options
}

fn case_label(spec: Option<&'static StateSpec>, when: &str) -> SharedString {
    let Some(spec) = spec else {
        return rox_i18n::t!("button-editor-case-always");
    };

    spec.cases
        .iter()
        .find(|case| case.id == when)
        .map(|case| rox_i18n::t!(case.label_key))
        .unwrap_or_else(|| rox_i18n::t!("button-editor-case-always"))
}

impl PanelSettings for ControlsPanel {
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

    fn pages(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("Layout", icons::ALIGN_LEFT),
            ("Content", icons::LAYOUT_GRID),
        ]
    }

    fn page_body(
        &mut self,
        page: &'static str,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        match page {
            "Layout" => self.layout_page(q, cx),

            _ => self.buttons_page(q, window, cx),
        }
    }
}

impl EventEmitter<PanelEvent> for ControlsPanel {}

impl Focusable for ControlsPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for ControlsPanel {
    fn panel_name(&self) -> &'static str {
        "custom controls"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("panel-title-custom-controls"),
        )
    }

    rox_panel_api::chrome_panel!();

    fn inner_padding(&self, _cx: &App) -> bool {
        false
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

    fn on_added_to(
        &mut self,
        tab_panel: WeakEntity<TabPanel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_panel = Some(tab_panel.clone());
        self.state
            .tab_hosts
            .update(cx, |hosts, _| hosts.report(tab_panel));
    }

    fn on_removed(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.tab_panel = None;
        self.held = None;
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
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

impl Render for ControlsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.window = Some(window.window_handle());
        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_rows_rebuild_when_the_language_changes() {
        let label = |rows: &[PickRow]| {
            rows.iter()
                .find(|row| row.value == Some(SharedString::from("toggle_playback")))
                .map(|row| row.label.clone())
                .expect("play/pause is offered")
        };

        rox_i18n::pin_thread_locale("en-CA");
        let english = label(&command_rows());
        assert_eq!(english, rox_i18n::t!("keymap-toggle-playback"));

        rox_i18n::pin_thread_locale("de");
        let german = label(&command_rows());
        assert_eq!(german, rox_i18n::t!("keymap-toggle-playback"));
        assert_ne!(english, german);

        rox_i18n::pin_thread_locale("en-CA");
        assert_eq!(label(&command_rows()), english);
    }

    fn b(id: u64) -> WellItem {
        WellItem::Button(id)
    }

    fn button(id: u64, action: &str, state: &str, cases: &[(&str, &str, &str)]) -> CustomButton {
        CustomButton {
            id,
            action: action.to_string(),
            state: state.to_string(),
            cases: cases
                .iter()
                .map(|(when, icon, color)| ButtonCase {
                    when: when.to_string(),
                    icon: icon.to_string(),
                    color: color.to_string(),
                    tip: String::new(),
                })
                .collect(),
        }
    }

    #[test]
    fn config_round_trips() {
        let config = ControlsConfig {
            buttons: vec![
                button(
                    3,
                    "toggle_playback",
                    "player.playback",
                    &[
                        ("playing", icons::PAUSE, "text"),
                        ("paused", icons::PLAY, "text"),
                    ],
                ),
                button(7, "cycle_loop", "", &[("", icons::REPEAT, "accent")]),
            ],
            items: vec![
                b(7),
                WellItem::Furniture(Furniture::Spacer(GapLength::Stretch)),
                b(3),
            ],
            align: Align::Center,
            ..ControlsConfig::default()
        };

        let json = serde_json::to_value(config.clone()).expect("the config serializes");
        let back: ControlsConfig = serde_json::from_value(json).expect("and reads back");

        assert!(
            back.buttons == config.buttons,
            "the buttons came back changed"
        );
        assert_eq!(back.items, config.items, "the well came back changed");
        assert!(back.align == Align::Center);
    }

    #[test]
    fn a_strip_saves_as_it_did_and_a_list_says_so() {
        let strip = serde_json::to_value(ControlsConfig::default()).unwrap();
        assert!(strip.get("layout").is_none());
        let back: ControlsConfig = serde_json::from_value(strip).unwrap();
        assert_eq!(back.layout, ControlsLayout::Row);

        let list = serde_json::to_value(ControlsConfig {
            layout: ControlsLayout::List,
            ..ControlsConfig::default()
        })
        .unwrap();
        assert_eq!(list["layout"], "list");
        let back: ControlsConfig = serde_json::from_value(list).unwrap();
        assert_eq!(back.layout, ControlsLayout::List);
    }

    #[test]
    fn the_playback_menu_runs_only_commands_there_are() {
        let menu = playback_menu();
        for def in &menu.buttons {
            assert!(keymap::dispatches(&def.action), "{}", def.action);
            assert!(state_spec(&def.state).is_some(), "{}", def.state);
        }
        assert_eq!(normalize_items(&menu.items, &menu.buttons), menu.items);
        assert_eq!(
            menu.items
                .iter()
                .filter(|i| matches!(i, WellItem::Button(_)))
                .count(),
            menu.buttons.len()
        );
    }

    #[test]
    fn a_row_says_how_its_command_stands() {
        use list::Mark;
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let mark = |action: &str, state: &str, case: &str| {
            list::mark(&button(1, action, state, &[]), Some(case))
        };
        assert_eq!(mark("toggle_eq", "", "on"), Mark::Switch(true));
        assert_eq!(mark("toggle_eq", "player.eq", "off"), Mark::Switch(false));
        assert_eq!(mark("toggle_mute", "", "muted"), Mark::Switch(true));
        assert_eq!(mark("nightcore", "", "active"), Mark::Tick(true));
        assert_eq!(mark("set_speed:1.25", "", "inactive"), Mark::Tick(false));
        assert_eq!(mark("cycle_loop", "", "all"), Mark::Reading("Queue".into()));
        assert_eq!(mark("toggle_playback", "", "paused"), Mark::Nothing);
        assert_eq!(
            mark("play_random", "player.eq", "on"),
            Mark::Reading("On".into()),
            "a press on it doesn't switch the equalizer"
        );
        assert_eq!(
            list::mark(&button(1, "play_random", "", &[]), None),
            Mark::Nothing
        );
        assert_eq!(list::mark(&button(1, "", "", &[]), None), Mark::Nothing);
    }

    #[test]
    fn a_row_goes_by_its_own_text_then_its_command() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let label = |def: &CustomButton, case| list::label(def, case, &look(def, case));

        let mut random = button(1, "play_random", "", &[("", icons::DICE, "text")]);
        assert_eq!(label(&random, None), command_label("play_random"));
        random.cases[0].tip = "Surprise Me".into();
        assert_eq!(label(&random, None), "Surprise Me");

        let eq = button(2, "toggle_eq", "", &[("", icons::SLIDERS, "text")]);
        assert_eq!(label(&eq, Some("on")), "Equalizer");
    }

    #[test]
    fn a_list_is_as_tall_as_its_rows() {
        let menu = playback_menu();
        let all = list::height(&placed(&menu.items, &menu.buttons));
        let less = list::height(&placed(&menu.items[1..], &menu.buttons));
        assert!(all > less);
        assert!(
            list::height(&[]) > px(0.),
            "an empty list still has its hint"
        );
    }

    #[test]
    fn a_slider_saves_by_name_and_sits_in_a_strip_once() {
        let items = vec![
            WellItem::Slider(Slider::Speed),
            WellItem::Furniture(Furniture::Spacer(GapLength::Stretch)),
            WellItem::Slider(Slider::Volume),
        ];
        let saved = serde_json::to_value(&items).unwrap();
        assert_eq!(saved, serde_json::json!(["speed", "spacer", "volume"]));

        let back: Vec<WellItem> = serde_json::from_value(saved).unwrap();
        assert_eq!(back, items);

        let twice = [items.clone(), items.clone()].concat();
        let kept = normalize_items(&twice, &[]);
        assert_eq!(
            kept.iter()
                .filter(|item| matches!(item, WellItem::Slider(_)))
                .count(),
            2
        );
    }

    #[test]
    fn the_speed_slider_centers_on_normal_speed() {
        assert_eq!(fraction_speed(0.0), 0.5);
        assert_eq!(fraction_speed(0.5), 1.0);
        assert_eq!(fraction_speed(1.0), 2.0);
        assert_eq!(fraction_speed(0.51), 1.0, "close enough lands on it");

        for speed in [0.5, 0.85, 1.0, 1.25, 1.5, 2.0] {
            let back = fraction_speed(speed_fraction(speed));
            assert!((back - speed).abs() < 0.001, "{speed} came back as {back}");
        }
    }

    #[test]
    fn the_pitch_slider_stops_on_whole_semitones_with_none_in_the_middle() {
        assert_eq!(fraction_pitch(0.0), -12.0);
        assert_eq!(fraction_pitch(0.5), 0.0);
        assert_eq!(fraction_pitch(0.515), 0.0, "close enough lands on it");
        assert_eq!(fraction_pitch(1.0), 12.0);

        for semitones in -12i8..=12 {
            let semitones = f32::from(semitones);
            assert_eq!(fraction_pitch(pitch_fraction(semitones)), semitones);
        }
    }

    fn own(action: &str) -> Option<&'static str> {
        buttons::own_state(keymap::split(action).0).map(|spec| spec.id)
    }

    #[test]
    fn a_layout_button_keeps_its_layout() {
        let cinema = button(
            4,
            "switch_layout:Cinema",
            buttons::LAYOUT_STATE,
            &[("active", icons::MONITOR_PLAY, "accent")],
        );

        let json = serde_json::to_value(&cinema).expect("the button serializes");
        assert_eq!(json["action"], "switch_layout:Cinema");

        let back: CustomButton = serde_json::from_value(json).expect("and reads back");
        assert!(back == cinema);
        assert_eq!(own(&back.action), Some(buttons::LAYOUT_STATE));
        assert!(keymap::dispatches(&back.action));
    }

    #[test]
    fn picking_the_layout_state_prefills_the_bare_switch() {
        let layout = state_spec(buttons::LAYOUT_STATE).expect("the layout state is in the catalog");

        let mut empty = String::new();
        prefill_action(&mut empty, Some(layout));
        assert_eq!(empty, "switch_layout");
        assert_eq!(own(&empty), Some(buttons::LAYOUT_STATE));
        assert!(
            !keymap::dispatches(&empty),
            "a switch with no layout runs nothing"
        );
    }

    #[test]
    fn a_view_button_keeps_its_view_and_lists_one_gone_missing() {
        let lyrics = button(
            5,
            "show_view:Lyrics",
            buttons::VIEW_STATE,
            &[("active", icons::PANEL_LEFT, "accent")],
        );
        let json = serde_json::to_value(&lyrics).expect("the button serializes");
        let back: CustomButton = serde_json::from_value(json).expect("and reads back");
        assert!(back == lyrics);
        assert_eq!(own(&back.action), Some(buttons::VIEW_STATE));
        assert!(keymap::dispatches(&back.action));

        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let names = ["Songs", "Lyrics"].map(|name| Named::view(name.into()));
        let held: Vec<String> = view_options("".into(), Some("Lyrics"), &names)
            .into_iter()
            .map(|(value, _)| value)
            .collect();
        assert_eq!(held, ["", "Songs", "Lyrics"]);

        let lost = view_options("".into(), Some("Gone"), &names);
        assert_eq!(lost[1].0, "Gone", "a view the window lost stays listed");
        assert_eq!(lost.len(), 4);
    }

    #[test]
    fn a_jump_button_can_name_a_view_or_leave_it() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let names = || vec![Named::view("Songs".into()), Named::view("Lyrics".into())];

        let bare = argument("jump_to_playing", names).expect("a jump takes a view");
        let named = argument("jump_to_playing:Songs", names).expect("a jump takes a view");
        for picked in [bare, named] {
            let values: Vec<&str> = picked.options.iter().map(|(v, _)| v.as_str()).collect();
            assert_eq!(values, ["", "Songs", "Lyrics"]);
            assert_eq!(picked.options[0].1.as_ref(), "Keep the current view");
        }

        assert!(argument("toggle_playback", names).is_none());
        assert!(argument("", names).is_none());
    }

    #[test]
    fn picking_the_view_state_prefills_the_bare_command() {
        let view = state_spec(buttons::VIEW_STATE).expect("the view state is in the catalog");

        let mut empty = String::new();
        prefill_action(&mut empty, Some(view));
        assert_eq!(empty, "show_view");
        assert_eq!(own(&empty), Some(buttons::VIEW_STATE));
        assert!(
            !keymap::dispatches(&empty),
            "a view button with no view runs nothing"
        );
    }

    #[test]
    fn a_speed_button_keeps_its_speed_and_lists_one_off_the_presets() {
        let fast = button(
            6,
            "set_speed:1.5",
            buttons::SPEED_STATE,
            &[("active", icons::GAUGE, "accent")],
        );
        let json = serde_json::to_value(&fast).expect("the button serializes");
        let back: CustomButton = serde_json::from_value(json).expect("and reads back");
        assert!(back == fast);
        assert_eq!(own(&back.action), Some(buttons::SPEED_STATE));
        assert!(keymap::dispatches(&back.action));

        let listed = speed_options(Some("1.5"));
        assert_eq!(listed.len(), SPEEDS.len() + 1);
        assert!(listed[0].0.is_empty());
        for ((value, _), speed) in listed[1..].iter().zip(SPEEDS) {
            assert_eq!(buttons::speed_arg(value), Some(speed));
        }

        let odd = speed_options(Some("1.1"));
        assert_eq!(odd.len(), listed.len() + 1);
        assert_eq!(odd[1].0, "1.1", "a speed off the presets stays listed");
    }

    #[test]
    fn picking_the_speed_state_prefills_the_bare_command() {
        let speed = state_spec(buttons::SPEED_STATE).expect("the speed state is in the catalog");

        let mut empty = String::new();
        prefill_action(&mut empty, Some(speed));
        assert_eq!(empty, "set_speed");
        assert_eq!(own(&empty), Some(buttons::SPEED_STATE));
        assert!(
            !keymap::dispatches(&empty),
            "a speed button with no speed runs nothing"
        );
    }

    #[test]
    fn items_normalize() {
        let buttons = vec![
            button(3, "toggle_playback", "", &[]),
            button(7, "cycle_loop", "", &[]),
        ];

        let spacer = WellItem::Furniture(Furniture::Spacer(GapLength::Stretch));
        assert_eq!(
            normalize_items(&[b(9), b(7), spacer, b(7), b(3), spacer, b(0)], &buttons),
            vec![b(7), spacer, b(3), spacer]
        );
        assert_eq!(normalize_items(&[], &buttons), Vec::<WellItem>::new());
        assert_eq!(normalize_items(&[b(3), b(7)], &[]), Vec::<WellItem>::new());
    }

    #[test]
    fn the_well_reads_numbers_and_words() {
        let old: Vec<WellItem> = serde_json::from_str("[3, 7]").expect("the old shape parses");
        assert_eq!(old, vec![b(3), b(7)]);

        let mixed: Vec<WellItem> =
            serde_json::from_str(r#"[3, "spacer", 7, "divider"]"#).expect("the mixed shape parses");
        assert_eq!(
            mixed,
            vec![
                b(3),
                WellItem::Furniture(Furniture::Spacer(GapLength::Stretch)),
                b(7),
                WellItem::Furniture(Furniture::Divider(DividerStyle::Stretch)),
            ]
        );

        let json = serde_json::to_string(&mixed).expect("and writes back");
        assert_eq!(json, r#"[3,"spacer",7,"divider"]"#);
    }

    #[test]
    fn removing_a_button_drops_it_from_the_well() {
        let mut buttons = vec![
            button(3, "toggle_playback", "", &[]),
            button(7, "cycle_loop", "", &[]),
        ];
        let mut items = vec![b(7), b(3)];

        remove_at(&mut buttons, &mut items, 1);

        assert_eq!(items, vec![b(3)]);
        assert_eq!(buttons.len(), 1);
        assert_eq!(buttons[0].id, 3);

        remove_at(&mut buttons, &mut items, 4);
        assert_eq!(buttons.len(), 1);
    }

    #[test]
    fn the_strip_follows_the_well_not_the_list() {
        let buttons = vec![
            button(3, "toggle_playback", "", &[]),
            button(7, "cycle_loop", "", &[]),
            button(9, "play_random", "", &[]),
        ];

        let drawn: Vec<Option<u64>> = placed(
            &[
                b(7),
                WellItem::Furniture(Furniture::Divider(DividerStyle::Stretch)),
                b(3),
            ],
            &buttons,
        )
        .iter()
        .map(|slot| match slot {
            Placed::Button(def) => Some(def.id),
            Placed::Furniture(_) | Placed::Slider(_) => None,
        })
        .collect();
        assert_eq!(
            drawn,
            vec![Some(7), None, Some(3)],
            "the strip sorted itself by definition"
        );
        assert!(
            !drawn.contains(&Some(9)),
            "a button off the well reached the strip"
        );

        assert!(placed(&[], &buttons).is_empty());
        assert!(placed(&[b(42)], &buttons).is_empty());
    }

    #[test]
    fn ids_normalize() {
        let mut buttons = vec![
            button(0, "", "", &[]),
            button(4, "", "", &[]),
            button(4, "", "", &[]),
            button(0, "", "", &[]),
            button(1, "", "", &[]),
        ];
        assign_button_ids(&mut buttons);

        let ids: Vec<u64> = buttons.iter().map(|def| def.id).collect();
        assert!(
            ids.iter().all(|id| *id != 0),
            "{ids:?} kept an unassigned id"
        );

        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "{ids:?} repeats an id");

        assert_eq!(ids[1], 4);
        assert_eq!(ids[4], 1);
    }

    #[test]
    fn an_unknown_icon_falls_back() {
        assert_eq!(icon_for(icons::PLAY), icons::PLAY);
        assert_eq!(icon_for("icons/does-not-exist.svg"), icons::SQUARE_DASHED);
        assert_eq!(icon_for(""), icons::SQUARE_DASHED);
    }

    #[test]
    fn an_unknown_colour_falls_back() {
        assert_eq!(color_for("accent"), palette::accent());
        assert_eq!(color_for("not-a-role"), palette::text());
        assert_eq!(color_for(""), palette::text());
    }

    #[test]
    fn picking_a_state_seeds_every_case() {
        let spec = state_spec("player.repeat").expect("repeat is in the catalog");
        let seeded = seed_cases(Some(spec), &[]);

        assert_eq!(seeded.len(), spec.cases.len());
        for (case, stock) in seeded.iter().zip(spec.cases) {
            assert_eq!(case.when, stock.id);
            assert_eq!(case.icon, stock.icon);
            assert_eq!(case.color, stock.color);
            assert!(case.tip.is_empty(), "the stock look carries no tooltip");
        }
    }

    #[test]
    fn reseeding_keeps_matching_cases() {
        let repeat = state_spec("player.repeat").expect("repeat is in the catalog");
        let mut held = seed_cases(Some(repeat), &[]);
        held[1].icon = icons::INFINITY.to_string();
        held[1].tip = "mine".to_string();
        held.push(ButtonCase {
            when: "gone".to_string(),
            icon: icons::DICE.to_string(),
            color: "accent".to_string(),
            tip: String::new(),
        });

        let again = seed_cases(Some(repeat), &held);

        assert_eq!(again.len(), repeat.cases.len());
        assert_eq!(again[1].icon, icons::INFINITY, "an edited icon survived");
        assert_eq!(again[1].tip, "mine");
        assert!(
            !again.iter().any(|case| case.when == "gone"),
            "a case the state can't be in kept its row"
        );

        let stateless = seed_cases(None, &again);
        assert_eq!(stateless.len(), 1);
        assert!(stateless[0].when.is_empty());
    }

    #[test]
    fn picking_a_state_prefills_an_empty_action_only() {
        let repeat = state_spec("player.repeat").expect("repeat is in the catalog");

        let mut empty = String::new();
        prefill_action(&mut empty, Some(repeat));
        assert_eq!(empty, "cycle_loop");

        let mut chosen = "play_random".to_string();
        prefill_action(&mut chosen, Some(repeat));
        assert_eq!(chosen, "play_random", "a chosen action was overwritten");

        let mut stateless = String::new();
        prefill_action(&mut stateless, None);
        assert!(stateless.is_empty());
    }

    #[test]
    fn every_state_action_is_a_global_command() {
        for spec in buttons::STATES {
            if spec.action.is_empty() {
                continue;
            }

            let Some(command) = keymap::COMMANDS.iter().find(|c| c.id == spec.action) else {
                panic!("{} prefills unknown command {}", spec.id, spec.action);
            };
            assert!(
                command.reach == keymap::Reach::Global,
                "{} prefills the panel-scoped command {}",
                spec.id,
                spec.action
            );
        }
    }

    #[test]
    fn only_the_position_bound_commands_lock() {
        for action in [
            "bookmark",
            "bookmark_named",
            "prev_bookmark",
            "next_bookmark",
            "cue",
            "cue_prev",
            "cue_next",
            "ab_repeat",
        ] {
            assert!(needs_position(action), "{action} should lock");
        }

        for action in [
            "ab_clear",
            "toggle_playback",
            "next_track",
            "cycle_loop",
            "",
        ] {
            assert!(!needs_position(action), "{action} should not lock");
        }
    }

    #[test]
    fn stock_icons_are_commands_in_the_catalog() {
        for (action, icon) in STOCK_ICONS {
            assert!(
                keymap::global_commands().any(|c| c.id == *action),
                "{action} is not a global command"
            );
            assert!(
                icons::CATALOG.contains(icon),
                "{icon} is not in the catalog"
            );
        }
    }

    #[test]
    fn every_position_bound_id_is_a_command() {
        for action in POSITION_BOUND {
            assert!(
                keymap::COMMANDS.iter().any(|c| c.id == *action),
                "{action} is not a command"
            );
        }
    }

    #[test]
    fn furniture_loads_every_saved_form() {
        let json = r#"[3,"spacer",{"item":"spacer","variant":"small"},7,"divider",{"item":"divider","variant":"bar"}]"#;
        let well: Vec<WellItem> = serde_json::from_str(json).expect("the rich shape parses");
        assert_eq!(
            well,
            vec![
                b(3),
                WellItem::Furniture(Furniture::Spacer(GapLength::Stretch)),
                WellItem::Furniture(Furniture::Spacer(GapLength::Small)),
                b(7),
                WellItem::Furniture(Furniture::Divider(DividerStyle::Stretch)),
                WellItem::Furniture(Furniture::Divider(DividerStyle::Bar)),
            ]
        );
        assert_eq!(serde_json::to_string(&well).expect("and writes back"), json);
    }
}
